mod cache;
mod config;
mod manifest;
mod processor;
mod resolver;

use crate::cache::TileCache;
use crate::config::Config;
use crate::processor::{ImageProcessor, ProcessError};
use crate::resolver::Resolver;
use iiif_core::{IiifPath, ImageInfo, ImageRequest, parse_path};

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderValue, Method, Request, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tower::ServiceExt;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

struct AppState {
    config: Config,
    processor: ImageProcessor,
    cache: TileCache,
    resolver: Resolver,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "rust_iiif=debug,tower_http=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = Config::load().expect("Failed to load configuration");

    std::fs::create_dir_all(&cfg.cache.disk_cache_dir).expect("Failed to create cache directory");
    if let Some(remote) = &cfg.remote {
        std::fs::create_dir_all(&remote.local_proxy_dir).expect("Failed to create remote proxy directory");
    }

    let state = Arc::new(AppState {
        config: cfg.clone(),
        processor: ImageProcessor::new(),
        cache: TileCache::new(cfg.cache.disk_cache_dir.clone(), cfg.parse_memory_limit()),
        resolver: Resolver::new(cfg.clone()),
    });

    let app = build_router(state, &cfg);

    let addr = format!("{}:{}", cfg.server.host, cfg.server.port)
        .parse::<SocketAddr>()
        .expect("Invalid address");
    tracing::info!("Listening on http://{}:{}", cfg.server.host, cfg.server.port);
    if cfg.wasm.enabled {
        tracing::info!("Client-side rendering examples: http://{}:{}/iiif-wasm/examples/", cfg.server.host, cfg.server.port);
    }
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

fn build_router(state: Arc<AppState>, cfg: &Config) -> Router {
    // Viewers and the Service Worker may live on another origin. Range-related
    // headers must be exposed so the client can do partial source reads.
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::HEAD, Method::OPTIONS])
        .allow_headers([header::RANGE, header::IF_NONE_MATCH, header::IF_MODIFIED_SINCE])
        .expose_headers([
            header::CONTENT_RANGE,
            header::ACCEPT_RANGES,
            header::CONTENT_LENGTH,
            header::LAST_MODIFIED,
            header::ETAG,
        ]);

    let mut app = Router::new()
        .route("/", get(index))
        // Using {*path} to capture identifiers with slashes
        .route("/iiif/3/{*full_path}", get(handle_iiif))
        .route("/manifest", get(handle_manifest_multi))
        .route("/manifest/{*identifier}", get(handle_manifest));

    if cfg.wasm.serve_source {
        app = app.route("/source/{*identifier}", get(handle_source));
    }

    let mut app = app.with_state(state);

    if cfg.wasm.enabled {
        // `Service-Worker-Allowed: /` lets /iiif-wasm/sw.js control pages at any path.
        let web = Router::new()
            .fallback_service(ServeDir::new(&cfg.wasm.web_dir).append_index_html_on_directories(true))
            .layer(SetResponseHeaderLayer::overriding(
                header::HeaderName::from_static("service-worker-allowed"),
                HeaderValue::from_static("/"),
            ))
            .layer(SetResponseHeaderLayer::if_not_present(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-cache"),
            ));
        app = app
            .nest("/iiif-wasm", web)
            .route("/examples", get(|| async { Redirect::temporary("/iiif-wasm/examples/") }));
    }

    app.layer(cors).layer(tower_http::trace::TraceLayer::new_for_http())
}

async fn index(State(state): State<Arc<AppState>>) -> Html<String> {
    let examples = if state.config.wasm.enabled {
        r#"<p>Client-side (WebAssembly) rendering examples: <a href="/iiif-wasm/examples/">/iiif-wasm/examples/</a></p>"#
    } else {
        ""
    };
    Html(format!(
        "<!doctype html><title>Rust IIIF Server</title><h1>Rust IIIF Server is running</h1>\
         <p>Image API: <code>{}{{identifier}}/info.json</code></p>{examples}",
        state.config.iiif.base_url
    ))
}

async fn handle_iiif(State(state): State<Arc<AppState>>, Path(full_path): Path<String>) -> Response {
    match parse_path(&full_path) {
        Ok(IiifPath::Info { identifier }) => get_info_logic(state, identifier).await,
        Ok(IiifPath::Image(req)) => get_image_logic(state, req, &full_path).await,
        Ok(IiifPath::Base { identifier }) => {
            Redirect::to(&format!("{}{}/info.json", state.config.iiif.base_url, identifier)).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, format!("Invalid IIIF request: {e}")).into_response(),
    }
}

async fn image_size(state: &AppState, identifier: &str) -> Result<(u32, u32), Response> {
    let Some(path) = state.resolver.resolve(identifier).await else {
        return Err((StatusCode::NOT_FOUND, "Image not found").into_response());
    };
    match state.processor.get_image_size(&path.to_string_lossy(), identifier) {
        Ok((w, h)) => Ok((w as u32, h as u32)),
        Err(e) => {
            tracing::error!("Failed to get image size: {:?}", e);
            Err((StatusCode::INTERNAL_SERVER_ERROR, "Failed to get image info").into_response())
        }
    }
}

async fn get_info_logic(state: Arc<AppState>, identifier: String) -> Response {
    match image_size(&state, &identifier).await {
        Ok((w, h)) => {
            let id_url = format!("{}{}", state.config.iiif.base_url, identifier);
            let mut info = ImageInfo::new(id_url, w, h);
            // Advertise the raw master so client-side renderers can find it.
            if state.config.wasm.serve_source && !identifier.contains(":page:") {
                if let Some(mime) = iiif_core::info::source_mime(&identifier) {
                    let base = manifest::public_base(&state.config.iiif.base_url);
                    info = info.with_source(format!("{base}source/{identifier}"), mime);
                }
            }
            Json(info).into_response()
        }
        Err(r) => r,
    }
}

async fn get_image_logic(state: Arc<AppState>, req: ImageRequest, full_path: &str) -> Response {
    let content_type = req.format.mime();
    // Cache key: the parameter part of the path (everything after the identifier).
    let cache_params = &full_path[req.identifier.len().min(full_path.len())..];
    let cache_key = TileCache::get_key(&req.identifier, cache_params);

    if let Some(cached_data) = state.cache.get(&cache_key).await {
        tracing::debug!("Cache hit for {}", cache_key);
        return ([(header::CONTENT_TYPE, content_type)], cached_data).into_response();
    }

    let Some(path) = state.resolver.resolve(&req.identifier).await else {
        return (StatusCode::NOT_FOUND, "Image not found").into_response();
    };
    match state.processor.process_image(&path.to_string_lossy(), &req) {
        Ok(data) => {
            state.cache.set(&cache_key, data.clone()).await;
            ([(header::CONTENT_TYPE, content_type)], data).into_response()
        }
        Err(ProcessError::BadRequest(m)) => (StatusCode::BAD_REQUEST, m).into_response(),
        Err(ProcessError::UnsupportedFormat(f)) => {
            (StatusCode::BAD_REQUEST, format!("Output format '{}' is not supported", f.extension())).into_response()
        }
        Err(ProcessError::Vips(e)) => {
            tracing::error!("Image processing error: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "Image processing failed").into_response()
        }
    }
}

/// Raw source asset for client-side rendering. Supports `Range`, `HEAD` and
/// conditional requests (via tower-http's `ServeFile`).
async fn handle_source(
    State(state): State<Arc<AppState>>,
    Path(identifier): Path<String>,
    request: Request<Body>,
) -> Response {
    if identifier.contains(":page:") {
        // PDF pages are rasterised server-side only.
        return (StatusCode::NOT_FOUND, "No raw source for PDF pages").into_response();
    }
    let Some(path) = state.resolver.resolve(&identifier).await else {
        return (StatusCode::NOT_FOUND, "Image not found").into_response();
    };
    match ServeFile::new(&path).oneshot(request).await {
        Ok(mut res) => {
            res.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600"));
            res.into_response()
        }
        Err(e) => {
            tracing::error!("Failed to serve source {}: {:?}", identifier, e);
            (StatusCode::INTERNAL_SERVER_ERROR, "Failed to read source").into_response()
        }
    }
}

/// IIIF Presentation 3 manifest with a single canvas for one image.
async fn handle_manifest(State(state): State<Arc<AppState>>, Path(identifier): Path<String>) -> Response {
    build_manifest(&state, vec![identifier.clone()], format!("manifest/{identifier}")).await
}

/// `/manifest?ids=a.tif,b.jpg` builds a multi-canvas manifest.
async fn handle_manifest_multi(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let ids: Vec<String> = q
        .get("ids")
        .map(|s| s.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect())
        .unwrap_or_default();
    if ids.is_empty() {
        return (StatusCode::BAD_REQUEST, "Pass ?ids=identifier1,identifier2").into_response();
    }
    let path = format!("manifest?ids={}", ids.join(","));
    build_manifest(&state, ids, path).await
}

async fn build_manifest(state: &AppState, ids: Vec<String>, self_path: String) -> Response {
    let mut canvases = Vec::new();
    for id in &ids {
        match image_size(state, id).await {
            Ok((w, h)) => canvases.push(manifest::CanvasImage { identifier: id.clone(), width: w, height: h }),
            Err(r) => return r,
        }
    }
    let image_base = &state.config.iiif.base_url;
    let public_base = manifest::public_base(image_base);
    let label = if ids.len() == 1 { ids[0].clone() } else { format!("{} images", ids.len()) };
    let canvas_base = format!("{public_base}manifest/{}", ids.join(","));
    let m = manifest::build(&format!("{public_base}{self_path}"), &canvas_base, &label, image_base, &canvases);
    let mut res = Json(m).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/ld+json;profile=\"http://iiif.io/api/presentation/3/context.json\""),
    );
    res
}

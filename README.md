# Rust IIIF Server

A high-performance IIIF Image API v3 server written in Rust, optimized for production use on a single VM. Inspired by `serverless-iiif` but ported to Rust and `libvips` for maximum efficiency.

## Features

- **IIIF Image API v3 compliant**: Supports standard IIIF URI patterns.
- **Fast Image Processing**: Leverages `libvips` for low-latency, low-memory transformations.
- **Supported Formats**: Pyramidal TIFF (optimized), TIFF, JPG, PNG, WebP.
- **PDF Support**: Dynamically extracts pages from PDFs using `:page:N` in the identifier (e.g., `my-doc.pdf:page:0`).
- **Remote Storage (S3/Petabox)**: Supports fetching and caching images from S3-compatible or HTTP sources.
- **Two-Level Caching**:
    - **L1 (In-Memory)**: Fast access to frequently used tiles (using `moka`).
    - **L2 (Disk)**: Persistent cache for generated tiles to survive restarts.
- **Proxy Caching**: Remote source files are cached locally in a proxy directory to ensure fast subsequent tile generation.
- **Client-side rendering (WebAssembly)**: An optional Service Worker renders IIIF tiles in the browser from the raw source, offloading the server. See [Client-side rendering](#client-side-rendering-webassembly).
- **Presentation manifests**: `/manifest/{identifier}` and `/manifest?ids=a,b` generate IIIF Presentation 3 manifests for viewers.

## Prerequisites

- **libvips**: Must be installed on the host system.
  - macOS: `brew install vips`
  - Ubuntu/Debian: `sudo apt-get install libvips-dev`

## Installation & Setup

1. **Clone the repository.**
2. **Configure your server**: Create or edit `config.toml`.
   ```toml
   [server]
   port = 8080
   host = "0.0.0.0"

   [iiif]
   source_dir = "./images"  # Local directory for images
   base_url = "http://localhost:8080/iiif/3/"

   [cache]
   memory_limit = "512MB"   # Max RAM for tile cache
   disk_cache_dir = "./cache"
   disk_limit = "10GB"

   # Optional: Remote storage support (S3/HTTP)
   [remote]
   base_url = "https://s3.amazonaws.com/your-bucket-name/"
   local_proxy_dir = "./remote_proxy"
   ```
3. **Run the server**:
   - On macOS (via Homebrew): Use the provided helper script:
     ```bash
     ./run.sh
     ```
   - On other systems:
     ```bash
     cargo run --release
     ```

## Usage

### Local Files
Place your images in the `images/` directory. Access them via:
`http://localhost:8080/iiif/3/{identifier}/{region}/{size}/{rotation}/{quality}.{format}`

**Example**:
`http://localhost:8080/iiif/3/test.tif/full/max/0/default.jpg`

### Remote Files (S3/Petabox)
If a file is not found locally, the server will check the `[remote]` `base_url`. It will download the file once to `local_proxy_dir` and then serve tiles from that local copy.

**Example**:
If `https://s3.amazonaws.com/my-bucket/collection/item.jpg` exists, and your remote `base_url` is set to the bucket root:
`http://localhost:8080/iiif/3/collection/item.jpg/full/max/0/default.jpg`

### PDF Support
Access specific pages of a PDF by appending `:page:N` to the identifier.

**Example**:
`http://localhost:8080/iiif/3/document.pdf:page:0/full/512,/0/default.jpg`

## Client-side rendering (WebAssembly)

This idea was originally Justin Coyne's. He leveraged client-side processing in a viewer. This is an experiment to see if  it can be offloaded to the client for any viewer (clover, uv, etc) by adding a simple script in the head.  

The image pipeline can also run in the browser. A Service Worker intercepts IIIF Image API requests made by `<img>` tags or any viewer, fetches the raw master and renders the tile with a Rust → WebAssembly build of the same IIIF code the server uses (`crates/iiif-core`).

The client is not tied to this server. It works in front of **any** IIIF Image API service, as long as it can find the raw source file (see [Where the source comes from](#where-the-source-comes-from)), and even with **no IIIF server at all**, reading byte ranges from a static bucket.

```
[ <img> / Mirador / Clover / UV ]
      │ GET /iiif/3/{id}/{region}/{size}/{rotation}/{quality}.{format}
      ▼
[ Service Worker  web/sw.js ] ── Cache API: rendered tiles + source blocks
      │ GET {source URL}   (HTTP Range requests for TIFF, whole file otherwise)
      ▼
[ iiif_wasm  crates/iiif-wasm ] parse → plan → decode → region/size → rotate → quality → encode
      │
      ▼ synthesized 200 response (CORS headers), or fall back to the server
```

What runs in the browser:

| Source | Client-side | Falls back to the server |
| :--- | :--- | :--- |
| Pyramidal/tiled TIFF | Reads only the IFDs and the tiles a request needs (Range requests), from the nearest pyramid level | planar config, unusual colour models |
| JPEG / PNG / WebP / GIF / BMP | Whole file once, mip levels built on demand | images over the pixel budget (40 MP default) |
| JPEG 2000 | Pure-Rust decode (`hayro-jpeg2000`) at the smallest wavelet resolution that satisfies the request | zoom levels whose decode would exceed the pixel budget |
| PDF pages, `.pdf` output | none | always |

Fallback is per request, so registering the worker never makes a page worse. Add `?iiif-wasm=off` to any image URL to force the server.

### Build and try it

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # must match crates/iiif-wasm/Cargo.toml
./scripts/build-wasm.sh                            # -> web/pkg/

# sample images (6000x4000 pyramidal TIFF, JP2, JPEG, PNG...)
python3 -m venv .venv && .venv/bin/pip install numpy pillow tifffile imagecodecs
.venv/bin/python scripts/make-sample-images.py ./images

./run.sh   # then open http://localhost:8080/iiif-wasm/examples/
```

Example pages (`web/examples/`), all using the Service Worker:

- `img.html`: plain `<img>` tags hitting the Image API directly (regions, sizes, rotation, qualities, formats, a tile mosaic, side-by-side server comparison)
- `mirador.html`: Mirador 4
- `clover.html`: Clover IIIF (`<clover-viewer>` web component)
- `uv.html`: Universal Viewer 4
- `static.html`: OpenSeadragon and `<img>` tags with **no IIIF server**. The worker answers `info.json` and tiles from a static file host (`?source=https://bucket.example/` to try your own)

Every page accepts `?ids=a.tif,b.jpg` to show other identifiers.

### Where the source comes from

For each image service the worker looks for the raw file, in this order:

1. **Template**: a configured mapping from an image-service prefix to a source URL, e.g. `https://iiif.example.org/iiif/3/` maps to `https://bucket.s3.amazonaws.com/{id}`.
2. **Discovery**: a source image service in the service's `info.json` ([docs/source-service.md](docs/source-service.md)). This server adds one automatically when `serve_source` is on:
   ```json
   "service": [{
     "id": "https://iiif.example.org/source/x.tif",
     "type": "ImageSource1",
     "profile": "https://github.com/davidschober/rust-iiif/blob/main/docs/source-service.md",
     "format": "image/tiff", "width": 6000, "height": 4000
   }]
   ```
   Any IIIF server can opt in the same way. For data published for client 0.1.x, a `seeAlso` link with an image `format` (`"type": "Dataset"`) is still accepted; this server and absolutezero publish both for now. Without either, the publisher hasn't offered the master, and the worker leaves that service alone. A discovered file whose pixel size doesn't match `info.json` is not used.
3. **Nothing found**: requests go to the IIIF server unchanged.

**Static level 0 hosts.** If a service is level 0 or untiled (e.g. a GitHub Pages site that publishes only previews plus a source TIFF), the worker upgrades the `info.json` it hands to pages it controls: it adds a tile grid and level 2 features, so viewers deep-zoom through the worker. It only does this after the source opens, so a viewer is never promised tiles that would 404. The published file is untouched. Disable with `upgradeInfo=0` on the worker URL.

A **static** template (`data-static`) declares that nothing serves IIIF behind the prefix. The worker then also synthesises `info.json`, and there is no server to fall back to. The source host needs `Range` support and CORS (`Access-Control-Allow-Origin`, `Access-Control-Allow-Headers: Range`, `Access-Control-Expose-Headers: Content-Range, Content-Length`).

### Adding it to a page

Same origin as this server (simplest):

```html
<script src="/iiif-wasm/register.js" data-badge></script>
<script>IIIFWasm.ready.then(() => startYourViewer());</script>
```

From any other website (a Service Worker must be same-origin with the page, so the site hosts a two-line shim and loads everything else from the IIIF server or a CDN):

```js
// https://www.example.org/iiif-sw.js
self.IIIF_WASM_BASE = 'https://iiif.example.org/iiif-wasm/';
importScripts(self.IIIF_WASM_BASE + 'sw.js');
```
```html
<script src="https://iiif.example.org/iiif-wasm/register.js" data-sw="/iiif-sw.js" data-badge></script>
```

`register.js` options:

| Attribute | Meaning |
| :--- | :--- |
| `data-template="<prefix>\|<source template with {id}>"` | map image services to source files (space-separate several) |
| `data-static="<prefix>\|<source template>"` | same, with no IIIF server behind the prefix |
| `data-service="<prefix>\|<source prefix>"` | shorthand for `data-template="<prefix>\|<source prefix>{id}"` |
| `data-sw="/iiif-sw.js"` | same-origin worker (shim) URL when the script comes from another origin |
| `data-no-discover` | don't look for a source (service or `seeAlso`) in `info.json` |
| `data-max-pixels`, `data-scope`, `data-debug`, `data-badge` | pixel budget, worker scope, logging, live status panel |

Templates are sent to the worker at runtime (and persisted), so pages with different templates share one worker without re-installing it. `window.IIIFWasm` exposes `ready`, `configure(templates)`, `stats()` (including how each service resolved, and recent fallbacks with reasons), `setEnabled(bool)`, `clearCache()`, `onTile(fn)` and `serverUrl(url)`.

### Releases for other sites

Sites that embed the client (e.g. [absolutezero](https://github.com/davidschober/absolutezero) with `tiles: browser`) pin a released tarball rather than building Rust. Pushing a tag `client-vX.Y.Z` runs `.github/workflows/client-release.yml`, which builds the client and publishes `iiif-wasm-client-X.Y.Z.tar.gz` (`iiif-wasm/` with `sw.js`, `register.js`, `pkg/`, `VERSION`) and its SHA-256 as a GitHub Release. Locally: `scripts/package-client.sh X.Y.Z` writes the same tarball to `dist/`. See [docs/client-releases.md](docs/client-releases.md) for the sites that use it, where they pin it, and how to ship a new version.

### Server configuration

```toml
[wasm]
enabled = true        # serve /iiif-wasm/ (worker, wasm bundle, examples)
serve_source = true   # expose raw masters at /source/{id}; set false to keep masters private
web_dir = "./web"
```

With `serve_source = false` the server neither exposes `/source/` nor advertises it in `info.json`, so the worker leaves its images to server rendering.

A native harness runs the same renderer without a browser, including a simulated Range mode:

```bash
cargo run -p iiif-wasm --example render --release -- images/sample-pyramid.tif 0,0,1024,1024/512,/0/default.jpg out.jpg --ranged
```

## Running with Docker

You can run the Rust IIIF Server using Docker. This provides a consistent environment and avoids the need to install `libvips` directly on your host.

### 1. Build the Image
From the project root:
```bash
docker build -t rust-iiif .
```

### 2. Run the Container
You should mount your `config.toml`, image directory, and cache directory as volumes.

```bash
docker run -p 8080:8080 \
  -v $(pwd)/config.toml:/app/config.toml:ro \
  -v $(pwd)/images:/app/images \
  -v $(pwd)/cache:/app/cache \
  -v $(pwd)/remote_proxy:/app/remote_proxy \
  rust-iiif
```

### 3. Using Docker Compose
The easiest way to manage your setup is with Docker Compose. This handles all volumes and ports automatically.

```bash
docker compose up -d
```

**Persistence & Data Layout:**

| Host Path | Container Path | Purpose |
| :--- | :--- | :--- |
| `./config.toml` | `/app/config.toml` | Your server configuration (mounted as Read-Only). |
| `./images` | `/app/images` | Source images for local serving. |
| `./cache` | `/app/cache` | Persistent tile cache (survives restarts). |
| `./remote_proxy`| `/app/remote_proxy`| Cached local copies of remote (S3/HTTP) files. |

**Notes:**
- Ensure the paths in `config.toml` are relative to the container’s `/app` folder (the defaults in the sample config already work).

## Architecture

- **Web Server**: [Axum](https://github.com/tokio-rs/axum)
- **Image Processing**: [libvips-rs](https://github.com/chandanpasunoori/libvips-rust-bindings)
- **Caching**: [Moka](https://github.com/moka-rs/moka) for L1, Local disk for L2.
- **Resolution**: Custom resolver for local and remote (S3/HTTP) sources.
- **Shared IIIF logic**: `crates/iiif-core` (URL parsing, region/size planning, info.json), used by the server and the WASM client.
- **Client renderer**: `crates/iiif-wasm` (`image`, `tiff`, `hayro-jpeg2000`, `wasm-bindgen`), driven by `web/sw.js`.

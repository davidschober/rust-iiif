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

The browser client lives in its own repo, **[iiif-sw](https://github.com/davidschober/iiif-sw)**
([demo](https://davidschober.github.io/iiif-sw/)). It is a Service Worker that renders IIIF Image API
requests in the browser with a Rust → WebAssembly build of the same IIIF logic this server uses
(`iiif-core`, which this server depends on from that repo by git tag). It works in front of any IIIF
service that advertises its source files, and with no IIIF server at all.

This idea was originally Justin Coyne's. He used client-side processing in a viewer; this experiment
offloads it to the client for any viewer (Clover, UV, etc.) by adding a script to the page's head.

What this server does for it:

- **Advertises its masters.** With `serve_source = true`, `info.json` lists the raw file as a source image
  service ([spec](https://github.com/davidschober/iiif-sw/blob/main/docs/source-service.md)), and `/source/{id}` serves it with HTTP Range support.
- **Serves the client and examples** at `/iiif-wasm/`, with `Service-Worker-Allowed: /`, so the worker can
  control pages at any path. The client files come from a pinned, sha256-verified iiif-sw release:

```bash
./scripts/fetch-client.sh            # installs web/sw.js, web/register.js, web/pkg/
./scripts/fetch-client.sh ~/iiif-sw/dist/iiif-sw-0.2.1-dev.tar.gz   # or a local client build

# sample images (6000x4000 pyramidal TIFF, JP2, JPEG, PNG...)
python3 -m venv .venv && .venv/bin/pip install numpy pillow tifffile imagecodecs
.venv/bin/python scripts/make-sample-images.py ./images

./run.sh   # then open http://localhost:8080/iiif-wasm/examples/
```

Example pages (`web/examples/`), all against this server, all using the Service Worker:

- `img.html`: plain `<img>` tags hitting the Image API directly (regions, sizes, rotation, qualities, formats, a tile mosaic, side-by-side server comparison)
- `mirador.html`: Mirador 4
- `clover.html`: Clover IIIF (`<clover-viewer>` web component)
- `uv.html`: Universal Viewer 4

Every page accepts `?ids=a.tif,b.jpg` to show other identifiers. To update the client, change the
`CLIENT_*` pin in `scripts/fetch-client.sh` (the values are in the iiif-sw release notes).

### Server configuration

```toml
[wasm]
enabled = true        # serve /iiif-wasm/ (worker, wasm bundle, examples)
serve_source = true   # expose raw masters at /source/{id}; set false to keep masters private
web_dir = "./web"
```

With `serve_source = false` the server neither exposes `/source/` nor advertises it in `info.json`, so
the worker leaves its images to server rendering.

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
- **Shared IIIF logic**: `iiif-core` from [iiif-sw](https://github.com/davidschober/iiif-sw) (URL parsing, region/size planning, info.json), used by this server and the browser client.
- **Browser client**: [iiif-sw](https://github.com/davidschober/iiif-sw), installed into `web/` by `scripts/fetch-client.sh`.

## License

MIT, see [LICENSE](LICENSE).

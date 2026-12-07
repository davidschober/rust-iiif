# Build stage
FROM rust:1.93-bookworm AS builder

# Install build dependencies
RUN apt-get update && apt-get install -y \
    libvips-dev \
    pkg-config \
    libssl-dev \
    libpoppler-glib-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Toolchain for the client-side (WebAssembly) renderer
RUN rustup target add wasm32-unknown-unknown \
    && cargo install wasm-bindgen-cli --version 0.2.130 --locked

# Copy source and build
COPY . .
RUN cargo build --release && ./scripts/build-wasm.sh

# Runtime stage
FROM debian:bookworm-slim

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    libvips42 \
    ca-certificates \
    libpoppler-glib8 \
    libgs-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Copy binary from builder
COPY --from=builder /app/target/release/rust-iiif /app/rust-iiif
# Service Worker, WASM bundle and example pages (served at /iiif-wasm/)
COPY --from=builder /app/web /app/web

# Expose port (ensure this matches your config.toml)
EXPOSE 8080

# Default command
CMD ["./rust-iiif"]

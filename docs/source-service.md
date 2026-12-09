# Source image service (`ImageSource1`)

This spec now lives in **[iiif-sw](https://github.com/davidschober/iiif-sw/blob/main/docs/source-service.md)**,
together with the browser client that reads it. Its profile URI is now
`https://github.com/davidschober/iiif-sw/blob/main/docs/source-service.md`.

This page's URL, `https://github.com/davidschober/rust-iiif/blob/main/docs/source-service.md`,
was the profile URI until client 0.2.2. The client still accepts it, so data published with it
keeps working. Keep this file at this path.

This server emits the service (with the new URI) when `[wasm] serve_source = true`; see the README.

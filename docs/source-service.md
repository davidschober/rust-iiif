# Source image service (`ImageSource1`)

This spec now lives in **[iiif-sw](https://github.com/davidschober/iiif-sw/blob/main/docs/source-service.md)**,
together with the browser client that reads it.

This page stays at this address on purpose. Its URL,
`https://github.com/davidschober/rust-iiif/blob/main/docs/source-service.md`, is the service's
`profile` URI, the identifier that clients match on. It is kept unchanged so existing `info.json`
files and clients keep working. Don't move or rename this file.

This server emits the service when `[wasm] serve_source = true`; see the README.

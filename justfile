# Task runner for annatarr-plugins (build WASM plugins, test, and smoke test)

set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

# Build all first-party WASM plugins targeting wasm32-wasip2 and stage next to plugin.toml
build-plugins:
    RUSTFLAGS="--remap-path-prefix=$HOME=/build/runner" cargo build -p show-plugin -p movie-plugin -p tmdb-discover --target wasm32-wasip2 --release
    cp target/wasm32-wasip2/release/show_plugin.wasm plugins/show-plugin/show_plugin.wasm
    cp target/wasm32-wasip2/release/movie_plugin.wasm plugins/movie-plugin/movie_plugin.wasm
    cp target/wasm32-wasip2/release/tmdb_discover.wasm plugins/tmdb-discover/tmdb_discover.wasm

# Run all workspace unit tests
test:
    cargo test --workspace

# Build plugins and registry CLI, then run the local signed catalog smoke test against annatar
smoke-test: build-plugins
    cargo build -p annatarr-registry
    ANNATARR_ROOT="${ANNATARR_ROOT:-../annatar}" python3 smoke-test.py

# Task runner for annatarr-plugins (build WASM plugins, test, and smoke test)

set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

# Build all first-party WASM plugins targeting wasm32-wasip2 and stage next to plugin.toml
build-plugins:
    RUSTFLAGS="--remap-path-prefix=$HOME=/build/runner" cargo build -p saga -p kino -p discovery -p babel --target wasm32-wasip2 --release
    cp target/wasm32-wasip2/release/saga.wasm plugins/saga/saga.wasm
    cp target/wasm32-wasip2/release/kino.wasm plugins/kino/kino.wasm
    cp target/wasm32-wasip2/release/discovery.wasm plugins/discovery/discovery.wasm
    cp target/wasm32-wasip2/release/babel.wasm plugins/babel/babel.wasm

# Run all workspace unit tests
test:
    cargo test --workspace

# Build plugins and registry CLI, then run the local signed catalog smoke test against annatar
smoke-test: build-plugins
    cargo build -p annatarr-registry
    ANNATARR_ROOT="${ANNATARR_ROOT:-../annatar}" python3 smoke-test.py

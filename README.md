# Signed Annatarr plugin repository

The publisher reads [repository.toml](repository.toml) and the staged components
under `plugins/<name>/`. The allowlist includes movies, shows and TMDB discovery.
Search ships in the web binary. Test plugins and local settings stay out of the catalog.

## Set up GitHub

1. Generate an Ed25519 key pair once, outside the checkout. The command prints
   the public key and creates a new private seed file with mode 0600. Keep a
   secure backup. Never commit the seed or put it in a workflow variable.

   ```sh
   cargo run --locked -p annatarr-registry -- keygen "$HOME/annatarr.ed25519-seed"
   ```

2. Create the GitHub Actions environment `plugin-signing`. Limit deployments
   to the default branch, require a reviewer and protect changes to the
   workflow and publisher. Set environment secret `ANNATARR_PLUGIN_SIGNING_KEY`
   to the private file contents and environment variable
   `ANNATARR_PLUGIN_PUBLIC_KEY` to the printed public key. For example, with
   GitHub CLI authenticated in this checkout, upload the secret from stdin.

   ```sh
   gh secret set ANNATARR_PLUGIN_SIGNING_KEY --env plugin-signing < "$HOME/annatarr.ed25519-seed"
   ```

3. Set repository variable `PKL_LINUX_AMD64_SHA256` to the independently
   verified SHA-256 of the Pkl 0.32.1 Linux amd64 executable. Allow the publish
   job to write the `plugin-updates` branch. This transport assumes a public
   GitHub repository.
4. Pin the printed public key in [source.toml](source.toml) before distributing
   Annatarr or set `ANNATARR_PLUGIN_PUBLIC_KEY` on clients through a trusted
   channel. An empty key blocks checking and installing. Never trust a new key
   obtained solely from the update branch.
5. Run [Publish signed plugin repository](../.github/workflows/plugin-repository.yml)
   on the default branch. Relevant pushes also trigger it. Review the source
   and version changes before approving publication. Bump the version in each
   changed plugin's `plugin.toml` for every change to its bytes or manifest.
   To add another package, extend the allowlist and build/staging lists in CI.

## Check and install

The CLI embeds the source defaults at compile time. Pass `--source path/to/source.toml`
to override them at runtime. With detection enabled the repository comes from
`GITHUB_REPOSITORY`, then a GitHub HTTPS or SSH origin, then
`github-user/foobar`. After a rename, update the fallback for clients outside
a checkout. Set `detect_repository = false` to use the configured name exclusively.

```sh
annatarr --config config.pkl plugins check-updates
annatarr plugins update movie-plugin
```

Checks run on demand and require no running daemon. The first install creates
`./data/plugins/movie-plugin/movie_plugin.wasm` and its sibling `plugin.toml`.
Set the plugin path in your configuration to that WASM path and restart the
daemon. Repeat the update command for subsequent versions. Use `--root` to
choose another managed directory. The updater leaves the source tree and
plugin permissions alone. Previously installed directories remain in
`.versions`. A failed verification leaves the current symlink untouched.

## Local publishing

From the repository root, with the key generated above and the public key
exported as `ANNATARR_PLUGIN_PUBLIC_KEY`, run the following.

```sh
just build-plugins
cargo build --locked -p annatarr-registry
ANNATARR_PLUGIN_SIGNING_KEY="$(cat "$HOME/annatarr.ed25519-seed")" target/debug/annatarr-registry publish
cp plugin-repo/source.toml plugin-repo/source.local.toml
echo 'directory = "plugin-repo/dist"' >> plugin-repo/source.local.toml
annatarr --config config.example.toml plugins check-updates --source plugin-repo/source.local.toml
annatarr plugins update show-plugin --source plugin-repo/source.local.toml
```

Paths in the source file are relative to the working directory. Only
`plugin-repo/dist/` is public. Each `catalog.signed` contains a format prefix,
Zstd-compressed CBOR and a 64-byte Ed25519 signature over both preceding parts.
The signed entries cover the exact manifest, version, full WASM BLAKE3 digest
and ordered chunk hashes. FastCDC uses 16/64/256 KiB boundaries. Each chunk is
compressed separately and named by its uncompressed BLAKE3 digest. The client
verifies the signature before decompressing the catalog and verifies the
chunks and reconstructed component before switching the active symlink.
A trusted signature establishes publisher identity. It does not guarantee
freshness on first install. Existing managed versions reject downgrades
and conflicting builds with the same version.

## Test without publishing

After staging the three WASM components, build both binaries with
`cargo build --locked -p annatarr -p annatarr-registry` and run
`python3 plugin-repo/smoke-test.py` with Python 3.11 or newer. It creates a
temporary signing key and repository, checks all configured plugins, installs
them into a temporary directory and compares each component and manifest with
the staged originals. Run `cargo test --locked -p annatarr-registry` for
tampering, version conflict, downgrade and atomic update tests.

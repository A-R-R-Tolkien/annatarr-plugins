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

3. Allow the publish job to write the `plugin-updates` branch here.
   No access to the private application repository is required.
4. Pin the printed public key in [source.toml](source.toml) before distributing
   Annatarr or set `ANNATARR_PLUGIN_PUBLIC_KEY` on clients through a trusted
   channel. An empty key blocks checking and installing. Never trust a new key
   obtained solely from the update branch.
5. Run [Publish signed plugin repository](.github/workflows/plugin-repository.yml)
   on the default branch. Relevant pushes also trigger it. Review the source
   and version changes before approving publication. Bump the version in each
   changed plugin's `plugin.toml` for every change to its bytes or manifest.
   Commit only reviewed release WASM files and their matching manifests
   under `plugins/<name>/`. These inputs are public. Extend `repository.toml`
   to add another package. The initial release uses Annatarr commit
   `9e9eade48be0c679765863e087a179adb0492770` with the local home path in
   WASM diagnostics replaced by `/build/runner`.

## Check and install

The plugin repository must be publicly readable for anonymous updates.
Only the allowlisted WASM components and their manifests are distributed.

Existing CLI builds may embed an older repository. Copy this checkout's
trusted `source.toml` to the client and pin the public key. Pass `--source path/to/source.toml`
to override the embedded defaults at runtime. With detection enabled the repository comes from
`GITHUB_REPOSITORY`, then a GitHub HTTPS or SSH origin, then
`A-R-R-Tolkien/annatarr-plugins`. After a rename, update the fallback for clients outside
a checkout. Set `detect_repository = false` to use the configured name exclusively.

```sh
annatarr --config config.pkl plugins check-updates --source source.toml
annatarr plugins update movie-plugin --source source.toml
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
cargo build --locked -p annatarr-registry
ANNATARR_PLUGIN_SIGNING_KEY="$(cat "$HOME/annatarr.ed25519-seed")" target/debug/annatarr-registry publish
cp source.toml source.local.toml
echo 'directory = "dist"' >> source.local.toml
annatarr --config ../annatar/config.example.toml plugins check-updates --source source.local.toml
annatarr plugins update show-plugin --source source.local.toml
```

Paths in the source file are relative to the working directory. Only
`dist/` is public. Each `catalog.signed` contains a format prefix,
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

With the Annatarr CLI built in debug mode and the three WASM components
staged here, run the following with Python 3.11 or newer.

```sh
cargo test --locked
cargo build --locked
ANNATARR_ROOT=../annatar python3 smoke-test.py
```

The smoke test uses a temporary signing key and catalog, checks for updates
and compares every installed component and manifest with the staged files.

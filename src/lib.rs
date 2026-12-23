//! Signed static plugin repository. The verification key is always local.
use anyhow::{Context, Result, bail, ensure};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use fastcdc::v2020::FastCDC;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

const CONTEXT: &[u8] = b"annatarr/plugin-catalog/v1\0";
const MAX_CATALOG: usize = 4 << 20;
const MAX_WASM: usize = 64 << 20;
const MAX_CHUNK: usize = 256 << 10;

#[derive(Deserialize)]
struct Repository {
    plugins: Vec<String>,
}
#[derive(Deserialize)]
struct Manifest {
    plugin: Metadata,
}
#[derive(Deserialize)]
struct Metadata {
    name: String,
    version: String,
    api: String,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub wasm_hash: String,
    manifest: String,
    chunks: Vec<String>,
}

pub fn digest(data: &[u8]) -> String {
    blake3::hash(data).to_hex().to_string()
}

fn validate(name: &str, manifest: &str) -> Result<Metadata> {
    ensure!(
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "Invalid name"
    );
    let meta = toml::from_str::<Manifest>(manifest)?.plugin;
    ensure!(
        meta.name == name && meta.api == "0.2",
        "Invalid plugin or API for {name}"
    );
    semver::Version::parse(&meta.version)?;
    Ok(meta)
}

fn decode_key(value: &str) -> Result<[u8; 32]> {
    let mut key = [0; 32];
    hex::decode_to_slice(value.trim(), &mut key).context("Expected a 32-byte hex key")?;
    Ok(key)
}
pub fn signing_key() -> Result<SigningKey> {
    Ok(SigningKey::from_bytes(&decode_key(
        &env::var("ANNATARR_PLUGIN_SIGNING_KEY").context("Missing signing seed")?,
    )?))
}

pub fn decode_verifying_key(value: &str) -> Result<VerifyingKey> {
    Ok(VerifyingKey::from_bytes(&decode_key(value)?)?)
}

fn load_repository(root: &Path) -> Result<Vec<String>> {
    let mut config: Repository =
        toml::from_str(&fs::read_to_string(root.join("repository.toml"))?)?;
    config.plugins.sort();
    ensure!(
        !config.plugins.is_empty() && config.plugins.windows(2).all(|pair| pair[0] != pair[1]),
        "Empty or duplicate plugin list"
    );
    Ok(config.plugins)
}

fn load_previous_catalog(path: &Path, key: &VerifyingKey) -> Result<BTreeMap<String, Package>> {
    let bytes = fs::read(path)
        .with_context(|| format!("Failed to read previous catalog {}", path.display()))?;
    let packages = verify(&bytes, key)?;
    Ok(packages.into_iter().map(|p| (p.name.clone(), p)).collect())
}

pub fn pending_plugins(
    root: &Path,
    previous_catalog: Option<&Path>,
    key: Option<&VerifyingKey>,
) -> Result<Vec<String>> {
    let plugins = load_repository(root)?;
    let previous = match previous_catalog.filter(|p| p.exists()) {
        Some(path) => {
            let key = key.context("Missing public key to verify previous catalog")?;
            load_previous_catalog(path, key)?
        }
        None => BTreeMap::new(),
    };
    let mut pending = Vec::new();
    for name in plugins {
        let manifest = fs::read_to_string(root.join("plugins").join(&name).join("plugin.toml"))?;
        let meta = validate(&name, &manifest)?;
        let desired = semver::Version::parse(&meta.version)?;
        if let Some(prev) = previous.get(&name) {
            let prev_ver = semver::Version::parse(&prev.version)?;
            if desired < prev_ver {
                bail!("Refusing downgrade of {name} ({desired} < {prev_ver})");
            }
            if desired == prev_ver {
                ensure!(
                    manifest == prev.manifest,
                    "{name} manifest changed at version {desired}; bump plugin.toml version before publishing"
                );
                continue;
            }
        }
        pending.push(name);
    }
    Ok(pending)
}

pub fn gc_chunks(catalog_path: &Path, chunks_dir: &Path, key: &VerifyingKey) -> Result<usize> {
    let bytes = fs::read(catalog_path)
        .with_context(|| format!("Failed to read catalog {}", catalog_path.display()))?;
    let packages = verify(&bytes, key)?;
    let live: HashSet<String> = packages
        .into_iter()
        .flat_map(|p| p.chunks)
        .map(|hash| format!("{hash}.zst"))
        .collect();
    if !chunks_dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in fs::read_dir(chunks_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.ends_with(".zst") && !live.contains(name_str) {
            fs::remove_file(entry.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn publish(root: &Path, out: &Path, key: &SigningKey) -> Result<()> {
    publish_with_previous(root, out, key, None)
}

pub fn publish_with_previous(
    root: &Path,
    out: &Path,
    key: &SigningKey,
    previous_catalog: Option<&Path>,
) -> Result<()> {
    let plugins = load_repository(root)?;
    let previous = match previous_catalog.filter(|p| p.exists()) {
        Some(path) => load_previous_catalog(path, &key.verifying_key())?,
        None => BTreeMap::new(),
    };
    fs::create_dir_all(out.join("chunks"))?;
    let mut packages = Vec::new();
    for name in plugins {
        let dir = root.join("plugins").join(&name);
        let manifest = fs::read_to_string(dir.join("plugin.toml"))?;
        let meta = validate(&name, &manifest)?;
        let desired = semver::Version::parse(&meta.version)?;
        if let Some(prev) = previous.get(&name) {
            let prev_ver = semver::Version::parse(&prev.version)?;
            if desired < prev_ver {
                bail!("Refusing downgrade of {name} ({desired} < {prev_ver})");
            }
            if desired == prev_ver {
                ensure!(
                    manifest == prev.manifest,
                    "{name} manifest changed at version {desired}; bump plugin.toml version before publishing"
                );
                packages.push(prev.clone());
                continue;
            }
        }
        let wasm = fs::read(dir.join(filename(&name)))?;
        ensure!(
            wasm.starts_with(b"\0asm\x0d\0\x01\0") && wasm.len() <= MAX_WASM,
            "Expected WASM component for {name}"
        );
        let mut chunks = Vec::new();
        for part in FastCDC::new(&wasm, 16384, 65536, 262144) {
            let data = &wasm[part.offset..part.offset + part.length];
            let hash = digest(data);
            fs::write(
                out.join(format!("chunks/{hash}.zst")),
                zstd::bulk::compress(data, 6)?,
            )?;
            chunks.push(hash);
        }
        packages.push(Package {
            name,
            version: meta.version,
            manifest,
            wasm_hash: digest(&wasm),
            chunks,
        });
    }
    let mut cbor = Vec::new();
    ciborium::into_writer(&packages, &mut cbor)?;
    ensure!(cbor.len() <= MAX_CATALOG, "Catalog too large");
    let mut signed = CONTEXT.to_vec();
    signed.extend(zstd::bulk::compress(&cbor, 6)?);
    signed.extend(key.sign(&signed).to_bytes());
    ensure!(signed.len() <= MAX_CATALOG, "Signed catalog too large");
    let temp = tempfile::NamedTempFile::new_in(out)?;
    fs::write(temp.path(), signed)?;
    temp.persist(out.join("catalog.signed"))?;
    Ok(())
}

fn verify(bytes: &[u8], key: &VerifyingKey) -> Result<Vec<Package>> {
    ensure!(
        bytes.len() > CONTEXT.len() + 64 && bytes.starts_with(CONTEXT),
        "Invalid catalog format"
    );
    let (signed, sig) = bytes.split_at(bytes.len() - 64);
    key.verify_strict(signed, &Signature::from_slice(sig)?)
        .context("Untrusted plugin catalog")?;
    let raw = zstd::bulk::decompress(&signed[CONTEXT.len()..], MAX_CATALOG)?;
    let packages: Vec<Package> = ciborium::from_reader(raw.as_slice())?;
    for p in &packages {
        let meta = validate(&p.name, &p.manifest)?;
        ensure!(
            meta.version == p.version && !p.chunks.is_empty() && p.chunks.len() <= 4096,
            "Invalid package"
        );
        for hash in p.chunks.iter().chain([&p.wasm_hash]) {
            ensure!(
                hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid hash"
            );
        }
    }
    Ok(packages)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    repository: String,
    branch: String,
    public_key: String,
    #[serde(default)]
    detect_repository: bool,
    directory: Option<PathBuf>,
}
fn origin(raw: &str) -> Option<&str> {
    let path = raw
        .trim()
        .strip_prefix("https://github.com/")
        .or_else(|| raw.trim().strip_prefix("git@github.com:"))?;
    Some(path.strip_suffix(".git").unwrap_or(path))
}
fn detected() -> Option<String> {
    if let Ok(repo) = env::var("GITHUB_REPOSITORY") {
        return Some(repo);
    }
    let output = std::process::Command::new("git")
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()?;
    origin(std::str::from_utf8(&output.stdout).ok()?).map(str::to_owned)
}
pub struct Registry {
    directory: Option<PathBuf>,
    base: String,
    client: reqwest::Client,
    key: VerifyingKey,
}
impl Registry {
    pub fn open(config: Option<&Path>) -> Result<Self> {
        let source: Source = toml::from_str(&match config {
            Some(path) => fs::read_to_string(path)?,
            None => include_str!("../source.toml").to_owned(),
        })?;
        let repo = if source.detect_repository {
            detected()
        } else {
            None
        }
        .unwrap_or(source.repository);
        let valid = |s: &str| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        };
        ensure!(
            repo.split('/').count() == 2 && repo.split('/').all(valid) && valid(&source.branch),
            "Invalid repository"
        );
        let base = format!("https://raw.githubusercontent.com/{repo}/{}", source.branch);
        let value = env::var("ANNATARR_PLUGIN_PUBLIC_KEY").unwrap_or(source.public_key);
        ensure!(
            !value.trim().is_empty(),
            "Pin ANNATARR_PLUGIN_PUBLIC_KEY or set public_key in the trusted source file before checking {base}"
        );
        let key = VerifyingKey::from_bytes(&decode_key(&value)?)?;
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            directory: source.directory,
            base,
            client,
            key,
        })
    }
    async fn read(&self, path: &str, limit: usize) -> Result<Vec<u8>> {
        let mut data = Vec::new();
        if let Some(dir) = &self.directory {
            fs::File::open(dir.join(path))?
                .take(limit as u64 + 1)
                .read_to_end(&mut data)?;
            ensure!(data.len() <= limit, "Oversized repository object");
        } else {
            let mut response = self
                .client
                .get(format!("{}/{path}", self.base))
                .send()
                .await?
                .error_for_status()?;
            while let Some(chunk) = response.chunk().await? {
                ensure!(
                    data.len() + chunk.len() <= limit,
                    "Oversized repository object"
                );
                data.extend_from_slice(&chunk);
            }
        }
        Ok(data)
    }
    pub async fn catalog(&self) -> Result<Vec<Package>> {
        verify(&self.read("catalog.signed", MAX_CATALOG).await?, &self.key)
    }

    /// Only manage our own symlink. Leave source trees and user-owned folders intact.
    pub async fn install(&self, name: &str, root: &Path) -> Result<PathBuf> {
        let package = self
            .catalog()
            .await?
            .into_iter()
            .find(|p| p.name == name)
            .context("Plugin not listed")?;
        let active = root.join(name);
        if let Ok(metadata) = active.symlink_metadata() {
            ensure!(
                metadata.is_symlink(),
                "Refusing to replace {}",
                active.display()
            );
            let target = fs::read_link(&active)?;
            ensure!(
                target.parent() == Some(Path::new(".versions")),
                "Unmanaged symlink"
            );
            if package.status(&active.join(filename(name)))? == "current" {
                return Ok(active.join(filename(name)));
            }
        }
        let cache = root.join(".chunks");
        let versions = root.join(".versions");
        fs::create_dir_all(&cache)?;
        fs::create_dir_all(&versions)?;
        let mut wasm = Vec::new();
        for hash in &package.chunks {
            let file = cache.join(hash);
            let bytes = if let Some(bytes) = fs::read(&file)
                .ok()
                .filter(|b| b.len() <= MAX_CHUNK && digest(b) == *hash)
            {
                bytes
            } else {
                let packed = self
                    .read(&format!("chunks/{hash}.zst"), MAX_CHUNK + 4096)
                    .await?;
                let bytes = zstd::bulk::decompress(&packed, MAX_CHUNK)?;
                ensure!(digest(&bytes) == *hash, "Invalid chunk");
                let tmp = tempfile::NamedTempFile::new_in(&cache)?;
                fs::write(tmp.path(), &bytes)?;
                tmp.persist(file)?;
                bytes
            };
            ensure!(wasm.len() + bytes.len() <= MAX_WASM, "Plugin too large");
            wasm.extend(bytes);
        }
        ensure!(
            digest(&wasm) == package.wasm_hash,
            "Plugin checksum mismatch"
        );
        let stage = tempfile::Builder::new()
            .prefix(&format!("{name}-{}-", package.version))
            .tempdir_in(&versions)?;
        fs::write(stage.path().join(filename(name)), wasm)?;
        fs::write(stage.path().join("plugin.toml"), package.manifest)?;
        let linkdir = tempfile::tempdir_in(root)?;
        let link = linkdir.path().join("current");
        std::os::unix::fs::symlink(
            Path::new(".versions").join(stage.path().file_name().unwrap()),
            &link,
        )?;
        fs::rename(link, &active)?;
        let _ = stage.keep();
        Ok(active.join(filename(name)))
    }
}

fn filename(name: &str) -> String {
    format!("{}.wasm", name.replace('-', "_"))
}

impl Package {
    pub fn status(&self, path: &Path) -> Result<&'static str> {
        if !path.try_exists()? {
            return Ok("missing");
        }
        let manifest = fs::read_to_string(path.with_file_name("plugin.toml"))?;
        let meta = validate(&self.name, &manifest)?;
        let installed = semver::Version::parse(&meta.version)?;
        let available = semver::Version::parse(&self.version)?;
        if installed > available {
            bail!("Refusing downgrade of {}", self.name);
        }
        if installed < available {
            return Ok("update available");
        }
        if manifest == self.manifest && digest(&fs::read(path)?) == self.wasm_hash {
            return Ok("current");
        }
        bail!(
            "{} differs at the same version. Bump the publisher version before updating",
            self.name
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn github_origins() {
        assert_eq!(
            origin("git@github.com:A-R-R-Tolkien/annatarr-plugins.git"),
            Some("A-R-R-Tolkien/annatarr-plugins")
        );
        assert_eq!(
            origin("https://github.com/org/renamed.git"),
            Some("org/renamed")
        );
        assert!(origin("https://github.example.org/org/other").is_none());
    }

    #[tokio::test]
    async fn verified_updates_are_atomic() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let dist = root.join("dist");
        let plugin = root.join("plugins/test");
        let installed = root.join("installed");
        fs::create_dir_all(&plugin)?;
        fs::write(root.join("repository.toml"), "plugins=['test']")?;
        let key = SigningKey::from_bytes(&rand::random());
        let registry = Registry {
            directory: Some(dist.clone()),
            base: String::new(),
            client: reqwest::Client::new(),
            key: key.verifying_key(),
        };
        let write = |version: &str, body: &[u8]| -> Result<()> {
            fs::write(
                plugin.join("test.wasm"),
                [b"\0asm\x0d\0\x01\0".as_slice(), body].concat(),
            )?;
            fs::write(
                plugin.join("plugin.toml"),
                format!("[plugin]\nname='test'\napi='0.2'\nversion='{version}'"),
            )?;
            publish(root, &dist, &key)
        };
        write("1.0.0", b"one")?;
        let catalog = fs::read(dist.join("catalog.signed"))?;
        write("1.0.0", b"one")?;
        assert_eq!(catalog, fs::read(dist.join("catalog.signed"))?);
        let mut bad = catalog.clone();
        bad[CONTEXT.len() + 2] ^= 1;
        assert!(verify(&bad, &key.verifying_key()).is_err());
        assert!(
            verify(
                &catalog,
                &SigningKey::from_bytes(&rand::random()).verifying_key()
            )
            .is_err()
        );
        let path = registry.install("test", &installed).await?;
        assert_eq!(registry.catalog().await?[0].status(&path)?, "current");
        let original = fs::read(&path)?;
        write("1.0.0", b"changed")?;
        assert!(registry.install("test", &installed).await.is_err());
        write("1.1.0", b"two")?;
        let package = registry.catalog().await?.remove(0);
        assert_eq!(package.status(&path)?, "update available");
        fs::write(
            dist.join(format!("chunks/{}.zst", package.chunks[0])),
            zstd::bulk::compress(b"tampered", 1)?,
        )?;
        assert!(registry.install("test", &installed).await.is_err());
        assert_eq!(fs::read(&path)?, original);
        write("1.1.0", b"two")?;
        registry.install("test", &installed).await?;
        assert!(fs::read(&path)?.ends_with(b"two"));
        write("1.0.0", b"one")?;
        assert!(registry.install("test", &installed).await.is_err());
        Ok(())
    }

    #[test]
    fn independent_publish_carries_forward_unchanged_plugins() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let dist1 = root.join("dist1");
        let dist2 = root.join("dist2");
        let alpha = root.join("plugins/alpha");
        let beta = root.join("plugins/beta");
        fs::create_dir_all(&alpha)?;
        fs::create_dir_all(&beta)?;
        fs::write(root.join("repository.toml"), "plugins = ['alpha', 'beta']")?;
        let key = SigningKey::from_bytes(&rand::random());
        let vk = key.verifying_key();

        let write_plugin = |dir: &Path, name: &str, version: &str, body: &[u8]| -> Result<()> {
            fs::write(
                dir.join(filename(name)),
                [b"\0asm\x0d\0\x01\0".as_slice(), body].concat(),
            )?;
            fs::write(
                dir.join("plugin.toml"),
                format!("[plugin]\nname='{name}'\napi='0.2'\nversion='{version}'\n"),
            )?;
            Ok(())
        };

        write_plugin(&alpha, "alpha", "0.1.0", b"alpha-v1")?;
        write_plugin(&beta, "beta", "0.1.0", b"beta-v1")?;
        publish_with_previous(root, &dist1, &key, None)?;

        let prev_catalog = dist1.join("catalog.signed");
        let initial = verify(&fs::read(&prev_catalog)?, &vk)?;
        let beta_initial = initial.iter().find(|p| p.name == "beta").unwrap().clone();

        // Bump only alpha and remove beta's WASM binary from disk.
        write_plugin(&alpha, "alpha", "0.2.0", b"alpha-v2")?;
        fs::remove_file(beta.join("beta.wasm"))?;

        assert_eq!(
            pending_plugins(root, Some(&prev_catalog), Some(&vk))?,
            vec!["alpha".to_owned()]
        );

        publish_with_previous(root, &dist2, &key, Some(&prev_catalog))?;
        let updated = verify(&fs::read(dist2.join("catalog.signed"))?, &vk)?;
        let alpha_updated = updated.iter().find(|p| p.name == "alpha").unwrap();
        let beta_updated = updated.iter().find(|p| p.name == "beta").unwrap();
        assert_eq!(alpha_updated.version, "0.2.0");
        assert_eq!(beta_updated.version, beta_initial.version);
        assert_eq!(beta_updated.wasm_hash, beta_initial.wasm_hash);
        assert_eq!(beta_updated.chunks, beta_initial.chunks);
        assert_eq!(beta_updated.manifest, beta_initial.manifest);

        // Changing a manifest without bumping version fails.
        fs::write(
            beta.join("plugin.toml"),
            "[plugin]\nname='beta'\napi='0.2'\nversion='0.1.0'\ndescription='changed'\n",
        )?;
        assert!(pending_plugins(root, Some(&prev_catalog), Some(&vk)).is_err());
        assert!(publish_with_previous(root, &dist2, &key, Some(&prev_catalog)).is_err());

        // Downgrading a version fails.
        fs::write(
            alpha.join("plugin.toml"),
            "[plugin]\nname='alpha'\napi='0.2'\nversion='0.0.9'\n",
        )?;
        assert!(pending_plugins(root, Some(&prev_catalog), Some(&vk)).is_err());
        assert!(publish_with_previous(root, &dist2, &key, Some(&prev_catalog)).is_err());
        Ok(())
    }

    #[test]
    fn gc_chunks_removes_only_orphaned_chunks() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let dist = root.join("dist");
        let alpha = root.join("plugins/alpha");
        let beta = root.join("plugins/beta");
        fs::create_dir_all(&alpha)?;
        fs::create_dir_all(&beta)?;
        fs::write(root.join("repository.toml"), "plugins = ['alpha', 'beta']")?;
        let key = SigningKey::from_bytes(&rand::random());
        let vk = key.verifying_key();

        let write_plugin = |dir: &Path, name: &str, version: &str, body: &[u8]| -> Result<()> {
            fs::write(
                dir.join(filename(name)),
                [b"\0asm\x0d\0\x01\0".as_slice(), body].concat(),
            )?;
            fs::write(
                dir.join("plugin.toml"),
                format!("[plugin]\nname='{name}'\napi='0.2'\nversion='{version}'\n"),
            )?;
            Ok(())
        };

        write_plugin(&alpha, "alpha", "0.1.0", b"alpha-v1")?;
        write_plugin(&beta, "beta", "0.1.0", b"beta-v1")?;
        publish_with_previous(root, &dist, &key, None)?;
        let v1_catalog = verify(&fs::read(dist.join("catalog.signed"))?, &vk)?;
        let alpha_v1_chunk = v1_catalog
            .iter()
            .find(|p| p.name == "alpha")
            .unwrap()
            .chunks[0]
            .clone();
        let beta_chunk = v1_catalog
            .iter()
            .find(|p| p.name == "beta")
            .unwrap()
            .chunks[0]
            .clone();

        // Bump alpha in place inside the same dist dir so alpha v1's chunk becomes orphaned.
        write_plugin(&alpha, "alpha", "0.2.0", b"alpha-v2")?;
        publish_with_previous(root, &dist, &key, Some(&dist.join("catalog.signed")))?;
        let v2_catalog = verify(&fs::read(dist.join("catalog.signed"))?, &vk)?;
        let alpha_v2_chunk = v2_catalog
            .iter()
            .find(|p| p.name == "alpha")
            .unwrap()
            .chunks[0]
            .clone();

        let chunks_dir = dist.join("chunks");
        assert!(chunks_dir.join(format!("{alpha_v1_chunk}.zst")).exists());
        let removed = gc_chunks(&dist.join("catalog.signed"), &chunks_dir, &vk)?;
        assert_eq!(removed, 1);
        assert!(!chunks_dir.join(format!("{alpha_v1_chunk}.zst")).exists());
        assert!(chunks_dir.join(format!("{alpha_v2_chunk}.zst")).exists());
        assert!(chunks_dir.join(format!("{beta_chunk}.zst")).exists());
        Ok(())
    }
}

//! Publisher tool. Never write the private key to stdout or include it in dist.
use annatarr_registry::{
    decode_verifying_key, gc_chunks, pending_plugins, publish_with_previous, signing_key,
};
use anyhow::{Result, bail, ensure};
use ed25519_dalek::SigningKey;
use std::{
    fs::OpenOptions,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

const USAGE: &str = "Usage: annatarr-registry keygen <private-file> | publish [--previous-catalog <path>] | pending [--previous-catalog <path>] | gc <chunks-dir> --catalog <path>";

fn parse_previous_catalog(args: &[String]) -> Result<Option<PathBuf>> {
    match args {
        [] => Ok(None),
        [flag, path] if flag == "--previous-catalog" => Ok(Some(PathBuf::from(path))),
        _ => bail!("{USAGE}"),
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, path] if cmd == "keygen" => {
            let key = SigningKey::from_bytes(&rand::random());
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)?;
            writeln!(file, "{}", hex::encode(key.to_bytes()))?;
            println!("{}", hex::encode(key.verifying_key().as_bytes()));
        }
        [cmd, rest @ ..] if cmd == "publish" => {
            let previous = parse_previous_catalog(rest)?;
            let key = signing_key()?;
            let expected = std::env::var("ANNATARR_PLUGIN_PUBLIC_KEY")?;
            ensure!(
                expected.trim() == hex::encode(key.verifying_key().as_bytes()),
                "Signing key does not match pinned publisher"
            );
            publish_with_previous(Path::new("."), Path::new("dist"), &key, previous.as_deref())?;
        }
        [cmd, rest @ ..] if cmd == "pending" => {
            let previous = parse_previous_catalog(rest)?;
            let vk = match previous.as_deref().filter(|p| p.exists()) {
                Some(_) => Some(decode_verifying_key(&std::env::var(
                    "ANNATARR_PLUGIN_PUBLIC_KEY",
                )?)?),
                None => None,
            };
            for name in pending_plugins(Path::new("."), previous.as_deref(), vk.as_ref())? {
                println!("{name}");
            }
        }
        [cmd, chunks_dir, flag, catalog] if cmd == "gc" && flag == "--catalog" => {
            let vk = decode_verifying_key(&std::env::var("ANNATARR_PLUGIN_PUBLIC_KEY")?)?;
            let removed = gc_chunks(Path::new(catalog), Path::new(chunks_dir), &vk)?;
            println!("Removed {removed} orphaned chunk(s).");
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

//! Publisher tool. Never write the private key to stdout or include it in dist.
use annatarr_registry::{publish, signing_key};
use anyhow::{Result, bail, ensure};
use ed25519_dalek::SigningKey;
use std::{fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt, path::Path};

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
        [cmd] if cmd == "publish" => {
            let key = signing_key()?;
            let expected = std::env::var("ANNATARR_PLUGIN_PUBLIC_KEY")?;
            ensure!(
                expected.trim() == hex::encode(key.verifying_key().as_bytes()),
                "Signing key does not match pinned publisher"
            );
            publish(Path::new("."), Path::new("plugin-repo/dist"), &key)?;
        }
        _ => bail!("Usage: annatarr-registry keygen <private-file> | publish"),
    }
    Ok(())
}

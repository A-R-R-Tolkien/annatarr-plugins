"""Exercise publisher and CLI with the staged components and an ephemeral key."""
from pathlib import Path
import os
import subprocess
import tempfile
import tomllib

root = Path(__file__).resolve().parent
publisher = root / "target/debug/annatarr-registry"
app = Path(os.environ["ANNATARR_ROOT"]).resolve()
cli = app / "target/debug/annatarr"
with tempfile.TemporaryDirectory() as temp:
    work = Path(temp)
    (work / "plugins").symlink_to(root / "plugins")
    (work / "repository.toml").symlink_to(root / "repository.toml")
    private = work / "test.ed25519-seed"
    public = subprocess.check_output([publisher, "keygen", private], text=True).strip()
    env = dict(os.environ, ANNATARR_PLUGIN_PUBLIC_KEY=public)
    subprocess.run(
        [publisher, "publish"], cwd=work, check=True,
        env=dict(env, ANNATARR_PLUGIN_SIGNING_KEY=private.read_text().strip()),
    )
    source = work / "local.toml"
    source.write_text((root / "source.toml").read_text()
                      + f'directory = "{work}/dist"\n')
    subprocess.run([cli, "--config", app / "config.example.toml", "plugins", "check-updates",
                    "--source", source], env=env, cwd=work, check=True)
    for name in tomllib.loads((work / "repository.toml").read_text())["plugins"]:
        subprocess.run([cli, "plugins", "update", name, "--source", source],
                       env=env, cwd=work, check=True)
        for filename in ["plugin.toml", name.replace("-", "_") + ".wasm"]:
            original = root / "plugins" / name / filename
            installed = work / "data/plugins" / name / filename
            assert installed.read_bytes() == original.read_bytes()
    print("Signed local catalog and installed files verified.")

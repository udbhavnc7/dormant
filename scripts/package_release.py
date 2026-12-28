"""Package a native binary with its license and instructions; no installation hooks."""
import argparse
import hashlib
import platform
import tarfile
import zipfile
import tomllib
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--version", default="v" + tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"])
args = p.parse_args()
system = {"Windows": "windows", "Darwin": "macos", "Linux": "linux"}[platform.system()]
arch = {"AMD64": "x86_64", "x86_64": "x86_64", "arm64": "arm64", "aarch64": "arm64"}[platform.machine()]
name = f"dormant-{args.version}-{system}-{arch}"
binary = Path("target/release") / ("dormant.exe" if system == "windows" else "dormant")
files = [binary, Path("LICENSE"), Path("NOTICE"), Path("README.md")]
out = Path("dist")
out.mkdir(exist_ok=True)
archive = out / (name + (".zip" if system == "windows" else ".tar.gz"))
if system == "windows":
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as z:
        for f in files:
            z.write(f, f"{name}/{f.name}")
else:
    with tarfile.open(archive, "w:gz") as z:
        for f in files:
            z.add(f, arcname=f"{name}/{f.name}")
digest = hashlib.sha256(archive.read_bytes()).hexdigest()
(out / (archive.name + ".sha256")).write_text(f"{digest}  {archive.name}\n", encoding="utf-8")
print(archive)

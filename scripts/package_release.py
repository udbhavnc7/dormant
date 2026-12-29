"""Package a native binary with its license and instructions; no installation hooks."""
import argparse
import hashlib
import platform
import tarfile
import zipfile
import re
from pathlib import Path

p = argparse.ArgumentParser()
version = re.search(r'^version\s*=\s*"([^"]+)"', Path("Cargo.toml").read_text(), re.MULTILINE)
if version is None:
    raise SystemExit("Package version is missing")
p.add_argument("--version", default="v" + version.group(1))
args = p.parse_args()
if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?", args.version):
    raise SystemExit("Expected a semantic version tag such as v0.2.0-beta.1")
if args.version != "v" + version.group(1):
    raise SystemExit("Release label must match the compiled package version")
system = {"Windows": "windows", "Darwin": "macos", "Linux": "linux"}[platform.system()]
arch = {"AMD64": "x86_64", "x86_64": "x86_64", "arm64": "arm64", "aarch64": "arm64"}[platform.machine()]
name = f"dormant-{args.version}-{system}-{arch}"
binary = Path("target/release") / ("dormant.exe" if system == "windows" else "dormant")
files = [binary, Path("LICENSE"), Path("NOTICE"), Path("README.md")]
if system == "windows":
    files += [Path("START-DORMANT.cmd"), Path("INSTALL-DORMANT.cmd"), Path("install-windows.ps1")]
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

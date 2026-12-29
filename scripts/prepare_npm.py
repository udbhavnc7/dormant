"""Bundle only exact binaries from checksum-pinned official native releases."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import shutil
import tarfile
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]
LIMIT = 64 * 1024 * 1024


def binary_bytes(data, item):
    if hashlib.sha256(data).hexdigest() != item['sha256']:
        raise ValueError(f"Archive checksum mismatch: {item['archive']}")
    if item['archive'].endswith('.zip'):
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            member = archive.getinfo(item['member'])
            if member.is_dir() or member.file_size > LIMIT:
                raise ValueError('Invalid binary archive member')
            return archive.read(member)
    with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as archive:
        member = archive.getmember(item['member'])
        if not member.isfile() or member.size > LIMIT:
            raise ValueError('Invalid binary archive member')
        return archive.extractfile(member).read()


def prepare(source=None, package=ROOT / 'npm'):
    manifest = json.loads((package / 'release-manifest.json').read_text())
    metadata = json.loads((package / 'package.json').read_text())
    if metadata['version'] != manifest['version']:
        raise ValueError('npm package version must match the bundled release')
    # Verify every archive before writing any executable into the package.
    binaries = []
    for platform, item in manifest['platforms'].items():
        if source:
            data = (source / item['archive']).read_bytes()
        else:
            url = f"https://github.com/{manifest['repository']}/releases/download/v{manifest['version']}/{item['archive']}"
            with urllib.request.urlopen(url, timeout=60) as response:
                data = response.read(LIMIT + 1)
        if len(data) > LIMIT:
            raise ValueError('Archive exceeds download size limit')
        binaries.append((platform, item['binary'], binary_bytes(data, item)))
    for platform, name, data in binaries:
        destination = package / 'native' / platform / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
        destination.chmod(0o755)
    for name in ('LICENSE', 'NOTICE'):
        shutil.copyfile(ROOT / name, package / name)
    print(f"Prepared {metadata['name']}@{metadata['version']} with verified native binaries")


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--from-dir', type=Path, help='Use previously downloaded official archives')
    args = parser.parse_args()
    prepare(args.from_dir)

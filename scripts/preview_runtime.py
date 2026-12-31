"""Stage the pinned Chrome Headless Shell distribution for packaged previews."""

import hashlib
import os
from pathlib import Path
import tempfile
import urllib.request
import zipfile


VERSION = "159.0.8154.112"
SHA256 = {
    "linux64": "698e182d4e1144476a76e1453057a7cd8b4a5532270ff8813942df620b02a802",
    "win64": "7ad3b156ffc0c19e6cb6ecb2767c00b4d97496425d1792688e1a98bed58e8ccd",
}
BASE_URL = "https://storage.googleapis.com/chrome-for-testing-public"
MAX_DOWNLOAD = 200 * 1024 * 1024


def verify(path: Path, platform: str) -> None:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    if digest.hexdigest() != SHA256[platform]:
        raise ValueError(f"SHA-256 mismatch for {path}. Remove the archive and retry.")


def get_archive(platform: str, cache: Path) -> Path:
    local = os.environ.get("ENSEMBLE_PREVIEW_ARCHIVE")
    if local:
        path = Path(local)
        verify(path, platform)
        return path

    path = cache / VERSION / f"chrome-headless-shell-{platform}.zip"
    if path.exists():
        verify(path, platform)
        return path

    path.parent.mkdir(parents=True, exist_ok=True)
    url = f"{BASE_URL}/{VERSION}/{platform}/{path.name}"
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        download = Path(tmp) / path.name
        with urllib.request.urlopen(url, timeout=90) as response, download.open("xb") as out:
            while chunk := response.read(1024 * 1024):
                if out.tell() + len(chunk) > MAX_DOWNLOAD:
                    raise ValueError("Preview runtime download exceeds 200 MiB.")
                out.write(chunk)
        verify(download, platform)
        download.replace(path)
    return path


def stage_runtime(platform: str, bin_dir: Path, cache: Path) -> None:
    archive = get_archive(platform, cache)
    root = f"chrome-headless-shell-{platform}"
    executable = "chrome-headless-shell.exe" if platform == "win64" else "chrome-headless-shell"
    with tempfile.TemporaryDirectory(dir=bin_dir) as tmp, zipfile.ZipFile(archive) as package:
        for name in package.namelist():
            if not name.startswith(root + "/") or ".." in name.split("/") or "\\" in name or ":" in name:
                raise ValueError(f"Unexpected preview runtime archive entry: {name}")
        package.extractall(tmp)
        runtime = Path(tmp) / root
        for name in (executable, "icudtl.dat", "ABOUT", "LICENSE.headless_shell"):
            if not (runtime / name).is_file():
                raise ValueError(f"Missing preview runtime file: {name}")
        if platform == "linux64":
            (runtime / executable).chmod(0o755)
        (runtime / "VERSION").write_text(VERSION + "\n", encoding="ascii")
        runtime.rename(bin_dir / "preview-runtime")

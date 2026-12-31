import hashlib
import io
import os
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from build import BuildConfig, EnsembleBuilder
from scripts import preview_runtime as runtime


def fixture(platform, extra=None):
    binary = "chrome-headless-shell.exe" if platform == "win64" else "chrome-headless-shell"
    result = io.BytesIO()
    with zipfile.ZipFile(result, "w") as archive:
        for name in (binary, "icudtl.dat", "ABOUT", "LICENSE.headless_shell", "locales/en-US.pak"):
            archive.writestr(f"chrome-headless-shell-{platform}/{name}", b"fixture")
        if extra:
            archive.writestr(extra, b"unexpected")
    return result.getvalue()


class PreviewRuntimeTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.cache = self.root / "cache"
        env = patch.dict(os.environ, ENSEMBLE_PREVIEW_ARCHIVE="")
        env.start()
        self.addCleanup(env.stop)

    def test_stage_both_platforms_and_reuse_verified_cache(self):
        for platform in ("linux64", "win64"):
            data = fixture(platform)
            binary = "chrome-headless-shell.exe" if platform == "win64" else "chrome-headless-shell"
            package = self.root / platform
            package.mkdir()
            with patch.dict(runtime.SHA256, {platform: hashlib.sha256(data).hexdigest()}), \
                    patch("urllib.request.urlopen", return_value=io.BytesIO(data)) as download:
                runtime.stage_runtime(platform, package, self.cache)
                cached = runtime.get_archive(platform, self.cache)
                download.assert_called_once()
                installed = package / "preview-runtime"
                self.assertTrue((installed / binary).is_file())
                self.assertTrue((installed / "LICENSE.headless_shell").is_file())
                self.assertTrue((installed / "locales/en-US.pak").is_file())
                if platform == "linux64" and os.name == "posix":
                    self.assertTrue(os.access(installed / binary, os.X_OK))
                cached.write_bytes(b"damaged")
                with self.assertRaisesRegex(ValueError, "SHA-256"):
                    runtime.get_archive(platform, self.cache)

    def test_invalid_download_is_never_published(self):
        with patch("urllib.request.urlopen", return_value=io.BytesIO(b"bad")):
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                runtime.stage_runtime("linux64", self.root, self.cache)
        self.assertFalse((self.root / "preview-runtime").exists())
        self.assertFalse(list(self.cache.rglob("*.zip")))

    def test_offline_archive_checks_paths_before_extraction(self):
        path = self.root / "local.zip"
        data = fixture("linux64", "chrome-headless-shell-linux64/../escape")
        path.write_bytes(data)
        os.environ["ENSEMBLE_PREVIEW_ARCHIVE"] = str(path)
        with patch.dict(runtime.SHA256, {"linux64": hashlib.sha256(data).hexdigest()}):
            with self.assertRaisesRegex(ValueError, "Unexpected"):
                runtime.stage_runtime("linux64", self.root, self.cache)
        self.assertFalse((self.root / "preview-runtime").exists())

    def test_slim_packaging_does_not_download(self):
        config = BuildConfig(build_dir=str(self.root), bundle_preview=False)
        (self.root / "ensemble").write_bytes(b"fixture")
        with patch("urllib.request.urlopen") as download:
            self.assertEqual(EnsembleBuilder(config, lambda _: None).package_linux(), 0)
            download.assert_not_called()
        self.assertFalse((self.root / "dist_linux/preview-runtime").exists())

    def test_distribution_layout_keeps_runtime_beside_ensemble(self):
        for target in ("appimage", "linux", "windows"):
            with self.subTest(target=target):
                windows = target == "windows"
                platform = "win64" if windows else "linux64"
                data = fixture(platform)
                path = self.root / "local.zip"
                path.write_bytes(data)
                os.environ["ENSEMBLE_PREVIEW_ARCHIVE"] = str(path)
                ext = ".exe" if windows else ""
                (self.root / f"ensemble{ext}").write_bytes(b"fixture")
                config = BuildConfig(target=target, build_dir=str(self.root), installer=windows)
                builder = EnsembleBuilder(config, lambda _: None)
                shell = f"preview-runtime/chrome-headless-shell{ext}"
                with patch.dict(runtime.SHA256, {platform: hashlib.sha256(data).hexdigest()}):
                    if windows:
                        with patch.object(builder, "package_inno", return_value=0) as inno:
                            self.assertEqual(builder.package_windows(), 0)
                            inno.assert_called_once_with(self.root.resolve() / "dist_win")
                        with zipfile.ZipFile(next(self.root.glob("Ensemble-*.zip"))) as archive:
                            self.assertIn(shell, archive.namelist())
                    elif target == "appimage":
                        with patch.object(builder, "_ensure_appimagetool", return_value=None):
                            self.assertEqual(builder.package_appimage(), 0)
                        self.assertTrue((self.root / "AppDir/usr/bin" / shell).is_file())
                    else:
                        self.assertEqual(builder.package_linux(), 0)
                        with tarfile.open(next(self.root.glob("*.tar.gz"))) as archive:
                            self.assertIn(shell, [n.removeprefix("./") for n in archive.getnames()])

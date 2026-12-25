"""Offline archive, metadata and release-version regression checks."""

import hashlib
import os
from pathlib import Path
import tarfile
import tempfile
import struct
import unittest
import zipfile

import package_release as release


class ReleasePackagingTests(unittest.TestCase):
    def test_archive_contents_permissions_and_checksums(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "binary"
            binary.write_bytes(b"archive fixture, not a native executable")
            version = release.workspace_version()
            for target in release.TARGETS:
                if "apple" in target:
                    continue  # Native Mach-O/signing is verified on macOS separately.
                with self.subTest(target=target):
                    output = root / target
                    release.package(version, target, binary, output)
                    archive = next(p for p in output.iterdir() if p.suffix != ".sha256")
                    name = f"globecraft-{version}-{release.TARGETS[target]}"
                    self.assertEqual(
                        archive.name,
                        name + (".zip" if "windows" in target else ".tar.gz"),
                    )
                    if "windows" not in target:
                        with tarfile.open(archive) as contents:
                            self.assertEqual(contents.getnames(), ["globecraft"])
                            executable = contents.getmember("globecraft")
                            if os.name != "nt":
                                self.assertEqual(executable.mode & 0o777, 0o755)
                            self.assertEqual(contents.extractfile(executable).read(), binary.read_bytes())
                    else:
                        with zipfile.ZipFile(archive) as contents:
                            self.assertEqual(contents.namelist(), ["globecraft.exe"])
                            self.assertEqual(contents.read("globecraft.exe"), binary.read_bytes())
                    expected = hashlib.sha256(archive.read_bytes()).hexdigest()
                    self.assertEqual(
                        archive.with_name(archive.name + ".sha256").read_bytes(),
                        f"{expected}  {archive.name}\n".encode("utf-8"),
                    )

    def test_updater_zip_keeps_whole_bundle_bytes_and_executable_mode(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            app = root / "GlobeCraft.app"
            executable = app / "Contents" / "MacOS" / "globecraft"
            executable.parent.mkdir(parents=True)
            executable.write_bytes(b"signed executable fixture")
            executable.chmod(0o755)
            signature = app / "Contents" / "_CodeSignature" / "CodeResources"
            signature.parent.mkdir()
            signature.write_bytes(b"bundle signature fixture")
            archive = root / "globecraft-0.1.0-macos-arm64-update.zip"
            release.write_update_archive(app, archive)
            with zipfile.ZipFile(archive) as contents:
                for entry in (executable, signature):
                    self.assertEqual(contents.read(entry.relative_to(root).as_posix()), entry.read_bytes())
                if os.name != "nt":
                    info = contents.getinfo("GlobeCraft.app/Contents/MacOS/globecraft")
                    self.assertEqual((info.external_attr >> 16) & 0o777, 0o755)
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            self.assertEqual(archive.with_name(archive.name + ".sha256").read_bytes(),
                             f"{digest}  {archive.name}\n".encode("utf-8"))

    def test_macos_rejects_invalid_architecture_headers(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "binary"
            for header in [
                b"invalid",
                struct.pack("<II", 0xFEEDFACF, 0x01000007),
                bytes.fromhex("ca fe ba be 00 00 00 02"),
            ]:
                binary.write_bytes(header)
                with self.subTest(header=header), self.assertRaisesRegex(
                    ValueError, "ARM64 Mach-O"
                ):
                    release.package(
                        release.workspace_version(), "aarch64-apple-darwin", binary, root / "out"
                    )

    def test_android_apk_is_named_checked_and_expected(self):
        version = release.workspace_version()
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            apk = root / "app-release.apk"
            with zipfile.ZipFile(apk, "w") as contents:
                contents.writestr("AndroidManifest.xml", b"manifest")
                contents.writestr("lib/arm64-v8a/libglobecraft_mobile.so", b"globe")
            # Without the C++ runtime the app closes at once (preview 1).
            with self.assertRaisesRegex(ValueError, "libc"):
                release.package_android(version, apk, root / "out")
            with zipfile.ZipFile(apk, "a") as contents:
                contents.writestr("lib/arm64-v8a/libc++_shared.so", b"runtime")
            release.package_android(version, apk, root / "out")
            name = f"globecraft-{version}-android-arm64.apk"
            self.assertEqual({path.name for path in (root / "out").iterdir()}, {name, name + ".sha256"})
            self.assertEqual((root / "out" / name).read_bytes(), apk.read_bytes())
            self.assertIn(name, release.expected_assets(version))
            self.assertEqual(len(release.expected_assets(version)), 23)

    def test_version_and_binary_validation(self):
        with self.assertRaises(ValueError):
            release.validate("v9999.0.0")
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "binary"
            with self.assertRaisesRegex(ValueError, "Release executable does not exist"):
                release.package(release.workspace_version(), next(iter(release.TARGETS)), binary, root / "out")


if __name__ == "__main__":
    unittest.main()

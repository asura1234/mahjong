import os
from pathlib import Path
import tempfile

from provision_policy_test import Base


class RustToolchainVerificationProbes(Base):
    def make_rust_tools(self, directory: Path, rustc_version: str, cargo_version: str = "1.90.0") -> Path:
        directory.mkdir(parents=True, exist_ok=True)
        cargo = directory / "cargo"
        cargo.write_text(f'#!/bin/sh\necho "cargo {cargo_version}"\n')
        cargo.chmod(0o755)
        rustc = directory / "rustc"
        rustc.write_text(f'#!/bin/sh\necho "rustc {rustc_version}"\n')
        rustc.chmod(0o755)
        return directory

    def test_numeric_minor_pin_rejects_prerelease_rustc(self):
        self.write("rust-toolchain.toml", '[toolchain]\nchannel="1.83"\n')
        bindir = self.make_rust_tools(
            self.root / "nightly", "1.83.0-nightly (abc 2024-09-01)"
        )
        profile = self.profile.scan(self.repo, use_cache=False)
        with self.assertRaisesRegex(
            ValueError,
            r"rust-toolchain\.toml requires Rust 1\.83; found 1\.83\.0-nightly",
        ):
            self.runner.verify_rust(self.repo, profile, {"PATH": str(bindir)})

    def test_missing_cwd_reports_cwd_error_not_missing_rust_toolchain(self):
        bindir = self.make_rust_tools(self.root / "rust", "1.83.0 (abc)")
        self.write(
            ".mahjong/repo.toml",
            '[worktree]\nsmoke=[{cwd="missing-dir",argv=["cargo","build","--locked"]}]\n',
        )
        self.commit()
        with self.assertRaisesRegex(ValueError, r"command cwd escapes or is missing"):
            self.runner.provision(self.repo, build_slot=self.slot, tool_bins=[bindir])

    def test_escaping_symlink_cwd_is_not_entered_by_verify_rust(self):
        with tempfile.TemporaryDirectory() as outside_dir:
            outside = Path(outside_dir).resolve()
            marker = outside / "entered-by-verify-rust"
            bindir = self.root / "spy-rust"
            bindir.mkdir(parents=True, exist_ok=True)
            for name, ver in (("cargo", "cargo 1.83.0"), ("rustc", "rustc 1.83.0")):
                exe = bindir / name
                exe.write_text(
                    f'#!/bin/sh\npwd > "{marker}"\necho "{ver}"\n'
                )
                exe.chmod(0o755)
            (self.repo / "escape").symlink_to(outside, target_is_directory=True)
            self.write(
                ".mahjong/repo.toml",
                '[worktree]\nsmoke=[{cwd="escape",argv=["cargo","build","--locked"]}]\n',
            )
            self.commit()
            with self.assertRaisesRegex(ValueError, r"command cwd escapes or is missing"):
                self.runner.provision(
                    self.repo, build_slot=self.slot, tool_bins=[bindir]
                )
            self.assertFalse(
                marker.exists(),
                "verify_rust spawned cargo/rustc inside symlink target outside repo before cwd containment check",
            )

    def test_explicit_path_rustc_is_verified_against_pin(self):
        self.write("rust-toolchain.toml", '[toolchain]\nchannel="1.83"\n')
        good_bin = self.make_rust_tools(self.root / "good", "1.83.0 (abc)")
        wrong_bin = self.make_rust_tools(self.root / "wrong", "1.80.0 (old)")
        wrong_rustc = wrong_bin / "rustc"
        self.write(
            ".mahjong/repo.toml",
            f'[worktree]\nsmoke=[{{cwd=".",argv=["{wrong_rustc}","--version"]}}]\n',
        )
        self.commit()
        with self.assertRaisesRegex(
            ValueError,
            r"rust-toolchain\.toml requires Rust 1\.83; found 1\.80\.0",
        ):
            self.runner.provision(
                self.repo, build_slot=self.slot, tool_bins=[good_bin]
            )

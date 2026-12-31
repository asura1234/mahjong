import json
import os
import unittest
from unittest.mock import patch

from provision_policy_test import Base


class RustCommandChecks(Base):
    def setUp(self):
        super().setUp()
        self.bin = self.tool("cargo", "echo cargo 1.83.0\n")
        self.tool("rustc", "echo rustc 1.83.0\n")
        self.other = self.root / "alternate"
        self.other.mkdir()
        compiler = self.other / "rustc"
        compiler.write_text("#!/bin/sh\necho rustc 1.82.0\n")
        compiler.chmod(0o755)

    def provision_step(self, argv, cwd=".", bins=None, **env):
        self.write(
            ".mahjong/repo.toml",
            f'[worktree]\nsmoke=[{{cwd="{cwd}",argv={json.dumps(argv)}}}]\n',
        )
        # The isolated fixture has an unborn HEAD. Keep all profile reads real.
        git = self.runner.git

        def fixture_git(repo, *args):
            if args == ("rev-parse", "HEAD"):
                return "a" * 40
            return git(repo, *args)

        with patch.object(self.runner, "git", fixture_git), patch.dict(os.environ, env):
            return self.runner.provision(
                self.repo, build_slot=self.slot, tool_bins=bins or [self.bin]
            )

    def test_extensionless_toml_enforces_numeric_channel(self):
        self.write("rust-toolchain", '[toolchain]\nchannel = "1.82.0"\n')
        with self.assertRaises(ValueError):
            self.provision_step(["rustc", "--version"])

    def test_extensionless_pin_wins_when_both_files_exist(self):
        self.write("rust-toolchain", "1.82.0\n")
        self.write("rust-toolchain.toml", '[toolchain]\nchannel = "1.83.0"\n')
        with self.assertRaises(ValueError):
            self.provision_step(["rustc", "--version"])

    def test_explicit_compiler_path_must_match_pin(self):
        self.write("rust-toolchain", "1.83.0\n")
        with self.assertRaises(ValueError):
            self.provision_step([str(self.other / "rustc"), "--version"])

    def test_cargo_compiler_override_must_match_pin(self):
        self.write("rust-toolchain", "1.83.0\n")
        self.tool(
            "cargo",
            'if [ "$1" = --version ]; then echo cargo 1.83.0; else "$RUSTC" --version; fi\n',
        )
        with self.assertRaises(ValueError):
            self.provision_step(["cargo", "build", "--locked"], RUSTC=str(self.other / "rustc"))

    def test_directory_alias_uses_pin_at_resolved_cwd(self):
        self.write("native/rust-toolchain", "1.82.0\n")
        (self.repo / "alias").symlink_to("native", target_is_directory=True)
        with self.assertRaises(ValueError):
            self.provision_step(["rustc", "--version"], cwd="alias")

    def test_outside_directory_rejected_before_version_probes(self):
        (self.repo / "alias").symlink_to(self.other, target_is_directory=True)
        self.tool("cargo", "pwd > version-probe-location\necho cargo 1.83.0\n")
        with self.assertRaises(ValueError):
            self.provision_step(["cargo", "--version"], cwd="alias")
        self.assertFalse((self.other / "version-probe-location").exists())

    def test_rust_bin_selection_preserves_node_pin(self):
        self.write("rust-toolchain", "1.82.0\n")
        self.write(".node-version", "22\n")
        self.tool("node", "echo v22.0.0\n")
        node = self.other / "node"
        node.write_text("#!/bin/sh\necho v20.0.0\n")
        node.chmod(0o755)
        self.tool(
            "cargo",
            'if [ "$1" = --version ]; then echo cargo 1.82.0; else node --version > node-used; fi\n',
        )
        try:
            self.provision_step(["cargo", "build", "--locked"], bins=[self.bin, self.other])
        except ValueError:
            self.assertFalse((self.repo / "node-used").exists())
        else:
            self.assertEqual((self.repo / "node-used").read_text().strip(), "v22.0.0")

    @unittest.skipUnless(os.name == "posix", "POSIX signal handling")
    def test_termination_during_check_does_not_retry_and_run_smoke(self):
        self.tool(
            "cargo",
            'if [ ! -e interrupted ]; then : > interrupted; kill -TERM "$PPID"; fi\necho cargo 1.83.0\n',
        )
        with self.assertRaisesRegex(ValueError, "interrupted by signal"):
            self.provision_step(["rustc", "--version"])

    def test_compiler_selected_by_cargo_config_or_rustup_must_match_pin(self):
        self.write("rust-toolchain", "1.83.0\n")
        self.tool(
            "cargo",
            'if [ "$1" = --version ]; then echo cargo 1.83.0; exit; fi\n'
            '"${RUSTC:-$CARGO_BUILD_RUSTC}" --version > compiler-used\n',
        )
        with self.subTest(selector="CARGO_BUILD_RUSTC"), patch.dict(os.environ):
            os.environ.pop("RUSTC", None)
            try:
                self.provision_step(
                    ["cargo", "build", "--locked"], CARGO_BUILD_RUSTC=str(self.other / "rustc")
                )
            except ValueError:
                self.assertFalse((self.repo / "compiler-used").exists())
            else:
                self.assertEqual((self.repo / "compiler-used").read_text().strip(), "rustc 1.83.0")

        with self.subTest(selector="+toolchain"):
            self.tool(
                "rustc",
                f'if [ "$1" = +older ]; then shift; exec "{self.other / "rustc"}" "$@"; fi\n'
                'echo rustc 1.83.0\n',
            )
            with self.assertRaises(ValueError):
                self.provision_step(["rustc", "+older", "--version"])

    def test_cargo_selector_applies_to_sibling_and_overridden_rustup_proxies(self):
        import shutil

        rustup = shutil.which("rustup")
        if not rustup:
            self.skipTest("requires rustup proxies")
        self.write("rust-toolchain", "1.83.0\n")
        home = self.root / "rustup"
        for name, directory in (("current-fixture", self.bin), ("old-fixture", self.other)):
            toolchain = home / "toolchains" / name
            toolchain.mkdir(parents=True)
            (toolchain / "bin").symlink_to(directory, target_is_directory=True)
        for command in ("cargo", "rustc"):
            (self.root / command).symlink_to(rustup)
        cargo = self.other / "cargo"
        cargo.write_text(
            '#!/bin/sh\nif [ "$1" = --version ]; then echo cargo 1.82.0; exit; fi\n'
            '"${RUSTC:-rustc}" --version > compiler-used\n'
        )
        cargo.chmod(0o755)
        os.environ.pop("RUSTC", None)
        os.environ.pop("CARGO_BUILD_RUSTC", None)
        marker = self.repo / "compiler-used"
        for command, overrides in (
            (str(self.root / "cargo"), {}),
            ("cargo", {"RUSTC": "rustc"}),
            ("cargo", {"CARGO_BUILD_RUSTC": "rustc"}),
        ):
            with self.subTest(command=command, overrides=overrides):
                marker.unlink(missing_ok=True)
                try:
                    self.provision_step(
                        [command, "+old-fixture", "build", "--locked"],
                        bins=[self.root],
                        RUSTUP_HOME=str(home),
                        RUSTUP_TOOLCHAIN="current-fixture",
                        **overrides,
                    )
                except ValueError:
                    self.assertFalse(marker.exists())
                else:
                    self.assertEqual(marker.read_text().strip(), "rustc 1.83.0")

    def test_cargo_selector_binds_compiler_relative_to_recipe_cwd(self):
        import shutil

        rustup = shutil.which("rustup")
        if not rustup:
            self.skipTest("requires rustup proxies")
        self.write("rust-toolchain", "1.83.0\n")
        home = self.root / "rustup"
        toolchain = home / "toolchains" / "current-fixture"
        toolchain.mkdir(parents=True)
        (toolchain / "bin").symlink_to(self.bin, target_is_directory=True)
        (self.root / "cargo").symlink_to(rustup)
        (self.repo / "tools").mkdir()
        (self.repo / "tools" / "rustc").symlink_to(rustup)
        self.tool(
            "cargo",
            'if [ "$1" = --version ]; then echo cargo 1.83.0; exit; fi\n'
            '"${RUSTC:-rustc}" --version > compiler-used\n',
        )
        marker = self.repo / "compiler-used"
        try:
            self.provision_step(
                ["cargo", "+current-fixture", "build", "--locked"],
                bins=[self.root],
                RUSTUP_HOME=str(home),
                RUSTUP_AUTO_INSTALL="0",
                RUSTC="",
                CARGO_BUILD_RUSTC="",
                PATH=os.pathsep.join(["tools", str(self.other), os.environ["PATH"]]),
            )
        except ValueError:
            self.assertFalse(marker.exists())
        else:
            self.assertEqual(marker.read_text().strip(), "rustc 1.83.0")

    @unittest.skipUnless(os.pathsep == ":", "POSIX PATH separator")
    def test_bare_rustc_honors_relative_path_in_cwd_with_colon(self):
        self.write("rust-toolchain", "1.83.0\n")
        tools = self.repo / "native:debug" / "tools"
        tools.mkdir(parents=True)
        (tools / "rustc").symlink_to(self.other / "rustc")
        with self.assertRaisesRegex(ValueError, r"found 1\.82\.0"):
            self.provision_step(
                ["rustc", "--version"],
                cwd="native:debug",
                bins=[self.root],
                PATH=os.pathsep.join(["tools", str(self.bin), os.environ["PATH"]]),
            )

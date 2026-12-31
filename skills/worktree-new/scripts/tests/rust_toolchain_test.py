import os
from unittest.mock import patch

from provision_policy_test import Base


class RustToolchainTests(Base):
    def tools(self):
        self.tool("cargo", 'test "$1" = --version || exit 1\necho cargo 1.90.0\n')
        return self.tool(
            "rustc", 'test "$1" = --version || exit 1\necho "rustc 1.83.0 (abc)"\n'
        )

    def verify(self, env, **kwargs):
        profile = self.profile.scan(self.repo, use_cache=False)
        self.runner.verify_rust(self.repo, profile, env, **kwargs)

    def test_no_pin_accepts_working_tools_on_path(self):
        env = {"PATH": str(self.tools())}
        self.verify(env, tool_bins=[self.root / "unused"])
        self.assertEqual(env["PATH"], str(self.root / "bin"))

    def test_missing_or_failing_tools_report_how_to_supply_them(self):
        with self.assertRaisesRegex(ValueError, "cargo/rustc.*--tool-bin"):
            self.verify({"PATH": str(self.root / "empty")})
        for binary in ("cargo", "rustc"):
            with self.subTest(failing=binary):
                bindir = self.tools()
                self.tool(binary, "exit 1\n")
                with self.assertRaisesRegex(ValueError, "cargo/rustc.*--tool-bin"):
                    self.verify({"PATH": str(bindir)})

    def test_tool_bin_supplies_missing_tools(self):
        env = {"PATH": str(self.root / "empty")}
        bindir = self.tools()
        self.verify(env, tool_bins=[bindir])
        self.assertEqual(env["PATH"].split(os.pathsep)[0], str(bindir.resolve()))

    def test_numeric_pin_matches_whole_rustc_segments(self):
        env = {"PATH": str(self.tools())}
        self.write("rust-toolchain.toml", '[toolchain]\nchannel="1.83"\n')
        self.verify(env)
        self.write("rust-toolchain.toml", '[toolchain]\nchannel="1.8"\n')
        with self.assertRaisesRegex(
            ValueError,
            r"rust-toolchain\.toml requires Rust 1\.8; found 1\.83\.0.*--tool-bin",
        ):
            self.verify(env)

    def test_tool_bin_can_override_mismatched_version(self):
        self.write("rust-toolchain", "1.83.0\n")
        self.tool("cargo", "echo cargo 1.82.0\n")
        old = self.tool("rustc", "echo rustc 1.82.0\n").rename(self.root / "old")
        env = {"PATH": str(old)}
        bindir = self.tools()
        self.verify(env, tool_bins=[bindir])
        self.assertEqual(env["PATH"].split(os.pathsep)[0], str(bindir.resolve()))

    def test_nearest_toml_channel_overrides_legacy_and_parent_pins(self):
        self.write("rust-toolchain.toml", '[toolchain]\nchannel="1.80"\n')
        self.write("native/rust-toolchain", "1.81\n")
        self.write("native/rust-toolchain.toml", '[toolchain]\nchannel="stable"\n')
        self.write("native/src/lib.rs", "")
        self.verify({"PATH": str(self.tools())}, cwd="native/src")

    def test_provision_checks_only_rust_commands(self):
        self.rust()
        self.write(
            ".mahjong/repo.toml",
            '[worktree]\nsmoke=['
            '{cwd=".",argv=["python3","build.py"]},'
            '{cwd=".",argv=["/opt/bin/rustc","--version"]}]\n',
        )
        self.commit()
        with (
            patch.object(self.runner, "verify_rust") as verify,
            patch.object(self.runner, "execute") as execute,
        ):
            self.runner.provision(self.repo, build_slot=self.slot)
        self.assertEqual(verify.call_count, 2)
        self.assertEqual(execute.call_count, 3)
        for check, step in zip(verify.call_args_list, execute.call_args_list[::2]):
            self.assertIs(check.args[2], step.args[2])

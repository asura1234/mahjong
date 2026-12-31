import json
import os
from pathlib import Path
import shutil
import subprocess
import unittest
from unittest.mock import patch

from provision_policy_test import Base


# The fixture replaces HOME, so remember where to look for installed toolchains.
RUSTUP_HOME = os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup"))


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
        self.assertEqual(env["RUSTC"], str(bindir.resolve() / "rustc"))

    def test_cargo_binds_verified_path_compiler(self):
        bindir = self.tools()
        env = {"PATH": str(bindir)}
        self.verify(env, argv=["cargo", "build"])
        self.assertEqual(env["RUSTC"], str(bindir / "rustc"))

    def test_cargo_uses_first_relative_path_proxy_from_recipe_cwd(self):
        self.write("native/rust-toolchain", "1.83.0\n")
        fallback = self.tool("cargo", "echo cargo 1.83.0\n")
        self.tool("rustc", "echo rustc 1.83.0\n")
        proxy = self.write("native/tools/rustup", "")
        proxy.chmod(0o755)
        compiler = proxy.with_name("rustc")
        compiler.symlink_to("rustup")
        for argv in (["cargo", "build"], ["cargo", "+stable", "build"]):
            with self.subTest(argv=argv):
                env = {"PATH": os.pathsep.join(["tools", str(fallback)])}
                proxy.write_text("#!/bin/sh\necho rustc 1.82.0\n")
                with self.assertRaisesRegex(ValueError, r"found 1\.82\.0"):
                    self.verify(env, cwd="native", argv=argv)
                self.assertNotIn("RUSTC", env)
                proxy.write_text(
                    '#!/bin/sh\necho "$0" > probed\necho rustc 1.83.0\n'
                )
                self.verify(env, cwd="native", argv=argv)
                self.assertEqual(env["RUSTC"], str(proxy.parent.resolve() / "rustc"))
                self.assertEqual(
                    (self.repo / "native/probed").read_text().strip(), env["RUSTC"]
                )

    @unittest.skipUnless(os.pathsep == ":", "POSIX PATH separator")
    def test_cargo_binds_first_rustc_proxy_in_cwd_with_colon(self):
        cwd = "native:debug"
        self.write(f"{cwd}/rust-toolchain", "1.83.0\n")
        fallback = self.tools()
        for entry in ("tools", ""):
            with self.subTest(entry=entry):
                env = {"PATH": os.pathsep.join([entry, str(fallback)])}
                proxy = self.write(
                    Path(cwd) / entry / "rustup", "#!/bin/sh\necho rustc 1.82.0\n"
                )
                proxy.chmod(0o755)
                proxy.with_name("rustc").symlink_to("rustup")
                with self.assertRaisesRegex(ValueError, r"found 1\.82\.0"):
                    self.verify(env, cwd=cwd, argv=["cargo", "build"])
                self.assertNotIn("RUSTC", env)

                proxy.write_text("#!/bin/sh\necho rustc 1.83.0\n")
                self.verify(env, cwd=cwd, argv=["cargo", "build"])
                self.assertEqual(env["RUSTC"], str(proxy.parent.resolve() / "rustc"))

    def test_empty_path_entries_select_compiler_in_recipe_cwd(self):
        self.write("native/rust-toolchain", "1.83.0\n")
        fallback = self.tools()
        (self.repo / "native/cargo").symlink_to(fallback / "cargo")
        compiler = self.write("native/rustc", "")
        compiler.chmod(0o755)
        for path in (os.pathsep + str(fallback), ""):
            with self.subTest(path=path):
                env = {"PATH": path}
                compiler.write_text("#!/bin/sh\necho rustc 1.82.0\n")
                with self.assertRaisesRegex(ValueError, r"found 1\.82\.0"):
                    self.verify(env, cwd="native", argv=["cargo", "build"])
                compiler.write_text("#!/bin/sh\necho rustc 1.83.0\n")
                self.verify(env, cwd="native", argv=["cargo", "build"])
                self.assertEqual(env["RUSTC"], str(compiler.resolve()))

    def test_cargo_binds_bare_custom_compiler_from_relative_path(self):
        compiler = self.write("native/tools/my-rustc", "#!/bin/sh\necho rustc 1.83.0\n")
        compiler.chmod(0o755)
        env = {
            "PATH": os.pathsep.join(["tools", str(self.tools())]),
            "CARGO_BUILD_RUSTC": "my-rustc",
        }
        self.verify(env, cwd="native", argv=["cargo", "build"])
        self.assertEqual(env["RUSTC"], str(compiler.resolve()))

    def test_missing_bare_compiler_override_reports_lookup_failure(self):
        env = {"PATH": str(self.tools()), "CARGO_BUILD_RUSTC": "missing-rustc"}
        with self.assertRaisesRegex(
            ValueError, r"missing-rustc --version \(cwd=.*\) not found on PATH"
        ):
            self.verify(env, argv=["cargo", "build"])
        self.assertNotIn("RUSTC", env)

    def test_cargo_build_rustc_must_match_and_is_bound_for_execution(self):
        self.write("rust-toolchain", "1.83.0\n")
        compiler = self.write("compiler", "#!/bin/sh\necho rustc 1.82.0\n")
        compiler.chmod(0o755)
        env = {"PATH": str(self.tools()), "CARGO_BUILD_RUSTC": "./compiler"}
        with self.assertRaisesRegex(ValueError, "found 1.82.0"):
            self.verify(env, argv=["cargo", "build"])
        self.assertNotIn("RUSTC", env)
        compiler.write_text("#!/bin/sh\necho rustc 1.83.0\n")
        self.verify(env, argv=["cargo", "build"])
        self.assertEqual(env["RUSTC"], str(compiler.resolve()))

    def test_rustup_selector_checks_selected_release_for_both_commands(self):
        self.write("rust-toolchain", "1.83.0\n")
        bindir = self.tool("cargo", 'echo "$*" > cargo-args\necho cargo 1.83.0\n')
        self.tool(
            "rustc",
            'case "$*" in\n'
            '  "+older --version") echo rustc 1.82.0 ;;\n'
            '  "+1.83.0 --version") echo rustc 1.83.0 ;;\n'
            '  *) exit 1 ;;\nesac\n',
        )
        for command, verb in (("cargo", "build"), ("rustc", "--version")):
            with self.subTest(command=command):
                env = {"PATH": str(bindir)}
                with self.assertRaisesRegex(ValueError, "found 1.82.0"):
                    self.verify(env, argv=[command, "+older", verb])
                self.verify(env, argv=[command, "+1.83.0", verb])
                if command == "cargo":
                    self.assertEqual(env["RUSTC"], str(bindir / "rustc"))
                else:
                    self.assertNotIn("RUSTC", env)
                self.assertEqual(
                    (self.repo / "cargo-args").read_text().strip(),
                    "+1.83.0 --version" if command == "cargo" else "--version",
                )

    def test_cargo_selector_keeps_explicit_compiler_and_rustc_precedence(self):
        self.write("rust-toolchain", "1.83.0\n")
        bindir = self.tools()
        self.tool("cargo", 'test "$*" = "+older --version" || exit 1\n')
        argv = ["cargo", "+older", "build"]
        env = {"PATH": str(bindir), "CARGO_BUILD_RUSTC": "rustc"}
        self.verify(env, argv=argv)
        self.assertEqual(env["RUSTC"], str(bindir / "rustc"))
        compiler = self.write("compiler", "#!/bin/sh\necho rustc 1.82.0\n")
        compiler.chmod(0o755)
        env["RUSTC"] = "./compiler"
        with self.assertRaisesRegex(ValueError, "found 1.82.0"):
            self.verify(env, argv=argv)

    def rustup_proxies(self):
        rustup = shutil.which("rustup")
        if not rustup:
            self.skipTest("requires rustup")
        for name in ("cargo", "rustc"):
            (self.root / name).symlink_to(rustup)

    def test_cargo_selector_overrides_inherited_toolchain_for_bound_proxies(self):
        self.rustup_proxies()
        self.write("rust-toolchain", "1.83.0\n")
        home = self.root / "rustup"
        for name, version in (("current-fixture", "1.83.0"), ("old-fixture", "1.82.0")):
            bindir = home / "toolchains" / name / "bin"
            bindir.mkdir(parents=True)
            for tool in ("cargo", "rustc"):
                exe = bindir / tool
                exe.write_text(f"#!/bin/sh\necho {tool} {version}\n")
                exe.chmod(0o755)
        for command, overrides in (
            (str(self.root / "cargo"), {}),
            ("cargo", {"RUSTC": "rustc"}),
            ("cargo", {"CARGO_BUILD_RUSTC": "rustc"}),
        ):
            with self.subTest(command=command, overrides=overrides):
                env = {
                    "PATH": str(self.root),
                    "RUSTUP_HOME": str(home),
                    "RUSTUP_TOOLCHAIN": "old-fixture",
                    **overrides,
                }
                self.verify(env, argv=[command, "+current-fixture", "build"])
                self.assertEqual(env["RUSTC"], str(self.root / "rustc"))
                self.assertEqual(env["RUSTUP_TOOLCHAIN"], "old-fixture")

    def test_cargo_selector_does_not_pass_selector_to_standalone_compiler(self):
        self.write("rust-toolchain", "1.83.0\n")
        bindir = self.tool("cargo", 'test "$*" = "+older --version" || exit 1\n')
        compiler = self.write(
            "compiler", '#!/bin/sh\ntest "$*" = --version || exit 1\necho rustc 1.83.0\n'
        )
        compiler.chmod(0o755)
        env = {"PATH": str(bindir), "RUSTC": "./compiler"}
        self.verify(env, argv=["cargo", "+older", "build"])
        self.assertEqual(env["RUSTC"], str(compiler.resolve()))
        self.assertNotIn("RUSTUP_TOOLCHAIN", env)

    def test_cargo_selector_binds_verified_proxy_ahead_of_build_rustc_config(self):
        self.rustup_proxies()
        env = {
            "HOME": str(self.home),
            "PATH": str(self.root) + os.pathsep + os.environ["PATH"],
            "RUSTUP_HOME": RUSTUP_HOME,
            "RUSTUP_AUTO_INSTALL": "0",
        }
        stable = subprocess.run(
            ["rustup", "which", "--toolchain", "stable", "cargo"],
            env=env,
            capture_output=True,
        )
        if stable.returncode:
            self.skipTest("requires an installed stable Cargo")
        self.write(
            "Cargo.toml", '[package]\nname="fixture"\nversion="0.1.0"\nedition="2021"\n'
        )
        self.write("src/lib.rs", "")
        self.write(".cargo/config.toml", '[build]\nrustc="./missing-compiler"\n')
        argv = ["cargo", "+stable", "check", "--offline"]
        self.verify(env, argv=argv)
        result = subprocess.run(
            argv, cwd=self.repo, env=env, capture_output=True, text=True
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(env["RUSTC"], str(self.root / "rustc"))

    def test_direct_rustc_ignores_cargo_compiler_override(self):
        env = {"PATH": str(self.tools()), "CARGO_BUILD_RUSTC": "missing"}
        self.verify(env, argv=["rustc", "--version"])
        self.assertNotIn("RUSTC", env)

    def test_extensionless_pin_wins_at_equal_depth(self):
        self.write("rust-toolchain", "1.83\n")
        self.write("rust-toolchain.toml", '[toolchain]\nchannel="1.81"\n')
        self.verify({"PATH": str(self.tools())})

    def test_nearest_pin_wins_before_filename_preference(self):
        self.write("rust-toolchain", "1.81\n")
        self.write("native/rust-toolchain.toml", '[toolchain]\nchannel="1.83"\n')
        self.write("native/src/lib.rs", "")
        self.verify({"PATH": str(self.tools())}, cwd="native/src")

    def test_scan_extracts_extensionless_toml_channel(self):
        self.write("rust-toolchain", '[toolchain]\nchannel="1.83"\nprofile="minimal"\n')
        profile = self.profile.scan(self.repo, use_cache=False)
        self.assertEqual(
            profile["toolchains"],
            [{"kind": "rust", "path": "rust-toolchain", "pin": "1.83"}],
        )

    def test_failed_version_probes_preserve_diagnostics_in_evidence(self):
        self.write(
            ".mahjong/repo.toml",
            '[worktree]\nsmoke=[{cwd="native",argv=["cargo","build"]}]\n',
        )
        self.write("native/rust-toolchain", "stable\n")
        self.commit()
        for binary in ("cargo", "rustc"):
            with self.subTest(binary=binary):
                bindir = self.tools()
                self.tool(binary, "echo 'SDK unavailable' >&2\nexit 13\n")
                with self.assertRaisesRegex(ValueError, "cargo/rustc.*--tool-bin"):
                    self.runner.provision(
                        self.repo, build_slot=self.slot, tool_bins=[bindir]
                    )
                evidence = json.loads(
                    (self.repo / "temp/.mahjong/worktree-ready.json").read_text()
                )
                self.assertEqual(evidence["status"], "failed")
                self.assertIn(f"{binary} --version", evidence["error"])
                self.assertIn(str((self.repo / "native").resolve()), evidence["error"])
                self.assertIn("exited 13", evidence["error"])
                self.assertIn("SDK unavailable", evidence["error"])
                self.assertFalse(self.slot.exists())

    def test_explicit_cargo_uses_sibling_unless_overridden(self):
        self.write("native/rust-toolchain", "1.83\n")
        cargo = self.write("native/bin/cargo", "#!/bin/sh\necho cargo 1.83.0\n")
        cargo.chmod(0o755)
        sibling = self.write("native/bin/rustc", "#!/bin/sh\necho rustc 1.80.0\n")
        sibling.chmod(0o755)
        env = {"PATH": str(self.tools())}
        step = {"cwd": "native", "argv": ["bin/cargo", "build"]}
        with self.assertRaisesRegex(ValueError, "found 1.80.0"):
            self.verify(env, **step)
        sibling.write_text("#!/bin/sh\necho rustc 1.83.0\n")
        self.verify(env, **step)
        self.assertEqual(env["RUSTC"], str(sibling.resolve()))
        compiler = self.write("native/compiler", "#!/bin/sh\necho rustc 1.83.0\n")
        compiler.chmod(0o755)
        sibling.write_text("#!/bin/sh\nexit 1\n")
        env["RUSTC"] = "./compiler"
        self.verify(env, **step)
        self.assertEqual(env["RUSTC"], str(compiler.resolve()))
        cargo.write_text("#!/bin/sh\necho 'cargo unavailable'\nexit 7\n")
        with self.assertRaisesRegex(
            ValueError, "bin/cargo --version.*exited 7.*cargo unavailable"
        ):
            self.verify(env, **step)

    def test_explicit_rustc_can_run_without_cargo(self):
        self.write("rust-toolchain", "1.83\n")
        compiler = self.write(
            "rustc", '#!/bin/sh\necho "$1" > probed\necho rustc 1.83.0\n'
        )
        compiler.chmod(0o755)
        env = {"PATH": str(self.root / "empty")}
        self.verify(env, argv=["./rustc", "--version"])
        self.assertEqual((self.repo / "probed").read_text().strip(), "--version")

    def test_bare_rustc_must_match_even_with_valid_cargo_override(self):
        self.write("rust-toolchain", "1.83\n")
        override = self.tools().rename(self.root / "override") / "rustc"
        self.tools()
        bindir = self.tool("rustc", "echo rustc 1.81.0\n")
        env = {"PATH": str(bindir), "RUSTC": str(override)}
        with self.assertRaisesRegex(ValueError, "found 1.81.0"):
            self.verify(env, argv=["rustc", "--version"])

    def test_rust_path_conflict_names_both_pins(self):
        self.write("rust-toolchain", "1.83\n")
        self.write(".node-version", "22\n")
        self.tools()
        shadow = self.tool("node", "echo v20.0.0\n").rename(self.root / "shadow")
        original = self.tool("node", "echo v22.0.0\n")
        env = {"PATH": str(original)}
        with self.assertRaisesRegex(ValueError, "Rust 1.83.*Node 22.*20.0.0"):
            self.verify(env, tool_bins=[shadow])
        self.assertEqual(env["PATH"], str(original))

    def test_interrupted_probe_does_not_retry(self):
        self.write(".node-version", "22\n")
        profile = self.profile.scan(self.repo, use_cache=False)
        for verify in (self.runner.verify_node, self.runner.verify_rust):
            with self.subTest(verify=verify.__name__), patch.object(
                self.runner.subprocess, "run", side_effect=InterruptedError
            ) as run:
                with self.assertRaises(InterruptedError):
                    verify(self.repo, profile, {"PATH": ""}, tool_bins=[self.root])
                self.assertEqual(run.call_count, 1)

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

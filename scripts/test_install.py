#!/usr/bin/env python3
"""Behavioral tests for packaging/install.sh, run against a fake release on disk.

The fake release is a SHA256SUMS file and one tarball for this machine's target, in the layout
scripts/package-release.sh writes. install.sh reads it through GOALCUP_RELEASE_BASE=file://...,
so nothing touches the network.
"""

from __future__ import annotations

import hashlib
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

INSTALL = Path(__file__).resolve().parent.parent / "packaging" / "install.sh"
VERSION = "9.8.7"
BINARIES = ("goalcup", "goalcup-verify")
PROFILES = (".zshrc", ".bashrc", ".profile", ".bash_profile")


def this_target() -> str:
    arch = {"arm64": "aarch64", "aarch64": "aarch64", "x86_64": "x86_64", "AMD64": "x86_64"}[
        platform.machine()
    ]
    if platform.system() == "Darwin":
        # install.sh installs the native build under Rosetta; the test host is the same machine.
        if arch == "x86_64" and subprocess.run(
            ["sysctl", "-n", "hw.optional.arm64"], capture_output=True, text=True
        ).stdout.strip() == "1":
            arch = "aarch64"
        return f"{arch}-apple-darwin"
    return f"{arch}-unknown-linux-gnu"


def make_release(root: Path, version: str = VERSION, broken: str | None = None) -> Path:
    """Write <root>/release/{SHA256SUMS,goalcup-<version>-<target>.tar.gz}; return the directory.

    `broken` names a binary that fails to run, as a build for a newer glibc does."""
    name = f"goalcup-{version}-{this_target()}"
    stage = root / "stage" / name
    (stage / "bin").mkdir(parents=True)
    for binary in BINARIES:
        path = stage / "bin" / binary
        if binary == broken:
            path.write_text("#!/bin/sh\necho 'GLIBC_2.34 not found' >&2\nexit 1\n")
        else:
            path.write_text(f'#!/bin/sh\necho "{binary} {version}"\n')
        path.chmod(0o755)
    for text in ("LICENSE", "NOTICE", "THIRD-PARTY-LICENSES.md"):
        (stage / text).write_text(text)
    release = root / "release"
    release.mkdir()
    tarball = release / f"{name}.tar.gz"
    with tarfile.open(tarball, "w:gz") as tar:
        tar.add(stage, arcname=name)
    digest = hashlib.sha256(tarball.read_bytes()).hexdigest()
    (release / "SHA256SUMS").write_text(f"{digest}  {tarball.name}\n")
    return release


class InstallTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.home = self.root / "home"
        self.home.mkdir()
        self.base_path = os.environ["PATH"]

    def scratch(self) -> Path:
        return Path(tempfile.mkdtemp(dir=self.root))

    def fake_goalcup(self, path: Path, *, stdout: str) -> Path:
        """A goalcup that logs its arguments to the returned file and prints `stdout`. Its own
        files live outside the install."""
        path.parent.mkdir(parents=True, exist_ok=True)
        aux = self.scratch()
        log, out = aux / "log", aux / "out"
        out.write_text(stdout)
        path.write_text(f'#!/bin/sh\necho "$@" >> "{log}"\ncat "{out}"\n')
        path.chmod(0o755)
        return log

    def install(self, release: Path, *args: str, **env: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["sh", str(INSTALL), *args],
            env={"PATH": self.base_path, "HOME": str(self.home),
                 "GOALCUP_RELEASE_BASE": release.as_uri(), **env},
            capture_output=True,
            text=True,
        )

    def tree(self, root: Path) -> dict[str, bytes | None]:
        """The observable installed files and directories, including unexpected leftovers."""
        return {str(path.relative_to(root)): None if path.is_dir() else path.read_bytes()
                for path in root.rglob("*")}

    def versions(self, prefix: Path) -> list[str]:
        return [subprocess.run([str(prefix / "bin" / b), "--version"], capture_output=True,
                               text=True).stdout.strip() for b in BINARIES]

    # --- install, checksum, target ------------------------------------------------------------

    def test_installs_under_the_home_and_writes_no_profile(self) -> None:
        result = self.install(make_release(self.scratch()), SHELL="/bin/zsh")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.versions(self.home / ".local"), [f"{b} {VERSION}" for b in BINARIES])
        for profile in PROFILES:
            self.assertFalse((self.home / profile).exists(), profile)
        self.assertEqual([p.name for p in self.home.iterdir()], [".local"])

    def test_fish_gets_fish_add_path(self) -> None:
        result = self.install(make_release(self.scratch()), SHELL="/opt/homebrew/bin/fish")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('fish_add_path "$HOME/.local/bin"', result.stdout)
        self.assertNotIn("export PATH", result.stdout)

    def test_an_unwritable_folder_is_named_with_a_next_step(self) -> None:
        locked = self.scratch()
        locked.chmod(0o555)
        self.addCleanup(locked.chmod, 0o755)
        result = self.install(make_release(self.scratch()), "--prefix", str(locked))
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(result.stderr.startswith("goalcup install: cannot write to"), result.stderr)
        self.assertIn('chown -R "$USER"', result.stderr)

    def test_wrong_checksum_installs_nothing(self) -> None:
        release = make_release(self.root)
        sums = release / "SHA256SUMS"
        sums.write_text("0" * 64 + sums.read_text()[64:])
        result = self.install(release)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(list(self.home.iterdir()), [])

    def test_a_release_without_this_target_is_refused(self) -> None:
        release = make_release(self.root)
        (release / "SHA256SUMS").write_text(
            "0" * 64 + "  goalcup-9.8.7-riscv64-unknown-linux-gnu.tar.gz\n")
        result = self.install(release)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(this_target(), result.stderr)
        self.assertEqual(list(self.home.iterdir()), [])

    def test_intel_mac_is_told_plainly(self) -> None:
        stubs = self.scratch()
        calls = stubs / "calls"
        for name, body in (("uname", 'case "$1" in -s) echo Darwin;; *) echo x86_64;; esac'),
                           ("sysctl", "exit 1"),
                           ("curl", f'echo curl >> "{calls}"; exit 1'),
                           ("wget", f'echo wget >> "{calls}"; exit 1')):
            (stubs / name).write_text(f"#!/bin/sh\n{body}\n")
            (stubs / name).chmod(0o755)
        self.base_path = f"{stubs}{os.pathsep}{self.base_path}"
        result = self.install(self.root / "unused", GOALCUP_RELEASE_BASE="https://example.invalid")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(
            result.stderr,
            "goalcup install: goalcup runs on Apple silicon Macs and Linux, not Intel Macs; a goalcup already "
            "installed here keeps working but cannot be upgraded\n")
        self.assertFalse(calls.exists())
        self.assertEqual(list(self.home.iterdir()), [])

    def test_wget_keeps_https_and_tls12(self) -> None:
        # A PATH with no curl: only what install.sh runs before its first download, and a wget
        # that logs its arguments and fails.
        bin_dir = self.scratch()
        for tool in ("sh", "uname", "mktemp", "rm", "grep", "sysctl", "ldd"):
            found = shutil.which(tool)
            if found:
                (bin_dir / tool).symlink_to(found)
        log = self.scratch() / "wget.log"
        (bin_dir / "wget").write_text(f'#!/bin/sh\necho "$@" > "{log}"\nexit 1\n')
        (bin_dir / "wget").chmod(0o755)
        result = subprocess.run(
            ["sh", str(INSTALL)],
            env={"PATH": str(bin_dir), "HOME": str(self.home),
                 "GOALCUP_RELEASE_BASE": "https://example.invalid/r"},
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("--https-only", log.read_text())
        self.assertIn("--secure-protocol=TLSv1_2", log.read_text())

    # --- rollback -----------------------------------------------------------------------------

    def old_install(self, prefix: Path) -> dict[str, bytes | None]:
        self.assertEqual(self.install(make_release(self.scratch()), "--prefix", str(prefix))
                         .returncode, 0)
        return self.tree(prefix)

    def newer(self, broken: str | None = None) -> Path:
        return make_release(self.scratch(), "9.8.8", broken)

    def assert_old_install(self, result: subprocess.CompletedProcess[str], prefix: Path,
                           before: dict[str, bytes | None]) -> None:
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.tree(prefix), before)
        self.assertEqual(self.versions(prefix), [f"{b} {VERSION}" for b in BINARIES])

    def test_a_binary_that_does_not_run_leaves_the_old_install_as_it_was(self) -> None:
        for binary in BINARIES:
            with self.subTest(binary=binary):
                prefix = self.scratch() / "prefix"
                before = self.old_install(prefix)
                result = self.install(self.newer(broken=binary), "--prefix", str(prefix))
                self.assert_old_install(result, prefix, before)

    def fault_path(self, tool: str, destination: Path, *, signal_after: bool = False) -> str:
        """Fail one filesystem operation, or TERM the installer just after it completes.

        All other operations use the real tool, including the rollback. This replaces only
        an otherwise difficult-to-reproduce filesystem failure, not the installer behavior.
        """
        fake = self.scratch()
        wrapper = fake / tool
        wrapper.write_text(
            f"#!{sys.executable}\n"
            "import os, pathlib, signal, subprocess, sys\n"
            f"real = {shutil.which(tool)!r}\n"
            f"destination = pathlib.Path({str(destination)!r})\n"
            f"marker = pathlib.Path({str(fake / 'triggered')!r})\n"
            "args = sys.argv[1:]\n"
            "match = pathlib.Path(args[-1]) == destination\n"
            # Staging can change, but the binary being copied and its prefix remain observable.
            "if pathlib.Path(sys.argv[0]).name == 'cp':\n"
            "    match = (pathlib.Path(args[-2]).name == destination.name\n"
            "             and destination.parent in pathlib.Path(args[-1]).parents)\n"
            "if match and not marker.exists():\n"
            "    marker.touch()\n"
            f"    if {signal_after!r}:\n"
            "        result = subprocess.run([real, *args])\n"
            "        if result.returncode == 0:\n"
            "            os.kill(os.getppid(), signal.SIGTERM)\n"
            "        sys.exit(result.returncode)\n"
            "    sys.exit(1)\n"
            "os.execv(real, [real, *args])\n"
        )
        wrapper.chmod(0o755)
        return f"{fake}{os.pathsep}{self.base_path}"

    def test_each_failed_copy_or_promotion_restores_the_complete_old_install(self) -> None:
        prefix = self.root / "prefix with spaces"
        before = self.old_install(prefix)
        newer = self.newer()
        for binary in BINARIES:
            destination = prefix / "bin" / binary
            for label, path in (("cp fails", self.fault_path("cp", destination)),
                                ("mv fails", self.fault_path("mv", destination)),
                                ("TERM after mv", self.fault_path("mv", destination,
                                                                  signal_after=True))):
                with self.subTest(binary=binary, fault=label):
                    result = self.install(newer, "--prefix", str(prefix), PATH=path)
                    self.assert_old_install(result, prefix, before)

    def test_a_live_run_does_not_block_the_install(self) -> None:
        # Each part pins its own binary, so the installer never asks the old goalcup anything.
        # `--force` is still accepted: 1.x told participants to pass it.
        for args in ((), ("--force",)):
            with self.subTest(args=args):
                prefix = self.scratch() / "prefix"
                self.old_install(prefix)
                log = self.fake_goalcup(prefix / "bin" / "goalcup",
                                        stdout='{"status":{"mode":"recording"}}\n')
                result = self.install(self.newer(), "--prefix", str(prefix), *args)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(self.versions(prefix), [f"{b} 9.8.8" for b in BINARIES])
                self.assertFalse(log.exists())


if __name__ == "__main__":
    unittest.main()

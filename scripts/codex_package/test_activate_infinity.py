import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from activate_infinity import activate, check_sandbox

from codex_package.layout import build_package_dir
from codex_package.targets import (
    PACKAGE_VARIANTS,
    TARGET_SPECS,
    PackageInputs,
    default_target,
)
from codex_package.version import read_workspace_version


@unittest.skipIf(os.name == "nt", "Unix symlinks")
class ActivationTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name).resolve()
        root = self.home / ".local/share/codex-infinity"
        self.current = root / "current"
        self.local = self.home / ".local/bin/codex-infinity"
        self.bun = self.home / ".bun/bin/codex-infinity"
        self.package = root / "releases/new"
        self.package.mkdir(parents=True)
        old = root / "releases/old"
        (old / "bin").mkdir(parents=True)
        self.current.symlink_to(old)
        for link in (self.local, self.bun):
            link.parent.mkdir(parents=True)
            link.symlink_to(old / "bin/codex")
        exe = self.home / "binary"
        version = read_workspace_version()
        exe.write_text(f"#!/bin/sh\necho codex-cli {version}\n")
        exe.chmod(0o755)
        spec = TARGET_SPECS[default_target()]
        build_package_dir(
            self.package,
            version,
            PACKAGE_VARIANTS["codex"],
            spec,
            PackageInputs(
                exe, exe, exe, exe, exe if spec.is_linux else None, None, None
            ),
        )

    def test_wrong_marker_leaves_current_unchanged(self):
        before = self.current.resolve()
        with self.assertRaisesRegex(RuntimeError, "expected marker"):
            activate(self.package, self.home, require_sandbox=True)
        self.assertEqual(self.current.resolve(), before)

    def test_loopback_failure_does_not_echo_arbitrary_output(self):
        probe = self.home / "probe"
        probe.write_text(
            "#!/bin/sh\necho 'bwrap: loopback: Failed RTM_NEWADDR: private' >&2\nexit 1\n"
        )
        probe.chmod(0o755)
        with self.assertRaisesRegex(RuntimeError, "RTM_NEWADDR") as failure:
            check_sandbox(probe)
        self.assertNotIn("private", str(failure.exception))

    def test_probe_runs_command_with_isolated_home(self):
        probe = self.home / "probe"
        probe.write_text(
            '#!/bin/sh\ntest "$CODEX_HOME" = "$PWD" || exit 1\nshift 2\nexec "$@"\n'
        )
        probe.chmod(0o755)
        check_sandbox(probe)

    def test_all_managed_launchers_follow_current(self):
        for _ in range(2):
            activate(self.package, self.home)
            self.assertEqual(self.current.resolve(), self.package)
            for link in (self.local, self.bun):
                self.assertEqual(link.resolve(), self.package / "bin/codex")

    def test_linux_accepts_native_gnu_package(self):
        path = self.package / "codex-package.json"
        data = json.loads(path.read_text())
        data["target"] = "x86_64-unknown-linux-gnu"
        path.write_text(json.dumps(data))
        helper = self.package / "codex-resources/bwrap"
        helper.touch()
        helper.chmod(0o755)
        with patch(
            "activate_infinity.default_target", return_value="x86_64-unknown-linux-musl"
        ):
            activate(self.package, self.home)
        self.assertEqual(self.current.resolve(), self.package)

    def test_missing_host_never_activated(self):
        (self.package / "bin/codex-code-mode-host").unlink()
        with self.assertRaises(RuntimeError):
            activate(self.package, self.home)
        self.assertEqual(self.current.resolve().name, "old")

    def test_wrong_version_never_activated(self):
        path = self.package / "codex-package.json"
        data = json.loads(path.read_text())
        data["version"] = "0.159.3-infinity.1"
        path.write_text(json.dumps(data))
        with self.assertRaises(RuntimeError):
            activate(self.package, self.home)
        self.assertEqual(self.current.resolve().name, "old")

    def test_rollback_on_post_activation_failure(self):
        before = [os.readlink(p) for p in (self.current, self.local, self.bun)]
        with (
            patch(
                "activate_infinity.check_version", side_effect=[None, RuntimeError()]
            ),
            self.assertRaises(RuntimeError),
        ):
            activate(self.package, self.home)
        self.assertEqual(
            [os.readlink(p) for p in (self.current, self.local, self.bun)], before
        )

    def test_preserve_unmanaged_executable(self):
        self.local.unlink()
        self.local.write_text("owned")
        with self.assertRaises(RuntimeError):
            activate(self.package, self.home)
        self.assertEqual(self.local.read_text(), "owned")
        self.assertEqual(self.current.resolve().name, "old")

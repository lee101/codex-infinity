"""Activate a trusted, assembled Codex Infinity package on Linux or macOS."""

import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path

os.environ.setdefault("CODEX_REPO_ROOT", str(Path(__file__).resolve().parents[1]))

from codex_package.layout import validate_package_dir
from codex_package.targets import PACKAGE_VARIANTS, TARGET_SPECS, default_target
from codex_package.version import read_workspace_version


def check_version(binary: Path, version: str) -> None:
    actual = subprocess.check_output(
        [binary, "--version"], text=True, timeout=15
    ).strip()
    if actual != f"codex-cli {version}":
        raise RuntimeError(
            f"{binary} reported {actual!r}, expected codex-cli {version}"
        )


def replace_link(link: Path, target: Path) -> None:
    with tempfile.TemporaryDirectory(dir=link.parent) as tmp:
        staged = Path(tmp) / "link"
        staged.symlink_to(target)
        staged.replace(link)


def check_sandbox(binary: Path) -> None:
    marker = "infinity-sandbox-ready"
    with tempfile.TemporaryDirectory() as tmp:
        result = subprocess.run(
            [binary, "sandbox", "--", "/bin/echo", marker],
            cwd=tmp,
            env={**os.environ, "CODEX_HOME": str(Path(tmp).resolve())},
            capture_output=True,
            timeout=20,
        )
    if result.returncode or result.stdout.strip() != marker.encode():
        reason = "sandbox command did not return the expected marker"
        if b"bwrap: loopback: Failed RTM_NEWADDR" in result.stderr:
            reason = "bubblewrap could not configure sandbox loopback (RTM_NEWADDR)"
        raise RuntimeError(f"Sandbox preflight failed: {reason}")


def activate(package: Path, home: Path, *, require_sandbox: bool = False) -> None:
    root = home / ".local/share/codex-infinity"
    releases = (root / "releases").resolve()
    package = package.resolve(strict=True)
    if package.parent != releases:
        raise RuntimeError(f"Place the assembled package directly under {releases}")
    metadata = json.loads((package / "codex-package.json").read_text())
    spec = TARGET_SPECS[default_target()]
    if (
        spec.is_linux
        and metadata.get("target") == spec.target.removesuffix("musl") + "gnu"
    ):
        spec = TARGET_SPECS[metadata["target"]]
    if spec.is_windows:
        raise RuntimeError("Activation requires Unix symlinks")
    validate_package_dir(package, PACKAGE_VARIANTS["codex"], spec)
    version = read_workspace_version()
    if "-infinity." not in version or metadata["version"] != version:
        raise RuntimeError(f"Expected an Infinity package matching {version}")
    check_version(package / "bin/codex", version)
    if require_sandbox:
        check_sandbox(package / "bin/codex")

    current = root / "current"
    local = home / ".local/bin/codex-infinity"
    local.parent.mkdir(exist_ok=True, parents=True)
    links = {current: package, local: current / "bin/codex"}
    bun = home / ".bun/bin/codex-infinity"
    if bun.is_symlink() and releases in bun.resolve().parents:
        links[bun] = current / "bin/codex"

    previous = {}
    for link in links:
        if link.is_symlink():
            if releases not in link.resolve().parents:
                raise RuntimeError(f"Unmanaged link at {link}")
            previous[link] = Path(os.readlink(link))
        elif link.exists():
            raise RuntimeError(f"Refusing to replace {link}")

    changed = []
    try:
        for link, target in links.items():
            if previous.get(link) != target:
                replace_link(link, target)
                changed.append(link)
        for link in links:
            if link != current:
                check_version(link, version)
    except BaseException:
        for link in reversed(changed):
            if link in previous:
                replace_link(link, previous[link])
            else:
                link.unlink()
        raise
    print(f"Activated {version} from {package}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument(
        "--require-sandbox",
        action="store_true",
        help="Require a working sandbox before switching launchers",
    )
    args = parser.parse_args()
    activate(args.package, Path.home(), require_sandbox=args.require_sandbox)

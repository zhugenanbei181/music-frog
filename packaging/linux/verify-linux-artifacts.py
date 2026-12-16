#!/usr/bin/env python3
"""Verify that a built Linux artifact carries the registered product identity.

The product identity registry (`product-identity.properties`) is the single
source for the package id, the binary name, the display name, the icon and
the desktop entry. This verifier reads the *built artifact* and compares it
against that registry, so a packaging script that drifts from the registry
fails here instead of shipping an artifact with the wrong identity.

The same checks run against three shapes of the artifact:

  * a Debian package (`.deb`),
  * an extracted AppImage (the squashfs payload of an `.AppImage`),
  * an installed tree on disk (the staged install of the install smoke).

On top of the identity checks, `--require-elf-abi` audits the *binary* payload,
which the release rules make a hard gate (`docs/UPSTREAM.md` "Zig 的边界",
`TESTING.md` cross-target checks): the architecture recorded in every packaged
ELF must match the target, and the highest `GLIBC_*` version the loader must
supply must not exceed the floor declared by the Debian control file
(`Depends: libc6 (>= X)`). That control file is the only source of the number,
so the audit reads it back instead of keeping a second copy. A statically
linked ELF (the bundled kernel) demands no glibc version and is recorded as
static rather than counted as a passing symbol check.

The read-only `--binary` preflight applies the same architecture and glibc
floor before either low-level packager stages the application. It does not
execute the candidate or resolve host-provided shared libraries.

Usage:
    python3 packaging/linux/verify-linux-artifacts.py --arch x86_64 \\
        --binary target/x86_64-unknown-linux-gnu/release/infiltrator-nsh
    python3 packaging/linux/verify-linux-artifacts.py --product nsh --arch x86_64 \\
        --deb dist/infiltrator_0.1.0_amd64.deb --appimage dist/Infiltrator-Linux-x86_64.AppImage
    python3 packaging/linux/verify-linux-artifacts.py --product nsh \\
        --installed-root target/.../staged-root
    python3 packaging/linux/verify-linux-artifacts.py --self-test

Exit codes: 0 every check passed, 1 an identity mismatch was found, 2 the
arguments or the artifact could not be read.
"""

from __future__ import annotations

import argparse
import contextlib
import enum
import json
import os
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
from collections.abc import Iterator
from dataclasses import dataclass, field
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from product_identity import read_properties  # noqa: E402  (the registry reader lives in scripts/)

DEB_ARCHITECTURES = {"x86_64": "amd64", "amd64": "amd64", "aarch64": "arm64", "arm64": "arm64"}

# The `e_machine` values the Linux release matrix ships for. The architecture is
# read out of the ELF header instead of readelf's machine label, which is
# localized and would make the check depend on the operator's locale.
EM_X86_64 = 0x3E
EM_AARCH64 = 0xB7
ELF_MACHINES = {"x86_64": EM_X86_64, "amd64": EM_X86_64, "aarch64": EM_AARCH64, "arm64": EM_AARCH64}

DEB_CONTROL_FILE = Path("packaging/linux/deb/debian/control")
GLIBC_DEPENDS_PATTERN = re.compile(r"libc6\s*\(\s*>=\s*(\d+(?:\.\d+)*)\s*\)")
GLIBC_SYMBOL_PATTERN = re.compile(r"\bGLIBC_(\d+(?:\.\d+)*)\b")
VERSION_NEEDS_HEADING = "Version needs section"
PROGRAM_INTERPRETER_TEXT = "program interpreter"


class ElfLinkage(enum.Enum):
    """How one packaged ELF obtains libc: the only three shapes that occur.

    A typed stage rather than a pair of flags: an ELF is self-contained, bound
    to versioned glibc symbols, or bound through an interpreter that carries no
    versioned glibc need. The third shape is real (a PIE with an interpreter
    but no `.gnu.version_r`) and proves nothing about the floor, so it gets its
    own name instead of being folded into a pass.
    """

    STATIC = "static"
    DYNAMIC_VERSIONED = "dynamic-versioned"
    DYNAMIC_UNVERSIONED = "dynamic-unversioned"


@dataclass(frozen=True)
class ElfAbi:
    """The architecture and glibc demand of one packaged ELF."""

    relative: str
    machine: int
    linkage: ElfLinkage
    glibc: tuple[int, ...] | None

    def describe(self) -> str:
        if self.linkage is ElfLinkage.STATIC:
            return f"{self.relative}: statically linked, no glibc version demanded"
        if self.glibc is None:
            return f"{self.relative}: dynamic without versioned glibc symbols"
        return f"{self.relative}: demands GLIBC_{format_version(self.glibc)}"


def parse_version(text: str) -> tuple[int, ...]:
    """Read `2.17` or `2.2.5` as a comparable tuple of numbers."""
    parts = text.strip().split(".")
    if not parts or any(not part.isdigit() for part in parts):
        raise ValueError(f"not a version number: {text!r}")
    return tuple(int(part) for part in parts)


def format_version(version: tuple[int, ...]) -> str:
    return ".".join(str(part) for part in version)


def pad_version(version: tuple[int, ...], width: int) -> tuple[int, ...]:
    """Extend a dotted version with zeros so different widths compare fairly."""
    return tuple(list(version) + [0] * (width - len(version)))


def compare_versions(left: tuple[int, ...], right: tuple[int, ...]) -> int:
    """Compare two dotted versions; a missing tail component counts as zero."""
    width = max(len(left), len(right))
    padded_left, padded_right = pad_version(left, width), pad_version(right, width)
    if padded_left == padded_right:
        return 0
    return -1 if padded_left < padded_right else 1


def highest_version(versions: list[tuple[int, ...]]) -> tuple[int, ...]:
    width = max(len(version) for version in versions)
    return max(versions, key=lambda version: pad_version(version, width))


def max_glibc_version(readelf_output: str) -> tuple[int, ...] | None:
    """The highest `GLIBC_*` an ELF requires, read from its needs section only.

    `readelf --version-info` prints more than one version table: the version
    *symbols* section lists entries per symbol, the version *definitions*
    section says what an ELF provides. Only the *needs* section states what the
    dynamic loader must supply, so the scan is confined to that region instead
    of grepping the whole output.
    """
    start = readelf_output.find(VERSION_NEEDS_HEADING)
    if start < 0:
        return None
    region = readelf_output[start:]
    following = region.find("section ", len(VERSION_NEEDS_HEADING))
    if following > 0:
        region = region[:following]
    versions = [parse_version(found) for found in GLIBC_SYMBOL_PATTERN.findall(region)]
    return highest_version(versions) if versions else None


def elf_machine(path: Path) -> int | None:
    """The `e_machine` field of an ELF header, or None when the file is not an ELF."""
    try:
        with path.open("rb") as handle:
            head = handle.read(20)
    except OSError:
        return None
    if len(head) < 20 or head[:4] != b"\x7fELF" or head[4] != 2:
        return None
    endian = "<" if head[5] == 1 else ">"
    return struct.unpack_from(endian + "H", head, 18)[0]


def inspect_elf(path: Path, root: Path) -> ElfAbi:
    """Read one payload file's architecture and its glibc requirement."""
    machine = elf_machine(path)
    if machine is None:
        raise ValueError(f"{path}: not a 64-bit ELF file")
    result = subprocess.run(
        ["readelf", "-W", "-l", "--version-info", str(path)],
        capture_output=True,
        text=True,
        check=False,
        env={**os.environ, "LC_ALL": "C", "LANG": "C"},
    )
    if result.returncode != 0:
        failure = result.stderr.strip() or result.stdout.strip()
        raise ValueError(f"{path}: readelf failed: {failure}")
    output = result.stdout
    glibc = max_glibc_version(output)
    if glibc is not None:
        linkage = ElfLinkage.DYNAMIC_VERSIONED
    elif PROGRAM_INTERPRETER_TEXT in output:
        linkage = ElfLinkage.DYNAMIC_UNVERSIONED
    else:
        linkage = ElfLinkage.STATIC
    return ElfAbi(relative=path.relative_to(root).as_posix(), machine=machine,
                  linkage=linkage, glibc=glibc)


def payload_elfs(root: Path) -> list[Path]:
    """Every ELF file inside an extracted payload, in a stable order."""
    found: list[Path] = []
    for directory, directories, names in os.walk(root):
        directories.sort()
        for name in sorted(names):
            path = Path(directory) / name
            if not path.is_symlink() and elf_machine(path) is not None:
                found.append(path)
    return found


def declared_glibc_floor(repo_root: Path = REPO_ROOT) -> tuple[int, ...]:
    """The glibc floor the Debian control template declares: its only source."""
    path = repo_root / DEB_CONTROL_FILE
    match = GLIBC_DEPENDS_PATTERN.search(path.read_text(encoding="utf-8"))
    if match is None:
        raise ValueError(f"{path}: declares no 'libc6 (>= X)' dependency to audit against")
    return parse_version(match.group(1))


def elf_policy(
    verdict: Verdict, artifact: str, architecture: str
) -> tuple[int, tuple[int, ...]] | None:
    """Resolve the same prerequisites for a candidate and a packed payload."""
    machine = ELF_MACHINES.get(architecture)
    if machine is None:
        verdict.add(artifact, "elf.architecture", False,
                    f"the architecture {architecture!r} has no registered ELF machine")
        return None
    if shutil.which("readelf") is None:
        verdict.add(artifact, "elf.readelf", False,
                    "readelf is not installed: the glibc floor cannot be audited")
        return None
    try:
        return machine, declared_glibc_floor()
    except (OSError, ValueError) as error:
        verdict.add(artifact, "elf.floor_source", False, str(error))
        return None


def verify_binary(verdict: Verdict, path: Path, architecture: str) -> None:
    """Reject a bad candidate before any package files are created."""
    artifact = str(path)
    policy = elf_policy(verdict, artifact, architecture)
    if policy is None:
        return
    if not path.is_file():
        verdict.add(artifact, "elf.binary", False, "candidate is not a regular file")
        return
    try:
        inspected = inspect_elf(path, path.parent)
    except ValueError as error:
        verdict.add(artifact, "elf.binary", False, str(error))
        return
    verdict.add(artifact, "elf.binary", True, inspected.describe())
    check_elf_requirements(verdict, artifact, [inspected], architecture, *policy)


def check_elf_abi(
    verdict: Verdict,
    artifact: str,
    root: Path,
    layout: Layout,
    architecture: str,
) -> None:
    """Audit the packaged ELFs: one architecture, one glibc symbol floor."""
    policy = elf_policy(verdict, artifact, architecture)
    if policy is None:
        return

    inspected: list[ElfAbi] = []
    failures: list[str] = []
    for path in payload_elfs(root):
        try:
            inspected.append(inspect_elf(path, root))
        except ValueError as error:
            failures.append(str(error))
    verdict.add(artifact, "elf.inventory", bool(inspected) and not failures,
                f"audited {len(inspected)} ELF payload file(s)"
                + (f"; unreadable: {'; '.join(failures)}" if failures else ""))

    by_relative = {entry.relative: entry for entry in inspected}
    for role, relative in (("binary", layout.binary), ("core", layout.core)):
        entry = by_relative.get(relative)
        verdict.add(artifact, f"elf.{role}", entry is not None,
                    entry.describe() if entry is not None
                    else f"{relative} is not an ELF inside the payload")

    check_elf_requirements(verdict, artifact, inspected, architecture, *policy)


def check_elf_requirements(
    verdict: Verdict,
    artifact: str,
    inspected: list[ElfAbi],
    architecture: str,
    expected_machine: int,
    floor: tuple[int, ...],
) -> None:
    """Decide the architecture and versioned needs from inspected metadata."""
    mismatched = [entry for entry in inspected if entry.machine != expected_machine]
    verdict.add(artifact, "elf.architecture", not mismatched,
                "wrong architecture: " + ", ".join(
                    f"{entry.relative}=0x{entry.machine:x}" for entry in mismatched)
                if mismatched else
                f"every audited ELF is e_machine 0x{expected_machine:x} ({architecture})")

    unversioned = [entry for entry in inspected
                   if entry.linkage is ElfLinkage.DYNAMIC_UNVERSIONED]
    versioned_count = sum(1 for entry in inspected if entry.glibc is not None)
    static_count = sum(1 for entry in inspected if entry.linkage is ElfLinkage.STATIC)
    verdict.add(artifact, "elf.glibc_symbols", not unversioned,
                "no versioned glibc need found for: "
                + ", ".join(entry.relative for entry in unversioned)
                if unversioned else
                f"the floor was audited against {versioned_count} versioned ELF(s), "
                f"{static_count} statically linked")

    demanding = [entry for entry in inspected
                 if entry.glibc is not None and compare_versions(entry.glibc, floor) > 0]
    demands = [entry.glibc for entry in inspected if entry.glibc is not None]
    if not demands:
        verdict.add(artifact, "elf.glibc_floor", False,
                    f"no audited ELF carries a versioned glibc need to compare with "
                    f"GLIBC_{format_version(floor)}")
        return
    worst = highest_version(demands)
    verdict.add(artifact, "elf.glibc_floor", not demanding,
                (f"GLIBC_{format_version(worst)} exceeds the declared floor "
                 f"GLIBC_{format_version(floor)}: "
                 + ", ".join(entry.relative for entry in demanding))
                if demanding else
                f"max GLIBC_{format_version(worst)} within the declared floor "
                f"GLIBC_{format_version(floor)}")


@dataclass(frozen=True)
class Layout:
    """Where a packaging layout keeps the product files, relative to its root."""

    binary: str
    desktop: str
    icon: str
    core: str
    launcher: str | None = None


@dataclass
class Finding:
    """One identity check and its verdict."""

    artifact: str
    check: str
    ok: bool
    detail: str = ""

    def as_dict(self) -> dict[str, object]:
        return {"artifact": self.artifact, "check": self.check, "ok": self.ok, "detail": self.detail}


@dataclass
class Verdict:
    """The collected findings of one verification run."""

    findings: list[Finding] = field(default_factory=list)

    def add(self, artifact: str, check: str, ok: bool, detail: str = "") -> None:
        self.findings.append(Finding(artifact=artifact, check=check, ok=ok, detail=detail))

    @property
    def ok(self) -> bool:
        return all(finding.ok for finding in self.findings)

    def as_dict(self) -> dict[str, object]:
        return {
            "ok": self.ok,
            "checks": [finding.as_dict() for finding in self.findings],
        }


def identity_for(product: str) -> dict[str, str]:
    """Read the registered identity of one desktop product."""
    values = read_properties()
    prefix = f"desktop.{product}"
    required = (
        "binary_name",
        "linux_package_id",
        "display_name",
        "icon_png",
        "linux_desktop_file",
        "release_artifact_prefix",
    )
    for key in required:
        if f"{prefix}.{key}" not in values:
            raise ValueError(f"the identity registry has no {prefix}.{key}")
    return values


def desktop_layout(values: dict[str, str], product: str) -> Layout:
    """The file layout a Debian package installs."""
    binary = values[f"desktop.{product}.binary_name"]
    package = values[f"desktop.{product}.linux_package_id"]
    return Layout(
        binary=f"usr/bin/{binary}",
        desktop=f"usr/share/applications/{package}.desktop",
        icon=f"usr/share/icons/hicolor/512x512/apps/{package}.png",
        core=f"usr/libexec/musicfrog/{binary}/mihomo",
    )


def appimage_layout(values: dict[str, str], product: str) -> Layout:
    """The file layout an AppImage carries."""
    binary = values[f"desktop.{product}.binary_name"]
    package = values[f"desktop.{product}.linux_package_id"]
    return Layout(
        binary=f"usr/bin/{binary}",
        desktop=f"usr/share/applications/{package}.desktop",
        icon=f"usr/share/icons/hicolor/512x512/apps/{package}.png",
        core="usr/bin/mihomo",
        launcher="AppRun",
    )


def directory_tree(root: Path) -> dict[str, tuple[bytes | None, int]]:
    """Read a directory tree into `path -> (content, mode)` pairs."""
    tree: dict[str, tuple[bytes | None, int]] = {}
    for path in sorted(root.rglob("*")):
        relative = path.relative_to(root).as_posix()
        mode = path.lstat().st_mode
        if path.is_symlink():
            tree[relative] = (None, stat.S_IFLNK | 0o777)
        elif path.is_dir():
            tree[relative] = (None, stat.S_IFDIR | 0o755)
        else:
            tree[relative] = (path.read_bytes(), stat.S_IMODE(mode))
    return tree


@contextlib.contextmanager
def extracted_deb(package: Path) -> Iterator[tuple[Path, dict[str, str]]]:
    """Extract a Debian package to a temporary tree that lives through the `with`."""
    sys.path.insert(0, str(REPO_ROOT / "packaging/linux/deb"))
    from deb_archive import extract_data  # noqa: PLC0415  (the writer lives with the builder)

    with tempfile.TemporaryDirectory(prefix="infiltrator-deb-verify-") as temporary:
        destination = Path(temporary)
        package_info = extract_data(package, destination)
        yield destination, package_info.control


@contextlib.contextmanager
def extracted_appimage(appimage: Path) -> Iterator[Path]:
    """Extract an AppImage to a temporary tree that lives through the `with`."""
    # The extraction runs in its own working directory, so the artifact path
    # must be absolute.
    artifact = appimage.resolve()
    with tempfile.TemporaryDirectory(prefix="infiltrator-appimage-verify-") as temporary:
        workspace = Path(temporary)
        result = subprocess.run(
            [str(artifact), "--appimage-extract"],
            cwd=workspace,
            capture_output=True,
            text=True,
            check=False,
            env={**os.environ, "APPIMAGE_EXTRACT_AND_RUN": "1"},
        )
        root = workspace / "squashfs-root"
        if result.returncode != 0 or not root.is_dir():
            raise ValueError(
                f"{appimage}: the AppImage payload cannot be extracted: "
                f"{result.stderr.strip() or result.stdout.strip()}"
            )
        yield root


def _parse_desktop(text: str) -> dict[str, str]:
    fields: dict[str, str] = {}
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("#") or stripped.startswith("["):
            continue
        key, separator, value = stripped.partition("=")
        if separator:
            fields[key.strip()] = value.strip()
    return fields


def check_tree(
    verdict: Verdict,
    artifact: str,
    tree: dict[str, tuple[bytes | None, int]],
    layout: Layout,
    values: dict[str, str],
    product: str,
    control: dict[str, str] | None = None,
    version: str | None = None,
) -> None:
    """Compare an installed tree against the registered product identity."""
    binary = values[f"desktop.{product}.binary_name"]
    package = values[f"desktop.{product}.linux_package_id"]
    display_name = values[f"desktop.{product}.display_name"]

    if control is not None:
        verdict.add(artifact, "control.package", control.get("Package") == package,
                    f"expected {package!r}, found {control.get('Package')!r}")
        expected_version = version or values["version.name"]
        verdict.add(artifact, "control.version", control.get("Version") == expected_version,
                    f"expected {expected_version!r}, found {control.get('Version')!r}")

    entry = tree.get(layout.binary)
    verdict.add(artifact, "binary.present", entry is not None, layout.binary)
    if entry is not None:
        verdict.add(artifact, "binary.executable", bool(entry[1] & 0o111), oct(entry[1]))

    entry = tree.get(layout.core)
    verdict.add(artifact, "core.present", entry is not None, layout.core)
    if entry is not None:
        verdict.add(artifact, "core.executable", bool(entry[1] & 0o111), oct(entry[1]))

    entry = tree.get(layout.desktop)
    verdict.add(artifact, "desktop.present", entry is not None, layout.desktop)
    if entry is not None and entry[0] is not None:
        fields = _parse_desktop(entry[0].decode("utf-8", "replace"))
        verdict.add(artifact, "desktop.name", fields.get("Name") == display_name,
                    f"expected {display_name!r}, found {fields.get('Name')!r}")
        verdict.add(artifact, "desktop.exec", fields.get("Exec", "").split()[0:1] == [binary],
                    f"expected {binary!r}, found {fields.get('Exec')!r}")
        verdict.add(artifact, "desktop.icon", fields.get("Icon") == package,
                    f"expected {package!r}, found {fields.get('Icon')!r}")

    entry = tree.get(layout.icon)
    verdict.add(artifact, "icon.present", entry is not None, layout.icon)
    if entry is not None and entry[0] is not None:
        expected = (REPO_ROOT / values[f"desktop.{product}.icon_png"]).read_bytes()
        verdict.add(artifact, "icon.matches_registry", entry[0] == expected,
                    f"expected the registered icon {values[f'desktop.{product}.icon_png']}")

    if layout.launcher is not None:
        entry = tree.get(layout.launcher)
        verdict.add(artifact, "launcher.present", entry is not None, layout.launcher)
        if entry is not None:
            verdict.add(artifact, "launcher.executable", bool(entry[1] & 0o111), oct(entry[1]))
            if entry[0] is not None:
                launcher = entry[0].decode("utf-8", "replace")
                verdict.add(artifact, "launcher.executes_binary", f"usr/bin/{binary}" in launcher,
                            f"the launcher must exec usr/bin/{binary}")


def verify_deb(
    verdict: Verdict,
    package: Path,
    values: dict[str, str],
    product: str,
    architecture: str,
    version: str | None = None,
    require_elf_abi: bool = False,
) -> None:
    """Verify a Debian package against the registered product identity."""
    expected_architecture = DEB_ARCHITECTURES.get(architecture, architecture)
    layout = desktop_layout(values, product)
    with extracted_deb(package) as (root, control):
        tree = directory_tree(root)
        verdict.add(str(package), "control.architecture",
                    control.get("Architecture") == expected_architecture,
                    f"expected {expected_architecture!r}, found {control.get('Architecture')!r}")
        check_tree(verdict, str(package), tree, layout, values, product, control, version)
        if require_elf_abi:
            check_elf_abi(verdict, str(package), root, layout, architecture)


def verify_appimage(
    verdict: Verdict,
    appimage: Path,
    values: dict[str, str],
    product: str,
    architecture: str = "x86_64",
    require_elf_abi: bool = False,
) -> None:
    """Verify an AppImage against the registered product identity."""
    layout = appimage_layout(values, product)
    with extracted_appimage(appimage) as root:
        tree = directory_tree(root)
        check_tree(verdict, str(appimage), tree, layout, values, product)
        if require_elf_abi:
            check_elf_abi(verdict, str(appimage), root, layout, architecture)


def selected_tree(root: Path, relatives: list[str]) -> dict[str, tuple[bytes | None, int]]:
    """Read exactly the listed paths of a tree, without walking it.

    A system install has the filesystem root as its root; walking it would
    read the whole machine, so only the paths the layout names are read.
    """
    tree: dict[str, tuple[bytes | None, int]] = {}
    for relative in relatives:
        path = root / relative
        if not path.exists() and not path.is_symlink():
            continue
        mode = path.lstat().st_mode
        if path.is_symlink():
            tree[relative] = (None, stat.S_IFLNK | 0o777)
        elif path.is_dir():
            tree[relative] = (None, stat.S_IFDIR | 0o755)
        else:
            tree[relative] = (path.read_bytes(), stat.S_IMODE(mode))
    return tree


def layout_paths(layout: Layout) -> list[str]:
    """The paths one layout names."""
    paths = [layout.binary, layout.desktop, layout.icon, layout.core]
    if layout.launcher is not None:
        paths.append(layout.launcher)
    return paths


def verify_installed_root(
    verdict: Verdict,
    root: Path,
    values: dict[str, str],
    product: str,
    layout_name: str = "deb",
    architecture: str = "x86_64",
    require_elf_abi: bool = False,
) -> None:
    """Verify an installed tree against the registered product identity."""
    layout = appimage_layout(values, product) if layout_name == "appimage" \
        else desktop_layout(values, product)
    tree = selected_tree(root, layout_paths(layout))
    check_tree(verdict, str(root), tree, layout, values, product)
    if require_elf_abi:
        check_elf_abi(verdict, str(root), root, layout, architecture)


def self_test() -> int:
    """Exercise the parsing rules the ABI gate rests on, including negative cases."""
    failures: list[str] = []

    def check(label: str, ok: bool) -> None:
        if not ok:
            failures.append(label)

    check("parse_version(2.17)", parse_version("2.17") == (2, 17))
    check("parse_version(2.2.5)", parse_version("2.2.5") == (2, 2, 5))
    check("reject a non-version", _raises(ValueError, parse_version, "two.point.seventeen"))
    check("2.2.5 is below 2.17", compare_versions((2, 2, 5), (2, 17)) < 0)
    check("2.4 equals 2.4.0", compare_versions((2, 4), (2, 4, 0)) == 0)
    check("2.18 exceeds 2.17", compare_versions((2, 18), (2, 17)) > 0)
    check("highest_version pads tail", highest_version([(2, 4), (2, 4, 1)]) == (2, 4, 1))

    readelf = """
Version symbols section '.gnu.version' contains 3 entries:
  000:   7 (GLIBC_9.9)
Version needs section '.gnu.version_r' contains 2 entries:
  000000: Version: 1  File: libc.so.6  Cnt: 2
  0x0010:   Name: GLIBC_2.2.5  Flags: none  Version: 2
  0x0020:   Name: GLIBC_2.17  Flags: none  Version: 3
"""
    check("only the needs section is scanned", max_glibc_version(readelf) == (2, 17))
    check("a static ELF has no needs section",
          max_glibc_version("No version information found in this file.\n") is None)
    check("a needs section without a GLIBC symbol",
          max_glibc_version("Version needs section '.gnu.version_r' contains 0 entries:\n") is None)

    head = bytearray(b"\x7fELF" + bytes(16))
    head[4] = 2
    head[5] = 1
    struct.pack_into("<H", head, 18, EM_X86_64)
    with tempfile.TemporaryDirectory() as directory:
        elf = Path(directory) / "sample"
        elf.write_bytes(head)
        check("read e_machine from ELF header", elf_machine(elf) == EM_X86_64)
        struct.pack_into("<H", head, 18, EM_AARCH64)
        elf.write_bytes(head)
        check("read aarch64 e_machine", elf_machine(elf) == EM_AARCH64)
        elf.write_text("#!/bin/sh\n", encoding="utf-8")
        check("a shell script is not an ELF", elf_machine(elf) is None)

        repo_fixture = Path(directory)
        (repo_fixture / "packaging/linux/deb/debian").mkdir(parents=True)
        control = repo_fixture / DEB_CONTROL_FILE
        control.write_text("Depends: libc6 (>= 2.17), libwayland-client0\n", encoding="utf-8")
        check("read the floor from the control file", declared_glibc_floor(repo_fixture) == (2, 17))
        control.write_text("Depends: libwayland-client0\n", encoding="utf-8")
        check("a control file without libc6 is rejected",
              _raises(ValueError, declared_glibc_floor, repo_fixture))

    check("the shipped control file declares a floor", declared_glibc_floor() == (2, 17))

    if failures:
        for label in failures:
            print(f"linux-artifact-verify self-test: FAIL {label}")
        return 1
    print("linux-artifact-verify self-test: OK (ELF ABI parsing and floor rules hold)")
    return 0


def _raises(expected: type[Exception], function: object, *arguments: object) -> bool:
    """Whether calling `function` with `arguments` raises `expected`."""
    try:
        function(*arguments)  # type: ignore[operator]
    except expected:
        return True
    except Exception:
        return False
    return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--product", help="the registered desktop product")
    parser.add_argument("--arch", default="x86_64", help="the target architecture")
    parser.add_argument("--binary", type=Path,
                        help="audit one candidate ELF before packaging, without executing it")
    parser.add_argument("--deb", type=Path, help="the Debian package to verify")
    parser.add_argument("--appimage", type=Path, help="the AppImage to verify")
    parser.add_argument("--installed-root", type=Path, help="an installed tree to verify")
    parser.add_argument("--layout", choices=("deb", "appimage"), default="deb",
                        help="the file layout of the installed tree")
    parser.add_argument("--version", help="the expected package version (default: the registry version)")
    parser.add_argument("--require-elf-abi", action="store_true",
                        help="audit packaged ELF architecture and the glibc symbol floor")
    parser.add_argument("--self-test", action="store_true",
                        help="exercise the parsing rules behind the ELF audit")
    parser.add_argument("--json", type=Path, help="write the verdict as JSON")
    arguments = parser.parse_args()

    if arguments.self_test:
        return self_test()
    verifying_product = any((arguments.deb, arguments.appimage, arguments.installed_root))
    if not arguments.binary and not verifying_product:
        parser.error("select --binary, --deb, --appimage, or --installed-root")
    if verifying_product and not arguments.product:
        parser.error("--product is required when verifying a packaged product")

    verdict = Verdict()
    try:
        values = identity_for(arguments.product) if verifying_product else {}
        if arguments.binary is not None:
            verify_binary(verdict, arguments.binary, arguments.arch)
        if arguments.deb is not None:
            verify_deb(verdict, arguments.deb, values, arguments.product, arguments.arch,
                       arguments.version, arguments.require_elf_abi)
        if arguments.appimage is not None:
            verify_appimage(verdict, arguments.appimage, values, arguments.product,
                            arguments.arch, arguments.require_elf_abi)
        if arguments.installed_root is not None:
            verify_installed_root(verdict, arguments.installed_root, values, arguments.product,
                                  arguments.layout, arguments.arch, arguments.require_elf_abi)
    except (OSError, ValueError, KeyError) as error:
        print(f"linux-artifact-verify: {error}", file=sys.stderr)
        return 2

    if arguments.json is not None:
        arguments.json.parent.mkdir(parents=True, exist_ok=True)
        arguments.json.write_text(json.dumps(verdict.as_dict(), ensure_ascii=False, indent=2),
                                  encoding="utf-8")
    for finding in verdict.findings:
        marker = "ok  " if finding.ok else "FAIL"
        print(f"[{marker}] {finding.artifact} :: {finding.check} :: {finding.detail}")
    if not verdict.ok:
        failed = [finding for finding in verdict.findings if not finding.ok]
        print(f"linux-artifact-verify: FAIL ({len(failed)} check failures)", file=sys.stderr)
        return 1
    print(f"linux-artifact-verify: OK ({len(verdict.findings)} checks)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

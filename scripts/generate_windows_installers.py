#!/usr/bin/env python3
"""Generate all NSIS surfaces, or check their identity and release filenames."""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import sys

from product_identity import product_ids, read_properties, render_template

ROOT = Path(__file__).resolve().parents[1]
NSIS = Path("packaging/windows/nsis")
UNIQUE = ("windows_install_dir", "windows_registry_id", "windows_installer_prefix",
          "binary_name", "display_name", "url_scheme", "windows_nsis_script")


def installers(root: Path) -> dict[str, tuple[Path, str, str]]:
    registry = read_properties(root / "product-identity.properties")
    template = (root / NSIS / "installer.nsi.in").read_text(encoding="utf-8")
    outputs = {}
    seen = set()
    for product in product_ids(registry, "desktop"):
        prefix = f"desktop.{product}."
        fields = {k.removeprefix(prefix): v for k, v in registry.items() if k.startswith(prefix)}
        for field in UNIQUE:
            pair = field, fields[field].casefold()
            if pair in seen:
                raise ValueError(f"{prefix}{field} collides with another installer")
            seen.add(pair)
        relative = Path(fields["windows_nsis_script"])
        if relative.parent != NSIS or relative.suffix != ".nsi":
            raise ValueError(f"{prefix}windows_nsis_script must be an NSIS source in {NSIS}")
        path = root / relative
        if path.is_symlink() or path.resolve().parent != root.resolve() / NSIS:
            raise ValueError(f"unexpected installer destination: {path}")
        for field in ("windows_install_dir", "windows_publisher", "display_name",
                      "windows_registry_id", "binary_name", "url_scheme", "windows_installer_prefix"):
            value = fields[field]
            if not re.fullmatch(r"[\w][\w .-]*", value) or value.endswith("."):
                raise ValueError(f"invalid NSIS value for {prefix}{field}")
        if not re.fullmatch(r"[\w./-]+\.ico", fields["icon_ico"]):
            raise ValueError(f"invalid NSIS icon path for {product}")
        fields["icon_ico"] = fields["icon_ico"].replace("/", "\\")
        rendered = render_template(template, {**fields, "version.name": registry["version.name"]})
        check_identity(product, fields, rendered)
        outputs[product] = path, rendered, fields["windows_installer_prefix"]
    return outputs


def check_identity(product: str, fields: dict[str, str], script: str) -> None:
    """Catch a broken template even if all three outputs were regenerated."""
    reg_id = fields["windows_registry_id"]
    app = rf"Software\MusicFrog\{reg_id}"
    arp = rf"Software\Microsoft\Windows\CurrentVersion\Uninstall\{reg_id}"
    name = fields["display_name"]
    exe = fields["binary_name"] + ".exe"
    required = (
        f'Name "{name}"',
        rf'InstallDir "$PROGRAMFILES64\{fields["windows_install_dir"]}"',
        f'InstallDirRegKey HKLM "{app}" "InstallDir"',
        f'WriteRegStr HKLM "{app}" "InstallDir" "$INSTDIR"',
        f'!define ICON_PATH "{fields["icon_ico"]}"',
        f'!define ARP_KEY "{arp}"',
        f'WriteRegStr HKLM "${{ARP_KEY}}" "DisplayName" "{name}"',
        f'WriteRegStr HKLM "${{ARP_KEY}}" "Publisher" "{fields["windows_publisher"]}"',
        rf'WriteRegStr HKLM "${{ARP_KEY}}" "DisplayIcon" "$INSTDIR\{exe},0"',
        r"""WriteRegStr HKLM "${ARP_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'""",
        r"""WriteRegStr HKLM "${ARP_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'""",
        f'DeleteRegKey HKLM "{arp}"',
        f'DeleteRegKey HKLM "{app}"',
    )
    lines = [line.strip() for line in script.splitlines()]
    for directive in required:
        if lines.count(directive) != 1:
            raise ValueError(f"{product}: expected exactly one {directive}")


def problems(root: Path = ROOT) -> list[str]:
    issues = []
    try:
        workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        commands = [s.strip() for s in re.sub(r"[ \t]*\\\n[ \t]*", " ", workflow).splitlines()]
        for product, (path, rendered, prefix) in installers(root).items():
            if not path.is_file() or path.read_text(encoding="utf-8") != rendered:
                issues.append(f"{path.name} is stale: run python3 scripts/generate_windows_installers.py")
            output = f'"dist/{prefix}-x86_64.exe"'
            start = f"bash packaging/windows/nsis/build-nsis.sh {product} "
            calls = [line for line in commands if line.startswith(start)]
            if calls != [start + '"${GITHUB_REF_NAME#v}" "$BIN_PATH" ' + output]:
                issues.append(f"{product} installer command must produce {output}")
            if commands.count("test -s " + output) != 1:
                issues.append(f"{product} release workflow must verify {output}")
    except (KeyError, OSError, ValueError) as error:
        issues.append(f"Windows installer identity: {error}")
    return issues


def generate(root: Path = ROOT) -> None:
    for path, rendered, _ in installers(root).values():
        path.write_text(rendered, encoding="utf-8", newline="\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="report drift without writing files")
    args = parser.parse_args()
    if not args.check:
        try:
            generate()
        except (KeyError, OSError, ValueError) as error:
            print(error, file=sys.stderr)
            return 1
    issues = problems()
    for issue in issues:
        print(issue, file=sys.stderr)
    return int(bool(issues))


if __name__ == "__main__":
    raise SystemExit(main())

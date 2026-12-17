#!/usr/bin/env python3
"""Read and verify the repository's pinned Android build toolchain."""

from __future__ import annotations

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from collections.abc import Mapping


ROOT = Path(__file__).resolve().parents[1]
ANDROID_ROOT = ROOT / "android"
TOOLCHAIN_FILE = ANDROID_ROOT / "toolchain.properties"
REQUIRED_KEYS = {
    "java.distribution",
    "java.major",
    "java.bytecode.target",
    "java.bootstrap.version",
    "java.bootstrap.directory",
    "java.bootstrap.url",
    "java.bootstrap.sha256",
    "android.sdk.platform",
    "android.min.sdk",
    "android.target.sdk",
    "android.build.tools",
    "android.emulator.api",
    "android.emulator.image",
    "android.platform.tools.revision",
    "android.emulator.revision",
    "android.emulator.image.revision",
    "android.ndk.version",
    "android.cmdline.tools.revision",
    "android.cmdline.tools.version",
}
REVIEWED_ANDROID_GRADLE_TUPLE = ("9.5.3", "2.5.0", "9.9.3")

# REL-0770: the repository-owned Gradle scripts. They are the only build
# scripts the Gradle compatibility guard reads; `android/settings.gradle.kts`
# stays outside because it owns repositories and plugin management, not
# module configuration.
GRADLE_BUILD_SCRIPTS = (
    ANDROID_ROOT / "build.gradle.kts",
    ANDROID_ROOT / "app/build.gradle.kts",
    ANDROID_ROOT / "core-host-tests/build.gradle.kts",
)

# REL-0770: Gradle APIs that a later Gradle removes. The labels and the
# removal versions come from the Gradle 9 upgrade guide ("Deprecations"
# sections), which is what the pinned Gradle 9.9.3 prints as "scheduled to
# be removed in Gradle N". A repository-owned Gradle script must not use any
# of them, because the Gradle 10 migration cannot be completed while it does.
#
# The reader is bounded and lexical: it masks comments and string literals
# first, so prose that mentions an API never trips the guard.
GRADLE_REMOVED_IDIOMS = (
    (
        re.compile(r"\bby\s+[\w.]*\.(?:creating|registering|existing|getting)\b"),
        "Kotlin DSL container delegate",
        "10",
    ),
    (
        re.compile(r"\bby\s+(?:project|settings|extra)\b"),
        "Kotlin DSL property delegate",
        "10",
    ),
    (
        re.compile(r"\bby\s+[\w.]*\.named\s*(?:<[^>]*>)?\s*\("),
        "Kotlin DSL value delegate on a Provider",
        "10",
    ),
    (
        re.compile(r"\breporting\s*\.\s*file\s*\("),
        "ReportingExtension.file(String)",
        "10",
    ),
    (
        re.compile(r"\bsetVisible\s*\("),
        "Configuration.setVisible(boolean)",
        "11",
    ),
    (
        re.compile(r"\bisVisible\s*="),
        "Configuration.setVisible(boolean)",
        "11",
    ),
    (
        re.compile(r"\bgetProperties\s*\(\s*\)"),
        "Project.getProperties()",
        "10",
    ),
    (
        re.compile(r"\bgetSignatures\s*\(\s*\)"),
        "SignOperation.getSignatures()",
        "10",
    ),
    (
        re.compile(r"\bgetSingleSignature\s*\(\s*\)"),
        "SignOperation.getSingleSignature()",
        "10",
    ),
    (
        re.compile(r"\bsigning\s*\.\s*setConfiguration\s*\("),
        "SigningExtension.setConfiguration(Configuration)",
        "10",
    ),
    (
        re.compile(r"\bconfigurations\s*\.\s*archives\b"),
        "the `archives` configuration",
        "10",
    ),
    (
        re.compile(r"\bruleSource\b"),
        "RuleSource dependency management",
        "10",
    ),
    (
        re.compile(r"\bant\s*\."),
        "the Ant integration",
        "10",
    ),
    (
        re.compile(r"\buseModule\s*\("),
        "useModule(Object)",
        "10",
    ),
    (
        re.compile(r"\bartifactUrls\b"),
        "MavenArtifactRepository.artifactUrls",
        "10",
    ),
    (
        re.compile(r"\bsetAllJvmArgs\s*\("),
        "JavaForkOptions.setAllJvmArgs()",
        "10",
    ),
    (
        re.compile(r"\bsetExitEnvironmentVar\s*\("),
        "ExecSpec.setExitEnvironmentVar(String)",
        "10",
    ),
)

# REL-0770: upstream paired pin. Detekt 1.23.8 calls two Gradle APIs from
# inside the plugin, not from this repository, so the only local "fix" would
# be to vendor or patch the plugin - both forbidden. The pin is therefore
# reviewed here and released by upstream: detekt has to publish a release
# that uses `ReportingExtension.baseDirectory` instead of
# `ReportingExtension.file(String)` and that guards
# `Configuration.setVisible` behind a Gradle version check. Both fixes are on
# detekt's `main` branch, which is published as the unreleased `dev.detekt`
# 2.0 alpha line - an alpha never enters this release toolchain, so the pin
# stays on the latest stable release.
REVIEWED_DETEKT_GRADLE_DEPRECATIONS = {
    "1.23.8": (
        "ReportingExtension.file(String)",
        "Configuration.setVisible(boolean)",
    ),
}


def read_properties(path: Path = TOOLCHAIN_FILE) -> dict[str, str]:
    values: dict[str, str] = {}
    for line_number, raw_line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        line = raw_line.strip()
        if not line or line.startswith(("#", "!")):
            continue
        key, separator, value = line.partition("=")
        if not separator or not key.strip():
            raise ValueError(f"invalid property at {path}:{line_number}")
        key = key.strip()
        if key in values:
            raise ValueError(f"duplicate property {key!r} at {path}:{line_number}")
        values[key] = value.strip()
    return values


def require_properties(values: Mapping[str, str]) -> None:
    missing = sorted(REQUIRED_KEYS - values.keys())
    if missing:
        raise ValueError(f"toolchain properties are missing: {', '.join(missing)}")
    for key in REQUIRED_KEYS:
        if not values[key]:
            raise ValueError(f"toolchain property {key!r} is empty")
    for key in (
        "java.major",
        "java.bytecode.target",
        "android.min.sdk",
        "android.target.sdk",
        "android.emulator.api",
        "android.cmdline.tools.revision",
    ):
        if not values[key].isdigit():
            raise ValueError(f"toolchain property {key!r} must be a positive integer")
        if int(values[key]) <= 0:
            raise ValueError(f"toolchain property {key!r} must be a positive integer")

    if not re.fullmatch(r"[1-9]\d*\.(0|[1-9]\d*)", values["android.sdk.platform"]):
        raise ValueError("android.sdk.platform must be a stable major.minor SDK version")

    ensure_java_pins(values)


def ensure_java_pins(values: Mapping[str, str]) -> None:
    """The bootstrap download must name the same LTS as `java.major`.

    `java.major` (the JDK that builds) and `java.bytecode.target` (the level
    compiled into the APK) are different facts, and the bootstrap URL belongs to
    the first one. Without this check a bump of either key can leave the other -
    or the downloaded JDK - silently pointing at the old release.
    """
    major = int(values["java.major"])
    bytecode = int(values["java.bytecode.target"])
    if bytecode > major:
        raise ValueError(
            f"java.bytecode.target {bytecode} cannot exceed the build JDK {major}"
        )
    if not values["java.bootstrap.version"].startswith(f"{major}."):
        raise ValueError(
            f"java.bootstrap.version {values['java.bootstrap.version']!r} is not a JDK {major} release"
        )
    if not values["java.bootstrap.directory"].startswith(f"jdk-{major}."):
        raise ValueError(
            f"java.bootstrap.directory {values['java.bootstrap.directory']!r} is not a JDK {major} directory"
        )
    if f"temurin{major}-binaries" not in values["java.bootstrap.url"]:
        raise ValueError(
            f"java.bootstrap.url does not download Temurin {major}: {values['java.bootstrap.url']!r}"
        )
    if not re.fullmatch(r"[0-9a-f]{64}", values["java.bootstrap.sha256"]):
        raise ValueError(
            f"java.bootstrap.sha256 is not a lowercase SHA-256 digest: {values['java.bootstrap.sha256']!r}"
        )


def java_major(version_output: str) -> int:
    match = re.search(r"(?:openjdk|java) version \"([^\"]+)\"", version_output, re.IGNORECASE)
    if match is None:
        match = re.search(r"(?m)^(?:openjdk|java)\s+(\d+(?:\.\d+)+)", version_output, re.IGNORECASE)
        version = match.group(1) if match else ""
    else:
        version = match.group(1)
    if not version:
        raise ValueError("could not read Java version output")
    components = version.split(".")
    return int(components[1]) if components[0] == "1" and len(components) > 1 else int(components[0])


def gradle_wrapper_version(properties_text: str) -> str:
    match = re.search(r"distributionUrl=.*?/gradle-([0-9.]+)-(?:bin|all)\.zip", properties_text)
    if match is None:
        raise ValueError("Gradle wrapper distribution URL is missing a pinned version")
    return match.group(1)


def android_gradle_plugin_versions(build_script: str) -> tuple[str, str]:
    agp = re.search(
        r'id\("com\.android\.application"\)\s+version\s+"([0-9.]+)"',
        build_script,
    )
    kotlin = re.findall(
        r'id\("org\.jetbrains\.kotlin\.jvm"\)\s+version\s+"([0-9.]+)"',
        build_script,
    )
    if agp is None or len(kotlin) != 1 or len(set(kotlin)) != 1:
        raise ValueError("Android Gradle and Kotlin plugin versions must be explicit and consistent")
    return agp.group(1), kotlin[0]


def find_java(values: Mapping[str, str]) -> Path:
    configured_home = os.environ.get("JAVA_HOME")
    if configured_home:
        candidate = Path(configured_home) / "bin" / "java"
        if candidate.is_file():
            return candidate
        raise ValueError("JAVA_HOME does not contain bin/java")

    candidates = [Path.home() / "android-tools-bevy" / "jdk" / "bin" / "java"]
    java_on_path = shutil.which("java")
    if java_on_path:
        candidates.append(Path(java_on_path))
    for candidate in candidates:
        if candidate.is_file():
            result = subprocess.run(
                [str(candidate), "-version"],
                check=False,
                capture_output=True,
                text=True,
            )
            if result.returncode == 0 and java_major(result.stdout + result.stderr) == int(values["java.major"]):
                return candidate
    raise ValueError(
        f"Java {values['java.major']} is required; set JAVA_HOME to a matching JDK"
    )


def sdk_root() -> Path:
    for variable in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        value = os.environ.get(variable)
        if value:
            return Path(value).expanduser()
    local_properties = ANDROID_ROOT / "local.properties"
    if local_properties.is_file():
        for raw_line in local_properties.read_text(encoding="utf-8").splitlines():
            if raw_line.startswith("sdk.dir="):
                return Path(raw_line.partition("=")[2].replace("\\:", ":")).expanduser()
    raise ValueError("set ANDROID_HOME/ANDROID_SDK_ROOT or sdk.dir in android/local.properties")


def resolve_ndk(values: Mapping[str, str]) -> Path:
    """Use only the pinned NDK; an explicit invalid override fails closed."""
    expected = values["android.ndk.version"]

    def checked(directory: Path, source: str) -> Path:
        metadata = directory / "source.properties"
        try:
            revision = read_properties(metadata).get("Pkg.Revision")
        except (OSError, ValueError) as error:
            raise ValueError(f"{source}: cannot verify NDK revision in {metadata}: {error}") from error
        if not revision:
            raise ValueError(f"{source}: cannot verify NDK revision in {metadata}: missing Pkg.Revision")
        if revision != expected:
            raise ValueError(f"{source}: NDK Pkg.Revision {revision!r} in {metadata}; expected pinned {expected!r}")
        return directory.absolute()

    for source in ("ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"):
        if value := os.environ.get(source):
            return checked(Path(value).expanduser(), source)

    properties = ANDROID_ROOT / "local.properties"
    local = read_properties(properties) if properties.is_file() else {}
    if value := local.get("ndk.dir"):
        return checked(Path(value.replace("\\:", ":")).expanduser(), "local.properties ndk.dir")

    candidates = (
        ("local.properties sdk.dir", local.get("sdk.dir", "").replace("\\:", ":")),
        ("ANDROID_SDK_ROOT", os.environ.get("ANDROID_SDK_ROOT")),
        ("ANDROID_HOME", os.environ.get("ANDROID_HOME")),
    )
    for source, value in candidates:
        if value and (directory := Path(value).expanduser() / "ndk" / expected).is_dir():
            return checked(directory, source)

    raise ValueError(
        f"pinned Android NDK {expected!r} not found; set ANDROID_NDK_HOME/ANDROID_NDK_ROOT, "
        f"ndk.dir, or use an SDK with ndk/{expected}"
    )


def installed_sdk_revision(sdk: Path, package: Path, expected: str, label: str) -> None:
    """Compare one installed package's own `source.properties` with its pin.

    `sdkmanager` resolves a bare package name to whatever Google currently
    publishes. Reading the installed metadata is the only way to prove CI and
    a local run did not silently drift from the reviewed stable revision.
    """
    properties = read_properties(sdk / package / "source.properties")
    actual = properties.get("Pkg.Revision")
    if actual != expected:
        raise ValueError(
            f"installed {label} revision {actual!r} differs from "
            f"android/toolchain.properties {expected!r}"
        )


def emulator_image_package(values: Mapping[str, str]) -> Path:
    """The SDK-relative directory the system image installs into."""
    return Path("system-images") / f"android-{values['android.emulator.api']}" / Path(
        values["android.emulator.image"].replace(";", "/")
    )


def verify_sdk_addon_revisions(
    values: Mapping[str, str], sdk: Path, require_emulator: bool = False
) -> list[str]:
    """Verify platform-tools always, and emulator/image only when requested.

    Release and local non-device paths do not install an emulator or a system
    image, so they must stay green without them. A device-test path opts in and
    gets both the presence and revision checks.
    """
    installed_sdk_revision(
        sdk, Path("platform-tools"), values["android.platform.tools.revision"], "platform-tools"
    )
    checks = [f"SDK Platform-Tools {values['android.platform.tools.revision']}"]
    if not require_emulator:
        return checks
    emulator_properties = sdk / "emulator" / "source.properties"
    image_properties = sdk / emulator_image_package(values) / "source.properties"
    for path in (emulator_properties, image_properties):
        if not path.is_file():
            raise ValueError(
                "device tests require the pinned emulator and system image; "
                f"missing {path}"
            )
    installed_sdk_revision(
        sdk, Path("emulator"), values["android.emulator.revision"], "emulator"
    )
    image = read_properties(image_properties)
    expected_image = {
        "Pkg.Revision": values["android.emulator.image.revision"],
        "AndroidVersion.ApiLevel": values["android.emulator.api"],
        "SystemImage.TagId": values["android.emulator.image"].split(";")[0],
        "SystemImage.Abi": values["android.emulator.image"].split(";")[1],
    }
    for key, expected in expected_image.items():
        if image.get(key) != expected:
            raise ValueError(
                f"installed system image {key}={image.get(key)!r} differs from "
                f"android/toolchain.properties {expected!r}"
            )
    checks.append(
        f"Android Emulator {values['android.emulator.revision']}, "
        f"system-image API {values['android.emulator.api']} "
        f"{values['android.emulator.image']} r{values['android.emulator.image.revision']}"
    )
    return checks


def java_version(java: Path) -> int:
    result = subprocess.run(
        [str(java), "-version"],
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise ValueError(f"Java version probe failed: {result.stderr.strip()}")
    return java_major(result.stdout + result.stderr)


def ensure_source_links(values: Mapping[str, str]) -> None:
    requirements = {
        ANDROID_ROOT / "app/build.gradle.kts": (
            'toolchainValue("android.sdk.platform")',
            'toolchainValue("android.build.tools")',
            'toolchainValue("android.ndk.version")',
            'toolchainInt("android.min.sdk")',
            'toolchainInt("android.target.sdk")',
            'toolchainValue("java.bytecode.target")',
        ),
        ANDROID_ROOT / "core-host-tests/build.gradle.kts": (
            'toolchainValue("android.sdk.platform")',
            'toolchainValue("java.bytecode.target")',
        ),
        ROOT / ".github/workflows/android.yml": (
            "steps.android-toolchain.outputs.java_major",
            "steps.android-toolchain.outputs.android_sdk_platform",
            "steps.android-toolchain.outputs.android_build_tools",
            "steps.android-toolchain.outputs.android_emulator_api",
            "steps.android-toolchain.outputs.android_emulator_image",
            "steps.android-toolchain.outputs.android_ndk_version",
            "steps.android-toolchain.outputs.android_cmdline_tools_revision",
            '--channel=0 --install "${PACKAGES[@]}"',
            "scripts/android-toolchain.py check",
        ),
        ROOT / ".github/workflows/release.yml": (
            "steps.android-toolchain.outputs.java_major",
            "steps.android-toolchain.outputs.android_sdk_platform",
            "steps.android-toolchain.outputs.android_build_tools",
            "steps.android-toolchain.outputs.android_ndk_version",
            "steps.android-toolchain.outputs.android_cmdline_tools_revision",
            '"platform-tools"',
        ),
        ROOT / "scripts/android-emulator-tests.sh": (
            "scripts/android-toolchain.py",
            'scripts/android-toolchain.py" check',
            '--channel=0 --install "${INSTALL_PACKAGES[@]}"',
        ),
        ROOT / "scripts/android-device-evidence.sh": (
            "scripts/android-toolchain.py",
            "get android.build.tools",
        ),
        ROOT / "scripts/android-check.sh": (
            "android-toolchain.py check",
        ),
    }
    for path, fragments in requirements.items():
        content = path.read_text(encoding="utf-8")
        missing = [fragment for fragment in fragments if fragment not in content]
        if missing:
            raise ValueError(
                f"{path.relative_to(ROOT)} does not consume the pinned toolchain: "
                + ", ".join(missing)
            )

    duplicated_pins = {
        values["android.ndk.version"],
        f"platforms;android-{values['android.sdk.platform']}",
        f"build-tools;{values['android.build.tools']}",
        f"system-images;android-{values['android.emulator.api']};{values['android.emulator.image']}",
        # The two Java facts are pinned separately above; neither may reappear
        # as a literal in a consumer.
        f"JavaVersion.VERSION_{values['java.bytecode.target']}",
        f"JvmTarget.JVM_{values['java.bytecode.target']}",
        f"java-version: '{values['java.major']}'",
        f"compileSdk = {values['android.sdk.platform'].split('.')[0]}",
        f'buildToolsVersion = "{values["android.build.tools"]}"',
        f"minSdk = {values['android.min.sdk']}",
        f"targetSdk = {values['android.target.sdk']}",
    }
    active_config_paths = (
        ANDROID_ROOT / "app/build.gradle.kts",
        ANDROID_ROOT / "core-host-tests/build.gradle.kts",
        ROOT / ".github/workflows/android.yml",
        ROOT / ".github/workflows/release.yml",
        ROOT / "scripts/android-emulator-tests.sh",
        ROOT / "scripts/android-check.sh",
        ROOT / "scripts/android-device-evidence.sh",
    )
    for path in active_config_paths:
        content = path.read_text(encoding="utf-8")
        duplicates = sorted(pin for pin in duplicated_pins if pin in content)
        if duplicates:
            raise ValueError(
                f"{path.relative_to(ROOT)} duplicates toolchain pins: " + ", ".join(duplicates)
            )

    rust_toolchain = (ROOT / "rust-toolchain.toml").read_text(encoding="utf-8")
    rust_match = re.search(r'^channel\s*=\s*"([^"]+)"', rust_toolchain, re.MULTILINE)
    if rust_match is None:
        raise ValueError("rust-toolchain.toml is missing a pinned channel")
    for workflow in (ROOT / ".github/workflows/android.yml", ROOT / ".github/workflows/release.yml"):
        workflow_text = workflow.read_text(encoding="utf-8")
        action_match = re.search(r'(?m)^\s*toolchain:\s*["\x27]?([0-9.]+)["\x27]?\s*$', workflow_text)
        if action_match is None or action_match.group(1) != rust_match.group(1):
            raise ValueError(f"{workflow.relative_to(ROOT)} Rust version differs from rust-toolchain.toml")


def mask_gradle_source(source: str) -> str:
    """Blank out comments and string literals, keeping every offset and line.

    The Gradle compatibility reader is lexical, so it has to ignore prose:
    a comment that names a removed API is documentation, not a call site.
    """
    masked: list[str] = []
    index = 0
    length = len(source)
    while index < length:
        character = source[index]
        pair = source[index : index + 2]
        if pair == "//":
            end = source.find("\n", index)
            end = length if end == -1 else end
            masked.append(" " * (end - index))
            index = end
            continue
        if pair == "/*":
            end = source.find("*/", index + 2)
            end = length if end == -1 else end + 2
            masked.append(_blank_source(source[index:end]))
            index = end
            continue
        if source[index : index + 3] == '"""':
            end = source.find('"""', index + 3)
            end = length if end == -1 else end + 3
            masked.append(_blank_source(source[index:end]))
            index = end
            continue
        if character in ('"', "'"):
            cursor = index + 1
            while cursor < length:
                if source[cursor] == "\\":
                    cursor += 2
                    continue
                if source[cursor] == character:
                    cursor += 1
                    break
                cursor += 1
            masked.append(_blank_source(source[index:cursor]))
            index = cursor
            continue
        masked.append(character)
        index += 1
    return "".join(masked)


def _blank_source(text: str) -> str:
    return "".join("\n" if character == "\n" else " " for character in text)


def gradle_removed_idiom_hits(source: str) -> list[tuple[int, str, str]]:
    """Return (line, label, removal version) for every removed idiom."""
    masked = mask_gradle_source(source)
    hits: list[tuple[int, str, str]] = []
    for line_number, line in enumerate(masked.splitlines(), start=1):
        for pattern, label, gradle_version in GRADLE_REMOVED_IDIOMS:
            if pattern.search(line):
                hits.append((line_number, label, gradle_version))
    return hits


def ensure_gradle_compatible_scripts() -> list[str]:
    """Fail when a repository-owned Gradle script uses an API Gradle removes."""
    findings: list[str] = []
    for path in GRADLE_BUILD_SCRIPTS:
        source = path.read_text(encoding="utf-8")
        for line_number, label, gradle_version in gradle_removed_idiom_hits(source):
            findings.append(
                f"{path.relative_to(ROOT)}:{line_number} uses {label}, "
                f"removed in Gradle {gradle_version}"
            )
    if findings:
        raise ValueError(
            "Gradle compatibility debt in repository-owned Gradle scripts: "
            + "; ".join(findings)
        )
    return [
        f"{path.relative_to(ROOT)} uses no API that Gradle 10 or 11 removes"
        for path in GRADLE_BUILD_SCRIPTS
    ]


def detekt_plugin_version(build_script: str) -> str:
    match = re.search(
        r'id\("io\.gitlab\.arturbosch\.detekt"\)\s+version\s+"([0-9.]+)"',
        build_script,
    )
    if match is None:
        raise ValueError("Detekt plugin must have an explicit version pin")
    return match.group(1)


def ensure_reviewed_detekt_pin() -> str:
    """The Detekt pin has to name a reviewed Gradle deprecation surface."""
    version = detekt_plugin_version((ANDROID_ROOT / "build.gradle.kts").read_text(encoding="utf-8"))
    if version not in REVIEWED_DETEKT_GRADLE_DEPRECATIONS:
        raise ValueError(
            f"Detekt {version} has not been reviewed for Gradle deprecations; "
            "re-run `./gradlew :app:tasks --warning-mode all` and update "
            "REVIEWED_DETEKT_GRADLE_DEPRECATIONS"
        )
    return version


def parse_gradle_deprecations(output: str) -> list[tuple[str, tuple[str, ...]]]:
    """Return (message, stack frames) for every deprecation Gradle reported."""
    entries: list[tuple[str, list[str]]] = []
    for line in output.splitlines():
        stripped = line.strip()
        if stripped.startswith("at "):
            if entries:
                entries[-1][1].append(stripped[3:].strip())
            continue
        if re.search(r"\b(?:has been|is|are) deprecated\b", stripped):
            entries.append((stripped, []))
    return [(message, tuple(frames)) for message, frames in entries]


def classify_gradle_deprecation(frames: tuple[str, ...]) -> str:
    """Attribute a deprecation to this repository, to Detekt, or to nobody.

    A repository-owned call site shows up as a `build.gradle.kts` stack
    frame. Detekt's call sites show up as `io.gitlab.arturbosch.detekt`
    frames. Anything else is unattributed and therefore not accepted.
    """
    if any(".kts:" in frame for frame in frames):
        return "repository"
    if any(frame.startswith("io.gitlab.arturbosch.detekt.") for frame in frames):
        return "detekt"
    return "unknown"


def gradle_deprecation_report(values: Mapping[str, str]) -> list[str]:
    """Run the Android Gradle build and classify every deprecation it reports."""
    java_home = resolve_java(values)
    environment = os.environ.copy()
    environment["JAVA_HOME"] = str(java_home)
    environment["PATH"] = f"{java_home / 'bin'}{os.pathsep}{environment.get('PATH', '')}"
    result = subprocess.run(
        [
            str(ANDROID_ROOT / "gradlew"),
            "--console=plain",
            "--no-configuration-cache",
            "--warning-mode=all",
            "--stacktrace",
            ":app:tasks",
            ":core-host-tests:tasks",
        ],
        cwd=ANDROID_ROOT,
        check=False,
        capture_output=True,
        text=True,
        env=environment,
    )
    output = result.stdout + result.stderr
    if result.returncode != 0:
        detail = result.stderr.strip().splitlines()
        reason = detail[-1] if detail else "no diagnostic output"
        raise ValueError(f"Gradle could not report its deprecations: {reason}")
    reviewed = REVIEWED_DETEKT_GRADLE_DEPRECATIONS[ensure_reviewed_detekt_pin()]
    report: list[str] = []
    unattributed: list[str] = []
    for message, frames in parse_gradle_deprecations(output):
        origin = classify_gradle_deprecation(frames)
        if origin == "repository":
            raise ValueError(
                "a repository-owned Gradle script uses an API Gradle removes: " + message
            )
        if origin == "detekt":
            if not any(entry in message for entry in reviewed):
                raise ValueError(
                    "Detekt reports a Gradle deprecation that has not been reviewed: "
                    + message
                )
            report.append(f"upstream paired pin (Detekt): {message}")
            continue
        unattributed.append(message)
    if unattributed:
        raise ValueError(
            "Gradle reported deprecations this guard cannot attribute: "
            + "; ".join(unattributed)
        )
    report.append("no repository-owned Gradle script uses an API Gradle removes")
    return report


def check(values: Mapping[str, str], require_emulator: bool = False) -> list[str]:
    require_properties(values)
    ensure_source_links(values)
    checks = ["Android toolchain source links are consistent"]

    java = find_java(values)
    expected_java = int(values["java.major"])
    actual_java = java_version(java)
    if actual_java != expected_java:
        raise ValueError(f"JDK is {actual_java}; expected {expected_java}")
    if not (java.parent / "javac").is_file():
        raise ValueError("JAVA_HOME must point to a JDK containing bin/javac")
    checks.append(f"JDK {actual_java}")

    wrapper_properties = (ANDROID_ROOT / "gradle/wrapper/gradle-wrapper.properties").read_text(
        encoding="utf-8"
    )
    expected_gradle = gradle_wrapper_version(wrapper_properties)
    gradle_environment = os.environ.copy()
    java_home = java.parent.parent
    gradle_environment["JAVA_HOME"] = str(java_home)
    gradle_environment["PATH"] = f"{java.parent}{os.pathsep}{gradle_environment.get('PATH', '')}"
    gradle_result = subprocess.run(
        [str(ANDROID_ROOT / "gradlew"), "--no-daemon", "--version"],
        cwd=ANDROID_ROOT,
        check=False,
        capture_output=True,
        text=True,
        env=gradle_environment,
    )
    if gradle_result.returncode != 0:
        raise ValueError(f"Gradle wrapper version probe failed: {gradle_result.stderr.strip()}")
    output = gradle_result.stdout + gradle_result.stderr
    installed_gradle = re.search(r"(?m)^Gradle\s+([0-9.]+)$", output)
    installed_java = re.search(r"(?m)^Launcher JVM:\s+([0-9]+)", output)
    if installed_gradle is None or installed_gradle.group(1) != expected_gradle:
        raise ValueError("Gradle launcher does not match gradle-wrapper.properties")
    if installed_java is None or int(installed_java.group(1)) != expected_java:
        raise ValueError("Gradle is not running on the pinned JDK major version")
    checks.append(f"Gradle {expected_gradle}")

    agp_version, kotlin_plugin_version = android_gradle_plugin_versions(
        (ANDROID_ROOT / "build.gradle.kts").read_text(encoding="utf-8")
    )
    current_tuple = (agp_version, kotlin_plugin_version, expected_gradle)
    if current_tuple != REVIEWED_ANDROID_GRADLE_TUPLE:
        raise ValueError(
            "Android Gradle compatibility tuple has not been reviewed: "
            f"AGP {agp_version}, KGP {kotlin_plugin_version}, Gradle {expected_gradle}; "
            "review BANDROID-024.1 and update the compatibility guard"
        )
    checks.append(
        f"AGP {agp_version}, Kotlin Gradle Plugin {kotlin_plugin_version}, Gradle {expected_gradle} "
        "match the reviewed compatibility tuple"
    )

    sdk = sdk_root()
    sdk_platform = values["android.sdk.platform"]
    build_tools = values["android.build.tools"]
    ndk_version = values["android.ndk.version"]
    command_line_tools_version = values["android.cmdline.tools.version"]
    required_paths = (
        sdk / "platforms" / f"android-{sdk_platform}" / "android.jar",
        sdk / "build-tools" / build_tools / "aapt",
        sdk / "ndk" / ndk_version / "source.properties",
        sdk / "cmdline-tools/latest/source.properties",
    )
    missing_paths = [str(path) for path in required_paths if not path.exists()]
    if missing_paths:
        raise ValueError("Android SDK packages are missing: " + ", ".join(missing_paths))
    ndk_properties = read_properties(sdk / "ndk" / ndk_version / "source.properties")
    if ndk_properties.get("Pkg.Revision") != ndk_version:
        raise ValueError("installed NDK revision differs from android/toolchain.properties")
    command_line_tools = read_properties(sdk / "cmdline-tools/latest/source.properties")
    if command_line_tools.get("Pkg.Revision") != command_line_tools_version:
        raise ValueError("installed command-line tools differ from android/toolchain.properties")
    for variable in ("ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"):
        configured_ndk = os.environ.get(variable)
        if configured_ndk:
            configured_properties = read_properties(Path(configured_ndk) / "source.properties")
            if configured_properties.get("Pkg.Revision") != ndk_version:
                raise ValueError(f"{variable} differs from android/toolchain.properties")
    checks.append(
        f"Android platform {sdk_platform}, Build Tools {build_tools}, "
        f"Command-line Tools {command_line_tools_version}, NDK {ndk_version}"
    )
    checks.extend(verify_sdk_addon_revisions(values, sdk, require_emulator))

    rust_channel = re.search(
        r'^channel\s*=\s*"([^"]+)"',
        (ROOT / "rust-toolchain.toml").read_text(encoding="utf-8"),
        re.MULTILINE,
    )
    rust_result = subprocess.run(
        ["rustc", "--version"],
        cwd=ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    if rust_channel is None or rust_result.returncode != 0 or not rust_result.stdout.startswith(
        f"rustc {rust_channel.group(1)} "
    ):
        raise ValueError("installed rustc does not match rust-toolchain.toml")
    checks.append(f"Rust {rust_channel.group(1)}")

    plugin_pins = (ANDROID_ROOT / "build.gradle.kts").read_text(encoding="utf-8")
    if re.search(r'id\("com\.android\.application"\)\s+version\s+"[0-9.]+"', plugin_pins) is None:
        raise ValueError("Android Gradle Plugin must have an explicit version pin")
    kotlin_versions = re.findall(
        r'id\("org\.jetbrains\.kotlin\.jvm"\)\s+version\s+"([0-9.]+)"',
        plugin_pins,
    )
    if len(kotlin_versions) != 1 or len(set(kotlin_versions)) != 1:
        raise ValueError("Kotlin JVM Gradle plugin must have one explicit version pin")
    checks.append("Android Gradle Plugin and Kotlin plugin are explicitly pinned")
    checks.extend(ensure_gradle_compatible_scripts())
    detekt_version = ensure_reviewed_detekt_pin()
    checks.append(
        f"Detekt {detekt_version} is a reviewed Gradle deprecation paired pin"
    )
    return checks


def github_outputs(values: Mapping[str, str], destination: Path) -> None:
    require_properties(values)
    output_values = {
        "java_distribution": values["java.distribution"],
        "java_major": values["java.major"],
        "android_sdk_platform": values["android.sdk.platform"],
        "android_min_sdk": values["android.min.sdk"],
        "android_target_sdk": values["android.target.sdk"],
        "android_build_tools": values["android.build.tools"],
        "android_emulator_api": values["android.emulator.api"],
        "android_emulator_image": values["android.emulator.image"],
        "android_ndk_version": values["android.ndk.version"],
        "android_cmdline_tools_revision": values["android.cmdline.tools.revision"],
        "android_cmdline_tools_version": values["android.cmdline.tools.version"],
    }
    with destination.open("a", encoding="utf-8") as output:
        for key, value in output_values.items():
            output.write(f"{key}={value}\n")


def resolve_java(values: Mapping[str, str]) -> Path:
    java = find_java(values)
    actual = java_version(java)
    expected = int(values["java.major"])
    if actual != expected:
        raise ValueError(f"JDK is {actual}; expected {expected}")
    return java.parent.parent


def self_test() -> None:
    assert java_major('openjdk version "17.0.20.1" 2025-01-01') == 17
    assert java_major("openjdk 25.0.3 2026-04-21") == 25
    assert java_major('java version "1.8.0_432"') == 8
    assert gradle_wrapper_version(
        "distributionUrl=https\\://services.gradle.org/distributions/gradle-9.9.3-bin.zip"
    ) == REVIEWED_ANDROID_GRADLE_TUPLE[2]
    assert android_gradle_plugin_versions(
        'id("com.android.application") version "9.5.3"\n'
        'id("org.jetbrains.kotlin.jvm") version "2.5.0"\n'
    ) == REVIEWED_ANDROID_GRADLE_TUPLE[:2]
    require_properties(read_properties())
    _self_test_gradle_compatibility()
    print("android-toolchain self-test: passed")


def _self_test_gradle_compatibility() -> None:
    """Prove the Gradle compatibility reader bites and stays quiet otherwise."""
    # Prose that names a removed API is documentation, not a call site.
    prose = (
        "// The `by configurations.creating { }` delegate is gone in Gradle 10.\n"
        'val note = "reporting.file(\\"detekt\\") is gone in Gradle 10"\n'
    )
    assert gradle_removed_idiom_hits(prose) == [], "comments and strings must not trip the reader"

    # Every registered idiom must be detected on a planted call site.
    planted = {
        "Kotlin DSL container delegate": 'val x: Configuration by configurations.creating {\n}\n',
        "Kotlin DSL property delegate": "val x: String by project\n",
        "Kotlin DSL value delegate on a Provider": 'val x by tasks.named("copy")\n',
        "ReportingExtension.file(String)": 'reporting.file("detekt")\n',
        "Configuration.setVisible(boolean)": "configuration.setVisible(false)\n",
        "Project.getProperties()": "project.getProperties()\n",
        "SignOperation.getSignatures()": "signatures.getSignatures()\n",
        "SignOperation.getSingleSignature()": "signature.getSingleSignature()\n",
        "SigningExtension.setConfiguration(Configuration)": "signing.setConfiguration(value)\n",
        "the `archives` configuration": "configurations.archives\n",
        "RuleSource dependency management": "ruleSource { }\n",
        "the Ant integration": "ant.get(\"target\")\n",
        "useModule(Object)": "useModule(Object)\n",
        "MavenArtifactRepository.artifactUrls": "artifactUrls = listOf()\n",
        "JavaForkOptions.setAllJvmArgs()": "ex.setAllJvmArgs(listOf())\n",
        "ExecSpec.setExitEnvironmentVar(String)": 'ex.setExitEnvironmentVar("A", "B")\n',
    }
    labels = {label for _, label, _ in GRADLE_REMOVED_IDIOMS}
    assert labels == set(planted), "every registered idiom needs a planted negative case"
    for label, snippet in planted.items():
        hits = gradle_removed_idiom_hits(snippet)
        assert hits, f"the reader missed the {label} idiom"
        assert any(hit[1] == label for hit in hits), f"the reader mislabelled the {label} idiom"

    # The idiom the guard exists for: the container delegate this repository
    # used before REL-0770.
    assert gradle_removed_idiom_hits(
        'val androidXCoreKtx: Configuration = configurations.create("androidXCoreKtx") {\n}\n'
    ) == [], "the explicit configuration API must stay clean"

    # The repository's own Gradle scripts must be clean today.
    ensure_gradle_compatible_scripts()

    # Attribution: a script frame is ours, a Detekt frame is the upstream pin.
    assert classify_gradle_deprecation(("Build_gradle.<init>(build.gradle.kts:31)",)) == "repository"
    assert (
        classify_gradle_deprecation(("io.gitlab.arturbosch.detekt.DetektPlugin.apply(DetektPlugin.kt:28)",))
        == "detekt"
    )
    assert classify_gradle_deprecation(("org.gradle.api.internal.Foo.bar(Foo.java:1)",)) == "unknown"

    # The parser must read the shape Gradle actually prints.
    parsed = parse_gradle_deprecations(
        "The ReportingExtension.file(String) method has been deprecated."
        " This is scheduled to be removed in Gradle 10.\n"
        "\tat org.gradle.api.reporting.ReportingExtension.file(ReportingExtension.java:102)\n"
        "\tat io.gitlab.arturbosch.detekt.DetektPlugin.apply(DetektPlugin.kt:28)\n"
    )
    assert len(parsed) == 1, "one deprecation must parse into one entry"
    assert classify_gradle_deprecation(parsed[0][1]) == "detekt"

    # The Detekt pin must stay on a reviewed release, and the reviewed
    # surface must name the two deprecations Gradle reports for it.
    version = ensure_reviewed_detekt_pin()
    assert version in REVIEWED_DETEKT_GRADLE_DEPRECATIONS
    assert "ReportingExtension.file(String)" in REVIEWED_DETEKT_GRADLE_DEPRECATIONS[version]
    assert "Configuration.setVisible(boolean)" in REVIEWED_DETEKT_GRADLE_DEPRECATIONS[version]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    check_parser = commands.add_parser(
        "check", help="verify local and source-pinned Android toolchains"
    )
    check_parser.add_argument(
        "--emulator",
        action="store_true",
        help="also require the pinned emulator and system image (device tests only)",
    )
    get_parser = commands.add_parser("get", help="print one property for local scripts")
    get_parser.add_argument("key")
    output_parser = commands.add_parser("github-output", help="write pinned setup values to GITHUB_OUTPUT")
    output_parser.add_argument("path", type=Path)
    commands.add_parser("resolve-java", help="print a locally installed JDK matching the pin")
    commands.add_parser("resolve-ndk", help="print a locally installed NDK matching the pin")
    commands.add_parser("self-test", help="exercise parser and pin validation")
    commands.add_parser(
        "gradle-deprecations",
        help="classify every deprecation the Android Gradle build reports",
    )
    args = parser.parse_args()
    try:
        values = read_properties()
        if args.command == "get":
            require_properties(values)
            if args.key not in values:
                raise ValueError(f"unknown toolchain property {args.key!r}")
            print(values[args.key])
        elif args.command == "github-output":
            github_outputs(values, args.path)
        elif args.command == "resolve-java":
            print(resolve_java(values))
        elif args.command == "resolve-ndk":
            require_properties(values)
            print(resolve_ndk(values).as_posix())
        elif args.command == "self-test":
            self_test()
        elif args.command == "gradle-deprecations":
            for line in gradle_deprecation_report(values):
                print(f"[android-toolchain] OK: {line}")
        else:
            for line in check(values, require_emulator=args.emulator):
                print(f"[android-toolchain] OK: {line}")
    except (OSError, ValueError) as error:
        print(f"[android-toolchain] ERROR: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

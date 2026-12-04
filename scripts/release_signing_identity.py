#!/usr/bin/env python3
"""The one release signing identity: record it, check it, verify artefacts.

A release APK is only trustworthy if every release carries the *same* signing
certificate and that certificate is knowable before download. This module owns
that single fact in `release/signing-identity.json`.

Two states, and they are not flags:

    pending      no persistent keystore has been recorded. A release build must
                 not publish at all, because anything it signs with cannot be
                 verified later. `release.yml` fails its gate long before this.
    established  `expected_apk_certificate_sha256` is the certificate digest of
                 the user-held keystore. Every APK the job produces is checked
                 against it; a mismatch is a release defect.

The digest is public information - `apksigner verify --print-certs` reads it out
of any published APK - so recording it in the repository leaks nothing. Private
key material never enters this file, this repository or the logs.

`keytool` and `apksigner` print the same SHA-256 in different shapes
(`72:8A:60:..` uppercase-colon versus `728a60..` lowercase-bare). Comparing them
raw can never succeed, which is exactly how a signing check turns into a
permanent false failure. Everything here goes through `normalize()`.

Usage:
    python3 scripts/release_signing_identity.py --check
    python3 scripts/release_signing_identity.py --verify --apksigner A --apk p=PATH
    python3 scripts/release_signing_identity.py --record --apk product=PATH
    python3 scripts/release_signing_identity.py --apk-digest PATH
    python3 scripts/release_signing_identity.py --keystore-digest KEYSTORE ALIAS
    python3 scripts/release_signing_identity.py --self-test
"""

from __future__ import annotations

import argparse
import datetime as dt
import io
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
IDENTITY = pathlib.Path("release/signing-identity.json")
SCHEMA_VERSION = 1
HEX64 = re.compile(r"^[0-9a-f]{64}$")
ENCODING = "lowercase hex, no colons"
STATUSES = ("pending", "established")


class IdentityError(RuntimeError):
    pass


def normalize(value: str) -> str:
    """Any certificate SHA-256 spelling -> the one stored spelling."""
    cleaned = re.sub(r"[^0-9a-fA-F]", "", value or "")
    return cleaned.lower()


# `keytool` prints `SHA256: 02:40:4F:..` (colon-grouped, uppercase) while
# `apksigner` label varies by build-tools: 36.x prints
# `Signer #1 certificate SHA-256 digest: 02404f..`, 37.x prints
# `V2 Signer: certificate SHA-256 digest: 02404f..`. Anchoring on the first
# colon therefore swallows label text, and a word like "certificate" is
# itself hex-like, so a naive parse yields a wrong digest instead of an error.
DIGEST_FIELD = re.compile(r"SHA-?256(?:\s+digest)?\s*:\s*([0-9a-fA-F:]{40,})")


def extract_digest(line: str) -> str | None:
    """The normalized SHA-256 in a tool output line, or None.

    Returns None unless exactly 64 hex digits follow the label, so a format
    change produces a loud error rather than a silently wrong identity.
    """
    match = DIGEST_FIELD.search(line)
    if match is None:
        return None
    digest = normalize(match.group(1))
    return digest if HEX64.fullmatch(digest) else None


def java_bin() -> str | None:
    """A JDK `bin` directory holding both tools, or None.

    `apksigner` and `keytool` are wrappers that `exec java`, so they exit 127
    without a JDK on PATH. The lookup order mirrors
    `scripts/blocked/lib.sh::blocked_java_bin` so local runs, the blocked-board
    procedures and CI all read a certificate with the same JDK.
    """
    candidates = []
    if os.environ.get("JAVA_HOME"):
        candidates.append(pathlib.Path(os.environ["JAVA_HOME"]) / "bin")
    candidates += [
        pathlib.Path.home() / "android-tools-bevy" / "jdk" / "bin",
        pathlib.Path("/usr/lib/jvm/default-java/bin"),
    ]
    for directory in candidates:
        if (directory / "keytool").is_file() and (directory / "java").is_file():
            return str(directory)
    found = shutil.which("keytool")
    return str(pathlib.Path(found).parent) if found else None


def tool_environment() -> dict[str, str]:
    """The environment for the wrapper tools, with a JDK on PATH."""
    environment = dict(os.environ)
    directory = java_bin()
    if directory:
        environment["PATH"] = f"{directory}{os.pathsep}{environment.get('PATH', '')}"
        environment.setdefault("JAVA_HOME", str(pathlib.Path(directory).parent))
    return environment


def android_sdk_root(root: pathlib.Path = ROOT) -> str | None:
    """The SDK root, by the same lookup order as `scripts/blocked/lib.sh`."""
    for variable in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        candidate = os.environ.get(variable, "")
        if candidate and pathlib.Path(candidate).is_dir():
            return candidate
    properties = root / "android/local.properties"
    if properties.is_file():
        for line in properties.read_text(encoding="utf-8").splitlines():
            if line.startswith("sdk.dir="):
                candidate = line.split("=", 1)[1].strip()
                if candidate and pathlib.Path(candidate).is_dir():
                    return candidate
    return None


def find_apksigner(root: pathlib.Path = ROOT) -> str | None:
    """The pinned build-tools `apksigner`, or None.

    A bare `apksigner` is usually not on PATH, so the pinned SDK is consulted
    the same way the release job consults it; the build-tools version comes
    from `android/toolchain.properties` so this never silently reads a
    certificate with a different tool than CI does.
    """
    explicit = shutil.which("apksigner")
    if explicit:
        return explicit
    sdk = android_sdk_root(root)
    if not sdk:
        return None
    pinned = root / "scripts/android-toolchain.py"
    version = ""
    if pinned.is_file():
        try:
            version = subprocess.run(
                [sys.executable, str(pinned), "get", "android.build.tools"],
                capture_output=True, text=True, timeout=60, check=False,
            ).stdout.strip()
        except (OSError, subprocess.SubprocessError):
            version = ""
    candidates = []
    if version:
        candidates.append(pathlib.Path(sdk) / "build-tools" / version / "apksigner")
    build_tools = pathlib.Path(sdk) / "build-tools"
    if build_tools.is_dir():
        candidates += sorted(build_tools.glob("*/apksigner"), reverse=True)
    for candidate in candidates:
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)
    return None


def load_document(root: pathlib.Path = ROOT) -> dict:
    path = root / IDENTITY
    if not path.is_file():
        raise IdentityError(f"missing release signing identity: {IDENTITY}")
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise IdentityError(f"{IDENTITY} is not valid JSON: {error}") from error
    if not isinstance(document, dict):
        raise IdentityError(f"{IDENTITY} must hold a JSON object")
    return document


def document_problems(document: dict) -> list[str]:
    """Shape rules: the state is declared, never implied by a null."""
    problems: list[str] = []
    if document.get("schema_version") != SCHEMA_VERSION:
        problems.append(
            f"{IDENTITY}: schema_version must be {SCHEMA_VERSION}, "
            f"found {document.get('schema_version')!r}"
        )
    status = document.get("status")
    if status not in STATUSES:
        problems.append(f"{IDENTITY}: status {status!r} must be one of {list(STATUSES)}")
    if document.get("encoding") != ENCODING:
        problems.append(f"{IDENTITY}: encoding must be {ENCODING!r}")
    expected = document.get("expected_apk_certificate_sha256")
    if status == "established":
        if not isinstance(expected, str) or not HEX64.fullmatch(expected):
            problems.append(
                f"{IDENTITY}: status=established requires a 64-char lowercase hex "
                f"expected_apk_certificate_sha256, found {expected!r}"
            )
        if not document.get("established_from"):
            problems.append(
                f"{IDENTITY}: status=established must say which release established it"
            )
    elif status == "pending":
        if expected is not None:
            problems.append(
                f"{IDENTITY}: status=pending must not carry a digest, found {expected!r}"
            )
    breaks = document.get("historical_break")
    if not isinstance(breaks, list) or not breaks:
        problems.append(f"{IDENTITY}: historical_break must list the published keys that differ")
    else:
        seen: set[str] = set()
        for index, entry in enumerate(breaks):
            if not isinstance(entry, dict):
                problems.append(f"{IDENTITY}: historical_break[{index}] must be an object")
                continue
            digest = entry.get("apk_certificate_sha256", "")
            if not isinstance(digest, str) or not HEX64.fullmatch(digest):
                problems.append(
                    f"{IDENTITY}: historical_break[{index}] needs a 64-char lowercase hex digest"
                )
            elif digest in seen:
                problems.append(
                    f"{IDENTITY}: historical_break[{index}] repeats digest {digest[:12]}..; "
                    "the point of this list is that they differ"
                )
            else:
                seen.add(digest)
            for field in ("release_tag", "signer_dn", "cause", "effect"):
                if not str(entry.get(field, "")).strip():
                    problems.append(f"{IDENTITY}: historical_break[{index}] is missing {field!r}")
    if not str(document.get("upgrade_consequence", "")).strip():
        problems.append(f"{IDENTITY}: upgrade_consequence must state what users must do")
    return problems


def run_digest_command(
    argv: list[str], label: str, environment: dict[str, str] | None = None
) -> str:
    try:
        completed = subprocess.run(
            argv, capture_output=True, text=True, timeout=180, check=False,
            env=environment if environment is not None else tool_environment(),
        )
    except (OSError, subprocess.SubprocessError) as error:
        raise IdentityError(f"cannot run {label}: {error}") from error
    if completed.returncode != 0:
        raise IdentityError(
            f"{label} failed (rc={completed.returncode}): {completed.stderr.strip()[:300]}"
        )
    return completed.stdout


def apk_digest(apksigner: str, apk: pathlib.Path) -> str:
    """The SHA-256 of the APK's signer certificate, normalized."""
    if not apk.is_file():
        raise IdentityError(f"APK does not exist: {apk}")
    out = run_digest_command([apksigner, "verify", "--print-certs", str(apk)], "apksigner")
    for line in out.splitlines():
        if "digest" not in line:
            continue
        digest = extract_digest(line)
        if digest:
            return digest
    raise IdentityError(f"apksigner printed no parseable SHA-256 certificate digest for {apk}")


def keystore_digest(keytool: str, keystore: pathlib.Path, alias: str, storepass: str) -> str:
    """The SHA-256 of a keystore alias, normalized; keytool prints it colon-grouped."""
    if not keystore.is_file():
        raise IdentityError(f"keystore does not exist: {keystore}")
    environment = tool_environment()
    # `-storepass:env` keeps the password out of argv, where any local process
    # could read it from `ps`; passing it as an argument - which is what this
    # script used to do - leaks the store secret into the process list on every
    # signing verification.
    environment["MUSICFROG_KEYSTORE_PASSWORD"] = storepass
    out = run_digest_command(
        [keytool, "-list", "-v", "-keystore", str(keystore), "-alias", alias,
         "-storepass:env", "MUSICFROG_KEYSTORE_PASSWORD"],
        "keytool",
        environment,
    )
    for line in out.splitlines():
        digest = extract_digest(line)
        if digest:
            return digest
    raise IdentityError("keytool printed no parseable SHA256 fingerprint for that alias")


def verify_release(
    root: pathlib.Path,
    apksigner: str,
    apks: list[tuple[str, pathlib.Path]],
    reader=None,
) -> list[str]:
    """The job may publish only artefacts signed by the recorded certificate.

    `reader` injects the digest source so the gate itself is testable without a
    keystore, an APK or a JDK, the way `neutral-release-guard` injects its
    runner and probe.
    """
    reader = reader or (lambda tool, path: apk_digest(tool, path))
    document = load_document(root)
    problems = document_problems(document)
    if problems:
        return problems
    if document["status"] == "pending":
        return [
            f"{IDENTITY}: status is pending, so this release has no recorded signing "
            "identity; publish nothing rather than publish unverifiable APKs"
        ]
    expected = document["expected_apk_certificate_sha256"]
    if not apks:
        return [f"{IDENTITY}: status=established but no APK was given to verify"]
    for product, path in apks:
        try:
            digest = reader(apksigner, path)
        except IdentityError as error:
            problems.append(str(error))
            continue
        if digest != expected:
            problems.append(
                f"{product} APK is signed by {digest[:16]}.. but the recorded release "
                f"identity is {expected[:16]}..; this build is not a release of this project"
            )
    return problems


def record_from_keystore(
    root: pathlib.Path,
    keystore: pathlib.Path,
    alias: str,
    cross_check_apk: pathlib.Path | None = None,
    apksigner: str | None = None,
    *,
    store_reader=None,
    apk_reader=None,
    jdk_finder=None,
) -> int:
    """Record the persistent keystore as the one release identity.

    The digest must come from the *keystore*, not from an APK. Reading it off a
    published APK would enshrine whatever key happened to sign that file - which
    is exactly how the throwaway CI certificate could have been promoted into a
    permanent identity. `--cross-check-apk` is allowed only as a confirmation
    that the keystore really is the key behind a release the user vouches for.

    The three readers are injectable so the recording rules are testable without
    a keystore, an APK or a JDK, the way `neutral-release-guard` injects its
    runner and probe.
    """
    storepass = os.environ.get("RELEASE_KEYSTORE_PASSWORD", "")
    if not storepass:
        raise IdentityError(
            "RELEASE_KEYSTORE_PASSWORD is not set; the identity is read from the "
            "keystore the user holds, and its password arrives through the environment"
        )
    store_reader = store_reader or keystore_digest
    apk_reader = apk_reader or apk_digest
    if store_reader is keystore_digest:
        # The real reader shells out, so it needs a JDK; an injected fake does not.
        directory = (jdk_finder or java_bin)()
        if not directory:
            raise IdentityError("no JDK with keytool was found")
        keytool = str(pathlib.Path(directory) / "keytool")
    else:
        keytool = "keytool"
    digest = store_reader(keytool, keystore, alias, storepass)

    provenance: dict[str, str] = {
        "recorded_at": dt.date.today().isoformat(),
        "source": "keystore certificate read with keytool",
    }
    if cross_check_apk is not None:
        if not apksigner:
            raise IdentityError("--cross-check-apk needs an apksigner")
        apk_side = apk_reader(apksigner, cross_check_apk)
        if apk_side != digest:
            raise IdentityError(
                f"the keystore is {digest[:16]}.. but {cross_check_apk.name} is signed by "
                f"{apk_side[:16]}..; this keystore did not sign that release"
            )
        provenance["cross_checked_apk"] = str(cross_check_apk)

    path = root / IDENTITY
    document = json.loads(path.read_text(encoding="utf-8"))
    current = document.get("expected_apk_certificate_sha256")
    if document["status"] == "established" and current != digest:
        raise IdentityError(
            f"identity already established as {str(current)[:16]}..; refusing to overwrite it "
            f"with {digest[:16]}.. - rotate deliberately by editing {IDENTITY} and its "
            "historical_break list, never implicitly through a command line"
        )
    document["status"] = "established"
    document["expected_apk_certificate_sha256"] = digest
    document["established_from"] = provenance
    path.write_text(json.dumps(document, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"release signing identity established: {digest}")
    return 0


def parse_apk(value: str) -> tuple[str, pathlib.Path]:
    product, separator, path = value.partition("=")
    if not separator or not product or not path:
        raise argparse.ArgumentTypeError("--apk must use PRODUCT=PATH")
    return product, pathlib.Path(path)


def resolve_apksigner(explicit: str) -> str:
    """The caller's `--apksigner`, or the pinned SDK's own."""
    tool = explicit if explicit and explicit != "apksigner" else (find_apksigner() or "")
    if not tool:
        raise IdentityError("no apksigner found; pass --apksigner PATH or install the pinned SDK")
    return tool


def release_notes_section(document: dict) -> str:
    """Render the upgrade warning straight from the identity ledger.

    Releases signed by different certificates cannot be upgraded over one
    another, and that is irreversible, so it has to appear in the release notes.
    Generating the text here keeps `signing-identity.json` the only place those
    digests live: a hand-copied paragraph in the workflow would drift the moment
    another version is added to the list.
    """
    breaks = document.get("historical_break") or []
    if not breaks:
        return ""
    lines = [
        "### Android upgrade note",
        "",
        "These published APKs were signed by **different certificates**, so Android "
        "refuses to install a newer one over an older one "
        "(`INSTALL_FAILED_UPDATE_INCOMPATIBLE`). If you are on one of them and it is "
        "not the newest, uninstall it first — this clears app data — then install the "
        "current release.",
        "",
    ]
    for entry in breaks:
        lines.append(
            f"- `{entry['release_tag']}` — signed by `{entry['signer_dn']}` "
            f"(certificate SHA-256 `{entry['apk_certificate_sha256'][:16]}…`)"
        )
    lines += [
        "",
        "The signing identity for future releases is fixed and recorded in "
        "`release/signing-identity.json`; the release job publishes nothing unless "
        "every APK carries it.",
    ]
    return "\n".join(lines) + "\n"


class temporary_repository:
    """A throwaway repository root holding one identity file."""

    def __enter__(self):
        self._temp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self._temp.name)
        (self.root / IDENTITY).parent.mkdir(parents=True, exist_ok=True)
        return self.root

    def __exit__(self, *exc):
        self._temp.cleanup()
        return False


class suppressed_stdout:
    """Keep a function's success line out of the structure-gate log."""

    def __enter__(self):
        self._saved = sys.stdout
        sys.stdout = io.StringIO()
        return self

    def __exit__(self, *exc):
        sys.stdout = self._saved
        return False


def write_document(root: pathlib.Path, document: dict) -> None:
    (root / IDENTITY).write_text(json.dumps(document, indent=2), encoding="utf-8")


class SelfTest(unittest.TestCase):
    def document(self, **overrides) -> dict:
        base = {
            "schema_version": SCHEMA_VERSION,
            "note": "n",
            "status": "pending",
            "expected_apk_certificate_sha256": None,
            "digest_algorithm": "SHA-256",
            "encoding": ENCODING,
            "established_from": None,
            "historical_break": [
                {"release_tag": "v1", "signer_dn": "CN=Debug", "apk_certificate_sha256": "a" * 64,
                 "cause": "c", "effect": "e"},
                {"release_tag": "v2", "signer_dn": "CN=Throwaway", "apk_certificate_sha256": "b" * 64,
                 "cause": "c", "effect": "e"},
            ],
            "upgrade_consequence": "uninstall first",
        }
        base.update(overrides)
        return base

    def test_the_real_file_is_consistent(self) -> None:
        self.assertEqual(document_problems(load_document()), [])

    def test_pending_must_not_carry_a_digest(self) -> None:
        self.assertTrue(any("must not carry a digest" in p for p in
                            document_problems(self.document(expected_apk_certificate_sha256="c" * 64))))

    def test_established_needs_a_normalized_digest(self) -> None:
        problems = document_problems(
            self.document(status="established", expected_apk_certificate_sha256="CC:DD",
                          established_from="v3")
        )
        self.assertTrue(any("lowercase hex" in p for p in problems), problems)

    def test_established_needs_its_origin(self) -> None:
        self.assertTrue(
            any("must say which release" in p for p in
                document_problems(self.document(status="established",
                                                expected_apk_certificate_sha256="c" * 64)))
        )

    def test_a_duplicated_historical_digest_is_rejected(self) -> None:
        same = "d" * 64
        breaks = [
            {"release_tag": "v1", "signer_dn": "A", "apk_certificate_sha256": same, "cause": "c", "effect": "e"},
            {"release_tag": "v2", "signer_dn": "B", "apk_certificate_sha256": same, "cause": "c", "effect": "e"},
        ]
        self.assertTrue(any("repeats digest" in p for p in
                            document_problems(self.document(historical_break=breaks))))

    def test_both_tools_agree_after_normalization(self) -> None:
        keytool_style = "\t SHA256: 02:40:4F:C6:85:53:92:2D:EA:A8:CF:38:49:CB:98:3E:18:67:C6:BB:3B:7E:F5:FE:DC:B1:95:FC:E7:A3:F8:76\n"
        apksigner_style = "Signer #1 certificate SHA-256 digest: 02404fc68553922deaa8cf3849cb983e1867c6bb3b7ef5fedcb195fce7a3f876\n"
        from_keytool = normalize(keytool_style.split("SHA256:", 1)[1])
        from_apksigner = normalize(apksigner_style.split(":", 1)[1])
        self.assertEqual(from_keytool, from_apksigner)
        self.assertTrue(HEX64.fullmatch(from_keytool))

    def test_every_apksigner_label_shape_parses(self) -> None:
        """build-tools renames this line; the parser must not care.

        36.x prints `Signer #1 certificate SHA-256 digest:`, 37.x prints
        `V2 Signer: certificate SHA-256 digest:` and a v3 signer prints
        `V3.0 Signer: certificate SHA-256 digest:`. The evidence script was
        anchored on the 36.x literal and returned nothing on the pinned 37.x,
        which read as "apksigner could not read the certificate".
        """
        want = "02404fc68553922deaa8cf3849cb983e1867c6bb3b7ef5fedcb195fce7a3f876"
        for line in (
            f"Signer #1 certificate SHA-256 digest: {want}",
            f"V2 Signer: certificate SHA-256 digest: {want}",
            f"V3.0 Signer: certificate SHA-256 digest: {want}",
            f"\t SHA256: {':'.join(want[i:i + 2].upper() for i in range(0, 64, 2))}",
        ):
            self.assertEqual(extract_digest(line), want, line)

    def test_a_label_like_word_cannot_leak_into_the_digest(self) -> None:
        """`certificate` is itself hex-lookalike, so a naive split corrupts it.

        Splitting on the first colon of `V2 Signer: certificate SHA-256 digest:`
        yields `certificate SHA-256 digest`, and stripping non-hex characters
        from that produces a plausible 38-char string instead of an error.
        """
        self.assertIsNone(extract_digest("V2 Signer: certificate"))
        self.assertIsNone(extract_digest("V2 Signer: certificate SHA-256 digest: zz"))
        self.assertIsNone(extract_digest("V2 Signer: certificate SHA-1 digest: abc"))
        self.assertIsNone(extract_digest("V2 Signer: certificate SHA-256 digest: 02404f"))

    def test_a_short_digest_is_not_accepted_as_sha256(self) -> None:
        self.assertIsNone(extract_digest("SHA-256 digest: " + "ab" * 20))
        self.assertEqual(extract_digest("SHA-256 digest: " + "ab" * 32), "ab" * 32)

    def test_compare_without_normalization_is_the_bug(self) -> None:
        raw_keytool = "02:40:4F:C6"
        raw_apksigner = "02404fc6"
        self.assertNotEqual(raw_keytool, raw_apksigner)
        self.assertEqual(normalize(raw_keytool), normalize(raw_apksigner))

    def test_pending_blocks_verification(self) -> None:
        with temporary_repository() as root:
            write_document(root, self.document())
            problems = verify_release(root, "/nonexistent/apksigner", [("compose", pathlib.Path("x.apk"))])
        self.assertTrue(any("status is pending" in p for p in problems), problems)

    def test_established_accepts_the_matching_certificate(self) -> None:
        want = "e" * 64
        with temporary_repository() as root:
            write_document(
                root,
                self.document(status="established",
                              expected_apk_certificate_sha256=want,
                              established_from="v0.70.0"),
            )
            problems = verify_release(
                root, "apksigner", [("compose", pathlib.Path("a.apk"))],
                reader=lambda tool, path: want,
            )
        self.assertEqual(problems, [])

    def test_established_rejects_a_different_certificate(self) -> None:
        """A build signed by any other key must never reach publication."""
        with temporary_repository() as root:
            write_document(
                root,
                self.document(status="established",
                              expected_apk_certificate_sha256="e" * 64,
                              established_from="v0.70.0"),
            )
            problems = verify_release(
                root, "apksigner", [("compose", pathlib.Path("a.apk"))],
                reader=lambda tool, path: "a" * 64,
            )
        self.assertTrue(any("not a release of this project" in p for p in problems), problems)

    def test_established_still_requires_apks(self) -> None:
        with temporary_repository() as root:
            write_document(
                root,
                self.document(status="established",
                              expected_apk_certificate_sha256="e" * 64,
                              established_from="v0.70.0"),
            )
            problems = verify_release(root, "apksigner", [])
        self.assertTrue(any("no APK was given" in p for p in problems), problems)

    def test_a_digest_read_failure_is_a_problem_not_a_pass(self) -> None:
        def broken(_tool, _path):
            raise IdentityError("apksigner died")

        with temporary_repository() as root:
            write_document(
                root,
                self.document(status="established",
                              expected_apk_certificate_sha256="e" * 64,
                              established_from="v0.70.0"),
            )
            problems = verify_release(root, "apksigner", [("compose", pathlib.Path("a.apk"))],
                                      reader=broken)
        self.assertEqual(problems, ["apksigner died"])

    def test_recording_needs_the_store_password(self) -> None:
        """Without a password there is no keystore read, so no identity."""
        saved = os.environ.pop("RELEASE_KEYSTORE_PASSWORD", None)
        self.addCleanup(restore_env, "RELEASE_KEYSTORE_PASSWORD", saved)
        with temporary_repository() as root:
            write_document(root, self.document())
            with self.assertRaises(IdentityError) as caught:
                record_from_keystore(root, root / "absent.jks", "infiltrator-release")
        self.assertIn("RELEASE_KEYSTORE_PASSWORD", str(caught.exception))

    def test_recording_refuses_to_rotate_the_identity_quietly(self) -> None:
        """A new key must be a deliberate edit, never a command-line surprise."""
        os.environ["RELEASE_KEYSTORE_PASSWORD"] = "p"
        self.addCleanup(os.environ.pop, "RELEASE_KEYSTORE_PASSWORD", None)
        with temporary_repository() as root:
            write_document(
                root,
                self.document(status="established",
                              expected_apk_certificate_sha256="e" * 64,
                              established_from="v0.70.0"),
            )
            with self.assertRaises(IdentityError) as caught:
                record_from_keystore(
                    root, root / "k.jks", "alias",
                    store_reader=lambda *args: "a" * 64,
                )
            # A refused rotation must leave the file untouched, so this is read
            # while the temporary repository still exists.
            self.assertEqual(
                load_document(root)["expected_apk_certificate_sha256"], "e" * 64
            )
        self.assertIn("refusing to overwrite", str(caught.exception))

    def test_a_cross_check_apk_signed_elsewhere_is_refused(self) -> None:
        os.environ["RELEASE_KEYSTORE_PASSWORD"] = "p"
        self.addCleanup(os.environ.pop, "RELEASE_KEYSTORE_PASSWORD", None)
        with temporary_repository() as root:
            write_document(root, self.document())
            with self.assertRaises(IdentityError) as caught:
                record_from_keystore(
                    root, root / "k.jks", "alias", root / "old.apk", "apksigner",
                    store_reader=lambda *args: "b" * 64,
                    apk_reader=lambda *args: "c" * 64,
                )
        self.assertIn("did not sign that release", str(caught.exception))

    def test_recording_from_the_keystore_establishes_the_identity(self) -> None:
        os.environ["RELEASE_KEYSTORE_PASSWORD"] = "p"
        self.addCleanup(os.environ.pop, "RELEASE_KEYSTORE_PASSWORD", None)
        digest = "9" * 64
        with temporary_repository() as root:
            write_document(root, self.document())
            with suppressed_stdout():
                record_from_keystore(
                    root, root / "k.jks", "alias",
                    store_reader=lambda *args: digest,
                )
            document = json.loads((root / IDENTITY).read_text(encoding="utf-8"))
        self.assertEqual(document["status"], "established")
        self.assertEqual(document["expected_apk_certificate_sha256"], digest)
        # The provenance must say the number came from a keystore, not an APK.
        self.assertIn("keystore", document["established_from"]["source"])

    def test_the_upgrade_note_is_generated_from_the_ledger(self) -> None:
        """The release-note warning must not be a hand-copied second source."""
        text = release_notes_section(load_document())
        self.assertIn("INSTALL_FAILED_UPDATE_INCOMPATIBLE", text)
        for entry in load_document()["historical_break"]:
            self.assertIn(entry["release_tag"], text)
            self.assertIn(entry["apk_certificate_sha256"][:16], text)

    def test_no_breaks_means_no_warning(self) -> None:
        self.assertEqual(release_notes_section(self.document(historical_break=[])), "")

    def test_a_broken_document_is_reported_before_verifying(self) -> None:
        with temporary_repository() as root:
            write_document(root, self.document(status="whatever"))
            problems = verify_release(root, "/nonexistent/apksigner", [])
        self.assertTrue(any("must be one of" in p for p in problems), problems)


def restore_env(name: str, value: str | None) -> None:
    """Put a variable back, including the case where it was absent."""
    if value is None:
        os.environ.pop(name, None)
    else:
        os.environ[name] = value


def self_test() -> int:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(SelfTest)
    result = unittest.TextTestRunner(verbosity=1).run(suite)
    if not result.wasSuccessful():
        return 1
    print("release signing identity self-test: PASS")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="validate the recorded identity")
    parser.add_argument("--verify", action="store_true", help="check built APKs against it")
    parser.add_argument("--record", action="store_true",
                        help="establish the identity from the persistent keystore "
                             "(needs --keystore, --alias and RELEASE_KEYSTORE_PASSWORD)")
    parser.add_argument("--keystore", metavar="PATH", help="keystore to record as the release identity")
    parser.add_argument("--alias", default="infiltrator-release", help="key alias inside that keystore")
    parser.add_argument("--cross-check-apk", metavar="PATH",
                        help="optional: assert this release APK was signed by that keystore")
    parser.add_argument("--apk-digest", metavar="PATH", help="print the normalized signer digest of an APK")
    parser.add_argument("--keystore-digest", nargs=2, metavar=("KEYSTORE", "ALIAS"),
                        help="print the normalized certificate digest of a keystore alias; "
                        "the store password comes from RELEASE_KEYSTORE_PASSWORD, never argv, "
                        "so it cannot appear in another process's command line")
    parser.add_argument("--apksigner", default="apksigner")
    parser.add_argument("--apk", action="append", type=parse_apk, default=[])
    parser.add_argument("--release-notes-section", action="store_true",
                        help="print the Android upgrade note generated from the ledger")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        return self_test()
    try:
        if args.release_notes_section:
            sys.stdout.write(release_notes_section(load_document(ROOT)))
            return 0
        if args.apk_digest:
            print(apk_digest(resolve_apksigner(args.apksigner), pathlib.Path(args.apk_digest)))
            return 0
        if args.keystore_digest:
            keystore, alias = args.keystore_digest
            storepass = os.environ.get("RELEASE_KEYSTORE_PASSWORD", "")
            if not storepass:
                raise IdentityError(
                    "RELEASE_KEYSTORE_PASSWORD is not set; the store password is read "
                    "from the environment so it never appears in a process list"
                )
            directory = java_bin()
            if not directory:
                raise IdentityError("no JDK with keytool was found")
            print(keystore_digest(str(pathlib.Path(directory) / "keytool"),
                                  pathlib.Path(keystore), alias, storepass))
            return 0
        if args.record:
            if not args.keystore:
                print("--record needs --keystore PATH", file=sys.stderr)
                return 2
            checker = None
            if args.cross_check_apk:
                checker = resolve_apksigner(args.apksigner)
            return record_from_keystore(
                ROOT, pathlib.Path(args.keystore), args.alias,
                pathlib.Path(args.cross_check_apk) if args.cross_check_apk else None,
                checker,
            )
        if args.verify:
            problems = verify_release(ROOT, resolve_apksigner(args.apksigner), args.apk)
        else:
            problems = document_problems(load_document(ROOT))
    except (IdentityError, OSError, json.JSONDecodeError) as error:
        print(f"release signing identity: {error}", file=sys.stderr)
        return 1
    if problems:
        for problem in problems:
            print(f"release signing identity: {problem}", file=sys.stderr)
        return 1
    document = load_document(ROOT)
    print(
        f"release signing identity: OK (status={document['status']}, "
        f"{len(document.get('historical_break', []))} published keys disclosed)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

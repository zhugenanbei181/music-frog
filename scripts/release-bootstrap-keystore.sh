#!/usr/bin/env bash
# Mint the persistent self-signed Android release key, outside the repository.
#
# Android release signing keys are self-signed by design: there is no CA to buy
# and no certificate authority that can issue one. What matters is only that the
# *same* key signs every release, because Android refuses an update whose signer
# differs from the installed app's (INSTALL_FAILED_UPDATE_INCOMPATIBLE).
#
# This repository is PUBLIC. So:
#   * the key and its password live OUTSIDE the working tree, by default under
#     `$HOME/.local/share/musicfrog-release` (override with MUSICFROG_RELEASE_DIR).
#     `.gitignore` is not a safety boundary here - `git add -f` defeats it - so the
#     key is simply never placed where it could be staged;
#   * `release-signing-material-guard.py` still fails the structure gate if a
#     key-shaped file is ever tracked, and if the ignore rules stop matching, so
#     a copy made by hand into the tree is caught rather than shipped;
#   * the password is generated and written to a file, never echoed, never
#     printed, and never passed on a command line - it would otherwise land in
#     shell history, CI logs or a transcript. `keytool -storepass:env` keeps it
#     out of the process arguments, where any local process could read it.
#   * only the certificate digest - public information, readable from any
#     published APK with `apksigner verify --print-certs` - is recorded in
#     `release/signing-identity.json`, which IS committed.
#
# Run once. Back the two files up offline; losing them means every installed
# user must uninstall before the next update.
set -euo pipefail

REPO_ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

umask 077
if [ -n "${MUSICFROG_RELEASE_DIR:-}" ]; then
    # An explicit override is honoured verbatim: the emptiness check below must
    # be able to see an empty override rather than silently falling back to the
    # default and writing a key somewhere the caller did not ask for.
    RELEASE_DIR="$MUSICFROG_RELEASE_DIR"
else
    RELEASE_DIR="$HOME/.local/share/musicfrog-release"
fi
case "$RELEASE_DIR" in
    "$REPO_ROOT"|"$REPO_ROOT"/*)
        printf '[release-bootstrap-keystore] refusing to store the release key inside the working tree (%s)\n' "$RELEASE_DIR" >&2
        printf '  This repository is public. Keep the key outside it; the guard rejects\n' >&2
        printf '  any tracked key file, but a path outside the tree cannot be staged.\n' >&2
        exit 1
        ;;
esac
case "$RELEASE_DIR" in
    ""|"/"|"/home"|"/usr"|"/var"|"/etc"|"$HOME")
        printf '[release-bootstrap-keystore] refusing an unsafe release directory: %q\n' "$RELEASE_DIR" >&2
        printf '  An empty or relative value resolves against the current directory,\n' >&2
        printf '  which is this repository when run from it; a shared top-level directory\n' >&2
        printf '  scatters the key and its password so "back up the key" has no meaning.\n' >&2
        exit 1
        ;;
esac
case "$RELEASE_DIR" in
    /*)
        ;;
    *)
        printf '[release-bootstrap-keystore] refusing a relative release directory: %q\n' "$RELEASE_DIR" >&2
        printf '  Use an absolute path.\n' >&2
        exit 1
        ;;
esac
KEYSTORE="$RELEASE_DIR/musicfrog-release.jks"
PASSWORD_FILE="$RELEASE_DIR/musicfrog-release.password"
ALIAS="infiltrator-release"
VALIDITY_DAYS=36500  # 100 years: Play requires >25, and rotation breaks upgrades
KEYALG="RSA"
KEYSIZE=4096
SIGALG="SHA256withRSA"
# The subject is cosmetic - Android pins the certificate, not the DN - so anyone
# may copy this string. `release/signing-identity.json` records the real identity.
DNAME="CN=MusicFrog Infiltrator, OU=Release, O=MusicFrog, C=CN"

if [ -e "$KEYSTORE" ]; then
    printf '[release-bootstrap-keystore] refusing to overwrite an existing keystore: %s\n' "$KEYSTORE" >&2
    printf '  Rotating a release key is a deliberate act: it strands every installed\n' >&2
    printf '  app. Delete the file first only if you mean that, then re-record the\n' >&2
    printf '  identity with scripts/release_signing_identity.py --record.\n' >&2
    exit 1
fi

JAVA_BIN=""
for candidate in "${JAVA_HOME:-}/bin" "$HOME/android-tools-bevy/jdk/bin"; do
    if [ -n "$candidate" ] && [ -x "$candidate/keytool" ]; then
        JAVA_BIN="$candidate"
        break
    fi
done
if [ -z "$JAVA_BIN" ]; then
    if command -v keytool >/dev/null 2>&1; then
        JAVA_BIN="$(dirname "$(command -v keytool)")"
    else
        printf '[release-bootstrap-keystore] no JDK with keytool found; set JAVA_HOME\n' >&2
        exit 1
    fi
fi

mkdir -p "$RELEASE_DIR"
chmod 700 "$RELEASE_DIR"
if [ -e "$PASSWORD_FILE" ]; then
    printf '[release-bootstrap-keystore] refusing to overwrite an existing password file: %s\n' "$PASSWORD_FILE" >&2
    exit 1
fi

# 32 bytes of entropy, written straight to the file: the value never appears in
# this shell's arguments, output, or history.
openssl rand -base64 32 | tr -d '\n=' > "$PASSWORD_FILE"
chmod 600 "$PASSWORD_FILE"

RELEASE_KEYSTORE_PASSWORD="$(cat "$PASSWORD_FILE")"
export RELEASE_KEYSTORE_PASSWORD
"$JAVA_BIN/keytool" -genkeypair \
    -keystore "$KEYSTORE" \
    -storepass:env RELEASE_KEYSTORE_PASSWORD \
    -keypass:env RELEASE_KEYSTORE_PASSWORD \
    -alias "$ALIAS" \
    -keyalg "$KEYALG" \
    -keysize "$KEYSIZE" \
    -sigalg "$SIGALG" \
    -validity "$VALIDITY_DAYS" \
    -dname "$DNAME"
test -s "$KEYSTORE"
chmod 600 "$KEYSTORE"

# Record the public certificate digest as the one release identity. This is the
# only value that is committed; the key and password stay outside the tree.
# The password must stay exported until here: --record reads the keystore, and
# unsetting it after keytool killed the recording half of the run while the key
# already existed, leaving a key on disk that nothing vouched for.
if ! python3 scripts/release_signing_identity.py \
    --record --keystore "$KEYSTORE" --alias "$ALIAS"; then
    printf '[release-bootstrap-keystore] FAILED to record the identity from %s\n' "$KEYSTORE" >&2
    printf '  The key exists but release/signing-identity.json still says pending;\n' >&2
    printf '  fix the cause and re-run --record, or delete this key deliberately.\n' >&2
    exit 1
fi

# Nothing after this point needs the password, so it leaves the environment here.
unset RELEASE_KEYSTORE_PASSWORD

printf '\n[release-bootstrap-keystore] done. Files (outside the repository; never commit them):\n'
printf '  keystore : %s\n' "$KEYSTORE"
printf '  password : %s\n' "$PASSWORD_FILE"
printf '  Back both up offline now: losing them means every installed app must be\n'
printf '  uninstalled before the next update can install.\n'
printf '\nUpload them as the four repository secrets, then tag a release:\n'
printf '  K="$(cat %s)"\n' "$PASSWORD_FILE"
printf '  gh secret set RELEASE_KEYSTORE_BASE64 -b "$(base64 -w0 %s)"\n' "$KEYSTORE"
printf '  gh secret set RELEASE_KEYSTORE_PASSWORD -b "$K"\n'
printf '  gh secret set RELEASE_KEY_ALIAS -b %q\n' "$ALIAS"
printf '  gh secret set RELEASE_KEY_PASSWORD -b "$K"\n'
printf '  unset K\n'

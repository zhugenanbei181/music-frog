#!/usr/bin/env bash
# Builds a Linux AppImage for a registered Infiltrator UI.
#
# The product identity (binary name, package id, icon and desktop entry)
# comes from the product identity registry and from nowhere else: APP_PRODUCT
# only selects which registered desktop product is packaged.
#
#   APP_PRODUCT    registered desktop product to package (default nsh)
#   BIN_PATH       the release binary to package
#   OUTPUT_PATH    where the AppImage is written (default: dist/<prefix>-Linux-<arch>.AppImage)
#   APPIMAGE_ARCH  target architecture: x86_64 | aarch64 (default x86_64)
#   APPIMAGE_TOOLCHAIN_CACHE_DIR  where the verified toolchain is cached
#                                 (default: target/appimagetool)
#
# The packaging toolchain is pinned, never floating. Upstream ships its
# newest appimagetool and its newest type 2 runtime under rolling
# "continuous" tags whose assets are replaced in place, so both are locked
# by SHA-256 in appimage-toolchain.json, which also records how the pinned
# versions were selected from the upstream release metadata. The tool is
# downloaded once into a cache beside the build output and reused after
# that, and the runtime is handed over through --runtime-file so the tool
# never downloads the floating runtime on its own.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
BIN_PATH="${1:-target/release/infiltrator-nsh}"
APP_PRODUCT="${APP_PRODUCT:-nsh}"
identity_value() {
    python3 "$REPO_ROOT/scripts/product_identity.py" --get "desktop.$APP_PRODUCT.$1"
}

# The AppImage arch label, the mihomo kernel target and the Debian multiarch
# tuple must move together; a mismatch silently ships an x86_64 kernel inside
# an arm64 image.
APPIMAGE_ARCH="${APPIMAGE_ARCH:-x86_64}"
case "$APPIMAGE_ARCH" in
    x86_64)
        KERNEL_TARGET="x86_64-unknown-linux-gnu"
        MULTIARCH="x86_64-linux-gnu"
        ;;
    aarch64)
        KERNEL_TARGET="aarch64-unknown-linux-gnu"
        MULTIARCH="aarch64-linux-gnu"
        ;;
    *)
        echo "Error: unsupported AppImage architecture: $APPIMAGE_ARCH" >&2
        exit 1
        ;;
esac

APP_BIN="$(identity_value binary_name)"
APP_PKG="$(identity_value linux_package_id)"
APP_DESKTOP="$(identity_value linux_desktop_file)"
APP_ICON="$(identity_value icon_png)"
OUTPUT_PATH="${2:-dist/$(identity_value release_artifact_prefix)-Linux-${APPIMAGE_ARCH}.AppImage}"
ICON_PATH="$REPO_ROOT/$APP_ICON"

if [ ! -f "$BIN_PATH" ]; then
    echo "Error: Binary not found at $BIN_PATH" >&2
    exit 1
fi

# Apply the same ABI preflight even when CI calls this builder directly.
# Nothing is staged and no tool assets are fetched before it passes.
python3 "$REPO_ROOT/packaging/linux/verify-linux-artifacts.py" \
    --arch "$APPIMAGE_ARCH" --binary "$BIN_PATH"

LOCK_FILE="$REPO_ROOT/packaging/linux/appimage/appimage-toolchain.json"
TOOL_CACHE_DIR="${APPIMAGE_TOOLCHAIN_CACHE_DIR:-$REPO_ROOT/target/appimagetool}"

lock_value() {
    python3 - "$LOCK_FILE" "$1" <<'PY'
import json
import sys

lock_path, dotted_path = sys.argv[1], sys.argv[2]
with open(lock_path, encoding="utf-8") as handle:
    node = json.load(handle)
try:
    for key in dotted_path.split("."):
        node = node[key]
except (KeyError, TypeError):
    sys.stderr.write(f"the toolchain lock has no entry for {dotted_path}\n")
    raise SystemExit(1)
print(json.dumps(node) if isinstance(node, (dict, list)) else node)
PY
}

sha256_of() {
    sha256sum "$1" | cut -d' ' -f1
}

# Downloads an artifact unless the cache already holds a copy with the
# locked digest, and checks the digest before the artifact is put in place.
fetch_locked_asset() {
    local url="$1" destination="$2" expected_sha256="$3" expected_size="$4" label="$5"
    if [ -f "$destination" ]; then
        if [ "$(sha256_of "$destination")" = "$expected_sha256" ]; then
            echo "[build-appimage] $label: reusing the verified cache $destination"
            return 0
        fi
        echo "[build-appimage] $label: the cached copy does not match the lock, refetching"
        rm -f "$destination"
    fi
    mkdir -p "$(dirname "$destination")"
    local staged
    staged="$(mktemp "${destination}.part.XXXXXX")"
    echo "[build-appimage] $label: downloading $url"
    curl --fail --silent --show-error --location --retry 3 --output "$staged" "$url"
    local actual_sha256 actual_size
    actual_sha256="$(sha256_of "$staged")"
    actual_size="$(stat -c%s "$staged")"
    if [ "$actual_sha256" != "$expected_sha256" ]; then
        rm -f "$staged"
        echo "Error: $label digest $actual_sha256 does not match the locked $expected_sha256" >&2
        exit 1
    fi
    if [ "$actual_size" != "$expected_size" ]; then
        rm -f "$staged"
        echo "Error: $label size $actual_size does not match the locked $expected_size" >&2
        exit 1
    fi
    mv "$staged" "$destination"
}

# The runtime is the one artifact upstream signs. The signature is checked
# against the key fingerprint pinned in the lock, so a substituted key
# cannot vouch for a substituted runtime.
verify_runtime_signature() {
    local runtime="$1" signature="$2" pubkey="$3" expected_fingerprint="$4"
    if ! command -v gpg >/dev/null 2>&1; then
        echo "Error: gpg is required to verify the type 2 runtime signature" >&2
        exit 1
    fi
    local keyring="$TOOL_CACHE_DIR/gnupg"
    mkdir -p "$keyring"
    chmod 700 "$keyring"
    GNUPGHOME="$keyring" gpg --batch --quiet --import "$pubkey" >/dev/null 2>&1 || true
    local status_file error_file
    status_file="$(mktemp)"
    error_file="$(mktemp)"
    if ! GNUPGHOME="$keyring" gpg --batch --status-fd 1 --verify "$signature" "$runtime" \
        >"$status_file" 2>"$error_file"; then
        cat "$error_file" >&2
        rm -f "$status_file" "$error_file"
        echo "Error: the type 2 runtime signature does not verify" >&2
        exit 1
    fi
    local fingerprint
    fingerprint="$(awk '/^\[GNUPG:\] VALIDSIG /{print $3; exit}' "$status_file")"
    rm -f "$status_file" "$error_file"
    if [ "$fingerprint" != "$expected_fingerprint" ]; then
        echo "Error: the runtime was signed by $fingerprint, not by the pinned $expected_fingerprint" >&2
        exit 1
    fi
    echo "[build-appimage] runtime signature verified with $fingerprint"
}

# appimagetool embeds the runtime at the head of the AppImage and then fills
# the runtime's reserved .digest_md5 section with the MD5 of the payload. Every
# byte outside that one section must equal the locked runtime, which is what
# proves the build did not fall back to the floating runtime download. The
# section bounds are read from the locked runtime's own ELF section headers
# rather than assumed; the payload MD5 may contain zero bytes, so the number of
# differing bytes may be smaller than the section.
verify_embedded_runtime() {
    python3 - "$OUTPUT_PATH" "$RUNTIME_PATH" "$RUNTIME_SHA256" <<'PY'
import hashlib
import struct
import sys

appimage_path, runtime_path, expected_sha256 = sys.argv[1], sys.argv[2], sys.argv[3]

with open(runtime_path, "rb") as handle:
    runtime = handle.read()
if hashlib.sha256(runtime).hexdigest() != expected_sha256:
    sys.stderr.write("Error: the cached runtime no longer matches the lock\n")
    raise SystemExit(1)


def digest_section(data):
    """Return the (file offset, size) of the .digest_md5 section of an ELF file."""
    if data[:4] != b"\x7fELF":
        raise ValueError("the locked runtime is not an ELF file")
    if data[4] != 2:
        raise ValueError("only 64-bit runtimes are supported")
    endian = "<" if data[5] == 1 else ">"
    sh_off = struct.unpack_from(endian + "Q", data, 0x28)[0]
    sh_entsize = struct.unpack_from(endian + "H", data, 0x3A)[0]
    sh_num = struct.unpack_from(endian + "H", data, 0x3C)[0]
    sh_strndx = struct.unpack_from(endian + "H", data, 0x3E)[0]
    strtab_off = struct.unpack_from(endian + "Q", data, sh_off + sh_entsize * sh_strndx + 0x18)[0]
    for index in range(sh_num):
        base = sh_off + sh_entsize * index
        name_off = struct.unpack_from(endian + "I", data, base)[0]
        name = data[strtab_off + name_off:data.index(b"\x00", strtab_off + name_off)]
        if name != b".digest_md5":
            continue
        offset = struct.unpack_from(endian + "Q", data, base + 0x18)[0]
        size = struct.unpack_from(endian + "Q", data, base + 0x20)[0]
        return offset, size
    raise ValueError("the locked runtime has no .digest_md5 section")


try:
    field_offset, field_size = digest_section(runtime)
except ValueError as error:
    sys.stderr.write(f"Error: {error}\n")
    raise SystemExit(1)
if field_offset + field_size > len(runtime):
    sys.stderr.write("Error: the .digest_md5 section runs past the runtime\n")
    raise SystemExit(1)
if runtime[field_offset:field_offset + field_size] != bytes(field_size):
    sys.stderr.write("Error: the locked runtime's digest field is not reserved zero space\n")
    raise SystemExit(1)

with open(appimage_path, "rb") as handle:
    head = handle.read(len(runtime))
if len(head) != len(runtime):
    sys.stderr.write("Error: the produced AppImage is shorter than the runtime\n")
    raise SystemExit(1)

if head[:field_offset] != runtime[:field_offset] or \
        head[field_offset + field_size:] != runtime[field_offset + field_size:]:
    differences = sum(1 for expected, embedded in zip(runtime, head) if expected != embedded)
    sys.stderr.write(
        f"Error: the produced AppImage differs from the locked runtime outside the "
        f"{field_size}-byte .digest_md5 field ({differences} bytes differ)\n"
    )
    raise SystemExit(1)

print(f"[build-appimage] the AppImage embeds the locked runtime {expected_sha256}")
print(
    f"[build-appimage]   .digest_md5 at offset {field_offset} size {field_size} carries "
    f"the payload MD5 {head[field_offset:field_offset + field_size].hex()}"
)
PY
}

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/infiltrator-appimage.XXXXXX")"
APP_DIR="$WORK_DIR/AppDir"
trap 'rm -rf "$WORK_DIR"' EXIT

echo "[build-appimage] Constructing AppDir structure for ${APP_PKG}..."
mkdir -p "$APP_DIR/usr/bin"
mkdir -p "$APP_DIR/usr/share/applications"
mkdir -p "$APP_DIR/usr/share/icons/hicolor/512x512/apps"
mkdir -p "$APP_DIR/usr/lib"

# Copy binary
cp "$BIN_PATH" "$APP_DIR/usr/bin/$APP_BIN"
chmod +x "$APP_DIR/usr/bin/$APP_BIN"
bash "$REPO_ROOT/scripts/fetch-mihomo.sh" --target "$KERNEL_TARGET" \
    --stage "$APP_DIR/usr/bin/mihomo"

# Copy desktop and icon metadata
python3 "$REPO_ROOT/scripts/render-product-template.py" \
    --input "$REPO_ROOT/$APP_DESKTOP" --output "$APP_DIR/${APP_PKG}.desktop"
python3 "$REPO_ROOT/scripts/render-product-template.py" \
    --input "$REPO_ROOT/$APP_DESKTOP" \
    --output "$APP_DIR/usr/share/applications/${APP_PKG}.desktop"
test -s "$ICON_PATH"
cp "$ICON_PATH" "$APP_DIR/${APP_PKG}.png"
cp "$ICON_PATH" "$APP_DIR/usr/share/icons/hicolor/512x512/apps/${APP_PKG}.png"

# Copy AppRun, substituting the packaged binary name and the Debian multiarch
# tuple used for the in-image library search path.
sed -e "s/@APP_BIN@/${APP_BIN}/g" -e "s/@MULTIARCH@/${MULTIARCH}/g" \
    "$REPO_ROOT/packaging/linux/appimage/AppRun" > "$APP_DIR/AppRun"
chmod +x "$APP_DIR/AppRun"

# The squashfs records the modification time of every packaged file, so an
# unpinned clock leaks the build machine's time into the artifact and two
# builds of the same inputs differ. mksquashfs normalizes every inode time
# (including the .DirIcon symlink appimagetool creates) from SOURCE_DATE_EPOCH,
# and appimagetool omits its own -mkfs-time once the variable is set. Pinning
# it to the epoch by default mirrors the fixed timestamps the Debian writer
# uses, while an outer release build may still override it.
export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-0}"

TOOL_VERSION="$(lock_value "appimagetool.version")"
TOOL_URL="$(lock_value "appimagetool.assets.${APPIMAGE_ARCH}.url")"
TOOL_SHA256="$(lock_value "appimagetool.assets.${APPIMAGE_ARCH}.sha256")"
TOOL_SIZE="$(lock_value "appimagetool.assets.${APPIMAGE_ARCH}.size")"
RUNTIME_VERSION="$(lock_value "runtime.version")"
RUNTIME_URL="$(lock_value "runtime.assets.${APPIMAGE_ARCH}.url")"
RUNTIME_SHA256="$(lock_value "runtime.assets.${APPIMAGE_ARCH}.sha256")"
RUNTIME_SIZE="$(lock_value "runtime.assets.${APPIMAGE_ARCH}.size")"
RUNTIME_SIG_URL="$(lock_value "runtime.assets.${APPIMAGE_ARCH}.signature_url")"
RUNTIME_SIG_SHA256="$(lock_value "runtime.assets.${APPIMAGE_ARCH}.signature_sha256")"
RUNTIME_SIG_SIZE="$(lock_value "runtime.assets.${APPIMAGE_ARCH}.signature_size")"
PUBKEY_URL="$(lock_value "runtime.pubkey.url")"
PUBKEY_SHA256="$(lock_value "runtime.pubkey.sha256")"
PUBKEY_SIZE="$(lock_value "runtime.pubkey.size")"
RUNTIME_FINGERPRINT="$(lock_value "runtime.signing_key.fingerprint")"

TOOL_PATH="$TOOL_CACHE_DIR/appimagetool-${APPIMAGE_ARCH}.AppImage"
RUNTIME_PATH="$TOOL_CACHE_DIR/runtime-${APPIMAGE_ARCH}"
RUNTIME_SIG_PATH="$TOOL_CACHE_DIR/runtime-${APPIMAGE_ARCH}.sig"
PUBKEY_PATH="$TOOL_CACHE_DIR/signing-pubkey.asc"

echo "[build-appimage] Resolving the pinned toolchain (appimagetool $TOOL_VERSION, runtime $RUNTIME_VERSION)..."
# The official appimagetool release is itself an AppImage that bundles a static
# mksquashfs, desktop-file-validate and zsyncmake, so no host squashfs-tools
# are required.
fetch_locked_asset "$TOOL_URL" "$TOOL_PATH" "$TOOL_SHA256" "$TOOL_SIZE" \
    "appimagetool $TOOL_VERSION"
chmod +x "$TOOL_PATH"
APPIMAGETOOL_BIN="$TOOL_PATH"
fetch_locked_asset "$RUNTIME_URL" "$RUNTIME_PATH" "$RUNTIME_SHA256" "$RUNTIME_SIZE" \
    "type 2 runtime $RUNTIME_VERSION"
chmod +x "$RUNTIME_PATH"
fetch_locked_asset "$RUNTIME_SIG_URL" "$RUNTIME_SIG_PATH" "$RUNTIME_SIG_SHA256" \
    "$RUNTIME_SIG_SIZE" "runtime signature"
fetch_locked_asset "$PUBKEY_URL" "$PUBKEY_PATH" "$PUBKEY_SHA256" "$PUBKEY_SIZE" \
    "runtime signing key"
verify_runtime_signature "$RUNTIME_PATH" "$RUNTIME_SIG_PATH" "$PUBKEY_PATH" "$RUNTIME_FINGERPRINT"

mkdir -p "$(dirname "$OUTPUT_PATH")"
echo "[build-appimage] Running appimagetool with zstd compression..."
APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$APPIMAGE_ARCH" "$APPIMAGETOOL_BIN" \
    --runtime-file "$RUNTIME_PATH" --no-appstream --comp zstd "$APP_DIR" "$OUTPUT_PATH"
chmod +x "$OUTPUT_PATH"

verify_embedded_runtime

echo "[build-appimage] Successfully generated: $OUTPUT_PATH"

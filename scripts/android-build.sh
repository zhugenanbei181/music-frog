#!/usr/bin/env bash
# Generate UniFFI bindings once, from the host bridge. Each Android flavor
# builds its own libinfiltrator_android.so; main/jniLibs must not shadow it.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"
GENERATED_DIR="$REPO_ROOT/android/app/src/main/java"
CRATE="infiltrator-android"
case "$(uname -s)" in
  Linux*) LIBNAME=libinfiltrator_android.so ;;
  Darwin*) LIBNAME=libinfiltrator_android.dylib ;;
  MINGW*|MSYS*|CYGWIN*) LIBNAME=infiltrator_android.dll ;;
  *) echo "unsupported build host" >&2; exit 2 ;;
esac
cargo build --locked -p "$CRATE" --lib
cargo run --locked -p "$CRATE" --bin uniffi-bindgen -- generate \
    "${CARGO_TARGET_DIR:-target}/debug/$LIBNAME" \
    --language kotlin \
    --out-dir "$GENERATED_DIR" \
    --no-format
echo "UniFFI Kotlin bindings generated in $GENERATED_DIR/infiltrator_android/"

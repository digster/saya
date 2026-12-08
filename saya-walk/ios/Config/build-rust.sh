#!/bin/sh
# Xcode's first build phase for saya's walk (the additions plan, checkpoint 3; made from the
# example's): the walk's Rust, saya-walk, as a static library for this build's platform and
# configuration, where the link step looks for it (the project's LIBRARY_SEARCH_PATHS).
#
# The crate's own library types are a page's and Rust's (cdylib, rlib), so the static library is
# asked of `cargo rustc` here, and only here: other builds don't spend time and disk on one.
#
# It runs cargo with a clean environment: Xcode's own variables (SDKROOT above all) would send
# cargo's builds for the Mac (every build script) to the iOS SDK. Only what cargo needs goes
# through: HOME, a PATH with rustup's cargo, the Xcode in use, and the deployment target.
set -eu

CORE="$SRCROOT/../.."
case "$PLATFORM_NAME" in
  iphonesimulator) TARGET=aarch64-apple-ios-sim ;;
  iphoneos) TARGET=aarch64-apple-ios ;;
  *)
    echo "error: build-rust.sh: no Rust target for the platform $PLATFORM_NAME" >&2
    exit 1
    ;;
esac
case "$RUST_PROFILE" in
  release) PROFILE=--release ;;
  debug) PROFILE= ;;
  *)
    echo "error: build-rust.sh: RUST_PROFILE is '$RUST_PROFILE': debug or release" >&2
    exit 1
    ;;
esac

if ! [ -x "$HOME/.cargo/bin/cargo" ]; then
  echo "error: build-rust.sh: no cargo at ~/.cargo/bin: install Rust with rustup" >&2
  exit 1
fi

# shellcheck disable=SC2086 # PROFILE is empty or one flag
env -i \
  HOME="$HOME" \
  PATH="$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
  DEVELOPER_DIR="$DEVELOPER_DIR" \
  IPHONEOS_DEPLOYMENT_TARGET="$IPHONEOS_DEPLOYMENT_TARGET" \
  cargo rustc --manifest-path "$CORE/Cargo.toml" -p saya-walk --lib \
  --crate-type staticlib --target "$TARGET" $PROFILE

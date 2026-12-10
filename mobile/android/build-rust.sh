#!/bin/sh
# Builds the Rust globe (crates/globecraft-mobile) into app/src/main/jniLibs for Gradle.
# Needs ANDROID_NDK_HOME (NDK r29), `rustup target add aarch64-linux-android` and
# `cargo install cargo-ndk`.
set -e
cd "$(dirname "$0")/../.."
cargo ndk -t arm64-v8a -P 30 -o mobile/android/app/src/main/jniLibs \
    build --release -p globecraft-mobile
# The library needs the NDK's C++ runtime (OpenH264, through the renderer): without it
# in the APK, loading the library fails and the app closes at start.
cp "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so \
    mobile/android/app/src/main/jniLibs/arm64-v8a/

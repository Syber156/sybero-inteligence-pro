#!/usr/bin/env bash
# Sybero Inteligence Pro — build Android reproduzível (APKs por ABI + universal).
# Desenvolvido por Marcelo de Oliveira Lima
# Requisitos: Android SDK (ANDROID_HOME), NDK (ANDROID_NDK_HOME), Rust com alvos Android, cargo-ndk, JDK 17+.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
command -v cargo-ndk >/dev/null || cargo install cargo-ndk --locked
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -P 26 -o apps/android/app/src/main/jniLibs build -p sybero-ffi --release --features jni
python3 scripts/gen_tokens.py
cd apps/android
./gradlew --no-daemon assembleRelease
mkdir -p "$ROOT/dist"
cp app/build/outputs/apk/release/*.apk "$ROOT/dist/"
ls -la "$ROOT/dist"

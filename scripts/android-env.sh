#!/usr/bin/env bash
# User-local Android/Rust toolchain for this machine (no sudo).
# Usage: source scripts/android-env.sh
#
# Installed by the Phase 0 setup; see docs/BUILDING.md for versions and provenance.

export JAVA_HOME="$HOME/toolchains/jdk-21"
export ANDROID_HOME="$HOME/toolchains/android-sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"

export PATH="$JAVA_HOME/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$HOME/.cargo/bin:$PATH"

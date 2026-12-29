#!/usr/bin/env bash
set -euo pipefail
export ANDROID_HOME="${ANDROID_SDK_ROOT:-$ANDROID_HOME}"
case "$1" in
  debug|release)
    bin="$ANDROID_HOME/ndk/27.0.12077973/toolchains/llvm/prebuilt/linux-x86_64/bin"
    export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.0.12077973"
    export CC_aarch64_linux_android="$bin/aarch64-linux-android24-clang"
    export AR_aarch64_linux_android="$bin/llvm-ar"
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
    cargo build --locked --release --target aarch64-linux-android -p meldhop -p meldhop-android
    if [[ "$1" == debug ]]; then
      gradle --no-daemon -p apps/android :app:assembleCoreDebug :app:assembleFullDebug
    else
      gradle --no-daemon -p apps/android :app:assembleCoreRelease
    fi
    ;;
  sign)
    tools="$ANDROID_HOME/build-tools/35.0.0"
    umask 077
    tmp=$(mktemp -d)
    trap 'rm -f "$tmp/key.jks" "$tmp/aligned.apk"' EXIT
    "$tools/zipalign" -P 16 4 unsigned/app-core-release-unsigned.apk "$tmp/aligned.apk"
    if [[ "$PRODUCTION" == true ]]; then
      [[ "$GITHUB_EVENT_NAME" == push && "$GITHUB_REF_PROTECTED" == true && "$GITHUB_REF" == "refs/tags/$TAG" ]]
      printf '%s' "${ANDROID_KEYSTORE_B64:?Missing release key}" | base64 -d > "$tmp/key.jks"
    else
      export ANDROID_KEY_ALIAS=preview ANDROID_KEYSTORE_PASSWORD=temporary ANDROID_KEY_PASSWORD=temporary
      keytool -genkeypair -alias preview -keyalg RSA -keysize 2048 -keystore "$tmp/key.jks" \
        -storepass:env ANDROID_KEYSTORE_PASSWORD -keypass:env ANDROID_KEY_PASSWORD \
        -validity 14 -dname "CN=Local Preview"
    fi
    mkdir -p dist
    "$tools/apksigner" sign --ks "$tmp/key.jks" --ks-key-alias "${ANDROID_KEY_ALIAS:?}" \
      --ks-pass env:ANDROID_KEYSTORE_PASSWORD --key-pass env:ANDROID_KEY_PASSWORD \
      --v4-signing-enabled false --out "dist/meldhop-android-$TAG.apk" "$tmp/aligned.apk"
    ;;
  *) exit 2 ;;
esac

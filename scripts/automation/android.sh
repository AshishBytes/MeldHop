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
  emulator)
    export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.0.12077973"
    bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
    export CC_x86_64_linux_android="$bin/x86_64-linux-android24-clang"
    export AR_x86_64_linux_android="$bin/llvm-ar"
    export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$CC_x86_64_linux_android"
    cargo build --locked --release --target x86_64-linux-android -p meldhop-android
    gradle --no-daemon -p apps/android -PmeldhopEmulator=true :app:assembleCoreDebug :app:assembleCoreDebugAndroidTest
    image='system-images;android-35;google_apis;x86_64'
    if [[ ! -x "$ANDROID_HOME/emulator/emulator" || ! -f "$ANDROID_HOME/system-images/android-35/google_apis/x86_64/system.img" ]]; then
      sdkmanager "emulator" "$image"
    fi
    # Use an explicit, throwaway profile. Some SDK images omit the devices.xml
    # used by avdmanager for named hardware profiles on hosted Linux runners.
    export ANDROID_AVD_HOME
    ANDROID_AVD_HOME=$(mktemp -d)
    avd="$ANDROID_AVD_HOME/meldhop_ci.avd"
    mkdir "$avd"
    test -f "$ANDROID_HOME/system-images/android-35/google_apis/x86_64/system.img"
    printf 'avd.ini.encoding=UTF-8\npath=%s\ntarget=android-35\n' "$avd" > "$ANDROID_AVD_HOME/meldhop_ci.ini"
    cat > "$avd/config.ini" <<'AVD'
AvdId=meldhop_ci
abi.type=x86_64
avd.ini.displayname=meldhop_ci
disk.dataPartition.size=4G
hw.cpu.arch=x86_64
hw.cpu.ncore=2
hw.keyboard=yes
hw.lcd.width=1080
hw.lcd.height=2400
hw.lcd.density=420
hw.ramSize=2048
image.sysdir.1=system-images/android-35/google_apis/x86_64/
tag.id=google_apis
tag.display=Google APIs
AVD
    "$ANDROID_HOME/emulator/emulator" -list-avds | grep -Fx meldhop_ci
    "$ANDROID_HOME/emulator/emulator" -avd meldhop_ci -no-window -no-audio -no-boot-anim \
      -no-snapshot -no-metrics -gpu swiftshader_indirect -accel on -memory 2048 &
    emulator_pid=$!
    trap 'kill "$emulator_pid" 2>/dev/null || true' EXIT
    deadline=$((SECONDS + 300))
    until [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)" == 1 ]]; do
      kill -0 "$emulator_pid" || { echo "Android emulator exited during boot" >&2; exit 1; }
      (( SECONDS < deadline )) || { echo "Android emulator boot timed out" >&2; exit 1; }
      sleep 2
    done
    adb shell input keyevent 82
    for scale in window_animation_scale transition_animation_scale animator_duration_scale; do
      adb shell settings put global "$scale" 0
    done
    gradle --no-daemon -p apps/android -PmeldhopEmulator=true :app:connectedCoreDebugAndroidTest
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

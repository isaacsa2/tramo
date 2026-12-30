# Where the Android tools are (sourced by tools/package-android.sh). ANDROID_HOME, JAVA_HOME
# and ANDROID_NDK_HOME are kept when they are set.
: "${ANDROID_HOME:=${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
if [ -z "${JAVA_HOME:-}" ]; then
    JAVA_HOME=$(dirname "$(dirname "$(readlink -f "$(command -v javac)")")")
fi
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
    ANDROID_NDK_HOME=$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -1)
fi
BUILD_TOOLS=$(ls -d "$ANDROID_HOME"/build-tools/* 2>/dev/null | sort -V | tail -1)
ANDROID_JAR=$(ls -d "$ANDROID_HOME"/platforms/android-3[4-9]/android.jar 2>/dev/null | sort -V | tail -1)
ANDROID_API=26
case "$(uname -s)" in
    Darwin) HOST_TAG=darwin-x86_64 ;;
    *) HOST_TAG=linux-x86_64 ;;
esac
NDK_BIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$HOST_TAG/bin"
export ANDROID_HOME JAVA_HOME ANDROID_NDK_HOME
export CC_aarch64_linux_android="$NDK_BIN/aarch64-linux-android$ANDROID_API-clang"
export CXX_aarch64_linux_android="$NDK_BIN/aarch64-linux-android$ANDROID_API-clang++"
export AR_aarch64_linux_android="$NDK_BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"

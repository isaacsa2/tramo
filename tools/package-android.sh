#!/bin/sh
# Build Tramo for Android (arm64): dist/Tramo-<version>-android-arm64.apk, the editor as
# libtramo.so with a small activity round it (android/). Needs Rust with the
# aarch64-linux-android target, the Android SDK (platform 34 or later, build-tools, the NDK)
# and a JDK.
#
# An update installs over the last version only when it is signed with the same key: give one
# as ANDROID_KEYSTORE (a file) and ANDROID_KEYSTORE_PASS. Without them a key for tests is made.
set -eu
cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
. android/env.sh
[ -x "$CC_aarch64_linux_android" ] || { echo "The Android NDK was not found (ANDROID_NDK_HOME)." >&2; exit 1; }
[ -f "$ANDROID_JAR" ] || { echo "No Android platform in $ANDROID_HOME/platforms." >&2; exit 1; }
[ -x "$BUILD_TOOLS/aapt" ] || { echo "No build-tools in $ANDROID_HOME." >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
code=$(echo "$version" | awk -F. '{print $1 * 10000 + $2 * 100 + $3}')
target=aarch64-linux-android
build=dist/android-build
rm -rf "$build"
mkdir -p "$build/classes" "$build/apk/lib/arm64-v8a"

cargo build --locked --release --target "$target" --example tramo_android --features android
so="$build/apk/lib/arm64-v8a/libtramo.so"
"$NDK_BIN/llvm-strip" --strip-debug -o "$so" "${CARGO_TARGET_DIR:-target}/$target/release/examples/libtramo_android.so"
# (Android refuses the whole library for one symbol the system does not have)
sysroot="$NDK_BIN/../sysroot/usr/lib/$target/$ANDROID_API"
"$NDK_BIN/llvm-nm" -D "$so" | awk '$1 == "U" {print $2}' | sed 's/@.*//' | sort -u > "$build/needed.txt"
for l in libc libm libdl liblog libandroid; do
    "$NDK_BIN/llvm-nm" -D --defined-only "$sysroot/$l.so" | awk '{print $3}'
done | sed 's/@.*//' | sort -u > "$build/provided.txt"
missing=$(comm -23 "$build/needed.txt" "$build/provided.txt")
[ -z "$missing" ] || { echo "libtramo.so needs symbols Android $ANDROID_API does not have:" >&2; echo "$missing" >&2; exit 1; }
"$NDK_BIN/llvm-nm" -D --defined-only "$so" | grep -q ' ANativeActivity_onCreate$' || { echo "libtramo.so has no entry point." >&2; exit 1; }

"$JAVA_HOME/bin/javac" -source 8 -target 8 -nowarn -Xlint:-options -encoding UTF-8 \
    -classpath "$ANDROID_JAR" -d "$build/classes" $(find android/java -name '*.java')
"$BUILD_TOOLS/d8" --release --min-api "$ANDROID_API" --lib "$ANDROID_JAR" --output "$build/apk" \
    $(find "$build/classes" -name '*.class')

sed -e "s/@VERSION_CODE@/$code/" -e "s/@VERSION_NAME@/$version/" android/AndroidManifest.xml > "$build/AndroidManifest.xml"
mkdir -p "$build/res/mipmap-xxxhdpi"
cp -R android/res/. "$build/res/"
cp assets/icons/app/tramo-512.png "$build/res/mipmap-xxxhdpi/ic_launcher.png"
"$BUILD_TOOLS/aapt" package -f -M "$build/AndroidManifest.xml" -S "$build/res" -I "$ANDROID_JAR" -F "$build/unsigned.apk"
( cd "$build/apk" && "$BUILD_TOOLS/aapt" add ../unsigned.apk classes.dex lib/arm64-v8a/libtramo.so >/dev/null )
"$BUILD_TOOLS/zipalign" -f -p 4 "$build/unsigned.apk" "$build/aligned.apk"

key=${ANDROID_KEYSTORE:-}
export KEY_PASS="${ANDROID_KEYSTORE_PASS:-tramo-test}"
if [ -z "$key" ]; then
    key=dist/test.keystore
    [ -f "$key" ] || "$JAVA_HOME/bin/keytool" -genkeypair -keystore "$key" -storepass:env KEY_PASS \
        -alias tramo -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Tramo test" >/dev/null 2>&1
fi
apk="dist/Tramo-$version-android-arm64.apk"
"$BUILD_TOOLS/apksigner" sign --ks "$key" --ks-pass env:KEY_PASS --out "$apk" "$build/aligned.apk"
"$BUILD_TOOLS/apksigner" verify "$apk"
rm -rf "$apk.idsig" "$build"
echo "$apk ($(du -h "$apk" | cut -f1))"

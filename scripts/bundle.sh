#!/usr/bin/env bash
set -euo pipefail

# Builds target/release/bundle/<name>.app and <name> <version>.dmg.
# Ad-hoc signed: no Developer ID certificate is involved.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

cargo build --release -p tars "$@"
python3 scripts/make-icon.py >/dev/null

eval "$(python3 - <<'PY'
import tomllib
pkg = tomllib.load(open("apps/tars/Cargo.toml", "rb"))["package"]
b = pkg.get("metadata", {}).get("bundle", {})
for key, value in {
    "APP_NAME": b.get("name", pkg["name"]),
    "APP_VERSION": pkg["version"],
    "APP_ID": b["identifier"],
    "APP_MIN_OS": b.get("osx_minimum_system_version", "12.0"),
    "APP_CATEGORY": {"Developer Tool": "public.app-category.developer-tools"}.get(
        b.get("category"), "public.app-category.utilities"
    ),
}.items():
    print(f"{key}={value!r}")
PY
)"

OUT="target/release/bundle"
APP="$OUT/$APP_NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/tars "$APP/Contents/MacOS/tars"
cp apps/tars/resources/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
printf 'APPL????' > "$APP/Contents/PkgInfo"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>tars</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIdentifier</key><string>$APP_ID</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>$APP_NAME</string>
  <key>CFBundleDisplayName</key><string>$APP_NAME</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$APP_VERSION</string>
  <key>CFBundleVersion</key><string>$APP_VERSION</string>
  <key>LSApplicationCategoryType</key><string>$APP_CATEGORY</string>
  <key>LSMinimumSystemVersion</key><string>$APP_MIN_OS</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

codesign --force --sign - --timestamp=none "$APP"

STAGE="$OUT/dmg"
rm -rf "$STAGE"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
DMG="$OUT/$APP_NAME $APP_VERSION.dmg"
hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
rm -rf "$STAGE"

echo "$APP"
echo "$DMG"

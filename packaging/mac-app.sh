#!/bin/sh
# Makes "A Hole in the Noise.app" in the folder $2 out of the program $1.
set -eu
program=$1
app="$2/A Hole in the Noise.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$program" "$app/Contents/MacOS/lunar_farside_obs"

# The game saves into the folder it is started from. An app is started from the root of the disk.
cat > "$app/Contents/MacOS/start" <<'START'
#!/bin/sh
here=$(cd "$(dirname "$0")" && pwd)
saves="$HOME/Library/Application Support/A Hole in the Noise"
mkdir -p "$saves" && cd "$saves" && exec "$here/lunar_farside_obs"
START
chmod +x "$app/Contents/MacOS/start" "$app/Contents/MacOS/lunar_farside_obs"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>A Hole in the Noise</string>
  <key>CFBundleIdentifier</key><string>io.github.hkilter.lunar-farside-obs</string>
  <key>CFBundleExecutable</key><string>start</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSArchitecturePriority</key><array><string>arm64</string><string>x86_64</string></array>
  <key>LSApplicationCategoryType</key><string>public.app-category.adventure-games</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
# Signed by nobody in particular, which Apple silicon needs before it runs anything at all.
codesign --force --sign - "$app/Contents/MacOS/lunar_farside_obs"
codesign --force --sign - "$app"

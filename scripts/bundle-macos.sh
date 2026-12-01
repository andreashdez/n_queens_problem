#!/usr/bin/env bash
# Builds the GUI in release mode and wraps it in a macOS app bundle at
# target/release/bundle/N-Queens.app, so the menu bar and Dock show "N-Queens"
# and the app icon instead of the executable name.
set -euo pipefail

if [[ "$(uname -s)" != Darwin ]]; then
    echo "error: $(basename "$0") builds a macOS .app bundle and only runs on macOS" >&2
    exit 1
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

package=n_queens_problem_gpui
app_name=N-Queens
bundle_id=dev.nqueens.app
icon="$root/assets/AppIcon.icns"
target_dir="${CARGO_TARGET_DIR:-$root/target}"

# `cargo pkgid` prints e.g. `path+file:///…/crates/gpui#n_queens_problem_gpui@0.1.0`.
pkgid="$(cargo pkgid -p "$package")"
version="${pkgid##*[#@]}"

cargo build --release -p "$package"

app="$target_dir/release/bundle/$app_name.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$target_dir/release/$package" "$app/Contents/MacOS/$package"
cp "$icon" "$app/Contents/Resources/AppIcon.icns"

cat >"$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>$app_name</string>
    <key>CFBundleExecutable</key>
    <string>$package</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>$bundle_id</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>$app_name</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.education</string>
    <key>LSMinimumSystemVersion</key>
    <string>10.15</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF
plutil -lint -s "$app/Contents/Info.plist"

# Ad-hoc signing seals Info.plist and the icon together with the executable.
codesign --force --sign - "$app"

echo "Built $app"
echo "Run it with: open \"$app\""

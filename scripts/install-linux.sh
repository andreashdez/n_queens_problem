#!/usr/bin/env bash
# Builds the GUI in release mode and installs it for the current user, with a desktop
# entry and an icon, so app launchers show "N-Queens". Run it again to update.
set -euo pipefail

if [[ "$(uname -s)" != Linux ]]; then
    echo "error: $(basename "$0") installs a Linux desktop entry and only runs on Linux" >&2
    exit 1
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

package=n_queens_problem_gpui
app_name=N-Queens
# The app gives its window the same ID, which is how a desktop finds the window's icon.
app_id=dev.nqueens.app
target_dir="${CARGO_TARGET_DIR:-$root/target}"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"

binary="$HOME/.local/bin/$package"
entry="$data_dir/applications/$app_id.desktop"
icon="$data_dir/icons/hicolor/scalable/apps/$app_id.svg"

cargo build --release --locked -p "$package"

install -Dm755 "$target_dir/release/$package" "$binary"
install -Dm644 "$root/assets/AppIcon.svg" "$icon"
mkdir -p "$(dirname "$entry")"
# The full path, because a launcher may not have ~/.local/bin in its PATH.
cat >"$entry" <<EOF
[Desktop Entry]
Type=Application
Name=$app_name
GenericName=N-Queens Solver
Comment=Watch a solver place queens so that none attack each other
Exec="$binary"
Icon=$app_id
Terminal=false
Categories=Education;Math;
Keywords=chess;queens;puzzle;genetic;algorithm;
StartupWMClass=$app_id
EOF

# Desktops that cache entries and icons may not notice new ones otherwise.
if command -v update-desktop-database >/dev/null; then
    update-desktop-database -q "$data_dir/applications"
fi
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -qtf "$data_dir/icons/hicolor"
fi

echo "Installed $app_name:"
printf '  %s\n' "$binary" "$entry" "$icon"

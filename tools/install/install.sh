#!/usr/bin/env sh
# Install or upgrade the ND Matrix 1 CLAP and VST3 plugins on Linux/macOS.
# Validates all sources first, stages each replacement before swapping, and
# removes any previous nd-matrix-1 or legacy nord-plugin CLAP/VST3 bundles
# so stale files never linger across upgrades.
set -eu

SCOPE="user"
for arg in "$@"; do
    case "$arg" in
        --system) SCOPE="system" ;;
        --user)   SCOPE="user" ;;
        -h|--help)
            echo "Usage: $0 [--user | --system]"
            exit 0
            ;;
        *)
            echo "Unknown option: $arg" >&2
            exit 1
            ;;
    esac
done

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
OS="$(uname -s)"

case "$OS" in
    Darwin)
        if [ "$SCOPE" = "system" ]; then
            CLAP_DIR="/Library/Audio/Plug-Ins/CLAP"
            VST3_DIR="/Library/Audio/Plug-Ins/VST3"
        else
            CLAP_DIR="$HOME/Library/Audio/Plug-Ins/CLAP"
            VST3_DIR="$HOME/Library/Audio/Plug-Ins/VST3"
        fi
        ;;
    Linux)
        if [ "$SCOPE" = "system" ]; then
            CLAP_DIR="/usr/lib/clap"
            VST3_DIR="/usr/lib/vst3"
        else
            CLAP_DIR="$HOME/.clap"
            VST3_DIR="$HOME/.vst3"
        fi
        ;;
    *)
        echo "Unsupported OS: $OS" >&2
        exit 1
        ;;
esac

for name in "nd-matrix-1.clap" "nd-matrix-1.vst3"; do
    if [ ! -e "$SCRIPT_DIR/$name" ]; then
        echo "Missing $name next to install.sh ($SCRIPT_DIR/$name)" >&2
        exit 1
    fi
done

if [ "$OS" = "Linux" ] && [ "$SCOPE" = "system" ] && command -v dpkg >/dev/null 2>&1; then
    for managed in "$CLAP_DIR/nd-matrix-1.clap" "$VST3_DIR/nd-matrix-1.vst3"; do
        if dpkg -S "$managed" >/dev/null 2>&1; then
            echo "Refusing to overwrite dpkg-managed path: $managed" >&2
            echo "Upgrade using the .deb package or run: sudo apt remove nd-matrix-1" >&2
            exit 1
        fi
    done
fi

install_plugin() {
    name="$1"
    legacy_name="$2"
    dest_dir="$3"
    src="$SCRIPT_DIR/$name"
    dest="$dest_dir/$name"
    staging="$dest_dir/.$name.staging.$$"
    backup="$dest_dir/.$name.bak.$$"

    mkdir -p "$dest_dir"
    rm -rf "$staging" "$backup"

    if ! cp -R "$src" "$staging"; then
        rm -rf "$staging"
        echo "Failed to stage $name into $dest_dir" >&2
        exit 1
    fi

    if [ -e "$dest" ] || [ -L "$dest" ]; then
        if ! mv "$dest" "$backup"; then
            rm -rf "$staging"
            echo "Failed to back up existing $dest" >&2
            exit 1
        fi
    fi

    echo "Installing $name -> $dest"
    if ! mv "$staging" "$dest"; then
        rm -rf "$staging"
        if [ -e "$backup" ] || [ -L "$backup" ]; then
            mv "$backup" "$dest" || true
        fi
        echo "Failed to install $name to $dest" >&2
        exit 1
    fi

    rm -rf "$backup"

    legacy_path="$dest_dir/$legacy_name"
    if [ -e "$legacy_path" ] || [ -L "$legacy_path" ]; then
        echo "Removing legacy $legacy_name at $legacy_path"
        rm -rf "$legacy_path"
    fi

    if [ "$OS" = "Darwin" ] && command -v xattr >/dev/null 2>&1; then
        xattr -dr com.apple.quarantine "$dest" 2>/dev/null || true
    fi
}

install_plugin "nd-matrix-1.clap" "nord-plugin.clap" "$CLAP_DIR"
install_plugin "nd-matrix-1.vst3" "nord-plugin.vst3" "$VST3_DIR"

echo "Done. Rescan plugins in your DAW."

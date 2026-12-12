#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
#
# Installs Vitral on Linux for the current user, without root:
#
#   curl -fsSL https://vitral.sh/install.sh | sh
#
# What it does:
#   1. asks GitHub for the latest release of mirrolabs/vitral (while every
#      release is a pre-release, such as the beta, the newest one) and
#      downloads vitral-linux-x86_64.tar.gz and its SHA-256 from it;
#   2. checks the SHA-256 and, if cosign is installed, the package's Sigstore
#      signature (that Vitral's release workflow signed it, for that release),
#      and stops, changing nothing, if either does not match; curl downloads
#      over HTTPS only, and wget, used where curl is missing, only where
#      cosign is installed;
#   3. puts Vitral in ~/.local/share/vitral, in place of the previous version,
#      and links ~/.local/bin/vitral to it;
#   4. adds Vitral to the applications menu (~/.local/share/applications)
#      as sh.vitral.Vitral, the app id of Vitral's window, from which the
#      dock takes the window's icon; Vitral draws that icon into
#      ~/.local/share/icons when it opens;
#   5. on GNOME, installs or updates Vitral's GNOME Shell extension for the
#      user (~/.local/share/gnome-shell/extensions), through which devices
#      may bring the desktop's windows to their screens; GNOME runs it from
#      the next login;
#   6. opens Vitral, when run in a desktop session.
#
# It connects to GitHub only (api.github.com, github.com, and the host GitHub
# keeps release files on), and cosign, if installed, to Sigstore, and sends
# nothing about you or this computer.
#
# To uninstall:
#
#   curl -fsSL https://vitral.sh/install.sh | sh -s -- --uninstall

set -eu

ASSET=vitral-linux-x86_64.tar.gz
SHARE="${XDG_DATA_HOME:-$HOME/.local/share}"
DIR="$SHARE/vitral"
BIN="$HOME/.local/bin"
# The menu entry, named after the app id of Vitral's window, and its icon,
# as Vitral writes them for a copy run from its folder.
ID=sh.vitral.Vitral
DESKTOP="$SHARE/applications/$ID.desktop"
ICONS="$SHARE/icons/hicolor"
# The menu entry of earlier versions of this script.
EARLIER_DESKTOP="$SHARE/applications/vitral.desktop"
EXTENSION="$SHARE/gnome-shell/extensions/vitral-windows@mirrolabs.com"
# GitHub, unless the tests point the script at a server of their own.
SERVER="${VITRAL_INSTALL_TEST_SERVER:-}"
PROTO='=https'
if [ -n "$SERVER" ]; then
    PROTO='=http,https'
    API="$SERVER/repos/mirrolabs/vitral/releases"
    DOWNLOADS="$SERVER/mirrolabs/vitral/releases/download/"
else
    API=https://api.github.com/repos/mirrolabs/vitral/releases
    DOWNLOADS=https://github.com/mirrolabs/vitral/releases/download/
fi
# Who signs the packages: Vitral's release workflow, for the release's tag
# (.github/workflows/release.yml), as GitHub Actions' OpenID Connect issuer
# vouches to Sigstore.
SIGNER=https://github.com/mirrolabs/vitral/.github/workflows/release.yml@refs/tags/
ISSUER=https://token.actions.githubusercontent.com

say() { printf '%s\n' "$*"; }
fail() { printf 'Vitral was not installed: %s\n' "$*" >&2; exit 1; }

# Checks that the downloads can be trusted. curl is kept to HTTPS,
# redirects included (--proto). wget follows a redirect to plain HTTP
# whatever its options: GNU wget's --https-only holds in recursive mode
# only, and BusyBox's wget has no such option. So wget is used only where
# cosign checks the package's signature; otherwise the script stops,
# changing nothing.
need_downloader() {
    command -v curl >/dev/null 2>&1 && return 0
    command -v wget >/dev/null 2>&1 || fail "it needs curl or wget."
    command -v cosign >/dev/null 2>&1 ||
        fail "without curl, it needs cosign to check the download, since wget may follow a redirect to plain HTTP. Install curl (or cosign) and run this again."
    say "Note: curl is not installed; downloading with wget, and cosign checks the package's signature."
}

# Writes the body of $1 to $2 (stdout when "-"), as need_downloader allows.
fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --proto "$PROTO" --tlsv1.2 -o "$2" "$1"
    else
        wget -q -O "$2" "$1"
    fi
}

# The download address of the release asset named $1, from the release in $2.
asset_url() {
    grep -o '"browser_download_url": *"[^"]*"' "$2" | sed 's/.*"\([^"]*\)"$/\1/' \
        | grep "/$1\$" | head -n 1 || true
}

# Checks the package's Sigstore signature with cosign, where it is installed:
# that Vitral's release workflow signed it, for release $tag. Without cosign
# the SHA-256 alone is checked.
check_signature() {
    if ! command -v cosign >/dev/null 2>&1; then
        say "Note: cosign is not installed, so the Sigstore signature was not checked (the SHA-256 was)."
        return 0
    fi
    bundle=$(asset_url "$ASSET.sigstore.json" "$temp/release.json")
    [ -n "$bundle" ] || fail "release $tag has no Sigstore signature ($ASSET.sigstore.json) for cosign to check."
    case "$bundle" in
        "$DOWNLOADS"*) ;;
        *) fail "unexpected download address: $bundle" ;;
    esac
    fetch "$bundle" "$temp/$ASSET.sigstore.json"
    if ! cosign verify-blob --bundle "$temp/$ASSET.sigstore.json" \
        --certificate-identity "$SIGNER$tag" --certificate-oidc-issuer "$ISSUER" \
        "$temp/$ASSET" > "$temp/cosign.log" 2>&1; then
        sed 's/^/  /' "$temp/cosign.log" >&2
        fail "the download's Sigstore signature does not check out. Please try again later."
    fi
    say "Sigstore signature checked: signed by Vitral's release workflow for $tag"
}

# Asks the Vitral programs that run from $DIR to close, and waits for them.
stop_vitral() {
    pids=$(pgrep -f "^$DIR/" || true)
    [ -n "$pids" ] || return 0
    say "Closing Vitral..."
    # shellcheck disable=SC2086 # one word per process
    kill $pids 2>/dev/null || true
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        pgrep -f "^$DIR/" >/dev/null || return 0
        sleep 1
    done
}

# True on GNOME, as XDG_CURRENT_DESKTOP names it among its desktops
# ("GNOME", "ubuntu:GNOME").
on_gnome() {
    case ":${XDG_CURRENT_DESKTOP:-}:" in
        *:[Gg][Nn][Oo][Mm][Ee]:*) return 0 ;;
        *) return 1 ;;
    esac
}

# Installs or updates Vitral's GNOME Shell extension for this user, on
# GNOME, with the vitral-display just installed: only where the copy there
# is missing or older, enabled unless the user turned it off. Vitral works
# without it, so a failure only says so.
gnome_extension() {
    on_gnome || return 0
    [ -x "$DIR/vitral-display" ] || return 0
    done=$("$DIR/vitral-display" --update-gnome-extension 2>/dev/null) || done=""
    case "$done" in
        *"GNOME Shell extension: not enabled"*) ;;
        *"GNOME Shell extension: "*", not running"*)
            say "Vitral's GNOME Shell extension is installed: to bring windows to your devices, log out and back in once." ;;
        *"GNOME Shell extension: "*) ;;
        *) say "Note: Vitral's GNOME Shell extension was not installed; Vitral installs it when it opens." ;;
    esac
}

uninstall() {
    stop_vitral
    rm -rf "$DIR" "$DESKTOP" "$EARLIER_DESKTOP" "$EXTENSION"
    rm -f "$ICONS"/*/apps/"$ID.png"
    if [ -L "$BIN/vitral" ]; then rm -f "$BIN/vitral"; fi
    say "Vitral is uninstalled: $DIR, $BIN/vitral, its menu entry and icon and its GNOME Shell extension are deleted."
    say "Your settings and paired devices stay in ${XDG_CONFIG_HOME:-$HOME/.config}/vitral;"
    say "delete that folder too to forget them."
}

install() {
    [ "$(uname -s)" = Linux ] || fail "this script is for Linux; see https://vitral.sh for other systems."
    case "$(uname -m)" in
        x86_64 | amd64) ;;
        *) fail "there is no Vitral for $(uname -m) yet (x86-64 only); see https://vitral.sh." ;;
    esac

    temp=$(mktemp -d)
    trap 'rm -rf "$temp"' EXIT

    need_downloader
    say "Looking for the latest Vitral..."
    # The latest release leaves pre-releases out; the list of releases,
    # newest first, has them.
    fetch "$API/latest" "$temp/release.json" 2>/dev/null \
        || fetch "$API?per_page=1" "$temp/release.json" \
        || fail "could not reach GitHub, or Vitral has no release there yet."
    grep -q '"tag_name"' "$temp/release.json" || fail "Vitral has no release on GitHub yet."
    tag=$(grep -o '"tag_name": *"[^"]*"' "$temp/release.json" | sed 's/.*"\([^"]*\)"$/\1/' | head -n 1)
    url=$(asset_url "$ASSET" "$temp/release.json")
    sums=$(asset_url "$ASSET.sha256" "$temp/release.json")
    [ -n "$sums" ] || sums=$(asset_url SHA256SUMS "$temp/release.json")
    if [ -z "$url" ] || [ -z "$sums" ]; then fail "release $tag has no $ASSET with its SHA-256."; fi
    for address in "$url" "$sums"; do
        case "$address" in
            "$DOWNLOADS"*) ;;
            *) fail "unexpected download address: $address" ;;
        esac
    done

    say "Downloading Vitral $tag..."
    fetch "$url" "$temp/$ASSET"
    fetch "$sums" "$temp/sums"
    # The SHA-256 is the first word of the line that names the file, or of
    # the only line of a .sha256 file.
    expected=$(awk -v f="$ASSET" 'NF == 1 || $2 == f || $2 == "*" f { print $1; exit }' "$temp/sums")
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum "$temp/$ASSET" | cut -d ' ' -f 1)
    else
        actual=$(shasum -a 256 "$temp/$ASSET" | cut -d ' ' -f 1)
    fi
    expected=$(printf '%s' "$expected" | tr 'A-F' 'a-f')
    if [ "${#expected}" -ne 64 ] || [ "$actual" != "$expected" ]; then
        fail "the download does not match its SHA-256 (expected $expected, got $actual). Please try again later."
    fi
    say "SHA-256 checked: $actual"
    check_signature

    # Unpacks beside the install folder, then swaps the folders, so that a
    # failure leaves the previous version as it was.
    rm -rf "$DIR.new" "$DIR.old"
    mkdir -p "$DIR.new"
    tar -xzf "$temp/$ASSET" -C "$DIR.new"
    [ -x "$DIR.new/vitral/vitral" ] || fail "$ASSET does not hold vitral/vitral."
    stop_vitral
    if [ -e "$DIR" ]; then mv "$DIR" "$DIR.old"; fi
    mv "$DIR.new/vitral" "$DIR"
    rm -rf "$DIR.new" "$DIR.old"

    mkdir -p "$BIN" "$(dirname "$DESKTOP")"
    ln -sf "$DIR/vitral" "$BIN/vitral"
    rm -f "$EARLIER_DESKTOP"
    cat > "$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=Vitral
Comment=Use a phone or tablet as another screen
Keywords=screen;display;monitor;tablet;phone;
Exec="$DIR/vitral"
TryExec=$DIR/vitral
Icon=$ID
StartupWMClass=$ID
Terminal=false
Categories=Utility;
EOF

    say ""
    say "Vitral $tag is installed in $DIR"
    gnome_extension
    case ":$PATH:" in
        *":$BIN:"*) say "Open it from the applications menu, or run: vitral" ;;
        *) say "Open it from the applications menu, or run: $BIN/vitral" ;;
    esac
    say "To uninstall: curl -fsSL https://vitral.sh/install.sh | sh -s -- --uninstall"
    if [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then
        say "Opening it now..."
        nohup "$DIR/vitral" >/dev/null 2>&1 &
    fi
}

# Everything runs from here, so that a download cut short runs nothing.
case "${1:-}" in
    --uninstall) uninstall ;;
    "") install ;;
    *) fail "unknown option $1 (the only one is --uninstall)." ;;
esac

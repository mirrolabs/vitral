#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Tests the installers the website serves (website/public/install.sh and
# install.ps1) against a release served on this computer, in place of
# GitHub's (VITRAL_INSTALL_TEST_SERVER): fake packages whose programs only
# leave a note that they ran. Each installer must install, check the SHA-256,
# replace a previous version, refuse a package whose SHA-256 does not match
# and leave the previous version as it was, and uninstall (install.ps1 keeps
# its folder when removing what Vitral added to Windows fails). Where cosign is
# installed (here, a stand-in that accepts the bundles this test signs), each
# must check the package's Sigstore bundle for the release's tag and refuse
# one that does not check out; without it, say so and go on. While every
# release is a pre-release (which GitHub's latest release leaves out), each
# must install the newest one. On GNOME, install.sh must also have the
# installed vitral-display install Vitral's GNOME Shell extension, and only
# there; its uninstall removes the extension. Nothing is installed outside a
# temporary folder.
#
# install.ps1 runs under PowerShell 7 (pwsh) when it is installed (it is on
# GitHub's Ubuntu runners): Windows' shortcuts are replaced by files, since
# Linux has no WScript.Shell.
#
# Usage: scripts/installers-test.sh   (needs python3, tar, zip, sha256sum)

set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd)"
WORK="$(mktemp -d)"
SERVER_PID=""
cleanup() {
    if [ -n "$SERVER_PID" ]; then kill "$SERVER_PID" 2>/dev/null || true; fi
    rm -rf "$WORK"
}
trap cleanup EXIT

fail() { echo "installers-test: FAIL: $*" >&2; exit 1; }
pass() { echo "installers-test: ok: $*"; }

# Windows PowerShell 5.1 reads a script served without a character set as
# Latin-1: the installers keep to ASCII.
if LC_ALL=C grep -n '[^[:print:][:space:]]' website/public/install.ps1 website/public/install.sh; then
    fail "the installers must be ASCII only"
fi
pass "the installers are ASCII only"

# A release named $1 whose programs print $1, in $WORK/serve/<$1>/; the
# SHA-256 of the Windows package as a .sha256 file, of the Linux one in
# SHA256SUMS, as releases may carry either.
make_release() {
    local tag="$1" pkg="$WORK/pkg-$1" out="$WORK/serve/$1"
    mkdir -p "$pkg/vitral" "$out"
    # shellcheck disable=SC2016 # expanded by the fake programs
    printf '#!/bin/sh\necho "%s $*" >> "$VITRAL_TEST_LOG"\n' "$tag" > "$pkg/vitral/vitral"
    cp "$pkg/vitral/vitral" "$pkg/vitral/vitral.exe"
    # Ends with $VITRAL_TEST_EXIT, as the real one ends with its removal's code.
    # shellcheck disable=SC2016
    printf '#!/bin/sh\necho "vitral-windows $*" >> "$VITRAL_TEST_LOG"\nexit "${VITRAL_TEST_EXIT:-0}"\n' > "$pkg/vitral/vitral-windows.exe"
    # As the real one answers --update-gnome-extension where it installed
    # the extension.
    # shellcheck disable=SC2016
    printf '#!/bin/sh\necho "vitral-display $*" >> "$VITRAL_TEST_LOG"\necho "vitral-display: GNOME Shell extension: installed, not running"\n' \
        > "$pkg/vitral/vitral-display"
    chmod 755 "$pkg/vitral/"*
    (cd "$pkg" && zip -qr "$out/vitral-windows-x86_64.zip" vitral/vitral.exe vitral/vitral-windows.exe)
    tar -C "$pkg" -czf "$out/vitral-linux-x86_64.tar.gz" vitral/vitral vitral/vitral-display
    (cd "$out" && sha256sum vitral-windows-x86_64.zip > vitral-windows-x86_64.zip.sha256)
    (cd "$out" && sha256sum vitral-linux-x86_64.tar.gz > SHA256SUMS)
    # Sigstore bundles, as far as the stand-in for cosign below knows them.
    for asset in vitral-windows-x86_64.zip vitral-linux-x86_64.tar.gz; do
        echo "signed $tag $(sha256sum < "$out/$asset" | cut -d ' ' -f 1)" > "$out/$asset.sigstore.json"
    done
}
make_release v1.0.0
make_release v2.0.0
make_release v3.0.0-beta
make_release bad
make_release badsig
# A package that is not the one its SHA-256 names.
echo tampered >> "$WORK/serve/bad/vitral-windows-x86_64.zip"
echo tampered >> "$WORK/serve/bad/vitral-linux-x86_64.tar.gz"
# A package whose SHA-256 matches but whose signature is someone else's.
for asset in vitral-windows-x86_64.zip vitral-linux-x86_64.tar.gz; do
    sed -i 's/^signed badsig/signed v2.0.0/' "$WORK/serve/badsig/$asset.sigstore.json"
done

# A stand-in for cosign, in $WORK/cosign/: `cosign verify-blob` succeeds when
# the bundle names the tag of --certificate-identity and the file's SHA-256,
# and the issuer is GitHub Actions'; it notes each call in $WORK/cosign.log.
mkdir -p "$WORK/cosign"
cat > "$WORK/cosign/cosign" <<'SH'
#!/bin/sh
echo "$*" >> "$COSIGN_TEST_LOG"
[ "$1" = verify-blob ] || exit 2
shift
while [ $# -gt 1 ]; do
    case "$1" in
        --bundle) bundle=$2; shift 2 ;;
        --certificate-identity) identity=$2; shift 2 ;;
        --certificate-oidc-issuer) issuer=$2; shift 2 ;;
        *) echo "unexpected option $1" >&2; exit 2 ;;
    esac
done
tag=${identity#https://github.com/mirrolabs/vitral/.github/workflows/release.yml@refs/tags/}
[ "$tag" != "$identity" ] || { echo "unexpected identity $identity" >&2; exit 1; }
[ "$issuer" = https://token.actions.githubusercontent.com ] || { echo "unexpected issuer $issuer" >&2; exit 1; }
if [ "$(cat "$bundle")" = "signed $tag $(sha256sum < "$1" | cut -d ' ' -f 1)" ]; then
    echo "Verified OK" >&2
    exit 0
fi
echo "Error: none of the expected identities matched what was in the certificate" >&2
exit 1
SH
chmod 755 "$WORK/cosign/cosign"
export COSIGN_TEST_LOG="$WORK/cosign.log"
# Whether this computer has a cosign of its own, which the tests without
# cosign cannot hide.
HAS_COSIGN=""
if command -v cosign >/dev/null 2>&1; then HAS_COSIGN=1; fi

# The server: /repos/mirrolabs/vitral/releases/latest describes the release
# named in $WORK/latest, as GitHub's API does, unless it is a pre-release (a
# hyphen in its tag), which GitHub leaves out: then only the list of releases,
# /repos/mirrolabs/vitral/releases, has it. Release files are under
# /mirrolabs/vitral/releases/download/<tag>/.
echo v1.0.0 > "$WORK/latest"
PORT=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
SERVER="http://127.0.0.1:$PORT"
python3 - "$WORK" "$PORT" <<'PY' &
import http.server, json, os, sys
work, port = sys.argv[1], int(sys.argv[2])
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass
    def send(self, body, kind):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def do_GET(self):
        base = f"http://127.0.0.1:{port}/mirrolabs/vitral/releases/download/"
        tag = open(os.path.join(work, "latest")).read().strip()
        names = sorted(os.listdir(os.path.join(work, "serve", tag)))
        assets = [{"name": n, "browser_download_url": base + tag + "/" + n} for n in names]
        release = {"tag_name": tag, "prerelease": "-" in tag, "assets": assets}
        if self.path == "/repos/mirrolabs/vitral/releases/latest" and "-" not in tag:
            body = json.dumps(release, indent=2).encode()
            return self.send(body, "application/json; charset=utf-8")
        if self.path == "/repos/mirrolabs/vitral/releases?per_page=1":
            body = json.dumps([release], indent=2).encode()
            return self.send(body, "application/json; charset=utf-8")
        if self.path.startswith("/mirrolabs/vitral/releases/download/"):
            tag, name = self.path.split("/")[-2:]
            path = os.path.join(work, "serve", tag, name)
            if os.path.isfile(path):
                return self.send(open(path, "rb").read(), "application/octet-stream")
        self.send_error(404)
http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
PY
SERVER_PID=$!
for _ in $(seq 50); do
    if python3 -c "import urllib.request; urllib.request.urlopen('$SERVER/repos/mirrolabs/vitral/releases/latest')" 2>/dev/null; then break; fi
    sleep 0.1
done

export VITRAL_INSTALL_TEST_SERVER="$SERVER"
export VITRAL_TEST_LOG="$WORK/ran.log"

# --- install.sh, with sh (dash where it is the system's sh) --------------------
test_sh() {
    local home="$WORK/home-sh" dir
    dir="$home/.local/share/vitral"
    mkdir -p "$home"
    run() { env -u DISPLAY -u WAYLAND_DISPLAY -u XDG_CURRENT_DESKTOP HOME="$home" XDG_DATA_HOME= sh "$ROOT/website/public/install.sh" "$@"; }
    # With the stand-in for cosign first on the PATH.
    run_cosign() { PATH="$WORK/cosign:$PATH" run; }

    local apps="$home/.local/share/applications"
    local entry="$apps/sh.vitral.Vitral.desktop"
    # The menu entry an earlier install.sh wrote, which is replaced.
    mkdir -p "$apps"
    printf '[Desktop Entry]\nName=Vitral\nExec="%s/vitral"\n' "$dir" > "$apps/vitral.desktop"

    echo v1.0.0 > "$WORK/latest"
    run > "$WORK/sh.out" || fail "install.sh did not install v1.0.0: $(cat "$WORK/sh.out")"
    grep -q 'SHA-256 checked' "$WORK/sh.out" || fail "install.sh did not report the SHA-256"
    if [ -z "$HAS_COSIGN" ]; then
        grep -q 'cosign is not installed' "$WORK/sh.out" || fail "install.sh did not say cosign is missing"
    fi
    grep -q 'v1.0.0' "$dir/vitral" || fail "install.sh did not put v1.0.0 in $dir"
    [ "$(readlink "$home/.local/bin/vitral")" = "$dir/vitral" ] || fail "install.sh did not link ~/.local/bin/vitral"
    grep -q "^Exec=\"$dir/vitral\"$" "$entry" || fail "install.sh did not write the menu entry"
    # The window's app id names the entry and its icon, as the application
    # writes them (crates/vitral-app/src/desktop_entry.rs).
    for line in "Icon=sh.vitral.Vitral" "StartupWMClass=sh.vitral.Vitral" "TryExec=$dir/vitral"; do
        grep -qx "$line" "$entry" || fail "install.sh's menu entry has no $line: $(cat "$entry")"
    done
    grep -q '"sh.vitral.Vitral"' crates/vitral-app/src/main.rs || fail "the application's window has another app id"
    [ ! -e "$apps/vitral.desktop" ] || fail "install.sh kept the earlier menu entry"
    if command -v desktop-file-validate >/dev/null 2>&1; then
        desktop-file-validate "$entry" || fail "install.sh's menu entry is not valid"
    fi
    pass "install.sh installs, checks the SHA-256 (says so when cosign is missing), links and adds the menu entry"

    echo v2.0.0 > "$WORK/latest"
    : > "$VITRAL_TEST_LOG"
    : > "$COSIGN_TEST_LOG"
    run_desktop() { env -u WAYLAND_DISPLAY -u XDG_CURRENT_DESKTOP HOME="$home" XDG_DATA_HOME= DISPLAY=:99 PATH="$WORK/cosign:$PATH" sh "$ROOT/website/public/install.sh"; }
    run_desktop > "$WORK/sh.out" || fail "install.sh did not update to v2.0.0: $(cat "$WORK/sh.out")"
    grep -q 'Sigstore signature checked' "$WORK/sh.out" || fail "install.sh did not check the Sigstore signature"
    grep -q -- '--certificate-identity https://github.com/mirrolabs/vitral/.github/workflows/release.yml@refs/tags/v2.0.0 ' \
        "$COSIGN_TEST_LOG" || fail "install.sh did not ask cosign for the release workflow's identity: $(cat "$COSIGN_TEST_LOG")"
    grep -q 'v2.0.0' "$dir/vitral" || fail "install.sh did not replace v1.0.0"
    if [ -e "$dir.old" ] || [ -e "$dir.new" ]; then fail "install.sh left a folder behind"; fi
    for _ in $(seq 50); do grep -q '^v2.0.0' "$VITRAL_TEST_LOG" && break; sleep 0.1; done
    grep -q '^v2.0.0' "$VITRAL_TEST_LOG" || fail "install.sh did not open Vitral in a desktop session"
    pass "install.sh checks the Sigstore signature with cosign, replaces the previous version and opens the new one"

    echo bad > "$WORK/latest"
    if run > "$WORK/sh.out" 2>&1; then fail "install.sh accepted a package whose SHA-256 does not match"; fi
    grep -q 'does not match its SHA-256' "$WORK/sh.out" || fail "install.sh did not say why: $(cat "$WORK/sh.out")"
    grep -q 'v2.0.0' "$dir/vitral" || fail "install.sh changed the installed version on a bad download"
    pass "install.sh refuses a package whose SHA-256 does not match, and keeps v2.0.0"

    echo badsig > "$WORK/latest"
    if run_cosign > "$WORK/sh.out" 2>&1; then fail "install.sh accepted a package whose signature does not check out"; fi
    grep -q 'Sigstore signature does not check out' "$WORK/sh.out" || fail "install.sh did not say why: $(cat "$WORK/sh.out")"
    grep -q 'v2.0.0' "$dir/vitral" || fail "install.sh changed the installed version on a bad signature"
    pass "install.sh refuses a package whose Sigstore signature does not check out, and keeps v2.0.0"

    echo v3.0.0-beta > "$WORK/latest"
    run_cosign > "$WORK/sh.out" 2>&1 || fail "install.sh did not install the pre-release: $(cat "$WORK/sh.out")"
    grep -q 'v3.0.0-beta' "$dir/vitral" || fail "install.sh did not install v3.0.0-beta"
    pass "install.sh installs the newest pre-release while there is no other release"

    # Without curl, wget is used only where cosign checks the signature: the
    # commands of this computer but curl, wget and cosign, then wget, then
    # the stand-in for cosign.
    if command -v wget >/dev/null 2>&1; then
        local tools="$WORK/no-curl" d f
        mkdir -p "$tools"
        for d in /usr/local/bin /usr/bin /bin; do
            for f in "$d"/*; do
                case "${f##*/}" in curl | wget | cosign) continue ;; esac
                # -L too: a link to a missing file is not -e, and is made once.
                [ -e "$tools/${f##*/}" ] || [ -L "$tools/${f##*/}" ] || ln -s "$f" "$tools/${f##*/}"
            done
        done
        run_path() { env -u DISPLAY -u WAYLAND_DISPLAY -u XDG_CURRENT_DESKTOP HOME="$home" XDG_DATA_HOME= PATH="$1" sh "$ROOT/website/public/install.sh"; }
        echo v2.0.0 > "$WORK/latest"
        if run_path "$tools" > "$WORK/sh.out" 2>&1; then fail "install.sh ran without curl or wget: $(cat "$WORK/sh.out")"; fi
        grep -q 'it needs curl or wget' "$WORK/sh.out" || fail "install.sh did not say it needs curl or wget: $(cat "$WORK/sh.out")"
        ln -s "$(command -v wget)" "$tools/wget"
        if run_path "$tools" > "$WORK/sh.out" 2>&1; then fail "install.sh downloaded with wget without cosign"; fi
        grep -q 'without curl, it needs cosign' "$WORK/sh.out" || fail "install.sh did not say why: $(cat "$WORK/sh.out")"
        grep -q 'v3.0.0-beta' "$dir/vitral" || fail "install.sh changed the installed version without downloading"
        run_path "$WORK/cosign:$tools" > "$WORK/sh.out" 2>&1 || fail "install.sh did not install with wget and cosign: $(cat "$WORK/sh.out")"
        grep -q 'downloading with wget' "$WORK/sh.out" || fail "install.sh did not say it uses wget"
        grep -q 'Sigstore signature checked' "$WORK/sh.out" || fail "install.sh did not check the signature with wget"
        grep -q 'v2.0.0' "$dir/vitral" || fail "install.sh did not install v2.0.0 with wget"
        pass "without curl, install.sh downloads with wget only where cosign checks the signature"
    else
        echo "installers-test: wget is not installed; the download without curl was not tried"
    fi

    # Away from GNOME (all the runs above), vitral-display is not asked.
    if grep -q '^vitral-display' "$VITRAL_TEST_LOG"; then fail "install.sh ran vitral-display away from GNOME"; fi
    : > "$VITRAL_TEST_LOG"
    env -u DISPLAY -u WAYLAND_DISPLAY HOME="$home" XDG_DATA_HOME= XDG_CURRENT_DESKTOP=ubuntu:GNOME \
        sh "$ROOT/website/public/install.sh" > "$WORK/sh.out" 2>&1 \
        || fail "install.sh did not install on GNOME: $(cat "$WORK/sh.out")"
    grep -q '^vitral-display --update-gnome-extension$' "$VITRAL_TEST_LOG" \
        || fail "install.sh did not have vitral-display install the GNOME Shell extension"
    grep -q 'log out and back in once' "$WORK/sh.out" || fail "install.sh did not say to log in again: $(cat "$WORK/sh.out")"
    pass "install.sh has vitral-display install the GNOME Shell extension on GNOME only, and says to log in again"

    local extension="$home/.local/share/gnome-shell/extensions/vitral-windows@mirrolabs.com"
    mkdir -p "$extension"
    : > "$extension/metadata.json"
    # The icon, as the application draws it when it opens, and another
    # application's, which stays.
    local icons="$home/.local/share/icons/hicolor"
    for size in 48x48 256x256; do
        mkdir -p "$icons/$size/apps"
        : > "$icons/$size/apps/sh.vitral.Vitral.png"
    done
    : > "$icons/48x48/apps/other.png"
    : > "$apps/vitral.desktop"
    run --uninstall > "$WORK/sh.out" || fail "install.sh --uninstall failed"
    if [ -e "$dir" ] || [ -e "$home/.local/bin/vitral" ] || [ -e "$entry" ] || [ -e "$apps/vitral.desktop" ] \
        || [ -e "$extension" ] || [ -e "$icons/48x48/apps/sh.vitral.Vitral.png" ] \
        || [ -e "$icons/256x256/apps/sh.vitral.Vitral.png" ]; then
        fail "install.sh --uninstall left files behind"
    fi
    [ -e "$icons/48x48/apps/other.png" ] || fail "install.sh --uninstall deleted another application's icon"
    pass "install.sh --uninstall removes the folder, the link, the menu entry, the icon and the GNOME Shell extension"
}
test_sh

# --- install.ps1, with PowerShell 7 ------------------------------------------
PWSH="${PWSH:-$(command -v pwsh || true)}"
if [ -z "$PWSH" ]; then
    echo "installers-test: pwsh is not installed; install.ps1 was not run"
    exit 0
fi
test_ps1() {
    local home="$WORK/home-ps"
    mkdir -p "$home/Desktop" "$home/Local" "$home/Roaming/Microsoft/Windows/Start Menu/Programs"
    cat > "$WORK/run.ps1" <<'PS'
param([string]$Mode)
# Linux has no WScript.Shell: a shortcut is a file naming its target.
function New-Object {
    if ($args[0] -ne '-ComObject') { return Microsoft.PowerShell.Utility\New-Object @args }
    $shell = [pscustomobject]@{}
    $shell | Add-Member ScriptMethod CreateShortcut {
        param($Path)
        $link = [pscustomobject]@{ Path = $Path; TargetPath = ''; WorkingDirectory = ''; Description = '' }
        $link | Add-Member ScriptMethod Save { Set-Content -Path $this.Path -Value $this.TargetPath }
        $link
    }
    $shell
}
$script = Get-Content -Raw $env:VITRAL_INSTALLER
if ($Mode -eq 'uninstall') {
    & ([scriptblock]::Create($script)) -Uninstall
} else {
    # As `irm https://vitral.sh/install.ps1 | iex` runs it.
    Invoke-Expression $script
}
PS
    run() {
        HOME="$home" LOCALAPPDATA="$home/Local" APPDATA="$home/Roaming" \
            VITRAL_INSTALLER="$ROOT/website/public/install.ps1" \
            "$PWSH" -NoProfile -NonInteractive -File "$WORK/run.ps1" "$@" < /dev/null
    }
    run_cosign() { PATH="$WORK/cosign:$PATH" run; }
    local dir="$home/Local/Programs/Vitral" menu="$home/Roaming/Microsoft/Windows/Start Menu/Programs/Vitral.lnk"

    echo v1.0.0 > "$WORK/latest"
    : > "$VITRAL_TEST_LOG"
    run > "$WORK/ps.out" 2>&1 || fail "install.ps1 did not install v1.0.0: $(cat "$WORK/ps.out")"
    grep -q 'SHA-256 checked' "$WORK/ps.out" || fail "install.ps1 did not report the SHA-256"
    if [ -z "$HAS_COSIGN" ]; then
        grep -q 'cosign is not installed' "$WORK/ps.out" || fail "install.ps1 did not say cosign is missing"
    fi
    grep -q 'v1.0.0' "$dir/vitral.exe" || fail "install.ps1 did not put v1.0.0 in $dir"
    [ "$(cat "$menu")" = "$dir/vitral.exe" ] || fail "install.ps1 did not add the Start menu shortcut"
    [ ! -e "$home/Desktop/Vitral.lnk" ] || fail "install.ps1 added a desktop shortcut without asking"
    for _ in $(seq 50); do grep -q '^v1.0.0' "$VITRAL_TEST_LOG" && break; sleep 0.1; done
    grep -q '^v1.0.0' "$VITRAL_TEST_LOG" || fail "install.ps1 did not open Vitral"
    pass "install.ps1 (through Invoke-Expression) installs, checks the SHA-256, adds the shortcut, opens Vitral"

    # A running copy of the installed version (a program named vitral that
    # runs from the folder) is closed before the folder is replaced. perl
    # runs under any name; sleep may be one program for all of coreutils,
    # which a copy under another name is not.
    cp "$(command -v perl)" "$dir/vitral"
    "$dir/vitral" -e 'sleep 300' &
    local running=$!
    echo v2.0.0 > "$WORK/latest"
    : > "$COSIGN_TEST_LOG"
    run_cosign > "$WORK/ps.out" 2>&1 || fail "install.ps1 did not update to v2.0.0: $(cat "$WORK/ps.out")"
    grep -q 'Sigstore signature checked' "$WORK/ps.out" || fail "install.ps1 did not check the Sigstore signature"
    grep -q -- '--certificate-identity https://github.com/mirrolabs/vitral/.github/workflows/release.yml@refs/tags/v2.0.0 ' \
        "$COSIGN_TEST_LOG" || fail "install.ps1 did not ask cosign for the release workflow's identity: $(cat "$COSIGN_TEST_LOG")"
    grep -q 'v2.0.0' "$dir/vitral.exe" || fail "install.ps1 did not replace v1.0.0"
    [ ! -e "$dir/vitral" ] || fail "install.ps1 kept files of the previous version"
    if [ -e "$dir.old" ] || [ -e "$dir.new" ]; then fail "install.ps1 left a folder behind"; fi
    grep -q 'Closing Vitral' "$WORK/ps.out" || fail "install.ps1 did not close the running Vitral"
    if kill -0 "$running" 2>/dev/null; then fail "the running Vitral was not closed"; fi
    pass "install.ps1 checks the Sigstore signature with cosign, closes the running Vitral and replaces the previous version"

    echo bad > "$WORK/latest"
    if run > "$WORK/ps.out" 2>&1; then fail "install.ps1 accepted a package whose SHA-256 does not match"; fi
    grep -q 'does not match its SHA-256' "$WORK/ps.out" || fail "install.ps1 did not say why: $(cat "$WORK/ps.out")"
    grep -q 'v2.0.0' "$dir/vitral.exe" || fail "install.ps1 changed the installed version on a bad download"
    pass "install.ps1 refuses a package whose SHA-256 does not match, and keeps v2.0.0"

    echo badsig > "$WORK/latest"
    if run_cosign > "$WORK/ps.out" 2>&1; then fail "install.ps1 accepted a package whose signature does not check out"; fi
    grep -q 'Sigstore signature does not check out' "$WORK/ps.out" || fail "install.ps1 did not say why: $(cat "$WORK/ps.out")"
    grep -q 'v2.0.0' "$dir/vitral.exe" || fail "install.ps1 changed the installed version on a bad signature"
    pass "install.ps1 refuses a package whose Sigstore signature does not check out, and keeps v2.0.0"

    echo v3.0.0-beta > "$WORK/latest"
    run_cosign > "$WORK/ps.out" 2>&1 || fail "install.ps1 did not install the pre-release: $(cat "$WORK/ps.out")"
    grep -q 'v3.0.0-beta' "$dir/vitral.exe" || fail "install.ps1 did not install v3.0.0-beta"
    pass "install.ps1 installs the newest pre-release while there is no other release"

    export VITRAL_TEST_EXIT=1
    if run uninstall > "$WORK/ps.out" 2>&1; then fail "install.ps1 -Uninstall went on after vitral-windows.exe --uninstall failed"; fi
    unset VITRAL_TEST_EXIT
    grep -q 'could be removed' "$WORK/ps.out" || fail "install.ps1 -Uninstall did not say why: $(cat "$WORK/ps.out")"
    [ -e "$dir/vitral-windows.exe" ] || fail "install.ps1 -Uninstall deleted the folder after a failed removal"
    pass "install.ps1 -Uninstall keeps the folder when vitral-windows.exe --uninstall fails, to run again"

    : > "$VITRAL_TEST_LOG"
    run uninstall > "$WORK/ps.out" 2>&1 || fail "install.ps1 -Uninstall failed: $(cat "$WORK/ps.out")"
    grep -q '^vitral-windows --uninstall' "$VITRAL_TEST_LOG" || fail "install.ps1 -Uninstall did not run vitral-windows.exe --uninstall"
    if [ -e "$dir" ] || [ -e "$menu" ]; then fail "install.ps1 -Uninstall left files behind"; fi
    pass "install.ps1 -Uninstall runs vitral-windows.exe --uninstall and removes the folder and the shortcut"
}
test_ps1
echo "installers-test: all passed"

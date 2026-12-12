#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs scripts/kde-test.cjs against a KDE Plasma 6 session in a virtual
# machine, for hosts without a graphics device (a container, a CI runner):
# KWin records a screen only with OpenGL compositing, and its virtual
# backend composites with OpenGL only on a DRM render node.
#
# The machine boots the distribution's own kernel (downloaded with apt, not
# installed) under QEMU, with KVM where there is one, else emulated. Its
# system is this host's /usr, /etc, /var, /home and /opt, shared read-only
# under memory overlays, so it runs the KWin, PipeWire and Mesa installed
# here; the kernel's vgem module gives the render node, Mesa's software
# renderer draws (softpipe when emulated: llvmpipe's generated code crashes
# under QEMU's emulation). vitral-display serves the page on the machine's
# port 7421, forwarded to this host's 17421, and the browser runs here.
#
# Needs a Debian or Ubuntu host with qemu-system-x86, busybox-static, zstd,
# and what scripts/kde-test.sh needs (installed here: the machine uses it).
# About 200 MB of disk under target/kde-vm.
# Usage: scripts/kde-vm.sh [test script, default scripts/kde-test.cjs]
set -euo pipefail
SCRIPT="${1:-scripts/kde-test.cjs}"
cd "$(dirname "$0")/.."
ROOT="$PWD"
WORK="${WORK:-$ROOT/target/kde-vm}"
KERNEL="${KERNEL:-$(apt-cache depends linux-image-generic 2>/dev/null \
    | sed -n 's/.*Depends: linux-image-\([0-9].*-generic\)$/\1/p' | head -1)}"
[ -n "$KERNEL" ] || { echo "kde-vm: no kernel found with apt; set KERNEL" >&2; exit 2; }
BUSYBOX="$(command -v busybox)"
file -L "$BUSYBOX" | grep -q 'statically linked' || { echo "kde-vm: needs busybox-static" >&2; exit 2; }
[ -n "${NO_BUILD:-}" ] || cargo build --release --quiet --bin vitral-display
[ -f crates/vitral-web/dist/index.html ] || { echo "kde-vm: run scripts/build-web.sh first" >&2; exit 2; }

mkdir -p "$WORK/cmd" "$WORK/logs" "$WORK/bin"
rm -f "$WORK"/cmd/* "$WORK"/logs/*
cp target/release/vitral-display "$WORK/bin/"
rm -rf "$WORK/bin/web" && cp -r crates/vitral-web/dist "$WORK/bin/web"

# The kernel and the modules the machine loads: 9p for its system, overlay,
# and vgem for the render node.
MODULES="netfs 9pnet 9pnet_virtio 9p overlay vgem"
if [ ! -f "$WORK/vmlinuz-$KERNEL" ]; then
    rm -rf "$WORK/debs" "$WORK/x" "$WORK/mods" && mkdir -p "$WORK/debs" "$WORK/x" "$WORK/mods"
    (cd "$WORK/debs" && apt-get download "linux-image-$KERNEL" "linux-modules-$KERNEL" \
        "linux-modules-extra-$KERNEL")
    for deb in "$WORK"/debs/*.deb; do dpkg -x "$deb" "$WORK/x"; done
    for m in $MODULES; do
        found="$(find "$WORK/x/lib/modules" -name "$m.ko*" | head -1)"
        case "$found" in
            *.zst) zstd -qd "$found" -o "$WORK/mods/$m.ko" ;;
            *) cp "$found" "$WORK/mods/$m.ko" ;;
        esac
    done
    cp "$WORK/x/boot/vmlinuz-$KERNEL" "$WORK/vmlinuz-$KERNEL"
    rm -rf "$WORK/debs" "$WORK/x"
fi

# The machine's first program: the modules, a root in memory over the
# host's system, then guest.sh. /proc, /sys, /dev, /run and /tmp are its
# own: over 9p, the host's would be dropped as they change.
INITRD="$WORK/initrd"
rm -rf "$INITRD" && mkdir -p "$INITRD"/{bin,mods,dev,proc,sys,newroot}
cp "$BUSYBOX" "$INITRD/bin/busybox"
cp "$WORK"/mods/*.ko "$INITRD/mods/"
cat > "$INITRD/init" <<EOF
#!/bin/busybox sh
/bin/busybox --install -s /bin
export PATH=/bin
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev
for m in $MODULES; do insmod /mods/\$m.ko || echo "init: \$m failed"; done
mount -t tmpfs -o size=3g tmpfs /newroot
cd /newroot
mkdir -p proc sys dev run tmp root mnt/work lower upper
for d in bin sbin lib lib64 lib32; do ln -s usr/\$d \$d; done
for d in usr etc var home opt; do
    mkdir -p lower/\$d upper/\$d/up upper/\$d/work \$d
    mount -t 9p -o trans=virtio,version=9p2000.L,msize=524288,cache=loose,ro host_\$d lower/\$d
    mount -t overlay -o lowerdir=lower/\$d,upperdir=upper/\$d/up,workdir=upper/\$d/work overlay \$d
done
mount -t 9p -o trans=virtio,version=9p2000.L,msize=524288 work mnt/work
cd /
for d in proc sys dev; do mount --move /\$d /newroot/\$d; done
exec switch_root /newroot /bin/bash /mnt/work/guest.sh
EOF
chmod +x "$INITRD/init"
(cd "$INITRD" && find . | cpio -o -H newc 2>/dev/null | gzip -1 > "$WORK/initrd.gz")

# In the machine: its devices and network, then each script the host drops
# in cmd/, its output beside it (NAME.out, then NAME.done).
cat > "$WORK/guest.sh" <<'EOF'
exec > /mnt/work/logs/guest.log 2>&1
mkdir -p /dev/pts /dev/shm
mount -t devpts devpts /dev/pts; mount -t tmpfs tmpfs /dev/shm
mount -t tmpfs tmpfs /run; mount -t tmpfs tmpfs /tmp
ip link set lo up; ip link set eth0 up
ip addr add 10.0.2.15/24 dev eth0; ip route add default via 10.0.2.2
touch /mnt/work/logs/ready
while true; do
    for f in /mnt/work/cmd/*.sh; do
        [ -e "$f" ] && [ ! -e "$f.started" ] || continue
        touch "$f.started"
        ( bash "$f" > "$f.out" 2>&1; echo "exit $?" > "$f.done" ) &
    done
    sleep 0.5
done
EOF

# Runs a command line in the session, as KDE_SHELL: its output, its status.
cat > "$WORK/shell.sh" <<EOF
#!/bin/sh
f="$WORK/cmd/\$(date +%s%N).sh"
printf '. /mnt/work/session.env\n%s\n' "\$1" > "\$f.tmp" && mv "\$f.tmp" "\$f"
while [ ! -s "\$f.done" ]; do sleep 0.2; done
cat "\$f.out"
exit "\$(sed -n 's/^exit //p' "\$f.done")"
EOF
cat > "$WORK/session.env" <<'EOF'
export XDG_RUNTIME_DIR=/run/user/0 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/0/bus
export WAYLAND_DISPLAY=wayland-0 QT_QPA_PLATFORM=wayland HOME=/root LANG=C.UTF-8
export XDG_CURRENT_DESKTOP=KDE XDG_SESSION_TYPE=wayland KDE_FULL_SESSION=true KDE_SESSION_VERSION=6
EOF

ACCEL=tcg,thread=multi SLOW="${SLOW:-6}" GALLIUM=softpipe
if [ -w /dev/kvm ]; then ACCEL=kvm SLOW="${SLOW:-1}" GALLIUM=llvmpipe; fi
SHARES=()
for d in usr etc var home opt; do
    SHARES+=(-fsdev "local,id=host_$d,path=/$d,security_model=passthrough,readonly=on"
        -device "virtio-9p-pci,fsdev=host_$d,mount_tag=host_$d")
done
qemu-system-x86_64 -accel "$ACCEL" -cpu max -smp "$(nproc)" -m 6G \
    -kernel "$WORK/vmlinuz-$KERNEL" -initrd "$WORK/initrd.gz" \
    -append "console=ttyS0 rdinit=/init quiet" "${SHARES[@]}" \
    -fsdev "local,id=work,path=$WORK,security_model=passthrough" \
    -device virtio-9p-pci,fsdev=work,mount_tag=work \
    -netdev user,id=n0,hostfwd=tcp:127.0.0.1:17421-:7421 -device virtio-net-pci,netdev=n0 \
    -nographic -serial "file:$WORK/logs/serial.log" -monitor none &
QEMU=$!
trap 'kill $QEMU 2>/dev/null || true' EXIT
for _ in $(seq 1 600); do [ -e "$WORK/logs/ready" ] && break; sleep 0.5; done
[ -e "$WORK/logs/ready" ] || { echo "kde-vm: the machine did not start" >&2; cat "$WORK/logs/serial.log"; exit 1; }

# The session: D-Bus, PipeWire, KWin with OpenGL; then vitral-display, its
# standard input the file display.in, which the test appends lines to.
sh "$WORK/shell.sh" "$(cat <<EOF
mkdir -p \$XDG_RUNTIME_DIR \$HOME/.config && chmod 700 \$XDG_RUNTIME_DIR
printf '[Daemon]\nAutolock=false\nLockOnResume=false\n' > \$HOME/.config/kscreenlockerrc
printf '[Wayland]\nInputMethod=\n' > \$HOME/.config/kwinrc
dbus-daemon --session --address=\$DBUS_SESSION_BUS_ADDRESS --fork
pipewire > /mnt/work/logs/pipewire.log 2>&1 &
sleep 1
wireplumber > /mnt/work/logs/wireplumber.log 2>&1 &
GALLIUM_DRIVER=$GALLIUM LIBGL_ALWAYS_SOFTWARE=1 KWIN_COMPOSE=O2 setsid kwin_wayland --virtual \
    --width 1280 --height 800 --socket wayland-0 > /mnt/work/logs/kwin.log 2>&1 < /dev/null &
for _ in \$(seq 1 600); do qdbus6 org.kde.KWin /KWin >/dev/null 2>&1 && break; sleep 0.5; done
qdbus6 org.kde.KWin /KWin org.kde.KWin.supportInformation | grep -E 'Compositing Type|renderer string'
: > /mnt/work/display.in
cd /tmp && tail -n 0 ---disable-inotify -s 0.3 -f /mnt/work/display.in | setsid \
    /mnt/work/bin/vitral-display --web 0.0.0.0:7421 --identity-dir /tmp/display-id \
    --until-input-ends --video off > /mnt/work/logs/display.log 2>&1 &
EOF
)"
for _ in $(seq 1 600); do grep -q 'open http' "$WORK/logs/display.log" 2>/dev/null && break; sleep 0.5; done

status=0
SLOW="$SLOW" KDE_SHELL="sh $WORK/shell.sh" DISPLAY_URL=http://127.0.0.1:17421/ \
    DISPLAY_LOG="$WORK/logs/display.log" DISPLAY_INPUT="$WORK/display.in" node "$SCRIPT" || status=$?
[ "$status" = 0 ] || echo "kde-vm: logs in $WORK/logs" >&2
exit "$status"

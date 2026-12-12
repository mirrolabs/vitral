#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Sets up a Raspberry Pi as a USB Ethernet gadget, so that a cable from its
# USB-C port (the USB data port on a Pi Zero 2 W) to a computer is a network
# link between them, faster and steadier than Wi-Fi, for Vitral to run over
# (docs/usb.md). It is a one-time configuration of the board's system, as
# setting up its Wi-Fi is: the stock dwc2 overlay, the kernel's own
# configfs and a small DHCP server; nothing is built. Vitral itself runs
# without administrator rights.
#
# On the board's side of the cable the board is 10.55.0.1, and it hands the
# computer 10.55.0.2, the same address every time, with no route and no
# name server: the computer's own network stays as it is.
#
#   sudo scripts/usb-gadget.sh            NCM: Linux, macOS, Windows 11
#   sudo scripts/usb-gadget.sh --rndis    RNDIS: for older Windows
#   sudo scripts/usb-gadget.sh --remove
#
# Then reboot. Needs dnsmasq's program: sudo apt install dnsmasq-base

set -euo pipefail

NAME=vitral-usb
BIN=/usr/local/sbin/$NAME
UNIT=/etc/systemd/system/$NAME.service
MODULES=/etc/modules-load.d/$NAME.conf
NM=/etc/NetworkManager/conf.d/$NAME.conf
MARK="# Vitral: the USB port as a network gadget (scripts/usb-gadget.sh)"
OVERLAY="dtoverlay=dwc2,dr_mode=peripheral"

usage() {
    echo "usage: sudo $0 [--rndis | --remove]" >&2
    exit 2
}

[ $# -le 1 ] || usage
FUNCTION=ncm
case "${1:-}" in
    "") ;;
    --rndis) FUNCTION=rndis ;;
    --remove) ;;
    *) usage ;;
esac
if [ "$(id -u)" -ne 0 ]; then
    echo "This changes the board's system configuration: run it with sudo." >&2
    exit 1
fi

# The boot configuration: /boot/firmware on Raspberry Pi OS 12 and later.
CONFIG=/boot/firmware/config.txt
[ -f "$CONFIG" ] || CONFIG=/boot/config.txt

if [ "${1:-}" = --remove ]; then
    systemctl disable --now "$NAME.service" 2>/dev/null || true
    rm -f "$BIN" "$UNIT" "$MODULES" "$NM"
    if [ -f "$CONFIG" ]; then
        sed -i "\|^$MARK\$|{N;d}" "$CONFIG"
    fi
    systemctl daemon-reload
    echo "Removed. Reboot to give the USB port back to its usual role."
    exit 0
fi

if [ ! -f "$CONFIG" ]; then
    echo "No $CONFIG: this script knows the Raspberry Pi's boot configuration only." >&2
    echo "On another board, enable its USB device controller, then follow docs/usb.md." >&2
    exit 1
fi
if ! command -v dnsmasq >/dev/null; then
    echo "dnsmasq's program is missing: sudo apt install dnsmasq-base" >&2
    exit 1
fi

# The port as a USB device rather than a host, in every model's section.
if ! grep -qxF "$MARK" "$CONFIG"; then
    printf '\n[all]\n%s\n%s\n' "$MARK" "$OVERLAY" >> "$CONFIG"
fi
printf 'dwc2\nlibcomposite\n' > "$MODULES"

# The gadget's interface is set up here, not by the board's network manager.
if [ -d "$(dirname "$NM")" ]; then
    printf '[keyfile]\nunmanaged-devices=interface-name:usb0\n' > "$NM"
fi

cat > "$BIN" <<EOF
#!/usr/bin/env bash
# Written by scripts/usb-gadget.sh: the USB port as a network link ($FUNCTION),
# 10.55.0.1 on this side, 10.55.0.2 handed to the computer.
set -euo pipefail
G=/sys/kernel/config/usb_gadget/vitral
modprobe libcomposite
mountpoint -q /sys/kernel/config || mount -t configfs none /sys/kernel/config
if [ ! -d "\$G" ]; then
    mkdir -p "\$G"
    cd "\$G"
    # The Linux Foundation's composite gadget.
    echo 0x1d6b > idVendor
    echo 0x0104 > idProduct
    echo 0x0100 > bcdDevice
    echo 0x0200 > bcdUSB
    mkdir -p strings/0x409 configs/c.1/strings/0x409
    SERIAL=\$(tr -dc '0-9a-f' < /proc/device-tree/serial-number 2>/dev/null || true)
    echo "\${SERIAL:-0000000000000001}" > strings/0x409/serialnumber
    echo "Raspberry Pi" > strings/0x409/manufacturer
    echo "Vitral screen" > strings/0x409/product
    echo "Network" > configs/c.1/strings/0x409/configuration
    echo 250 > configs/c.1/MaxPower
    mkdir -p functions/$FUNCTION.usb0
    # Addresses of the link's two ends, the same at every start, made from
    # the board's serial number so that two boards differ.
    MAC=\$(echo "\${SERIAL:-1}" | md5sum | sed 's/^\(..\)\(..\)\(..\)\(..\).*/\1:\2:\3:\4/')
    echo "02:\$MAC:01" > functions/$FUNCTION.usb0/dev_addr
    echo "02:\$MAC:02" > functions/$FUNCTION.usb0/host_addr
    if [ $FUNCTION = rndis ]; then
        # Windows loads its own RNDIS driver for a device that says so.
        echo 1 > os_desc/use
        echo 0xcd > os_desc/b_vendor_code
        echo MSFT100 > os_desc/qw_sign
        echo RNDIS > functions/rndis.usb0/os_desc/interface.rndis/compatible_id
        echo 5162001 > functions/rndis.usb0/os_desc/interface.rndis/sub_compatible_id
        ln -s configs/c.1 os_desc/
    fi
    ln -s functions/$FUNCTION.usb0 configs/c.1/
fi
cd "\$G"
if [ -z "\$(cat UDC)" ]; then
    ls /sys/class/udc | head -n 1 > UDC
fi
IF=\$(cat functions/$FUNCTION.usb0/ifname)
ip address replace 10.55.0.1/24 dev "\$IF"
ip link set "\$IF" up
# Only the computer's address, for a few hours at a time; no router and no
# name server, so the computer keeps its own network for everything else.
exec dnsmasq --keep-in-foreground --conf-file=/dev/null --port=0 \\
    --interface="\$IF" --bind-interfaces \\
    --dhcp-range=10.55.0.2,10.55.0.2,255.255.255.0,6h \\
    --dhcp-option=3 --dhcp-option=6 --dhcp-leasefile=/run/$NAME.leases
EOF
chmod 755 "$BIN"

cat > "$UNIT" <<EOF
[Unit]
Description=Vitral: the USB port as a network link to a computer
After=local-fs.target
Before=network.target

[Service]
ExecStart=$BIN
Restart=on-failure
RestartSec=3

[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable "$NAME.service" >/dev/null

echo "Ready. Reboot, then connect the board's USB port to the computer with a"
echo "data cable. The board is 10.55.0.1 on the cable, the computer 10.55.0.2."
echo "See docs/usb.md for the rest: the screen, the power the board draws."

# A USB cable as the link

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

A USB-C cable between the computer and a phone, a tablet or a Raspberry Pi is a faster
and steadier link than Wi-Fi: no other device shares it, nothing is lost on it, and the
round trip stays under a millisecond. Vitral uses it with no driver of its own.

## How it works

A phone or tablet that shares its connection over USB (USB tethering), or a board set up
as a USB Ethernet gadget, shows on the computer as one more network interface (RNDIS,
NCM or ECM), with an address on each side of the cable. Vitral's links (WebTransport and
WebSocket for browsers, TCP for native receivers) run over it as over any network;
everything above the link, the layers, the video and the rate control, is the same.

What Vitral adds is knowing which addresses are on a cable (`vitral-transport::usb`):

- **Linux**: an interface is a USB link when the driver of its device, in
  `/sys/class/net/<interface>/device/driver`, is one of the kernel's for networking with
  a device over USB: `rndis_host` (Android), `cdc_ncm`, `cdc_ether`, `cdc_eem`,
  `cdc_subset` (boards and other gadgets), `ipheth` (iPhone). On a board, its own end of
  the cable, an interface of its USB gadget, is one too. A USB Ethernet adapter, whose
  driver is a network card's (such as `r8152`), is a wired network, not a device. A
  virtual interface whose name starts with `usb` counts as a cable, for tests. Addresses
  come from `ip -o -4 addr show`.
- **Windows**: an adapter is a USB link when its description names one: "Remote NDIS
  based Internet Sharing Device" (Android), "UsbNcm Host Device" (NCM),
  "USB Ethernet/RNDIS Gadget", "Apple Mobile Device Ethernet" (iPhone). PowerShell lists
  them with their addresses through .NET's `NetworkInterface.GetAllNetworkInterfaces()`;
  no new call to Windows is made.

With that:

- A sender listening on every address (`--web 0.0.0.0:7421`, as the application does)
  also listens on cables plugged in later. It names their addresses first: the QR code's
  address carries them in `u`, before the network's address in `a` (spec section 3.3):
  `https://vitral.sh/receiver/#v=0&a=192.168.1.10:7421&h=...&u=192.168.42.37:7421`.
  It prints them too: `linked by USB at 192.168.42.37: a device on the cable connects
  through it`. With the page it serves itself, it prints, and shows as its code, the
  cable's address: `open http://192.168.42.37:7421 in a browser on the device linked by
  USB, or http://192.168.1.10:7421 on the network`.
- The page tries the cable's addresses first, then the network's; away from the cable,
  a page waits 0.6 s for each, then tries the network at once. Linked through the
  network, it tries the cable every 5 seconds, and once the cable answers it links again
  through it: a cable plugged in while the screen shows is taken within seconds. A cable
  unplugged ends that link; the page links again through the network.
- The page shows **USB** at its top right for a few seconds when a link starts over a
  cable. The page a sender serves itself asks it (`GET /via` answers `usb` or `network`
  by the address the request came to).
- The sender says `connected through ... over USB`, and the application marks the device
  **USB** in its list of devices.
- A native receiver says `connected over a post-quantum encrypted link (ML-KEM-768 +
  X25519) over USB`, and its window's title reads "Vitral · USB".
- A sender that connects to a native receiver takes several addresses, tried in order,
  the first that answers within 3 seconds taken: `--connect 10.55.0.1:7420,192.168.1.20:7420`.
  In the application, give the computer's address as `10.55.0.1, 192.168.1.20`. The
  order is kept at each new link; a link through the network is not moved to the cable
  while it lasts.

Only IPv4 addresses are named; the cable's IPv6 link-local addresses need a zone that
an address in a page cannot carry.

## A phone or a tablet

1. Connect it to the computer with a data cable.
2. **Android**: Settings, Network and internet, Hotspot and tethering, **USB
   tethering** (the words vary by maker). **iPhone, iPad with cellular**: Settings,
   Personal Hotspot, Allow Others to Join; on Windows, iTunes or the Apple Devices app
   provides the driver. A Wi-Fi-only iPad has no Personal Hotspot, and no link over USB.
3. Start sharing on the computer, then scan the code on the device as usual.

An Android device with USB debugging on can also connect without tethering: the
application finds it with `adb` and maps the sender's port onto the device
(`adb reverse`), so its browser reaches the sender at `http://127.0.0.1:<port>`, and
*Open over USB* opens Vitral's page on it (`crates/vitral-app/src/usb_connect.rs`). The
device asks once to allow the computer's debugging, and `adb` must be installed, which
the application offers to do.

Tethering also offers the phone's internet to the computer, which may take it as its
own route. To keep the computer's own network for everything else:

- **Linux** (NetworkManager): `nmcli connection modify "<the cable's connection>"
  ipv4.never-default yes`, then plug the cable again.
- **Windows**: give the adapter a high metric, as an administrator:
  `Set-NetIPInterface -InterfaceAlias "<adapter>" -InterfaceMetric 9000`.

On Windows the tethered network is usually marked public. The application's button that
lets devices through the firewall allows public networks while the computer is on one:
press it once with the cable plugged in. On Linux, a firewall that limits incoming
connections must let the cable's interface in, for example
`sudo ufw allow in on usb0 to any port 7421` (TCP and UDP).

## A Raspberry Pi

A Raspberry Pi 4 or 5 is a USB device on its USB-C port, a Pi Zero 2 W on its micro-USB
data port (marked USB). The board's side is set up once with `scripts/usb-gadget.sh`,
run on the board; it changes the board's system configuration, as setting up its Wi-Fi
does, and builds nothing:

```sh
sudo apt install dnsmasq-base
sudo scripts/usb-gadget.sh           # NCM: Linux, macOS, Windows 11
sudo scripts/usb-gadget.sh --rndis   # RNDIS: older Windows
sudo reboot
```

It adds `dtoverlay=dwc2,dr_mode=peripheral` to the boot configuration
(`/boot/firmware/config.txt`), loads `libcomposite`, and installs a service,
`vitral-usb`, that at each start:

1. creates the gadget through configfs, one network function (`ncm` or `rndis`, with the
   descriptors Windows reads to load its RNDIS driver by itself):

   ```sh
   G=/sys/kernel/config/usb_gadget/vitral
   mkdir -p $G && cd $G
   echo 0x1d6b > idVendor && echo 0x0104 > idProduct
   mkdir -p strings/0x409 configs/c.1 functions/ncm.usb0
   echo "Vitral screen" > strings/0x409/product
   ln -s functions/ncm.usb0 configs/c.1/
   ls /sys/class/udc | head -n 1 > UDC
   ```

2. gives the board `10.55.0.1/24` on the gadget's interface, which NetworkManager is told
   to leave alone;
3. runs a DHCP server (`dnsmasq`, its own instance, DHCP only) that hands the computer
   `10.55.0.2`, the same address every time, with no route and no name server.

`sudo scripts/usb-gadget.sh --remove` undoes it. On another board, the same configfs
steps apply once its USB device controller is enabled.

The cable also powers the board. A computer's USB-C port gives 15 W at most, enough for
a Pi Zero 2 W and for a Pi 4 showing a screen; a Pi 5 then limits the power of its own
USB ports. A board that reboots under load needs a USB-C hub with its own power supply,
or its usual supply and a data cable to the computer's USB-A port (a Pi 4 or 5 still
takes data only through its USB-C port).

Then, with the browser receiver (docs/raspberry-pi.md), give the computer's address on
the cable first:

```sh
scripts/raspberry-pi.sh http://10.55.0.2:7421 http://192.168.1.10:7421
```

The board opens the page at the first address that answers; shown from the network, it
returns to the cable once the cable answers. The page pairs once at each address.

With the native receiver, the board listens and the computer connects, the cable first:

```sh
vitral-receiver --listen 0.0.0.0:7420                         # on the board
vitral-display --connect 10.55.0.1:7420,192.168.1.20:7420     # on the computer
```

## Tests

- Unit tests: sample `/sys` trees (a phone, a board seen from the computer, an iPhone, a
  USB Ethernet adapter, Wi-Fi, a board's own gadget, virtual interfaces), sample lists of
  Windows adapters, `ip`'s output, the order of addresses, the page's address with `u`,
  the ways the page takes and gives up, receivers tried in order, `/via`.
- In the lab, a pair of virtual interfaces stands in for a cable, its end on this side
  named `usb0` (as root, or in a network namespace of one's own):

  ```sh
  sudo ip link add usb0 type veth peer name cable0
  sudo ip addr add 10.55.0.2/24 dev usb0 && sudo ip addr add 10.55.0.1/24 dev cable0
  sudo ip link set usb0 up && sudo ip link set cable0 up
  USB=10.55.0.2 node scripts/web-test.cjs                        # the page it serves
  PAGES=target/pages USB=10.55.0.2 node scripts/web-test.cjs     # the website's page
  PAGES=target/pages USB=10.55.0.2 USB_GONE=1 node scripts/web-test.cjs
  ```

  The page and the demo must say the link went over USB; with `USB_GONE`, the cable's
  address answers nothing and the page must link through the network.
- What needs the hardware: a phone tethered to Windows and to Linux (the adapters'
  descriptions and drivers named above, Windows' firewall on the tethered network), and
  a Raspberry Pi as a gadget (the overlay on a Pi 5's USB-C port, NCM on Windows 11,
  RNDIS on Windows 10, the board's gadget interface seen as a cable, power).

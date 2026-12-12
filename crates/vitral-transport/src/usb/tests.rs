// SPDX-License-Identifier: AGPL-3.0-only

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::linux::parse_ip_addr;
use super::windows::{is_usb_adapter, parse_adapters};
use super::*;

fn v4(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn at(text: &str, usb: bool) -> Address {
    Address { ip: v4(text), usb }
}

#[test]
fn usb_links_come_first_then_the_route_then_the_others() {
    let found = vec![
        at("127.0.0.1", false),
        at("172.17.0.1", false),
        at("192.168.1.23", false),
        at("10.55.0.2", true),
        at("169.254.10.3", false),
        at("192.168.42.37", true),
    ];
    let ordered = ordered(found, Some(v4("192.168.1.23")));
    assert_eq!(
        ordered,
        vec![
            at("10.55.0.2", true),
            at("192.168.42.37", true),
            at("192.168.1.23", false),
            at("172.17.0.1", false),
        ]
    );
}

#[test]
fn a_usb_link_keeps_its_link_local_address_and_each_address_comes_once() {
    let found = vec![
        at("169.254.7.9", true),
        at("192.168.1.23", false),
        at("192.168.1.23", false),
    ];
    let ordered = ordered(found, Some(v4("192.168.1.23")));
    assert_eq!(
        ordered,
        vec![at("169.254.7.9", true), at("192.168.1.23", false)]
    );
    // The route alone, when the system lists nothing; never the loopback.
    assert_eq!(
        super::ordered(Vec::new(), Some(v4("10.0.0.4"))),
        vec![at("10.0.0.4", false)]
    );
    assert!(super::ordered(Vec::new(), Some(v4("127.0.0.1"))).is_empty());
    // A phone that shares its connection may carry the route too: still USB.
    let tethered = super::ordered(vec![at("192.168.42.37", true)], Some(v4("192.168.42.37")));
    assert_eq!(tethered, vec![at("192.168.42.37", true)]);
}

#[test]
fn an_ipv4_address_seen_through_ipv6_is_itself() {
    let mapped = IpAddr::V6(Ipv4Addr::new(10, 55, 0, 2).to_ipv6_mapped());
    assert_eq!(unmapped(mapped), v4("10.55.0.2"));
    assert_eq!(
        unmapped(IpAddr::V6(Ipv6Addr::LOCALHOST)),
        "::1".parse::<IpAddr>().unwrap()
    );
}

#[test]
fn ip_lists_interfaces_and_their_addresses() {
    let text = "\
1: lo    inet 127.0.0.1/8 scope host lo\\       valid_lft forever preferred_lft forever
3: wlp0s20f3    inet 192.168.1.23/24 brd 192.168.1.255 scope global dynamic noprefixroute wlp0s20f3\\       valid_lft 85000sec preferred_lft 85000sec
7: enp0s20f0u2    inet 192.168.42.37/24 brd 192.168.42.255 scope global dynamic noprefixroute enp0s20f0u2\\       valid_lft 3500sec preferred_lft 3500sec
9: usb0@usbpeer    inet 10.55.0.2/24 scope global usb0\\       valid_lft forever preferred_lft forever
not a line of ip
";
    assert_eq!(
        parse_ip_addr(text),
        vec![
            ("lo".to_owned(), v4("127.0.0.1")),
            ("wlp0s20f3".to_owned(), v4("192.168.1.23")),
            ("enp0s20f0u2".to_owned(), v4("192.168.42.37")),
            ("usb0".to_owned(), v4("10.55.0.2")),
        ]
    );
}

#[test]
fn windows_names_usb_links_in_their_adapters_descriptions() {
    let text = "Intel(R) Wi-Fi 6 AX201 160MHz\t192.168.1.23\r\n\
                Remote NDIS based Internet Sharing Device\t192.168.42.37\r\n\
                UsbNcm Host Device\t10.55.0.23\r\n\
                USB Ethernet/RNDIS Gadget #2\t169.254.20.5\r\n\
                Apple Mobile Device Ethernet\t172.20.10.2\r\n\
                Realtek USB GbE Family Controller\t192.168.1.40\r\n\
                Hyper-V Virtual Ethernet Adapter\t172.29.16.1\r\n\
                Bluetooth Device (Personal Area Network)\tnot an address\r\n";
    let adapters = parse_adapters(text);
    assert_eq!(adapters.len(), 7);
    let usb: Vec<bool> = adapters.iter().map(|(d, _)| is_usb_adapter(d)).collect();
    assert_eq!(usb, [false, true, true, true, true, false, false]);
    assert_eq!(adapters[1].1, v4("192.168.42.37"));
    assert!(!is_usb_adapter("Intel(R) Ethernet Connection I219-LM"));
    assert!(!is_usb_adapter(
        "Killer(TM) Wi-Fi 6E AX1675i 160MHz Wireless Network Adapter"
    ));
}

#[test]
fn the_powershell_lines_ask_for_ipv4_addresses_with_their_adapters() {
    let script = super::windows::SCRIPT;
    assert!(script.contains("NetworkInterface]::GetAllNetworkInterfaces()"));
    assert!(script.contains("OperationalStatus -eq 'Up'"));
    assert!(script.contains("AddressFamily -eq 'InterNetwork'"));
    assert!(script.contains("$d + [char]9 + $_.Address.IPAddressToString"));
}

#[test]
fn stale_cache_answers_known_addresses_without_blocking_and_refreshes_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let cache = Mutex::new(None);
    let t0 = Instant::now();
    let loads = AtomicUsize::new(0);
    let spawns = AtomicUsize::new(0);

    // Cold cache loads synchronously once.
    let initial = cached_addresses(
        &cache,
        t0,
        |_| false,
        || {
            loads.fetch_add(1, Ordering::SeqCst);
            vec![at("192.168.1.12", false)]
        },
        || {
            spawns.fetch_add(1, Ordering::SeqCst);
        },
    );
    assert_eq!(initial, vec![at("192.168.1.12", false)]);
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    assert_eq!(spawns.load(Ordering::SeqCst), 0);

    // Stale cache for a known IP returns immediately and spawns at most one refresh.
    let stale_at = t0 + KEPT + Duration::from_secs(1);
    for _ in 0..3 {
        let got = cached_addresses(
            &cache,
            stale_at,
            |cached| !cached.iter().any(|a| a.ip == v4("192.168.1.12")),
            || panic!("known cached IP must not block on synchronous load"),
            || {
                spawns.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert_eq!(got, vec![at("192.168.1.12", false)]);
    }
    assert_eq!(spawns.load(Ordering::SeqCst), 1);

    // Stale cache for an unknown IP (newly plugged USB link) refreshes synchronously.
    let got = cached_addresses(
        &cache,
        stale_at,
        |cached| !cached.iter().any(|a| a.ip == v4("192.168.42.10")),
        || {
            loads.fetch_add(1, Ordering::SeqCst);
            vec![at("192.168.42.10", true), at("192.168.1.12", false)]
        },
        || {
            spawns.fetch_add(1, Ordering::SeqCst);
        },
    );
    assert_eq!(loads.load(Ordering::SeqCst), 2);
    assert!(got.iter().any(|a| a.ip == v4("192.168.42.10") && a.usb));
}

#[cfg(unix)]
mod sysfs {
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};

    use super::super::linux::is_usb_link;

    /// A small `/sys`: the devices, the drivers, and each interface's link
    /// to its device, as the kernel lays them out.
    struct Sys(PathBuf);

    impl Sys {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("vitral-sysfs-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("class/net")).unwrap();
            Self(root)
        }

        fn net(&self) -> PathBuf {
            self.0.join("class/net")
        }

        /// Interface `name` of the device at `device` (under `devices`),
        /// bound to `driver` of `bus`, if any.
        fn interface(&self, name: &str, device: Option<&str>, driver: Option<(&str, &str)>) {
            let dir = self.net().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let Some(device) = device else {
                return;
            };
            let device = self.0.join("devices").join(device);
            std::fs::create_dir_all(&device).unwrap();
            symlink(&device, dir.join("device")).unwrap();
            if let Some((bus, driver)) = driver {
                let driver = self.0.join("bus").join(bus).join("drivers").join(driver);
                std::fs::create_dir_all(&driver).unwrap();
                symlink(&driver, device.join("driver")).unwrap();
            }
        }

        fn usb(&self, name: &str) -> bool {
            is_usb_link(&self.net(), name)
        }
    }

    impl Drop for Sys {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(Path::new(&self.0));
        }
    }

    #[test]
    fn interfaces_of_usb_networking_drivers_are_usb_links() {
        let sys = Sys::new("computer");
        let usb = "pci0000:00/0000:00:14.0/usb3";
        // An Android phone sharing its connection.
        sys.interface(
            "usb0",
            Some(&format!("{usb}/3-1/3-1:1.0")),
            Some(("usb", "rndis_host")),
        );
        // A Raspberry Pi set up as an NCM gadget, named by its address.
        sys.interface(
            "enx2a7c5a1e0b01",
            Some(&format!("{usb}/3-2/3-2:1.0")),
            Some(("usb", "cdc_ncm")),
        );
        // An iPhone sharing its connection.
        sys.interface(
            "eth1",
            Some(&format!("{usb}/3-3/3-3:4.2")),
            Some(("usb", "ipheth")),
        );
        // A USB Ethernet adapter: a wired network, not a device.
        sys.interface(
            "enx00e04c680001",
            Some(&format!("{usb}/3-4/3-4:1.0")),
            Some(("usb", "r8152")),
        );
        // The Wi-Fi and the wired network.
        sys.interface(
            "wlp0s20f3",
            Some("pci0000:00/0000:00:14.3"),
            Some(("pci", "iwlwifi")),
        );
        sys.interface(
            "enp0s31f6",
            Some("pci0000:00/0000:00:1f.6"),
            Some(("pci", "e1000e")),
        );
        assert!(sys.usb("usb0"));
        assert!(sys.usb("enx2a7c5a1e0b01"));
        assert!(sys.usb("eth1"));
        assert!(!sys.usb("enx00e04c680001"));
        assert!(!sys.usb("wlp0s20f3"));
        assert!(!sys.usb("enp0s31f6"));
        assert!(!sys.usb("missing0"));
    }

    #[test]
    fn the_boards_gadget_and_a_virtual_usb0_are_usb_links() {
        let sys = Sys::new("board");
        // The board's end of the cable: the gadget's interface, whose
        // device has no driver of its own.
        sys.interface("usb0", Some("platform/soc/fe980000.usb/gadget.0"), None);
        sys.interface(
            "wlan0",
            Some("platform/soc/fe300000.mmcnr/mmc_host/mmc1/mmc1:0001/mmc1:0001:1"),
            Some(("sdio", "brcmfmac")),
        );
        assert!(sys.usb("usb0"));
        assert!(!sys.usb("wlan0"));
        // Virtual interfaces: one that stands in for a cable in a test,
        // and others.
        let lab = Sys::new("lab");
        lab.interface("usb0", None, None);
        lab.interface("veth0", None, None);
        lab.interface("lo", None, None);
        assert!(lab.usb("usb0"));
        assert!(!lab.usb("veth0"));
        assert!(!lab.usb("lo"));
    }
}

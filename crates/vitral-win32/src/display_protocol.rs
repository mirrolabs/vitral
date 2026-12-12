// SPDX-License-Identifier: AGPL-3.0-only
//! What programs ask Vitral's display driver (`drivers/windows/control.h`,
//! which this mirrors; the two change together), as bytes: safe code, tested
//! on every system. `crate::display_driver` sends them.
//!
//! Each display has an identifier its caller keeps; Vitral numbers them by
//! slot ([`display_id`]), so that the first device's display is the same one
//! every time and Windows keeps where it goes and its mode.

/// The device interface programs open, as Windows' GUID fields.
pub const INTERFACE: (u32, u16, u16, [u8; 8]) = (
    0x3a9d_1c4e,
    0x6b2f,
    0x4e07,
    [0x9d, 0x58, 0x1f, 0x6c, 0x2a, 0x7b, 0x8e, 0x41],
);

/// The version of the requests below: 2 since the driver's displays have a
/// hardware cursor, so that a driver that draws the pointer into the
/// pictures is installed again.
pub const PROTOCOL: u32 = 2;

/// The control code of request `number` (CTL_CODE of an unknown device,
/// buffered, any access).
const fn ioctl(number: u32) -> u32 {
    (0x22 << 16) | ((0x900 + number) << 2)
}

/// Out: the driver's [`PROTOCOL`].
pub const IOCTL_PROTOCOL: u32 = ioctl(0);
/// In: [`add_request`]. Out: [`Added`].
pub const IOCTL_ADD: u32 = ioctl(1);
/// In: a display's identifier.
pub const IOCTL_REMOVE: u32 = ioctl(2);
/// Removes every display.
pub const IOCTL_REMOVE_ALL: u32 = ioctl(3);
/// In: the graphics card that draws the displays (a LUID).
pub const IOCTL_RENDER_ADAPTER: u32 = ioctl(4);

/// The name Windows gives the driver's graphics adapter (its INF).
pub const ADAPTER_NAME: &str = "Vitral display adapter";

/// How many displays there may be at once.
pub const MAX_DISPLAYS: u8 = 8;
/// The size of an add request, and of its answer.
pub const ADD_SIZE: usize = 44;
pub const ADDED_SIZE: usize = 16;
/// The longest name, in bytes; the driver shows at most 13.
const NAME_SIZE: usize = 16;

/// The sizes every display offers besides the one it starts with, wide: those
/// of common phones, tablets and screens (`drivers/windows/modes.cpp`, which
/// this mirrors), each at 60 and 120 pictures a second.
pub const SIZES: [(u32, u32); 22] = [
    (1280, 720),
    (1280, 800),
    (1600, 720),
    (1920, 1080),
    (1920, 1200),
    (1920, 1280),
    (2048, 1536),
    (2160, 1080),
    (2160, 1440),
    (2224, 1668),
    (2340, 1080),
    (2360, 1640),
    (2400, 1080),
    (2436, 1125),
    (2532, 1170),
    (2560, 1080),
    (2560, 1440),
    (2560, 1600),
    (2732, 2048),
    (2778, 1284),
    (3840, 2160),
    (3840, 2400),
];

/// A display's mode: its size and pictures a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
}

/// The identifier of the display in `slot`, as the 16 bytes of a GUID: the
/// same on every run, different for every slot (and in the serial number
/// Windows reads from its first four bytes).
pub fn display_id(slot: u8) -> [u8; 16] {
    let mut id = [
        0x00, 0x7a, 0x52, 0x56, 0x1d, 0x3c, 0x58, 0x4f, 0xa1, 0x6e, 0x92, 0x0b, 0x5d, 0x47, 0xc3,
        0x00,
    ];
    id[0] = slot;
    id[15] = slot;
    id
}

/// The name of the display in `slot`: "Vitral 1" for the first.
pub fn display_name(slot: u8) -> String {
    format!("Vitral {}", u32::from(slot) + 1)
}

/// The request that adds display `id` with `mode` and `name`.
pub fn add_request(id: &[u8; 16], mode: Mode, name: &str) -> [u8; ADD_SIZE] {
    let mut request = [0u8; ADD_SIZE];
    request[..16].copy_from_slice(id);
    request[16..20].copy_from_slice(&mode.width.to_le_bytes());
    request[20..24].copy_from_slice(&mode.height.to_le_bytes());
    request[24..28].copy_from_slice(&mode.refresh.to_le_bytes());
    let name = name.as_bytes();
    let length = name.len().min(NAME_SIZE - 1);
    request[28..28 + length].copy_from_slice(&name[..length]);
    request
}

/// Where Windows shows a display the driver added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Added {
    /// Its adapter's LUID: low and high parts.
    pub adapter: (u32, i32),
    /// Its target on that adapter.
    pub target: u32,
    /// True if it was there already.
    pub existed: bool,
}

/// The driver's answer to an add request; `None` if it is not one.
pub fn added(answer: &[u8]) -> Option<Added> {
    let word = |at: usize| -> Option<[u8; 4]> { answer.get(at..at + 4)?.try_into().ok() };
    Some(Added {
        adapter: (u32::from_le_bytes(word(0)?), i32::from_le_bytes(word(4)?)),
        target: u32::from_le_bytes(word(8)?),
        existed: u32::from_le_bytes(word(12)?) != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_codes_are_those_of_the_driver() {
        // CTL_CODE(FILE_DEVICE_UNKNOWN, 0x900, METHOD_BUFFERED, FILE_ANY_ACCESS)
        assert_eq!(IOCTL_PROTOCOL, 0x0022_2400);
        assert_eq!(IOCTL_ADD, 0x0022_2404);
        assert_eq!(IOCTL_RENDER_ADAPTER, 0x0022_2410);
    }

    #[test]
    fn an_add_request_is_laid_out_as_the_driver_reads_it() {
        let id = display_id(2);
        let mode = Mode {
            width: 2400,
            height: 1080,
            refresh: 120,
        };
        let request = add_request(&id, mode, "Vitral 3");
        assert_eq!(&request[..16], &id);
        assert_eq!(&request[16..20], &2400u32.to_le_bytes());
        assert_eq!(&request[20..24], &1080u32.to_le_bytes());
        assert_eq!(&request[24..28], &120u32.to_le_bytes());
        assert_eq!(&request[28..36], b"Vitral 3");
        assert!(request[36..].iter().all(|&b| b == 0));
        // A long name keeps its last byte zero.
        let long = add_request(&id, mode, "a name much too long");
        assert_eq!(long[ADD_SIZE - 1], 0);
    }

    #[test]
    fn every_slot_has_its_own_identifier_and_serial() {
        let ids: Vec<[u8; 16]> = (0..MAX_DISPLAYS).map(display_id).collect();
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                assert_ne!(a, b);
                assert_ne!(a[..4], b[..4]);
            }
        }
        assert_eq!(display_id(0), display_id(0));
        assert_eq!(display_name(0), "Vitral 1");
    }

    #[test]
    fn an_answer_is_read() {
        let mut answer = [0u8; ADDED_SIZE];
        answer[..4].copy_from_slice(&0x1234u32.to_le_bytes());
        answer[4..8].copy_from_slice(&(-1i32).to_le_bytes());
        answer[8..12].copy_from_slice(&7u32.to_le_bytes());
        answer[12..].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(
            added(&answer),
            Some(Added {
                adapter: (0x1234, -1),
                target: 7,
                existed: true
            })
        );
        assert_eq!(added(&answer[..10]), None);
    }
}

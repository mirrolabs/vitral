// SPDX-License-Identifier: AGPL-3.0-only
//! The graphics card chosen, told to Windows the way its own settings do
//! (Settings, System, Display, Graphics): a value per program under
//! `HKEY_CURRENT_USER\Software\Microsoft\DirectX\UserGpuPreferences`, named
//! by the program's path. On a laptop with two cards, Windows wakes the
//! dedicated card only for programs that ask for it there, and its encoder
//! refuses to start otherwise.
//!
//! The value is the user's own, needs no administrator, and is written each
//! time sharing starts, with the program's path then, so a portable folder
//! that moved is followed. Automatic mode writes it for the card it chooses
//! ([`crate::auto_card`]); where it chooses none, as on a computer with one
//! card, the value is removed, leaving the decision to Windows again.

use crate::gpus::Gpu;

/// What Windows is asked: 1 to save power, 2 for high performance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preference {
    PowerSaving,
    HighPerformance,
}

impl Preference {
    /// The preference for the card `chosen` among `all`, or `None` to let
    /// Windows decide. Intel's cards share the processor's power; NVIDIA's
    /// are dedicated; AMD's are dedicated beside Intel, and built in beside
    /// NVIDIA.
    pub fn for_card(chosen: Option<&Gpu>, all: &[Gpu]) -> Option<Self> {
        let chosen = chosen?.value.to_lowercase();
        let has = |vendor: &str| all.iter().any(|g| g.value.eq_ignore_ascii_case(vendor));
        Some(match chosen.as_str() {
            "intel" => Preference::PowerSaving,
            "amd" if has("nvidia") => Preference::PowerSaving,
            _ => Preference::HighPerformance,
        })
    }

    /// The value as Windows writes it.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn text(self) -> &'static str {
        match self {
            Preference::PowerSaving => "GpuPreference=1;",
            Preference::HighPerformance => "GpuPreference=2;",
        }
    }
}

/// Tells Windows the card `program` should run on; `None` removes the
/// preference. A failure only means Windows chooses.
#[cfg(windows)]
pub fn apply(program: &std::path::Path, preference: Option<Preference>) {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    const KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
    let name = program.as_os_str();
    let user = RegKey::predef(HKEY_CURRENT_USER);
    match preference {
        Some(preference) => {
            if let Ok((key, _)) = user.create_subkey(KEY) {
                let _ = key.set_value(name, &preference.text());
            }
        }
        None => {
            if let Ok(key) = user.open_subkey_with_flags(KEY, winreg::enums::KEY_SET_VALUE) {
                let _ = key.delete_value(name);
            }
        }
    }
}

/// Elsewhere the system chooses.
#[cfg(not(windows))]
pub fn apply(_program: &std::path::Path, _preference: Option<Preference>) {}

/// The computer's power, as Windows reports it now
/// ([`crate::auto_card::Power`]); elsewhere none is read.
pub fn power() -> crate::auto_card::Power {
    #[cfg(windows)]
    let status = vitral_win32::power::ac_line_status();
    #[cfg(not(windows))]
    let status = None;
    crate::auto_card::Power::from_ac_line(status)
}

/// The names of the graphics cards the system lists to this program, as it
/// describes them (`NVIDIA GeForce RTX 3050 Laptop GPU`); read at once, as
/// the sender reads them, whatever their encoders. Elsewhere none.
pub fn adapters() -> Vec<String> {
    #[cfg(windows)]
    {
        vitral_win32::adapter::cards()
            .into_iter()
            .map(|card| card.name)
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(value: &str) -> Gpu {
        Gpu {
            label: value.to_uppercase(),
            value: value.into(),
        }
    }

    #[test]
    fn each_card_gets_its_preference() {
        let laptop = [gpu("intel"), gpu("nvidia")];
        let of = |chosen: &str, all: &[Gpu]| Preference::for_card(Some(&gpu(chosen)), all);
        assert_eq!(of("nvidia", &laptop), Some(Preference::HighPerformance));
        assert_eq!(of("intel", &laptop), Some(Preference::PowerSaving));
        assert_eq!(
            of("amd", &[gpu("amd"), gpu("nvidia")]),
            Some(Preference::PowerSaving)
        );
        assert_eq!(
            of("amd", &[gpu("intel"), gpu("amd")]),
            Some(Preference::HighPerformance)
        );
        assert_eq!(Preference::for_card(None, &laptop), None);
        assert_eq!(Preference::HighPerformance.text(), "GpuPreference=2;");
    }
}

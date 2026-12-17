// SPDX-License-Identifier: AGPL-3.0-only
//! What the window says, in eighteen languages ([`Language`]). The
//! system's language is the default; the one the user chooses is
//! remembered.

mod de;
mod en;
mod es;
mod fr;
mod hi;
mod id;
mod it;
mod ja;
mod ko;
mod language;
mod nl;
mod pl;
mod pt;
mod ru;
mod tr;
mod uk;
mod vi;
mod zh_hans;
mod zh_hant;

pub use language::{caps, chosen, save, speak, Language};

pub struct Texts {
    pub tagline: (&'static str, &'static str),
    pub share_title: &'static str,
    pub share_body: &'static str,
    pub receive_title: &'static str,
    pub receive_body: &'static str,
    pub share_soon: &'static str,
    /// The share card where only mirroring is offered.
    pub share_body_mirror: &'static str,
    pub back: &'static str,
    pub how: &'static str,
    pub target: &'static str,
    pub target_browsers: &'static str,
    pub target_computer: &'static str,
    pub computer_address: &'static str,
    pub sending_to: &'static str,
    pub extend: &'static str,
    pub mirror: &'static str,
    /// The scale of a device's monitor that follows its kind.
    pub scale_auto: &'static str,
    /// The size of the cursor a device shows, in its settings.
    pub cursor_size: &'static str,
    /// How many pictures a second a device's own monitor runs at, in its
    /// settings: the row's name, 60, and smooth (120 where the device's
    /// screen shows as many).
    pub refresh: &'static str,
    pub refresh_standard: &'static str,
    pub refresh_smooth: &'static str,
    /// What a device shows, in its settings: a monitor of its own or the
    /// same as the computer's, how large its own one shows things, and
    /// which monitor it mirrors (with its number where it gives no name).
    pub device_screen: &'static str,
    pub new_screen: &'static str,
    pub same_screen: &'static str,
    pub size: &'static str,
    pub monitor: &'static str,
    /// The sound in a device's settings: the row's name, where it plays,
    /// the button that has it play there, a link that takes none, and the
    /// switch that lets the device play it.
    pub sound: &'static str,
    pub sound_here: &'static str,
    pub sound_muted: &'static str,
    pub play_here: &'static str,
    pub sound_none: &'static str,
    /// The switch, folded under "More options", that lets a device play
    /// the sound; what the sound row says while it is off.
    pub sound_allowed: &'static str,
    pub sound_off_here: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    /// Turning a single device's virtual screen off/on or removing a left screen.
    pub screen_off: &'static str,
    pub screen_remove: &'static str,
    pub screen_on: &'static str,
    pub screen_paused_tag: &'static str,
    /// Forgetting a device: it must pair again, with a new code.
    pub forget: &'static str,
    /// The question asked before a device is forgotten, what it means,
    /// and the answers.
    pub forget_question: &'static str,
    pub forget_confirm: &'static str,
    pub forget_yes: &'static str,
    pub cancel: &'static str,
    pub smoothness: &'static str,
    pub video: &'static str,
    pub video_gpu: &'static str,
    pub video_cpu: &'static str,
    pub video_off: &'static str,
    pub page: &'static str,
    pub page_web: &'static str,
    /// What the website gives: the page only, never the screen.
    pub page_web_note: &'static str,
    /// The headline before sharing, and its dimmed second line.
    pub share_headline: (&'static str, &'static str),
    /// The devices a screen can be shared to, under the illustration.
    pub share_devices: &'static str,
    /// The line that unfolds the rest of a device's settings.
    pub more_options: &'static str,
    /// The small menu of what is seldom needed while sharing: the live
    /// figures, the network's permissions, and supporting the project.
    pub menu: &'static str,
    /// The line that opens the options most never need.
    pub advanced: &'static str,
    pub page_local: &'static str,
    pub start_sharing: &'static str,
    pub stop: &'static str,
    pub scan: &'static str,
    pub or_open: &'static str,
    /// Puts the page's address on the clipboard, and says it did.
    pub copy: &'static str,
    pub copied: &'static str,
    pub waiting_devices: &'static str,
    pub devices: &'static str,
    pub live: &'static str,
    pub starting: &'static str,
    pub fps: &'static str,
    pub round_trip: &'static str,
    pub bandwidth: &'static str,
    pub no_encoder: &'static str,
    /// A video plays and goes uncoded: no card could code it.
    pub video_uncoded: &'static str,
    pub pair_label: &'static str,
    pub pair_title: &'static str,
    pub pair_body: &'static str,
    pub allow: &'static str,
    pub ignore: &'static str,
    pub start_receiving: &'static str,
    pub receive_waiting: &'static str,
    /// The headline before receiving, and while waiting for a computer.
    pub receive_headline: (&'static str, &'static str),
    pub receive_ready: (&'static str, &'static str),
    /// The rows that say where to connect: this computer's address, and
    /// the command that connects to it.
    pub receive_address: &'static str,
    pub receive_command: &'static str,
    pub receive_code: &'static str,
    pub receive_connected: &'static str,
    pub missing: &'static str,
    pub ended: &'static str,
    /// The invitation to support the project, which opens the donation page.
    pub donate: &'static str,
    /// The note that asks people who use Vitral a lot to support it
    /// ([`crate::support`]): its question, what it asks, the button that
    /// opens the donation page, the one that puts it off, and the link
    /// that puts it away for good; the same page in the menu.
    pub support_question: &'static str,
    pub support_body: &'static str,
    pub support_yes: &'static str,
    pub support_later: &'static str,
    pub support_never: &'static str,
    pub support_menu: &'static str,
    /// «Report a problem» ([`crate::report`]): the item and the link,
    /// and what is said once the report is saved, or could not be; the
    /// steps that follow.
    pub report: &'static str,
    pub report_saved: &'static str,
    pub report_failed: &'static str,
    pub report_steps: &'static str,
    /// The notice shown while GNOME does not run Vitral's GNOME Shell
    /// extension yet ([`crate::gnome_extension`]): a title that says what
    /// it is for, and the one step that remains. The phone's page says the
    /// second (`windowsAfterLogin` of `www/texts-*.js`).
    pub gnome_extension: (&'static str, &'static str),
    /// Which graphics card encodes video, where there is more than one.
    pub gpu: &'static str,
    pub gpu_auto: &'static str,
    /// Under the automatic choice, and under a chosen card (Windows).
    pub gpu_auto_note: &'static str,
    /// A copy without Vitral's display driver (Windows): extending needs
    /// the download that includes it, and the way to it.
    pub extend_needs_driver: &'static str,
    pub extend_get_driver: &'static str,
    /// A Linux session on X11, where sharing cannot start: what it is and
    /// what to do.
    pub x11_session: (&'static str, &'static str),
    /// Windows: the window could not open, said in a box of Windows' own.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub window_failed: (&'static str, &'static str),
    /// Activating the extra screens with the driver that comes with Vitral:
    /// the button, while it runs, and how it ended.
    pub extend_activate: &'static str,
    pub extend_activate_note: &'static str,
    pub extend_activating: &'static str,
    /// The button that repairs the extra screens once their driver stopped.
    pub extend_repair: &'static str,
    pub extend_restart: &'static str,
    pub extend_failed: &'static str,
    /// Help for a device that does not connect: the firewall (Windows).
    pub network_help: &'static str,
    pub network_fix: &'static str,
    pub network_checking: &'static str,
    pub network_done: &'static str,
    pub network_public: &'static str,
    pub network_failed: &'static str,
    /// The firewall lets devices through, on a private network.
    pub network_ready: &'static str,
    /// No rule lets devices reach this copy of Vitral, or one blocks it.
    pub network_missing: &'static str,
    pub network_grant: &'static str,
    /// Automatic USB tethering / Android ADB quick-connect bar under the QR code.
    pub usb_tether_ready: &'static str,
    pub usb_adb_ready: &'static str,
    pub usb_adb_wireless: &'static str,
    pub usb_adb_authorize: &'static str,
    pub usb_adb_open: &'static str,
    pub usb_adb_opening: &'static str,
    pub usb_adb_failed: &'static str,
    pub usb_phone_missing_adb: &'static str,
    pub usb_phone_enable_debug: &'static str,
    pub usb_phone_tether_only: &'static str,
    pub usb_adb_install: &'static str,
    pub usb_adb_installing: &'static str,
    pub usb_adb_install_failed: &'static str,
    pub gpu_card_note: &'static str,
    /// The menu of the icon beside the clock (Windows).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub tray_open: &'static str,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub tray_quit: &'static str,
    /// Windows' notice above the icon (Windows): the window closed and
    /// Vitral goes on, and the way back.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub notice_title: &'static str,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub notice_back: &'static str,
    /// A device that connected or left, `{device}` standing for it: in
    /// Windows' notice, and in the window's line of news; one that
    /// connected by a USB cable, and where the sound went.
    pub notice_connected: &'static str,
    pub notice_left: &'static str,
    pub sound_moved: &'static str,
    pub sound_muted_on: &'static str,
    /// How many devices show this screen now: none, one, or `{n}`.
    pub screens: (&'static str, &'static str, &'static str),
    pub troubles: Troubles,
    pub guide: Guide,
    pub uninstall: Uninstall,
}

/// Removing Vitral from this computer, in the advanced options (Windows):
/// a button, what it removes, asked first, and how it went.
pub struct Uninstall {
    pub button: &'static str,
    pub confirm: &'static str,
    pub remove: &'static str,
    pub cancel: &'static str,
    pub removing: &'static str,
    pub done: &'static str,
    /// Removed, and Windows finishes after a restart.
    pub restart: &'static str,
    pub failed: &'static str,
}

/// The guide shown the first time ([`crate::ui::guide`]).
pub struct Guide {
    pub label: &'static str,
    pub headline: (&'static str, &'static str),
    /// Each step: a title, and what to do.
    pub steps: [(&'static str, &'static str); 3],
    pub start: &'static str,
    /// The way back to it, on the first screen.
    pub again: &'static str,
}

/// The problems the window explains ([`crate::troubles`]): for each, a
/// title and what happened or what to do.
pub struct Troubles {
    pub port_in_use: (&'static str, &'static str),
    pub uncoded: (&'static str, &'static str),
    /// `{card}` stands for the card that codes instead.
    pub stand_in: (&'static str, &'static str),
    pub capture_slow: (&'static str, &'static str),
    pub unreachable: (&'static str, &'static str),
    pub refused: (&'static str, &'static str),
    pub no_extend: (&'static str, &'static str),
    /// The extra screen's driver stopped while it showed: Windows let it go.
    pub screen_lost: (&'static str, &'static str),
    pub other: (&'static str, &'static str),
}

impl Texts {
    /// How many devices show this screen now, said in full.
    pub fn screens_connected(&self, count: usize) -> String {
        match count {
            0 => self.screens.0.to_owned(),
            1 => self.screens.1.to_owned(),
            n => self.screens.2.replace("{n}", &n.to_string()),
        }
    }
}

impl Language {
    /// What the window says in this language.
    pub fn texts(self) -> &'static Texts {
        match self {
            Language::En => &en::TEXTS,
            Language::Es => &es::TEXTS,
            Language::Pt => &pt::TEXTS,
            Language::Fr => &fr::TEXTS,
            Language::De => &de::TEXTS,
            Language::It => &it::TEXTS,
            Language::Nl => &nl::TEXTS,
            Language::Pl => &pl::TEXTS,
            Language::Tr => &tr::TEXTS,
            Language::Id => &id::TEXTS,
            Language::Vi => &vi::TEXTS,
            Language::Ru => &ru::TEXTS,
            Language::Uk => &uk::TEXTS,
            Language::Hi => &hi::TEXTS,
            Language::ZhHans => &zh_hans::TEXTS,
            Language::ZhHant => &zh_hant::TEXTS,
            Language::Ja => &ja::TEXTS,
            Language::Ko => &ko::TEXTS,
        }
    }
}

#[cfg(test)]
mod tests;

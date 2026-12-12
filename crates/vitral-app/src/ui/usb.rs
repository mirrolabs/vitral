// SPDX-License-Identifier: AGPL-3.0-only
//! Compact USB / ADB quick-connect bar shown under the QR code whenever a
//! USB-tethered interface or Android debugging device is detected.

use eframe::egui::{vec2, Align, Layout, RichText, Ui};

use crate::texts::Texts;
use crate::theme;
use crate::ui::widgets;
use crate::usb_connect::{AdbDevice, AdbState, InstallOutcome, LaunchOutcome, Monitor, UsbPhone};

/// Action returned when the user interacts with the USB / ADB quick-connect bar.
pub enum Action {
    OpenAdb { serial: String, model: String },
    InstallAdb,
}

/// Draws the USB / ADB status, non-technical setup guidance, and one-click
/// controls. Draws nothing when no USB link, ADB device, or USB phone is seen.
pub fn bar(ui: &mut Ui, texts: &Texts, monitor: &Monitor) -> Option<Action> {
    let has_tether = !monitor.snapshot.tether_ips.is_empty();
    let has_adb = !monitor.snapshot.adb.is_empty();
    let has_phone = monitor.snapshot.usb_phone.is_some();
    if !has_tether && !has_adb && !has_phone && !monitor.installing_adb {
        return None;
    }
    let mut action = None;
    ui.add_space(10.0);
    if has_tether {
        let ips = monitor.snapshot.tether_ips.join(", ");
        let text = texts.usb_tether_ready.replace("{ip}", &ips);
        ui.label(
            RichText::new(text)
                .font(theme::label(11.0))
                .color(theme::OK),
        );
    }
    for dev in &monitor.snapshot.adb {
        if let Some(asked) = adb_row(ui, texts, monitor, dev) {
            action = Some(asked);
        }
    }
    if !has_tether && !has_adb {
        if let Some(phone) = &monitor.snapshot.usb_phone {
            if let Some(asked) = phone_help(ui, texts, monitor, phone) {
                action = Some(asked);
            }
        }
    }
    failures(ui, texts, monitor);
    action
}

/// One Android device seen through ADB: what to do on it, or the button
/// that opens Vitral on it.
fn adb_row(ui: &mut Ui, texts: &Texts, monitor: &Monitor, dev: &AdbDevice) -> Option<Action> {
    let mut action = None;
    let row = vec2(ui.available_width(), widgets::BUTTON_HEIGHT);
    let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
    ui.allocate_ui_with_layout(row, layout, |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        match dev.state {
            AdbState::Unauthorized => {
                ui.label(
                    RichText::new(texts.usb_adb_authorize)
                        .font(theme::label(11.0))
                        .color(theme::WHITE),
                );
            }
            AdbState::Ready => {
                let kind = if dev.wireless {
                    texts.usb_adb_wireless
                } else {
                    texts.usb_adb_ready
                };
                let status = kind.replace("{device}", &dev.model);
                let busy = monitor.launching.as_deref() == Some(dev.serial.as_str());
                let color = if dev.tunneled { theme::OK } else { theme::DIM };
                ui.label(RichText::new(status).font(theme::label(11.0)).color(color));
                let btn = if busy {
                    texts.usb_adb_opening
                } else {
                    texts.usb_adb_open
                };
                if !busy && widgets::secondary(ui, btn).clicked() {
                    action = Some(Action::OpenAdb {
                        serial: dev.serial.clone(),
                        model: dev.model.clone(),
                    });
                }
            }
        }
    });
    action
}

/// A phone on a USB cable that is neither tethered nor seen through ADB:
/// what to turn on, and the button that installs ADB where it is missing.
fn phone_help(ui: &mut Ui, texts: &Texts, monitor: &Monitor, phone: &UsbPhone) -> Option<Action> {
    let msg = if !phone.android {
        texts.usb_phone_tether_only.replace("{device}", &phone.name)
    } else if monitor.snapshot.adb_installed {
        texts
            .usb_phone_enable_debug
            .replace("{device}", &phone.name)
    } else {
        texts.usb_phone_missing_adb.replace("{device}", &phone.name)
    };
    ui.label(
        RichText::new(msg)
            .font(theme::label(10.5))
            .color(theme::WHITE),
    );
    if phone.android && !monitor.snapshot.adb_installed && monitor.snapshot.can_install_adb {
        ui.add_space(6.0);
        let btn = if monitor.installing_adb {
            texts.usb_adb_installing
        } else {
            texts.usb_adb_install
        };
        if !monitor.installing_adb && widgets::secondary(ui, btn).clicked() {
            return Some(Action::InstallAdb);
        }
    }
    None
}

/// The last failure to install ADB or to open Vitral on a device, if any.
fn failures(ui: &mut Ui, texts: &Texts, monitor: &Monitor) {
    if let Some(InstallOutcome::Failed(err)) = &monitor.last_install {
        let msg = if err.is_empty() {
            texts.usb_adb_install_failed.to_owned()
        } else {
            format!("{} ({err})", texts.usb_adb_install_failed)
        };
        ui.label(
            RichText::new(msg)
                .font(theme::label(10.5))
                .color(theme::WARN),
        );
    }
    if let Some(LaunchOutcome::Failed(err)) = &monitor.last_launch {
        let msg = if err.is_empty() {
            texts.usb_adb_failed.to_owned()
        } else {
            format!("{} ({err})", texts.usb_adb_failed)
        };
        ui.label(
            RichText::new(msg)
                .font(theme::label(10.5))
                .color(theme::WARN),
        );
    }
}

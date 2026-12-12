// SPDX-License-Identifier: AGPL-3.0-only
//! Pictures of the window at given times, for documentation and tests:
//! `VITRAL_APP_SCREENSHOTS=3:home.ppm,9:share.ppm` saves the window three
//! and nine seconds after it opens, as binary PPM files.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{self, ColorImage, ScreenshotCallback, ViewportCommand};

/// The pictures still to take, the earliest first.
#[derive(Default)]
pub struct Screenshots {
    pending: Vec<(Duration, PathBuf)>,
}

impl Screenshots {
    pub fn from_env() -> Self {
        let mut pending: Vec<(Duration, PathBuf)> = std::env::var("VITRAL_APP_SCREENSHOTS")
            .unwrap_or_default()
            .split(',')
            .filter_map(|entry| {
                let (seconds, path) = entry.split_once(':')?;
                Some((
                    Duration::from_secs_f64(seconds.parse().ok()?),
                    PathBuf::from(path),
                ))
            })
            .collect();
        pending.sort_by_key(|(at, _)| *at);
        Self { pending }
    }

    /// Asks for the next picture once its time has come; the window saves
    /// it when taken.
    pub fn update(&mut self, ctx: &egui::Context, elapsed: Duration) {
        if self.pending.first().is_some_and(|(at, _)| elapsed >= *at) {
            let (_, path) = self.pending.remove(0);
            let save_it = move |image: std::sync::Arc<ColorImage>| {
                if let Err(e) = save(&image, &path) {
                    eprintln!("vitral: could not save {}: {e}", path.display());
                }
            };
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(
                save_it,
            )));
        }
        // A window with nothing moving draws again only when asked: the next
        // picture's time asks.
        if let Some((at, _)) = self.pending.first() {
            ctx.request_repaint_after(at.saturating_sub(elapsed));
        }
    }
}

fn save(image: &ColorImage, path: &PathBuf) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    write!(out, "P6\n{} {}\n255\n", image.size[0], image.size[1])?;
    for pixel in &image.pixels {
        out.write_all(&[pixel.r(), pixel.g(), pixel.b()])?;
    }
    out.flush()
}

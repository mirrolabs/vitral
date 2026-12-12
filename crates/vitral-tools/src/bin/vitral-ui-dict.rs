// SPDX-License-Identifier: AGPL-3.0-only
//! Makes the built-in Zstandard dictionary of `Encoding::Packed`
//! (`crates/vitral-codec/src/ui_dict.zstd`) from synthetic interface
//! pictures, and compares dictionaries on pictures they were not made from.
//! `scripts/ui-dict.sh` runs it; see `docs/benchmarks.md`.

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use vitral_codec::{planar_planes, zstd::UI_DICT_ID};
use vitral_tools::ui_samples::{pictures, Fonts};

/// The seed of the pictures the dictionary is made from.
const TRAIN_SEED: u64 = 0x5654_5241_494E;
/// The seed of the pictures dictionaries are compared on.
const COMPARE_SEED: u64 = 0x5654_4556_414C;
/// The dictionary's size, as the codec expects it.
const DICT_SIZE: usize = 16 * 1024;
/// The level the codec compresses with the dictionary at.
const DICT_LEVEL: i32 = 3;
/// The level the codec compresses without it at.
const PLAIN_LEVEL: i32 = 1;

#[derive(Parser)]
#[command(about = "Make or compare the Zstandard dictionary of packed updates")]
struct Args {
    /// The folder holding the Geist faces.
    #[arg(long, default_value_os_t = default_fonts())]
    fonts: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Make the dictionary and write it to `out`.
    Train {
        out: PathBuf,
        /// How many pictures to make it from.
        #[arg(long, default_value_t = 1500)]
        pictures: usize,
    },
    /// Write the first pictures of the training series to `dir`, as PPM,
    /// to look at them.
    Show {
        dir: PathBuf,
        #[arg(long, default_value_t = 12)]
        pictures: usize,
    },
    /// Compress pictures not used for training with each dictionary given.
    Compare {
        dicts: Vec<PathBuf>,
        #[arg(long, default_value_t = 400)]
        pictures: usize,
    },
}

fn default_fonts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../vitral-app/assets/fonts")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let fonts = Fonts::load(&args.fonts)?;
    match args.command {
        Command::Train { out, pictures: n } => {
            let samples = planes(TRAIN_SEED, n, &fonts);
            let total: usize = samples.iter().map(Vec::len).sum();
            let mut dict = zstd::dict::from_samples(&samples, DICT_SIZE)?;
            // The trainer derives an identifier from the content; the codec
            // names its dictionary with a fixed one instead.
            dict[4..8].copy_from_slice(&UI_DICT_ID.to_le_bytes());
            std::fs::write(&out, &dict)?;
            println!(
                "{} bytes from {} pictures ({total} bytes of planes), identifier {UI_DICT_ID:#010x}",
                dict.len(),
                samples.len()
            );
        }
        Command::Show { dir, pictures: n } => {
            std::fs::create_dir_all(&dir)?;
            for (i, p) in pictures(TRAIN_SEED, n, &fonts).iter().enumerate() {
                let mut file = std::fs::File::create(dir.join(format!("{i:03}.ppm")))?;
                vitral_codec::write_ppm(&mut file, &p.pixels, p.width, p.height)?;
            }
        }
        Command::Compare { dicts, pictures: n } => {
            let dicts = dicts
                .iter()
                .map(|p| Ok((p.display().to_string(), std::fs::read(p)?)))
                .collect::<std::io::Result<Vec<_>>>()?;
            let samples = planes(COMPARE_SEED, n, &fonts);
            // Pictures by size, in pixels: a dictionary helps small ones most.
            for (lo, hi) in [(1024, 4096), (4097, 16_384), (16_385, 65_536)] {
                let some: Vec<&Vec<u8>> = samples
                    .iter()
                    .filter(|s| (lo * 3..=hi * 3).contains(&s.len()))
                    .collect();
                compare(&some, &dicts, &format!("{lo} to {hi} pixels"))?;
            }
            compare(&samples.iter().collect::<Vec<_>>(), &dicts, "all")?;
        }
    }
    Ok(())
}

/// Prints the size of `samples` compressed without a dictionary and with
/// each of `dicts`.
fn compare(samples: &[&Vec<u8>], dicts: &[(String, Vec<u8>)], what: &str) -> std::io::Result<()> {
    let raw: usize = samples.iter().map(|s| s.len()).sum();
    let plain: usize = samples
        .iter()
        .map(|s| zstd::bulk::compress(s, PLAIN_LEVEL).map_or(s.len(), |z| z.len()))
        .sum();
    println!("{what}: {} pictures, {raw} bytes of planes", samples.len());
    println!("  {plain:>9}  no dictionary (level {PLAIN_LEVEL})");
    for (name, dict) in dicts {
        let mut c = zstd::bulk::Compressor::with_dictionary(DICT_LEVEL, dict)?;
        let mut with = 0;
        for s in samples {
            with += c.compress(s)?.len();
        }
        let pct = 100.0 * (with as f64 / plain as f64 - 1.0);
        println!("  {with:>9}  {name} ({pct:+.1} %)");
    }
    Ok(())
}

/// The planes `Encoding::Packed` would compress for `n` pictures of `seed`.
fn planes(seed: u64, n: usize, fonts: &Fonts) -> Vec<Vec<u8>> {
    pictures(seed, n, fonts)
        .iter()
        .filter_map(|p| planar_planes(&p.pixels, p.width))
        .collect()
}

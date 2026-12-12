// SPDX-License-Identifier: AGPL-3.0-only
//! Compares the layered approach with a flat-framebuffer baseline on
//! synthetic desktop activities, and verifies that the receiver reproduces
//! every frame exactly.
//!
//! Runs entirely in memory: no network, no window, no special hardware.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Parser;
use vitral_engine::EngineConfig;
use vitral_proto::{encode, Message};
use vitral_receiver_core::Receiver;
use vitral_tools::baseline::FlatDriver;
use vitral_tools::driver::{LayeredDriver, OUTPUT};
use vitral_tools::scene::{Scenario, Scene};

#[derive(Parser)]
#[command(
    version,
    about = "Measure bytes on the wire and encode time per desktop activity"
)]
struct Args {
    /// Screen width in pixels.
    #[arg(long, default_value_t = 1920)]
    width: u32,
    /// Screen height in pixels.
    #[arg(long, default_value_t = 1080)]
    height: u32,
    /// Frames to simulate per scenario.
    #[arg(long, default_value_t = 120)]
    frames: u32,
    /// Frame rate used to express bandwidth.
    #[arg(long, default_value_t = 60)]
    fps: u32,
    /// Run only these scenarios.
    #[arg(long, value_enum, value_delimiter = ',')]
    scenario: Vec<Scenario>,
}

#[derive(Default)]
struct Totals {
    bytes: u64,
    time: Duration,
}

fn wire_bytes(msgs: &[Message]) -> u64 {
    msgs.iter().map(|m| encode(m).len() as u64 + 4).sum()
}

fn main() -> ExitCode {
    let args = Args::parse();
    let scenarios = if args.scenario.is_empty() {
        Scenario::ALL.to_vec()
    } else {
        args.scenario.clone()
    };
    print_header(&args);
    let mut failed = false;
    for scenario in scenarios {
        let result = run_scenario(&args, scenario);
        failed |= !result.verified_all(&args);
        print_row(&args, scenario, &result);
    }
    print_legend();
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// What one scenario measured.
struct ScenarioResult {
    layered: Totals,
    flat: Totals,
    /// Frames where the receiver's picture matched the reference.
    verified: u32,
}

impl ScenarioResult {
    fn verified_all(&self, args: &Args) -> bool {
        self.verified == args.frames + 1
    }
}

/// Plays one scenario through the layered and the flat sender, checking
/// every frame of the layered one on a receiver. Frame 0 sends the initial
/// desktop; it is left out of the totals.
fn run_scenario(args: &Args, scenario: Scenario) -> ScenarioResult {
    let mut scene = Scene::new(args.width, args.height);
    let mut layered = LayeredDriver::new(EngineConfig::default());
    let mut flat = FlatDriver::new(EngineConfig::default());
    let mut receiver = Receiver::default();
    receiver.handle(layered.hello()).expect("hello");
    layered
        .accept_hello(&receiver.hello())
        .expect("receiver hello");
    flat.accept_hello(&receiver.hello())
        .expect("receiver hello");

    let mut result = ScenarioResult {
        layered: Totals::default(),
        flat: Totals::default(),
        verified: 0,
    };
    for frame in 0..=args.frames {
        let info = if frame == 0 {
            Default::default()
        } else {
            scene.step(scenario)
        };
        let start = Instant::now();
        let msgs = layered
            .frame(&scene, info, u64::from(frame))
            .expect("layered frame");
        let layered_time = start.elapsed();
        let start = Instant::now();
        let flat_msgs = flat.frame(&scene, u64::from(frame)).expect("flat frame");
        let flat_time = start.elapsed();

        let bytes = wire_bytes(&msgs);
        for m in msgs {
            receiver.handle(m).expect("receiver accepts sender output");
        }
        if receiver
            .output(OUTPUT)
            .is_some_and(|o| o.pixels == scene.compose())
        {
            result.verified += 1;
        }
        if frame > 0 {
            result.layered.bytes += bytes;
            result.layered.time += layered_time;
            result.flat.bytes += wire_bytes(&flat_msgs);
            result.flat.time += flat_time;
        }
    }
    result
}

fn print_header(args: &Args) {
    let raw_frame = u64::from(args.width) * u64::from(args.height) * 4;
    println!(
        "Vitral benchmark: {}x{}, {} frames per scenario, bandwidth at {} fps",
        args.width, args.height, args.frames, args.fps
    );
    println!(
        "Uncompressed full frames would need {:.0} Mbit/s.",
        mbps(raw_frame, args.fps)
    );
    println!();
    println!(
        "{:<12} {:>13} {:>10} {:>8} {:>13} {:>10} {:>13} {:>10} {:>9}",
        "scenario",
        "layered KB/f",
        "flat KB/f",
        "saving",
        "layered Mb/s",
        "flat Mb/s",
        "layered ms/f",
        "flat ms/f",
        "verified"
    );
}

fn print_row(args: &Args, scenario: Scenario, result: &ScenarioResult) {
    let n = u64::from(args.frames.max(1));
    let (lb, fb) = (result.layered.bytes / n, result.flat.bytes / n);
    let saving = if fb > 0 {
        100.0 * (1.0 - lb as f64 / fb as f64)
    } else {
        0.0
    };
    let verified = if result.verified_all(args) {
        format!("{}/{}", result.verified, args.frames + 1)
    } else {
        format!("FAIL {}", result.verified)
    };
    println!(
        "{:<12} {:>13.1} {:>10.1} {:>7.0}% {:>13.2} {:>10.2} {:>13.2} {:>10.2} {:>9}",
        scenario.to_string(),
        lb as f64 / 1024.0,
        fb as f64 / 1024.0,
        saving,
        mbps(lb, args.fps),
        mbps(fb, args.fps),
        result.layered.time.as_secs_f64() * 1e3 / n as f64,
        result.flat.time.as_secs_f64() * 1e3 / n as f64,
        verified,
    );
}

fn print_legend() {
    println!();
    println!("layered: one layer per surface, positions sent as placements, scrolling as in-layer copies.");
    println!("flat:    one composed picture per frame; the changed area is compressed with the same codec.");
    println!("ms/f:     sender CPU time per frame on this machine (diffing and compression).");
    println!(
        "verified: frames where the receiver's picture matched the reference pixel for pixel."
    );
}

fn mbps(bytes_per_frame: u64, fps: u32) -> f64 {
    bytes_per_frame as f64 * 8.0 * f64::from(fps) / 1e6
}

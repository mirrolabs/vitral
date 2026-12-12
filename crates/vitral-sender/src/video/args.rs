// SPDX-License-Identifier: AGPL-3.0-only
//! How a sender sends video areas, from its command line: which encoders
//! may be used, and which codecs it offers, in 4:2:0 and, where the GPU
//! codes it, in 4:4:4 (`docs/video-444.md`).

use clap::ValueEnum;
use vitral_proto::caps;
use vitral_video::Acceleration;

/// How a sender sends video areas, from its command line.
#[derive(clap::Args, Debug, Clone)]
pub struct VideoArgs {
    /// Where a video plays, send it as video, encoded by the GPU (hardware;
    /// by the processor where there is no GPU encoder at all, except on ARM
    /// boards), by the GPU or the processor (software), or never (off).
    /// Elsewhere the screen is always sent losslessly.
    #[arg(long, value_enum, default_value_t = Video::Hardware)]
    pub video: Video,
    /// Video codecs to offer, such as av1,hevc to leave out H.264. By
    /// default every one this system encodes, preferring AV1, then HEVC.
    #[arg(long, value_enum, value_delimiter = ',')]
    pub video_codec: Vec<VideoCodec>,
    /// List this system's hardware video encoders, one a line, and exit;
    /// `VITRAL_VIDEO_ENCODER` names the one to use, by its name or the start
    /// of it (Linux), or a part of it (Windows).
    #[arg(long)]
    pub list_video_encoders: bool,
    /// Offer video in 4:4:4, which keeps coloured text sharp under it,
    /// where the GPU's encoder codes it (on), or never (off). Only a
    /// receiver that decodes it in hardware takes it.
    #[arg(long, value_enum, default_value_t = Video444::On)]
    pub video_444: Video444,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, ValueEnum)]
pub enum Video444 {
    On,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, ValueEnum)]
pub enum Video {
    Off,
    Hardware,
    Software,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, ValueEnum)]
pub enum VideoCodec {
    Av1,
    Hevc,
    Vp9,
    H264,
}

impl VideoCodec {
    fn cap(self) -> u32 {
        match self {
            VideoCodec::Av1 => caps::VIDEO_AV1,
            VideoCodec::Hevc => caps::VIDEO_HEVC,
            VideoCodec::Vp9 => caps::VIDEO_VP9,
            VideoCodec::H264 => caps::VIDEO_H264,
        }
    }
}

impl VideoArgs {
    /// Lists the hardware encoders if asked; true if the program should
    /// then end.
    pub fn list_if_asked(&self) -> bool {
        if self.list_video_encoders {
            for name in vitral_video::hardware_encoders() {
                println!("{name}");
            }
        }
        self.list_video_encoders
    }

    /// Which encoders may be used, and the codecs to offer (for
    /// [`crate::LinkArgs::video`]): those asked for that this system
    /// encodes, with the 4:4:4 bits of those its GPU codes in 4:4:4. Says
    /// which, or that there are none.
    pub fn choose(&self, program: &str) -> (Option<Acceleration>, u32) {
        let acceleration = match self.video {
            Video::Off => return (None, 0),
            Video::Hardware => Acceleration::HardwareOnly,
            Video::Software => Acceleration::AllowSoftware,
        };
        let asked = if self.video_codec.is_empty() {
            caps::VIDEO
        } else {
            self.video_codec.iter().fold(0, |bits, c| bits | c.cap())
        };
        let mut codecs = vitral_video::encoder_caps(acceleration) & asked;
        let mut acceleration = acceleration;
        let broken = vitral_video::broken_hardware_encoders();
        let arch = std::env::consts::ARCH;
        if codecs == 0 && acceleration == Acceleration::HardwareOnly {
            if processor_encodes_by_default(arch) {
                // No GPU encoder at all: the processor encodes rather than
                // every motion going losslessly.
                codecs = vitral_video::encoder_caps(Acceleration::AllowSoftware) & asked;
                if codecs != 0 {
                    if let Some(line) = broken_line(&broken, false) {
                        say!(program, "{line}");
                    }
                    say!(
                        program,
                        "no GPU video encoder: the processor encodes videos"
                    );
                    acceleration = Acceleration::AllowSoftware;
                }
            } else {
                if let Some(line) = broken_line(&broken, true) {
                    say!(program, "{line}");
                }
                say!(
                    program,
                    "no hardware video encoder: on this {arch} processor videos are \
                     sent losslessly, which leaves it to the desktop; --video software has it \
                     encode them"
                );
                return (None, 0);
            }
        }
        if codecs == 0 {
            if let Some(line) = broken_line(&broken, true) {
                say!(program, "{line}");
            }
            say!(
                program,
                "no video encoder found: videos are sent losslessly"
            );
            return (None, 0);
        }
        say!(
            program,
            "videos on the screen are sent as {}",
            caps::names(codecs).join(" or ")
        );
        let allowed = self.video_444 == Video444::On;
        let yuv444 = offered_444(codecs, vitral_video::encoder_caps_444(), allowed);
        if yuv444 != 0 {
            say!(
                program,
                "the GPU codes {} in 4:4:4, for receivers that decode it in hardware",
                caps::names(yuv444).join(" and ")
            );
        }
        (Some(acceleration), codecs | yuv444)
    }
}

/// What to say of `broken`, the GPU's encoders that the system lists but
/// cannot make, if there are any. With `none_left`, no encoder codes video
/// instead, and the line, which says "cannot start", is a problem the
/// application shows; otherwise the processor codes it, and the line is for
/// the log only.
fn broken_line(broken: &[String], none_left: bool) -> Option<String> {
    if broken.is_empty() {
        return None;
    }
    let names = broken.join(", ");
    let fix = "after a driver update, restarting the computer usually fixes this";
    Some(if none_left {
        format!(
            "the graphics card's video encoders cannot start ({names}): the system lists \
             them, but they do not load; {fix}"
        )
    } else {
        format!("the graphics card's video encoders do not load ({names}); {fix}")
    })
}

/// True where a sender with no hardware encoder has the processor encode
/// videos unless told otherwise: not on an ARM board, such as a Raspberry
/// Pi 5, whose few cores also run the desktop being sent and the video
/// player in it. A video layer is kept over the whole screen while a
/// receiver is connected, and a software encoder of the whole screen would
/// take those cores from them.
fn processor_encodes_by_default(arch: &str) -> bool {
    !matches!(arch, "aarch64" | "arm")
}

/// The 4:4:4 bits a sender offers: those of `hardware_444`, the codecs its
/// hardware encoders code in 4:4:4, whose codec it offers among `codecs`.
fn offered_444(codecs: u32, hardware_444: u32, allowed: bool) -> u32 {
    if !allowed {
        return 0;
    }
    vitral_proto::Codec::PREFERENCE
        .into_iter()
        .filter(|c| codecs & c.cap() != 0)
        .fold(0, |bits, c| bits | c.cap_444())
        & hardware_444
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yuv444_is_offered_only_for_codecs_offered_and_coded_in_hardware() {
        let hevc_444 = caps::VIDEO_HEVC_444;
        // HEVC offered, and its GPU encoder codes 4:4:4.
        let codecs = caps::VIDEO_HEVC | caps::VIDEO_H264;
        assert_eq!(offered_444(codecs, hevc_444, true), hevc_444);
        // Turned off.
        assert_eq!(offered_444(codecs, hevc_444, false), 0);
        // HEVC left out with --video-codec, or no encoder codes it in 4:4:4
        // (old GPUs, AMD, the processor, Windows).
        assert_eq!(offered_444(caps::VIDEO_H264, hevc_444, true), 0);
        assert_eq!(offered_444(codecs, 0, true), 0);
        // AV1 4:2:0 in hardware is not AV1 4:4:4.
        let both = caps::VIDEO_AV1 | caps::VIDEO_HEVC;
        assert_eq!(offered_444(both, hevc_444, true), hevc_444);
    }

    #[test]
    fn broken_gpu_encoders_are_a_problem_only_when_nothing_codes_instead() {
        assert_eq!(broken_line(&[], true), None);
        let nvidia = ["nvh264enc".to_owned(), "nvh265enc".to_owned()];
        let none_left = broken_line(&nvidia, true).unwrap();
        assert!(none_left.starts_with("the graphics card's video encoders cannot start"));
        assert!(none_left.contains("nvh264enc, nvh265enc"));
        assert!(none_left.contains("restarting the computer"));
        // The processor codes instead: no word the application takes for a
        // problem.
        let processor = broken_line(&nvidia, false).unwrap();
        for word in ["cannot", "failed", "error", "refused", "not found"] {
            assert!(!processor.contains(word), "{processor}");
        }
    }

    #[test]
    fn an_arm_board_encodes_on_its_processor_only_when_told() {
        assert!(processor_encodes_by_default("x86_64"));
        assert!(!processor_encodes_by_default("aarch64"));
        assert!(!processor_encodes_by_default("arm"));
    }
}

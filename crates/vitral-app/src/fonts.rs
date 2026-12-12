// SPDX-License-Identifier: AGPL-3.0-only
//! Fonts for the scripts Geist lacks, read from the system as the window
//! runs, never bundled: Chinese, Japanese and Korean characters, Devanagari,
//! and the letters of Vietnamese with two accents. Geist covers Latin and
//! Cyrillic. Only the font of the language in use is read ([`for_language`]);
//! another is read only when a character of its script is drawn
//! ([`provider`]), as the names of the languages in their list are. A font
//! not found leaves its characters as boxes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use eframe::egui::{FallbackRequest, FontData, FontInsert, FontProvider};

use crate::texts::Language;

/// What a language needs beyond Geist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Script {
    /// Chinese in simplified characters.
    Simplified,
    /// Chinese in traditional characters.
    Traditional,
    Japanese,
    Korean,
    Devanagari,
    Vietnamese,
}

impl Script {
    /// What `language` needs beyond Geist, if anything.
    pub fn of(language: Language) -> Option<Script> {
        match language {
            Language::ZhHans => Some(Script::Simplified),
            Language::ZhHant => Some(Script::Traditional),
            Language::Ja => Some(Script::Japanese),
            Language::Ko => Some(Script::Korean),
            Language::Hi => Some(Script::Devanagari),
            Language::Vi => Some(Script::Vietnamese),
            _ => None,
        }
    }

    /// The script a character Geist lacks belongs to, if one of these;
    /// Chinese characters and punctuation alone are taken as simplified.
    pub fn of_char(c: char) -> Option<Script> {
        match c as u32 {
            0x0900..=0x097F | 0xA8E0..=0xA8FF => Some(Script::Devanagari),
            0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => Some(Script::Korean),
            0x3040..=0x30FF | 0x31F0..=0x31FF => Some(Script::Japanese),
            0x2E80..=0x2FDF | 0x3000..=0x303F | 0x3400..=0x4DBF | 0x4E00..=0x9FFF => {
                Some(Script::Simplified)
            }
            0xF900..=0xFAFF | 0xFF00..=0xFFEF => Some(Script::Simplified),
            0x01A0..=0x01B0 | 0x1EA0..=0x1EFF => Some(Script::Vietnamese),
            _ => None,
        }
    }

    /// A character a font for the script must have.
    fn sample(self) -> char {
        match self {
            Script::Simplified => '简',
            Script::Traditional => '體',
            Script::Japanese => 'あ',
            Script::Korean => '한',
            Script::Devanagari => 'क',
            Script::Vietnamese => 'ế',
        }
    }

    /// The language fontconfig is asked a font for.
    fn fontconfig(self) -> &'static str {
        match self {
            Script::Simplified => "zh-cn",
            Script::Traditional => "zh-tw",
            Script::Japanese => "ja",
            Script::Korean => "ko",
            Script::Devanagari => "hi",
            Script::Vietnamese => "vi",
        }
    }
}

/// Where a system keeps its fonts.
#[derive(Debug, Clone, Copy)]
pub enum System<'a> {
    /// Windows' folder of fonts.
    Windows(&'a Path),
    /// The usual folders of Linux distributions.
    Unix,
}

/// The faces of Noto Sans CJK's collection, in its order.
const NOTO_CJK: [&str; 5] = [
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
];

/// The files that may hold a font for `script` on `system`, in order of
/// preference, each with the face to use where it holds several.
pub fn candidates(script: Script, system: System<'_>) -> Vec<(PathBuf, u32)> {
    match system {
        System::Windows(fonts) => {
            let files: &[&str] = match script {
                Script::Simplified => &["msyh.ttc", "simsun.ttc"],
                Script::Traditional => &["msjh.ttc", "mingliu.ttc", "msyh.ttc"],
                Script::Japanese => &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"],
                Script::Korean => &["malgun.ttf", "gulim.ttc"],
                Script::Devanagari => &["Nirmala.ttc", "Nirmala.ttf", "mangal.ttf"],
                Script::Vietnamese => &["segoeui.ttf", "arial.ttf"],
            };
            files.iter().map(|f| (fonts.join(f), 0)).collect()
        }
        System::Unix => {
            // Noto Sans CJK holds Japanese, Korean, simplified and
            // traditional Chinese, in that order.
            let face = match script {
                Script::Japanese => Some(0),
                Script::Korean => Some(1),
                Script::Simplified => Some(2),
                Script::Traditional => Some(3),
                _ => None,
            };
            let others: &[&str] = match script {
                Script::Simplified | Script::Traditional => &[
                    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
                    "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
                    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
                ],
                Script::Japanese => &["/usr/share/fonts/opentype/ipafont-gothic/ipagp.ttf"],
                Script::Korean => &["/usr/share/fonts/truetype/nanum/NanumGothic.ttf"],
                Script::Devanagari => &[
                    "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf",
                    "/usr/share/fonts/noto/NotoSansDevanagari-Regular.ttf",
                    "/usr/share/fonts/google-noto/NotoSansDevanagari-Regular.ttf",
                    "/usr/share/fonts/google-noto-vf/NotoSansDevanagari[wght].ttf",
                    "/usr/share/fonts/truetype/lohit-devanagari/Lohit-Devanagari.ttf",
                ],
                Script::Vietnamese => &[
                    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
                    "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                    "/usr/share/fonts/TTF/DejaVuSans.ttf",
                    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
                ],
            };
            let noto = face
                .into_iter()
                .flat_map(|face| NOTO_CJK.iter().map(move |f| (PathBuf::from(f), face)));
            noto.chain(others.iter().map(|f| (PathBuf::from(f), 0)))
                .collect()
        }
    }
}

/// The system this program runs on: Windows' folder of fonts from
/// `%WINDIR%` (or `%SystemRoot%`), or the folders of Linux.
fn system_fonts() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let windows = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot"))?;
    Some(PathBuf::from(windows).join("Fonts"))
}

/// The font for what `language` needs beyond Geist, with its name, if it
/// needs any and the system has one.
pub fn for_language(language: Language) -> Option<(String, FontData)> {
    load(Script::of(language)?)
}

/// A provider of fonts for the characters of the scripts above that no
/// font of the window has, read when first drawn.
pub fn provider() -> Arc<dyn FontProvider> {
    Arc::new(|request: &FallbackRequest<'_>| {
        let script = Script::of_char(request.cluster.chars().next()?)?;
        let (name, data) = load(script)?;
        Some(FontInsert::new(&name, data, Vec::new()))
    })
}

/// The fonts found, and the files read: kept only while a font uses them.
#[derive(Default)]
struct Found {
    scripts: HashMap<Script, Option<(PathBuf, u32)>>,
    files: HashMap<PathBuf, Weak<Vec<u8>>>,
}

impl Found {
    /// The content of `file`, shared with whoever already holds it.
    fn read(&mut self, file: &Path) -> Option<Arc<Vec<u8>>> {
        if let Some(bytes) = self.files.get(file).and_then(Weak::upgrade) {
            return Some(bytes);
        }
        let bytes = Arc::new(std::fs::read(file).ok()?);
        self.files.insert(file.to_owned(), Arc::downgrade(&bytes));
        Some(bytes)
    }
}

/// The font for `script`: the first of its files that exists, can be read
/// as a font and has its characters; else the one fontconfig names, where
/// it has them. Each script is looked for once.
fn load(script: Script) -> Option<(String, FontData)> {
    static FOUND: OnceLock<Mutex<Found>> = OnceLock::new();
    let mut found = FOUND
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (file, face, bytes) = match found.scripts.get(&script) {
        Some(known) => {
            let (file, face) = known.clone()?;
            let bytes = found.read(&file)?;
            (file, face, bytes)
        }
        None => {
            let system = system_fonts();
            let system = match &system {
                Some(fonts) => System::Windows(fonts),
                None => System::Unix,
            };
            let first = candidates(script, system)
                .into_iter()
                .chain(fontconfig(script))
                .find_map(|(file, face)| {
                    let bytes = found.read(&file)?;
                    covers(&bytes, face, script.sample()).then_some((file, face, bytes))
                });
            found
                .scripts
                .insert(script, first.as_ref().map(|(f, i, _)| (f.clone(), *i)));
            first?
        }
    };
    let name = format!("system:{}#{face}", file.display());
    Some((name, FontData::from_blob(bytes, face)))
}

/// Whether `bytes` is a font whose face `face` has `sample`.
fn covers(bytes: &[u8], face: u32, sample: char) -> bool {
    use skrifa::MetadataProvider as _;
    skrifa::FontRef::from_index(bytes, face).is_ok_and(|font| font.charmap().map(sample).is_some())
}

/// The font fontconfig chooses for `script`'s language, where it runs.
fn fontconfig(script: Script) -> Option<(PathBuf, u32)> {
    if cfg!(windows) {
        return None;
    }
    let output = std::process::Command::new("fc-match")
        .arg("--format=%{file}\n%{index}")
        .arg(format!(":lang={}", script.fontconfig()))
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let output = String::from_utf8(output.stdout).ok()?;
    let (file, face) = output.split_once('\n')?;
    Some((PathBuf::from(file), face.trim().parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_beyond_geist_need_a_script() {
        assert_eq!(Script::of(Language::ZhHans), Some(Script::Simplified));
        assert_eq!(Script::of(Language::ZhHant), Some(Script::Traditional));
        assert_eq!(Script::of(Language::Ja), Some(Script::Japanese));
        assert_eq!(Script::of(Language::Ko), Some(Script::Korean));
        assert_eq!(Script::of(Language::Hi), Some(Script::Devanagari));
        assert_eq!(Script::of(Language::Vi), Some(Script::Vietnamese));
        for language in [Language::En, Language::De, Language::Ru, Language::Uk] {
            assert_eq!(Script::of(language), None, "{language:?}");
        }
    }

    #[test]
    fn the_names_of_the_languages_find_their_script() {
        let first = |l: Language| l.name().chars().find_map(Script::of_char);
        assert_eq!(first(Language::Hi), Some(Script::Devanagari));
        assert_eq!(first(Language::Ko), Some(Script::Korean));
        assert_eq!(first(Language::Ja), Some(Script::Simplified));
        assert_eq!(first(Language::ZhHant), Some(Script::Simplified));
        assert_eq!(first(Language::Vi), Some(Script::Vietnamese));
        assert_eq!(first(Language::Ru), None);
        assert_eq!(Script::of_char('の'), Some(Script::Japanese));
    }

    #[test]
    fn windows_fonts_come_from_its_folder() {
        let folder = Path::new(r"D:\Win\Fonts");
        let first = |script| candidates(script, System::Windows(folder))[0].clone();
        assert_eq!(first(Script::Simplified), (folder.join("msyh.ttc"), 0));
        assert_eq!(first(Script::Traditional), (folder.join("msjh.ttc"), 0));
        assert_eq!(first(Script::Japanese), (folder.join("YuGothM.ttc"), 0));
        assert_eq!(first(Script::Korean), (folder.join("malgun.ttf"), 0));
        assert_eq!(first(Script::Devanagari), (folder.join("Nirmala.ttc"), 0));
        assert_eq!(first(Script::Vietnamese), (folder.join("segoeui.ttf"), 0));
        let japanese = candidates(Script::Japanese, System::Windows(folder));
        assert!(japanese.contains(&(folder.join("meiryo.ttc"), 0)));
        let hindi = candidates(Script::Devanagari, System::Windows(folder));
        assert!(hindi.contains(&(folder.join("Nirmala.ttf"), 0)));
    }

    #[test]
    fn linux_takes_each_language_from_noto_cjk() {
        let first = |script| candidates(script, System::Unix)[0].clone();
        let noto = PathBuf::from(NOTO_CJK[0]);
        assert_eq!(first(Script::Japanese), (noto.clone(), 0));
        assert_eq!(first(Script::Korean), (noto.clone(), 1));
        assert_eq!(first(Script::Simplified), (noto.clone(), 2));
        assert_eq!(first(Script::Traditional), (noto, 3));
        let (devanagari, _) = first(Script::Devanagari);
        assert!(devanagari.ends_with("NotoSansDevanagari-Regular.ttf"));
        let (vietnamese, _) = first(Script::Vietnamese);
        assert!(vietnamese.ends_with("NotoSans-Regular.ttf"));
    }

    #[test]
    fn what_is_not_a_font_is_not_used() {
        assert!(!covers(b"not a font", 0, 'a'));
        let geist = include_bytes!("../assets/fonts/Geist-Regular.ttf");
        assert!(covers(geist, 0, 'a'));
        assert!(covers(geist, 0, 'Ж'));
        assert!(!covers(geist, 0, '简'));
        assert!(!covers(geist, 1, 'a'));
    }

    #[test]
    fn a_missing_font_is_no_failure() {
        let folder = Path::new("/nonexistent-vitral-fonts");
        let mut found = Found::default();
        for (file, _) in candidates(Script::Japanese, System::Windows(folder)) {
            assert!(found.read(&file).is_none());
        }
    }
}

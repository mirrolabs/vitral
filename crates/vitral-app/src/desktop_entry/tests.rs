// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

const PROGRAM: &str = "/home/u/Downloads/vitral/vitral";

/// The entry `install.sh` writes for its copy in `dir`.
fn installed(dir: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Vitral\nExec=\"{dir}/vitral\"\n\
         TryExec={dir}/vitral\nIcon=sh.vitral.Vitral\nStartupWMClass=sh.vitral.Vitral\n"
    )
}

/// A folder of its own under the system's temporary folder, emptied.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "vitral-desktop-entry-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_entry_names_the_program_its_icon_and_the_window() {
    let text = entry(PROGRAM).unwrap();
    assert!(text.starts_with("[Desktop Entry]\n"));
    for (key, value) in [
        ("Type", "Application"),
        ("Name", "Vitral"),
        ("Exec", "\"/home/u/Downloads/vitral/vitral\""),
        ("TryExec", PROGRAM),
        ("Icon", "sh.vitral.Vitral"),
        ("StartupWMClass", "sh.vitral.Vitral"),
        ("Terminal", "false"),
        ("Categories", "Utility;"),
        (MARK, "true"),
    ] {
        assert_eq!(field(&text, key), Some(value), "{key}");
    }
    assert_eq!(crate::APP_ID, "sh.vitral.Vitral");
    assert!(
        !text.contains("NoDisplay"),
        "it shows in the applications menu"
    );
}

#[test]
fn any_program_path_comes_back_from_the_exec_key() {
    for program in [
        PROGRAM,
        "/home/u/My Apps/vitral 2/vitral",
        "/tmp/a\"b`c$d\\e%f%%g/vitral",
        "/home/ü/Escritorio/vitral/vitral",
    ] {
        let text = entry(program).unwrap();
        assert_eq!(exec_program(&text).as_deref(), Some(program), "{text}");
    }
    assert_eq!(
        exec_value("/a b/%u\\$x").as_deref(),
        Some(r#""/a b/%%u\\\\\\$x""#)
    );
    assert_eq!(entry("/tmp/a\nExec=/bin/evil"), None);
}

#[test]
fn the_exec_key_is_read_as_the_desktop_reads_it() {
    let exec = |value: &str| exec_program(&format!("[Desktop Entry]\nExec={value}\n"));
    assert_eq!(
        exec("/opt/vitral/vitral %U").as_deref(),
        Some("/opt/vitral/vitral")
    );
    assert_eq!(exec("vitral").as_deref(), Some("vitral"));
    assert_eq!(
        exec(r#""/a\sb/vitral" --x"#).as_deref(),
        Some("/a b/vitral")
    );
    assert_eq!(exec(r#""/unterminated"#), None);
    assert_eq!(exec(""), None);
    // Only the main group counts.
    let other = "[Desktop Action new]\nExec=/other\n[Desktop Entry]\nExec = /main\n";
    assert_eq!(exec_program(other).as_deref(), Some("/main"));
    assert_eq!(exec_program("[Desktop Action new]\nExec=/other\n"), None);
}

#[test]
fn what_is_written_depends_on_the_entries_found() {
    let gone = |_: &str| false;
    let there = |_: &str| true;
    // None yet: written, unless the system has one.
    assert_eq!(plan(None, false, PROGRAM, gone), Plan::Entry);
    assert_eq!(plan(None, true, PROGRAM, gone), Plan::Nothing);
    // install.sh's, for this program or another that exists: kept.
    let mine = installed("/home/u/Downloads/vitral");
    assert_eq!(plan(Some(&mine), false, PROGRAM, gone), Plan::Icon);
    let other = installed("/home/u/.local/share/vitral");
    assert_eq!(plan(Some(&other), false, PROGRAM, there), Plan::Icon);
    // install.sh's, whose program is gone: replaced.
    assert_eq!(plan(Some(&other), false, PROGRAM, gone), Plan::Entry);
    // The application's own, for whichever program: written again, so that
    // a moved folder or the copy run last is the one the menu opens.
    let own = entry("/home/u/old/vitral").unwrap();
    assert_eq!(plan(Some(&own), false, PROGRAM, there), Plan::Entry);
    assert_eq!(
        plan(Some(&entry(PROGRAM).unwrap()), false, PROGRAM, there),
        Plan::Entry
    );
    // One that runs nothing: replaced.
    assert_eq!(
        plan(
            Some("[Desktop Entry]\nName=Vitral\n"),
            false,
            PROGRAM,
            there
        ),
        Plan::Entry
    );
}

#[test]
fn it_is_checked_once_a_version_and_program_path() {
    let now = Remembered {
        version: Some("0.2.0".into()),
        program: Some(PROGRAM.into()),
    };
    assert!(due(&Remembered::default(), "0.2.0", PROGRAM));
    assert!(!due(&now, "0.2.0", PROGRAM));
    assert!(due(&now, "0.3.0", PROGRAM), "a new version");
    assert!(
        due(&now, "0.2.0", "/home/u/Apps/vitral/vitral"),
        "a moved folder"
    );
}

#[test]
fn what_is_remembered_comes_back() {
    for what in [
        Remembered::default(),
        Remembered {
            version: Some("0.1.0".into()),
            program: Some("/home/u/My Apps/vitral".into()),
        },
    ] {
        assert_eq!(parse(&text(&what)), what);
    }
    assert_eq!(parse("noise\nversion=\nprogram=\n"), Remembered::default());
}

#[test]
fn an_earlier_installers_entry_is_recognised() {
    let installed_program = Path::new("/home/u/.local/share/vitral/vitral");
    let earlier = "[Desktop Entry]\nType=Application\nName=Vitral\n\
                   Exec=\"/home/u/.local/share/vitral/vitral\"\nIcon=video-display\n";
    assert!(earlier_install(earlier, installed_program));
    assert!(!earlier_install(
        &installed("/opt/vitral"),
        installed_program
    ));
    let renamed = earlier.replace("Name=Vitral", "Name=My Vitral");
    assert!(!earlier_install(&renamed, installed_program));
}

#[test]
fn the_icon_is_a_png_of_each_size() {
    for side in [32, 512] {
        let bytes = png(side).unwrap();
        let reader = png::Decoder::new(io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let info = reader.info();
        assert_eq!((info.width, info.height), (side as u32, side as u32));
        assert_eq!(info.color_type, png::ColorType::Rgba);
    }
}

#[test]
fn the_entry_and_icon_are_written_in_the_users_folder() {
    let home = scratch("write");
    let system = scratch("system");
    let apps = home.join("applications");
    let file = apps.join("sh.vitral.Vitral.desktop");
    // An earlier install.sh's entry goes.
    fs::create_dir_all(&apps).unwrap();
    let earlier = format!(
        "[Desktop Entry]\nName=Vitral\nExec=\"{}\"\nIcon=video-display\n",
        home.join("vitral/vitral").display()
    );
    fs::write(apps.join("vitral.desktop"), earlier).unwrap();
    write(&home, std::slice::from_ref(&system), PROGRAM).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), entry(PROGRAM).unwrap());
    assert!(!apps.join("vitral.desktop").exists());
    for side in SIZES {
        let icon = home.join(format!(
            "icons/hicolor/{side}x{side}/apps/sh.vitral.Vitral.png"
        ));
        assert!(
            fs::metadata(&icon).unwrap().len() > 100,
            "{}",
            icon.display()
        );
    }
    let leftovers: Vec<_> = fs::read_dir(&apps)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(
        leftovers,
        ["sh.vitral.Vitral.desktop"],
        "no temporary file is left"
    );
    // install.sh's entry for an existing program is kept.
    let other = home.join("vitral");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("vitral"), "").unwrap();
    let kept = installed(&other.display().to_string());
    fs::write(&file, &kept).unwrap();
    write(&home, std::slice::from_ref(&system), PROGRAM).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), kept);
    let _ = fs::remove_dir_all(&home);
    let _ = fs::remove_dir_all(&system);
}

#[test]
fn a_system_wide_entry_leaves_nothing_to_write() {
    let home = scratch("home");
    let system = scratch("dirs");
    fs::create_dir_all(system.join("applications")).unwrap();
    fs::write(
        system.join("applications/sh.vitral.Vitral.desktop"),
        installed("/usr/lib/vitral"),
    )
    .unwrap();
    write(&home, std::slice::from_ref(&system), PROGRAM).unwrap();
    assert!(!home.join("applications").exists());
    assert!(!home.join("icons").exists());
    let _ = fs::remove_dir_all(&home);
    let _ = fs::remove_dir_all(&system);
}

#[test]
fn a_deleted_entry_or_icon_is_missed() {
    let home = scratch("present");
    assert!(!present(&home));
    write(&home, &[], PROGRAM).unwrap();
    assert!(present(&home));
    fs::remove_file(icon_file(&home, 64)).unwrap();
    assert!(!present(&home), "the icon deleted");
    write(&home, &[], PROGRAM).unwrap();
    fs::remove_file(home.join("applications").join(desktop_file())).unwrap();
    assert!(!present(&home), "the entry deleted");
    let _ = fs::remove_dir_all(&home);
}

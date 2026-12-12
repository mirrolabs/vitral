// SPDX-License-Identifier: AGPL-3.0-only
//! The problem report: its name, its order of steps, and what it holds.

use std::cell::RefCell;

use super::*;

#[test]
fn the_file_is_named_after_the_time_in_utc() {
    assert_eq!(file_name(0), "vitral-report-19700101-000000.txt");
    assert_eq!(
        file_name(1_796_740_205),
        "vitral-report-20261208-143005.txt"
    );
    assert_eq!(readable(951_868_799), "2000-02-29 23:59:59");
    assert_eq!(readable(4_107_542_400), "2100-03-01 00:00:00");
    // Any time at all, without overflowing.
    let _ = file_name(u64::MAX);
}

#[test]
fn a_marked_sender_is_waited_for_before_the_report_is_written() {
    let steps = RefCell::new(Vec::new());
    let written = finish(
        true,
        |wait| {
            steps
                .borrow_mut()
                .push(format!("wait {} ms", wait.as_millis()))
        },
        || {
            steps.borrow_mut().push("write".to_owned());
            7
        },
    );
    assert_eq!(written, 7);
    assert_eq!(*steps.borrow(), ["wait 1000 ms", "write"]);
    // Not sharing, nothing was marked: the report is written at once.
    steps.borrow_mut().clear();
    finish(
        false,
        |_| steps.borrow_mut().push("wait".to_owned()),
        || steps.borrow_mut().push("write".to_owned()),
    );
    assert_eq!(*steps.borrow(), ["write"]);
}

#[test]
fn the_tail_keeps_the_last_whole_lines() {
    let text = "one\ntwo\nthree\nfour\n";
    assert_eq!(tail(text, 2, 1000), "three\nfour");
    assert_eq!(tail(text, 10, 1000), "one\ntwo\nthree\nfour");
    assert_eq!(tail(text, 0, 1000), "");
    // Bytes count too: a line cut by them goes whole.
    assert_eq!(tail(text, 10, 12), "three\nfour");
    assert_eq!(tail("ñandú\nñandú", 10, 7), "ñandú");
    assert_eq!(tail("ñandú", 10, 3), "");
    assert_eq!(tail("", 10, 10), "");
}

#[test]
fn the_logs_share_what_a_report_holds() {
    let long: String = (0..100).map(|i| format!("line {i}\n")).collect();
    let logs = [
        ("crash.log".to_owned(), "panic\n".to_owned()),
        ("vitral-windows.log".to_owned(), long.clone()),
        ("vitral-receiver.log".to_owned(), long),
    ];
    let cut = ends(&logs, 41, 1_000_000);
    assert_eq!(cut[0], "panic");
    // What the short log leaves goes to the two others: 40 lines.
    assert_eq!(cut[1].lines().count(), 20);
    assert_eq!(cut[2].lines().count(), 20);
    assert!(cut[1].ends_with("line 99"));
    let total: usize = cut.iter().map(|e| e.len()).sum();
    assert!(
        ends(&logs, 10_000, 100)
            .iter()
            .map(|e| e.len())
            .sum::<usize>()
            <= 100
    );
    assert!(total > 0);
}

#[test]
fn the_report_says_what_it_is_then_each_log() {
    let about = [
        ("version", "0.1.0".to_owned()),
        ("screen", "share".to_owned()),
    ];
    let logs = [(
        "vitral-display.prev.log + vitral-display.log".to_owned(),
        "a\nb\n".to_owned(),
    )];
    let text = compose(&about, &logs);
    assert!(text.starts_with("Vitral problem report\n"));
    // What the report says of itself, and of the link, is not taken for a
    // key or an address.
    let head = format!("{}link: {LINK}\n", text.split("version").next().unwrap());
    assert_eq!(Redactor::new(None, None, None).text(&head), head);
    assert!(text.contains("\nversion: 0.1.0\nscreen: share\n"));
    assert!(text.contains(
        "--- vitral-display.prev.log + vitral-display.log: the last 2 lines ---\na\nb\n"
    ));
    assert!(compose(&about, &[]).contains("no log found"));
}

#[test]
fn the_current_logs_of_the_folder_come_first_then_the_runs_before() {
    let folder = std::env::temp_dir().join(format!("vitral-report-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("vitral-windows.prev2.log"), "oldest\n").unwrap();
    std::fs::write(folder.join("vitral-windows.prev.log"), "old\n").unwrap();
    std::fs::write(folder.join("vitral-windows.log"), "new\n").unwrap();
    std::fs::write(folder.join("crash.log"), "panic\n").unwrap();
    std::fs::write(folder.join("support"), "sessions=5\n").unwrap();
    std::fs::write(folder.join("vitral-report-19700101-000000.txt"), "x").unwrap();
    let found = logs(&folder);
    assert_eq!(
        found,
        [
            ("crash.log", "panic\n"),
            ("vitral-windows.log", "new\n"),
            ("vitral-windows.prev.log", "old\n"),
            ("vitral-windows.prev2.log", "oldest\n"),
        ]
        .map(|(name, text)| (name.to_owned(), text.to_owned()))
    );
    // The report says the current log first, whole, though the run before
    // fills what a report holds.
    let long: String = (0..5000).map(|i| format!("before {i}\n")).collect();
    let logs = [
        ("vitral-display.prev.log".to_owned(), long),
        (
            "vitral-display.log".to_owned(),
            "the link closed\n".to_owned(),
        ),
    ];
    let text = compose(&[], &logs);
    let current = text.find("the link closed").unwrap();
    assert!(current < text.find("before 4999").unwrap());
    assert!(text.lines().count() <= LINES + 20);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn the_distribution_is_named_as_os_release_says() {
    let text = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n";
    assert_eq!(pretty_name(text).as_deref(), Some("Ubuntu 24.04.1 LTS"));
    assert_eq!(pretty_name("PRETTY_NAME=\"\""), None);
    assert_eq!(pretty_name("ID=arch"), None);
    assert!(!system().is_empty());
}

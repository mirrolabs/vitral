// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[test]
fn the_extension_is_added_once_to_the_enabled_ones() {
    let ours = format!("'{EXTENSION}'");
    assert_eq!(with_extension("@as []\n"), Some(format!("[{ours}]")));
    assert_eq!(
        with_extension("['one@example.org', 'two@example.org']\n"),
        Some(format!("['one@example.org', 'two@example.org', {ours}]"))
    );
    assert_eq!(with_extension(&format!("['a@b', {ours}]")), None);
    assert_eq!(with_extension("garbage"), None);
    // A name that only begins as ours is another extension.
    assert_eq!(
        with_extension(&format!("['{EXTENSION}.old']")),
        Some(format!("['{EXTENSION}.old', {ours}]"))
    );
}

#[test]
fn the_extension_leaves_the_disabled_ones_alone_but_itself() {
    let ours = format!("'{EXTENSION}'");
    assert_eq!(
        without_extension(&format!("['a@b', {ours}, 'c@d']\n")),
        Some("['a@b', 'c@d']".into())
    );
    assert_eq!(without_extension(&format!("[{ours}]")), Some("[]".into()));
    assert_eq!(without_extension("@as []"), None);
    assert_eq!(without_extension("['a@b']"), None);
    assert_eq!(without_extension("garbage"), None);
}

#[test]
fn a_list_holds_the_extension_only_by_its_whole_name() {
    assert!(listed(&format!("['a@b', '{EXTENSION}']\n")));
    assert!(!listed("@as []"));
    assert!(!listed(&format!("['x{EXTENSION}']")));
    assert!(!listed("garbage"));
}

/// A `metadata.json` of `version`, or of none, with its other fields as
/// the one shipped.
fn metadata(version: Option<u64>) -> String {
    let mut value: serde_json::Value = serde_json::from_str(METADATA).unwrap();
    let fields = value.as_object_mut().unwrap();
    match version {
        Some(v) => fields.insert("version".into(), v.into()),
        None => fields.remove("version"),
    };
    serde_json::to_string_pretty(&value).unwrap()
}

#[test]
fn a_missing_or_older_copy_is_installed_and_a_current_one_left() {
    let ours = version(METADATA).expect("the extension shipped has a version");
    assert!(ours >= 1);
    assert_eq!(need(None, None), Need::Install);
    assert_eq!(need(None, Some(SCRIPT)), Need::Install);
    assert_eq!(need(Some(METADATA), Some(SCRIPT)), Need::Nothing);
    // Copies installed by hand before versions were given.
    assert_eq!(need(Some(&metadata(None)), Some(SCRIPT)), Need::Update);
    assert_eq!(
        need(Some(&metadata(Some(ours - 1))), Some(SCRIPT)),
        Need::Update
    );
    // At the same version, a copy that differs is written again.
    assert_eq!(need(Some(METADATA), None), Need::Update);
    assert_eq!(need(Some(METADATA), Some("// changed")), Need::Update);
    assert_eq!(need(Some("not json"), Some(SCRIPT)), Need::Update);
    // A newer Vitral's copy stays.
    assert_eq!(
        need(Some(&metadata(Some(ours + 1))), Some("// newer")),
        Need::Nothing
    );
}

#[test]
fn it_runs_on_the_gnome_shells_it_lists() {
    assert!(supported(Some("46")));
    assert!(supported(Some("45")));
    assert!(!supported(Some("44")));
    assert!(!supported(Some("4")));
    assert!(supported(None));
}

#[test]
fn the_extension_shipped_is_the_one_the_sender_asks() {
    assert!(METADATA.contains(&format!("\"uuid\": \"{EXTENSION}\"")));
    assert!(SCRIPT.contains(&format!("'{NAME}'")));
    assert!(SCRIPT.contains("GetWindows"));
    // The methods of the window list (vitral_sender::gnome::listing) and fast cursor.
    for method in [
        "ListWindows",
        "MoveWindow",
        "TextFocus",
        "WatchCursor",
        "GetCursorSprite",
    ] {
        assert!(SCRIPT.contains(&format!("<method name=\"{method}\">")));
    }
}

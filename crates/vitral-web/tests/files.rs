// SPDX-License-Identifier: AGPL-3.0-only
//! The list of the receiver's files (`www/files.js`) names every file of
//! `www/`, as the offline service worker caches them and the page fetches
//! them again for a newer build; and both take it from there.

use std::collections::BTreeSet;
use std::path::Path;

/// The page's own files, read from `www/`.
fn www(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("www").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The entries of the array `name` that `files.js` exports, without `./`.
fn listed(files: &str, name: &str) -> Vec<String> {
    let start = format!("export const {name} = [");
    let body = files
        .split_once(&start)
        .and_then(|(_, rest)| rest.split_once("];"))
        .unwrap_or_else(|| panic!("files.js exports no {name}"))
        .0;
    body.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let quoted = entry.strip_prefix("'./").and_then(|e| e.strip_suffix('\''));
            quoted
                .unwrap_or_else(|| panic!("{entry} is not './name'"))
                .to_owned()
        })
        .collect()
}

#[test]
fn every_file_of_the_receiver_is_listed_once() {
    let files = www("files.js");
    let core = listed(&files, "CORE");
    let optional = listed(&files, "OPTIONAL");
    let all: Vec<&String> = core.iter().chain(&optional).collect();
    let unique: BTreeSet<&str> = all.iter().map(|s| s.as_str()).collect();
    assert_eq!(unique.len(), all.len(), "a file is listed twice");

    // The page itself ("./"), and the two files wasm-bindgen writes beside
    // the page's own.
    for built in ["", "vitral_web.js", "vitral_web_bg.wasm"] {
        assert!(core.iter().any(|f| f == built), "CORE lacks './{built}'");
    }
    let mut on_disk: BTreeSet<String> =
        std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("www"))
            .expect("www/")
            .map(|entry| {
                entry
                    .expect("an entry of www/")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
    // The service worker is not cached by itself.
    on_disk.remove("sw.js");
    let named: BTreeSet<String> = unique
        .iter()
        .filter(|f| !["", "vitral_web.js", "vitral_web_bg.wasm"].contains(f))
        .map(|f| f.to_string())
        .collect();
    assert_eq!(named, on_disk, "files.js and www/ differ");
    // As the page needs it, a file the corner menu imports among them.
    assert!(core.iter().any(|f| f == "keys.js"));
}

#[test]
fn the_page_and_the_service_worker_take_the_list_from_files_js() {
    assert!(www("main.js").contains("import { CORE } from './files.js';"));
    let worker = www("sw.js");
    // scripts/build-web.sh puts the list in place of this line.
    assert!(worker.lines().any(|line| line == "// __FILES__"));
    assert!(
        !worker.contains("const CORE"),
        "sw.js keeps a list of its own"
    );
}

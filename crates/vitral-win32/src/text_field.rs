// SPDX-License-Identifier: AGPL-3.0-only
//! Whether the element that has the keyboard takes typed text, and where.
//!
//! UI Automation describes the focused element by its control type, its
//! state and the patterns it supports; `text_focus` reads them on Windows,
//! and this module decides from them, on every platform, so that the
//! decision is tested anywhere. A device opens its keyboard when a text
//! field has the keyboard on its monitor (spec §5.21).

use crate::window_place::{monitor_at, Edges};

/// The kind of control, from UI Automation's control type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An edit box: one or several lines of text.
    Edit,
    /// A document: a word processor's page, a web page, a code editor.
    Document,
    /// A control that may hold a value but is not typed into: a button, a
    /// check box, a radio button, a hyperlink, a menu, list or tree item, a
    /// tab, a slider, a scroll bar or a progress bar.
    NotTyped,
    /// Any other control: a pane, a custom control, a grid's cell.
    Other,
}

/// What a pattern of the element says of its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Says {
    /// The element does not support the pattern.
    Missing,
    /// The pattern says its text is read-only.
    ReadOnly,
    /// The pattern says its text can be changed.
    Writable,
    /// The element supports the pattern, which does not say: its text is
    /// partly read-only, or the attribute is not supported.
    Unsure,
}

/// The focused element as UI Automation describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Element {
    pub kind: Kind,
    pub enabled: bool,
    pub keyboard_focus: bool,
    pub keyboard_focusable: bool,
    /// The value pattern's `IsReadOnly`.
    pub value: Says,
    /// The text pattern's document range, by its `IsReadOnly` attribute; the
    /// text edit pattern extends the text pattern.
    pub text: Says,
}

impl Element {
    /// Whether the text pattern is worth asking: it costs two calls to the
    /// element's program, and decides only what the value pattern left open.
    pub fn asks_text(&self) -> bool {
        self.enabled
            && self.keyboard_focus
            && self.kind != Kind::NotTyped
            && !matches!(self.value, Says::Writable | Says::ReadOnly)
    }
}

/// Whether text typed now goes into `element`.
///
/// The element must be enabled, have the keyboard, and not be a control
/// that is clicked or chosen rather than typed into. Then, in order:
///
/// 1. The value pattern decides where the element supports it: a web
///    page's document has one, read-only, and so has a closed list box.
/// 2. Else the text pattern decides where it says: a word processor's page
///    supports the text pattern only.
/// 3. Else an edit box that takes the keyboard is taken as a text field. A
///    document that says nothing is not: it is most often a page to read.
pub fn typed_into(element: &Element) -> bool {
    if !element.enabled || !element.keyboard_focus || element.kind == Kind::NotTyped {
        return false;
    }
    match (element.value, element.text) {
        (Says::Writable, _) => true,
        (Says::ReadOnly, _) => false,
        (_, Says::Writable) => true,
        (_, Says::ReadOnly) => false,
        _ => element.kind == Kind::Edit && element.keyboard_focusable,
    }
}

/// The point where typed text goes, on the desktop.
///
/// 1. The text cursor `caret`, where it lies within the text field `field`:
///    a large document's own rectangle spans more than the line typed on.
/// 2. Else the centre of `field`, unless `field` is empty, as UI
///    Automation gives an element scrolled out of view.
/// 3. Else the text cursor, for programs UI Automation does not describe
///    as a text field but that show the system's text cursor.
///
/// Returns `None` when neither is known.
pub fn spot(field: Option<Edges>, caret: Option<Edges>) -> Option<(i32, i32)> {
    let caret = caret.and_then(centre);
    let Some(field) = field.filter(|f| centre(*f).is_some()) else {
        return caret;
    };
    let within =
        |(x, y): (i32, i32)| (field.0..field.2).contains(&x) && (field.1..field.3).contains(&y);
    caret.filter(|c| within(*c)).or_else(|| centre(field))
}

/// The monitor, among `monitors`, where text typed now goes: that of
/// [`spot`] of `field` and `caret`. Returns `None` when neither is known
/// or the point lies on no monitor.
pub fn monitor(
    monitors: &[(String, Edges)],
    field: Option<Edges>,
    caret: Option<Edges>,
) -> Option<&str> {
    let (x, y) = spot(field, caret)?;
    monitor_at(monitors, x, y)
}

/// The centre of `r`, or `None` when `r` is empty.
fn centre(r: Edges) -> Option<(i32, i32)> {
    let (left, top, right, bottom) = r;
    if right <= left || bottom <= top {
        return None;
    }
    let middle = |a: i32, b: i32| i32::try_from(i64::from(a) + (i64::from(b) - i64::from(a)) / 2);
    Some((middle(left, right).ok()?, middle(top, bottom).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDIT: Element = Element {
        kind: Kind::Edit,
        enabled: true,
        keyboard_focus: true,
        keyboard_focusable: true,
        value: Says::Writable,
        text: Says::Missing,
    };

    #[test]
    fn a_writable_value_is_a_text_field() {
        assert!(typed_into(&EDIT), "an address bar, a search box");
        let cell = Element {
            kind: Kind::Other,
            ..EDIT
        };
        assert!(typed_into(&cell), "a spreadsheet's cell");
    }

    #[test]
    fn a_read_only_value_is_not_a_text_field() {
        let page = Element {
            kind: Kind::Document,
            value: Says::ReadOnly,
            text: Says::Writable,
            ..EDIT
        };
        assert!(!typed_into(&page), "the value pattern decides first");
        let read_only = Element {
            value: Says::ReadOnly,
            ..EDIT
        };
        assert!(!typed_into(&read_only));
    }

    #[test]
    fn the_text_pattern_decides_without_a_value() {
        let page = Element {
            kind: Kind::Document,
            value: Says::Missing,
            text: Says::Writable,
            ..EDIT
        };
        assert!(typed_into(&page), "a word processor's page");
        let shown = Element {
            text: Says::ReadOnly,
            ..page
        };
        assert!(!typed_into(&shown), "a document opened read-only");
    }

    #[test]
    fn an_edit_box_that_says_nothing_is_a_text_field_and_a_document_is_not() {
        let quiet = Element {
            value: Says::Missing,
            text: Says::Unsure,
            ..EDIT
        };
        assert!(typed_into(&quiet));
        assert!(typed_into(&Element {
            text: Says::Missing,
            ..quiet
        }));
        assert!(
            !typed_into(&Element {
                keyboard_focusable: false,
                ..quiet
            }),
            "not focusable"
        );
        let document = Element {
            kind: Kind::Document,
            ..quiet
        };
        assert!(!typed_into(&document), "a page to read");
        let pane = Element {
            kind: Kind::Other,
            ..quiet
        };
        assert!(!typed_into(&pane));
    }

    #[test]
    fn a_disabled_unfocused_or_clicked_control_is_not_a_text_field() {
        let off = Element {
            enabled: false,
            ..EDIT
        };
        assert!(!typed_into(&off), "disabled");
        let away = Element {
            keyboard_focus: false,
            ..EDIT
        };
        assert!(!typed_into(&away), "without the keyboard");
        let item = Element {
            kind: Kind::NotTyped,
            ..EDIT
        };
        assert!(!typed_into(&item), "a list item with a writable value");
    }

    #[test]
    fn the_text_pattern_is_asked_only_when_it_decides() {
        let page = Element {
            kind: Kind::Document,
            value: Says::Missing,
            text: Says::Missing,
            ..EDIT
        };
        assert!(page.asks_text());
        assert!(!EDIT.asks_text(), "the value pattern decided");
        let unsure = Element {
            value: Says::Unsure,
            ..page
        };
        assert!(unsure.asks_text(), "the value pattern did not decide");
        assert!(!Element {
            keyboard_focus: false,
            ..page
        }
        .asks_text());
        assert!(!Element {
            enabled: false,
            ..page
        }
        .asks_text());
        assert!(!Element {
            kind: Kind::NotTyped,
            ..page
        }
        .asks_text());
    }

    fn monitors() -> Vec<(String, Edges)> {
        vec![
            ("main".into(), (0, 0, 1920, 1080)),
            ("device".into(), (1920, 0, 4260, 1080)),
        ]
    }

    #[test]
    fn the_field_s_centre_picks_the_monitor() {
        let all = monitors();
        let field = Some((2000, 100, 2400, 140));
        assert_eq!(monitor(&all, field, None), Some("device"));
        assert_eq!(spot(field, None), Some((2200, 120)));
        let far = Some((-10_000, -10_000, -9_000, -9_000));
        assert_eq!(monitor(&all, far, None), None, "on no monitor");
    }

    #[test]
    fn the_caret_within_the_field_is_more_precise() {
        let all = monitors();
        // A document spanning both monitors, its centre on the main one.
        let document = Some((0, 0, 3000, 1080));
        let caret = Some((2500, 500, 2502, 520));
        assert_eq!(monitor(&all, document, caret), Some("device"));
        assert_eq!(monitor(&all, document, None), Some("main"));
        let elsewhere = Some((100, 100, 102, 120));
        let field = Some((2000, 100, 2400, 140));
        assert_eq!(
            monitor(&all, field, elsewhere),
            Some("device"),
            "a caret outside the field is another program's"
        );
    }

    #[test]
    fn the_caret_stands_in_for_a_missing_or_empty_field() {
        let all = monitors();
        let caret = Some((2500, 500, 2502, 520));
        assert_eq!(monitor(&all, None, caret), Some("device"));
        let scrolled = Some((0, 0, 0, 0));
        assert_eq!(monitor(&all, scrolled, caret), Some("device"));
        assert_eq!(monitor(&all, scrolled, None), None);
        assert_eq!(monitor(&all, None, None), None);
        let empty_caret = Some((2500, 500, 2500, 500));
        assert_eq!(spot(None, empty_caret), None);
    }

    #[test]
    fn the_centre_of_the_widest_rectangle_does_not_overflow() {
        assert_eq!(
            centre((i32::MIN, i32::MIN, i32::MAX, i32::MAX)),
            Some((-1, -1))
        );
        assert_eq!(centre((10, 10, 5, 20)), None);
    }
}

// SPDX-License-Identifier: AGPL-3.0-only
//! Repeated lines of a log, collapsed for a report: a burst of the same few
//! messages, such as GStreamer-CRITICAL lines printed for every device that
//! connected, filled the share of the report a log has, and the end of the
//! session, what the user saw last, was cut when the report was pasted.

use std::collections::VecDeque;

/// How many of the lines before one are compared with it: a burst cycles
/// through a few messages.
const WINDOW: usize = 8;

/// `text` with each line that repeats one of the [`WINDOW`] lines kept
/// before it, but for its time, left out; where lines were left out, a line
/// says how many.
pub fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut kept: VecDeque<String> = VecDeque::with_capacity(WINDOW);
    let mut left_out = 0usize;
    for line in text.lines() {
        let shape = shape(line);
        if kept.contains(&shape) {
            left_out += 1;
            continue;
        }
        say_left_out(&mut out, &mut left_out);
        out.push_str(line);
        out.push('\n');
        if kept.len() == WINDOW {
            kept.pop_front();
        }
        kept.push_back(shape);
    }
    say_left_out(&mut out, &mut left_out);
    out
}

fn say_left_out(out: &mut String, left_out: &mut usize) {
    if *left_out > 0 {
        out.push_str(&format!(
            "  ... {left_out} more lines like those above, left out\n"
        ));
        *left_out = 0;
    }
}

/// A line without what changes from one repetition to the next: the
/// seconds since the log began that start it, and, in a message of GLib
/// (`(program:pid): GStreamer-CRITICAL **: 11:38:27.596: ...`), the
/// process and the time. Other numbers stay: two statistics lines differ.
fn shape(line: &str) -> String {
    let rest = line.trim_start();
    let rest = match rest.split_once(' ') {
        Some((time, after)) if time.parse::<f64>().is_ok() => after,
        _ => rest,
    };
    let Some((head, message)) = rest.split_once(" **: ") else {
        return rest.to_owned();
    };
    let head: String = head.chars().filter(|c| !c.is_ascii_digit()).collect();
    let message = message
        .split_once(": ")
        .filter(|(time, _)| {
            time.chars()
                .all(|c| c.is_ascii_digit() || c == ':' || c == '.')
        })
        .map_or(message, |(_, after)| after);
    format!("{head} **: {message}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_of_the_same_messages_is_left_out_and_counted() {
        let burst = [
            "  13.356 (vitral-display:2674370): GStreamer-CRITICAL **: 11:38:27.596: \
             gst_element_factory_get_element_type: assertion 'GST_IS_ELEMENT_FACTORY (factory)' failed",
            "  13.356 (vitral-display:2674370): GLib-GObject-CRITICAL **: 11:38:27.596: \
             cannot retrieve class for invalid (unclassed) type '<invalid>'",
            "  13.359 (vitral-display:2674370): GStreamer-CRITICAL **: 11:38:27.600: \
             gst_element_factory_get_element_type: assertion 'GST_IS_ELEMENT_FACTORY (factory)' failed",
            "  13.359 (vitral-display:2674370): GLib-GObject-CRITICAL **: 11:38:27.600: \
             cannot retrieve class for invalid (unclassed) type '<invalid>'",
            "  13.361 (vitral-display:2674370): GStreamer-CRITICAL **: 11:38:27.602: \
             gst_element_factory_get_element_type: assertion 'GST_IS_ELEMENT_FACTORY (factory)' failed",
        ];
        let mut text = String::from("   0.031 vitral-display: started\n");
        for _ in 0..40 {
            text.extend(burst.iter().map(|l| format!("{l}\n")));
        }
        text.push_str("  14.000 vitral-display: the receiver closed the link\n");
        let collapsed = collapse(&text);
        let lines: Vec<&str> = collapsed.lines().collect();
        assert_eq!(lines.len(), 5, "{collapsed}");
        assert_eq!(lines[1], burst[0]);
        assert_eq!(lines[2], burst[1]);
        assert!(lines[3].contains("198 more lines like those above"));
        assert!(lines[4].ends_with("the receiver closed the link"));
    }

    #[test]
    fn lines_that_differ_but_for_their_time_stay() {
        // Statistics differ in their numbers, and a line said again much
        // later is kept.
        let mut text = String::new();
        for i in 0..20 {
            text.push_str(&format!("  {i}.000 vitral-display: {i} frames/s\n"));
        }
        assert_eq!(collapse(&text), text);
        let far = "   1.000 a\n   2.000 b\n   3.000 c\n   4.000 d\n   5.000 e\n   6.000 f\n\
                   \x20  7.000 g\n   8.000 h\n   9.000 i\n  10.000 a\n";
        assert_eq!(collapse(far), far);
    }
}

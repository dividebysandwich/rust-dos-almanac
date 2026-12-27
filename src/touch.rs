//! How a game is best played with a finger on a touchscreen, as players
//! report it: Rust-DOS's `direct_touch` and `touch_hold`, the `[touch]`
//! section of a game's profile.
//!
//! They have a field of their own beside the settings: they say something of
//! the game, count only on a device with a touchscreen, and a Rust-DOS that
//! doesn't know them reads the rest. A key or a value that this almanac
//! doesn't know, from a newer Rust-DOS, is left out and the rest is kept,
//! and so is anything that isn't an object.

use serde::{Deserialize, Serialize};

/// `direct_touch`: its values, and what each says of the game.
pub const DIRECT: [(&str, &str); 3] = [
    ("off", "A finger moves the pointer, as on a trackpad"),
    ("on", "The pointer goes where you tap"),
    ("hidden", "The pointer goes where you tap, and Rust-DOS's own is hidden"),
];
/// `touch_hold`, for a game that is tapped.
pub const HOLD: [(&str, &str); 2] = [("left", "A long press holds the left button"), ("right", "A long press is a right click")];

/// At least one of the two is there in one that `checked` gave.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "serde_json::Value")]
pub struct Touch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direct_touch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub touch_hold: Option<String>,
}

impl From<serde_json::Value> for Touch {
    fn from(fields: serde_json::Value) -> Self {
        let text = |key: &str| fields.get(key).and_then(|v| v.as_str()).unwrap_or_default();
        Self::new(text("direct_touch"), text("touch_hold"))
    }
}

impl Touch {
    /// The two values, each left out if it isn't known. `touch_hold` says
    /// nothing of a game that isn't tapped, and is left out there.
    pub fn new(direct_touch: &str, touch_hold: &str) -> Self {
        let known = |value: &str, values: &[(&str, &str)]| {
            let value = value.trim().to_ascii_lowercase();
            values.iter().any(|(v, _)| *v == value).then_some(value)
        };
        let direct_touch = known(direct_touch, &DIRECT);
        let touch_hold = known(touch_hold, &HOLD).filter(|_| direct_touch.as_deref().is_some_and(taps));
        Self { direct_touch, touch_hold }
    }

    /// None if it says nothing.
    pub fn checked(self) -> Option<Self> {
        self.direct_touch.is_some().then_some(self)
    }

    /// The lines of a `[touch]` section, as `Display` writes them.
    pub fn parse(text: &str) -> Self {
        let last = |key: &str| text.lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim() == key).next_back();
        let value = |key: &str| last(key).map_or("", |(_, v)| v);
        Self::new(value("direct_touch"), value("touch_hold"))
    }

    /// What it says, in words.
    pub fn describe(&self) -> String {
        let words = |value: &Option<String>, values: &[(&str, &'static str)]| {
            values.iter().find(|(v, _)| Some(*v) == value.as_deref()).map(|(_, words)| *words)
        };
        let said: Vec<&str> = [words(&self.direct_touch, &DIRECT), words(&self.touch_hold, &HOLD)].into_iter().flatten().collect();
        said.join(". ")
    }

    /// One answer from several reports', the newest first: tapped or not,
    /// as most of them say, then the pointer and the long press as most of
    /// those that tap say. A report without a long press says that Rust-DOS's
    /// own did, and counts for none. The newest of those that tie counts.
    pub fn most(reports: &[Self]) -> Option<Self> {
        let direct = |t: &Self| t.direct_touch.clone();
        let taps = most(reports.iter().filter_map(|t| t.direct_touch.as_deref()).map(taps))?;
        if !taps {
            return Self::new("off", "").checked();
        }
        let tapped = || reports.iter().filter(|t| t.direct_touch.as_deref().is_some_and(self::taps));
        let pointer = most(tapped().filter_map(direct))?;
        let hold = most(tapped().map(|t| t.touch_hold.clone())).flatten().unwrap_or_default();
        Self::new(&pointer, &hold).checked()
    }
}

fn taps(direct_touch: &str) -> bool {
    direct_touch != "off"
}

/// The value that is there most often, the first of those that tie.
fn most<T: PartialEq>(values: impl Iterator<Item = T>) -> Option<T> {
    let mut counts: Vec<(T, usize)> = Vec::new();
    for value in values {
        match counts.iter_mut().find(|(v, _)| *v == value) {
            Some((_, n)) => *n += 1,
            None => counts.push((value, 1)),
        }
    }
    counts.into_iter().reduce(|a, b| if b.1 > a.1 { b } else { a }).map(|(v, _)| v)
}

impl std::fmt::Display for Touch {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let lines = [("direct_touch", &self.direct_touch), ("touch_hold", &self.touch_hold)];
        let lines: Vec<String> = lines.iter().filter_map(|(k, v)| Some(format!("{k}={}", v.as_deref()?))).collect();
        f.write_str(&lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_isnt_known_is_left_out_and_the_rest_stays() {
        let of = |json: &str| serde_json::from_str::<Touch>(json).unwrap().checked().map(|t| t.to_string());
        let both = Some("direct_touch=on\ntouch_hold=right".to_string());
        assert_eq!(of(r#"{"direct_touch": "on", "touch_hold": "right"}"#), both);
        assert_eq!(of(r#"{"direct_touch": " ON ", "touch_hold": "right", "touch_scroll": {"fingers": 2}}"#), both);
        assert_eq!(of(r#"{"direct_touch": "hidden", "touch_hold": "middle"}"#).as_deref(), Some("direct_touch=hidden"));
        // The long press says nothing without a tap.
        assert_eq!(of(r#"{"direct_touch": "off", "touch_hold": "right"}"#).as_deref(), Some("direct_touch=off"));
        for nothing in [r#"{"touch_hold": "right"}"#, r#"{"direct_touch": 1}"#, "{}", "\"on\"", "[1]", "true"] {
            assert_eq!(of(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn the_lines_read_back_as_they_were_written() {
        let touch = Touch::new("hidden", "left");
        assert_eq!(Touch::parse(&touch.to_string()), touch);
        assert_eq!(Touch::parse("").checked(), None);
    }

    #[test]
    fn several_reports_give_one_answer() {
        let t = Touch::new;
        assert_eq!(Touch::most(&[]), None);
        // Two ways to tap outvote one trackpad, and a tie goes to the newest.
        let answer = Touch::most(&[t("off", ""), t("hidden", "right"), t("on", "")]);
        assert_eq!(answer, Some(t("hidden", "right")));
        assert_eq!(Touch::most(&[t("off", ""), t("on", "right")]), Some(t("off", "")));
        assert_eq!(Touch::most(&[t("on", "left"), t("on", "right"), t("on", "right")]), Some(t("on", "right")));
        // One player's long press isn't what most of them have.
        assert_eq!(Touch::most(&[t("on", "right"), t("on", ""), t("on", "")]), Some(t("on", "")));
    }
}

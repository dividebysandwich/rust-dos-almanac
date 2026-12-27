//! A game's gamepad mapping: the lines of a Rust-DOS game profile's
//! `[gamepad]` section, such as `x=space Jump`. What it presses is the
//! emulated machine's keyboard, mouse and joystick, by the names of
//! Rust-DOS's `src/padmap.rs` and `src/keyboard.rs`. Rust-DOS checks a
//! mapping by the same limits before it plays with it
//! (`padmap::check_shared`), so a name added there is added here first.

/// The longest mapping, in characters with its line breaks: as it comes,
/// checked before anything of it is read, and as it is kept.
pub const MAX_TEXT: usize = 4096;
pub const MAX_LINES: usize = 48;
pub const MAX_LINE: usize = 160;
/// The most characters of what a line says its input does.
pub const MAX_WORDS: usize = 40;
/// The most actions of a line.
const MAX_ACTIONS: usize = 4;
/// The most items of the action wheel.
const MAX_WHEEL: u32 = 16;

/// The gamepad's inputs, in the order a mapping is kept in.
const INPUTS: [&str; 24] = [
    "up",
    "down",
    "left",
    "right",
    "b",
    "a",
    "x",
    "y",
    "l",
    "r",
    "l2",
    "r2",
    "l3",
    "r3",
    "select",
    "start",
    "lstick_left",
    "lstick_right",
    "lstick_up",
    "lstick_down",
    "rstick_left",
    "rstick_right",
    "rstick_up",
    "rstick_down",
];
const MOUSE_WHEEL: [&str; 2] = ["mousewheelup", "mousewheeldown"];
const SPEEDS: [&str; 3] = ["padmousespeed", "mousespeed", "mousexfactor"];

const OTHER_ACTIONS: [&str; 22] = [
    "wheel",
    "mouse_move_up",
    "mouse_move_down",
    "mouse_move_left",
    "mouse_move_right",
    "mouse_left_click",
    "mouse_right_click",
    "mouse_middle_click",
    "mouse_speed_up",
    "mouse_speed_down",
    "joy_up",
    "joy_down",
    "joy_left",
    "joy_right",
    "joy_button1",
    "joy_button2",
    "joy_button3",
    "joy_button4",
    "joy_2_up",
    "joy_2_down",
    "joy_2_left",
    "joy_2_right",
];

/// The PC's keys, each by the name Rust-DOS's editor writes.
const KEYS: &str = "a b c d e f g h i j k l m n o p q r s t u v w x y z 0 1 2 3 4 5 6 7 8 9 \
    minus equals leftbracket rightbracket backslash semicolon quote comma period slash backquote \
    space enter backspace tab escape f1 f2 f3 f4 f5 f6 f7 f8 f9 f10 f11 f12 up down left right \
    home end pageup pagedown insert delete kp0 kp1 kp2 kp3 kp4 kp5 kp6 kp7 kp8 kp9 kpperiod kpplus \
    kpminus kpmultiply kpdivide kpenter leftshift rightshift leftctrl rightctrl leftalt rightalt \
    capslock numlock scrolllock printscreen extra_lt_gt";

/// Rust-DOS's other names of keys and actions, and the names above. The
/// joystick's hat and second stick are the same two axes there.
const ALIASES: [(&str, &str); 16] = [
    ("return", "enter"),
    ("esc", "escape"),
    ("lshift", "leftshift"),
    ("shift", "leftshift"),
    ("rshift", "rightshift"),
    ("ctrl", "leftctrl"),
    ("lctrl", "leftctrl"),
    ("rctrl", "rightctrl"),
    ("alt", "leftalt"),
    ("lalt", "leftalt"),
    ("ralt", "rightalt"),
    ("grave", "backquote"),
    ("joy_hat_up", "joy_2_up"),
    ("joy_hat_down", "joy_2_down"),
    ("joy_hat_left", "joy_2_left"),
    ("joy_hat_right", "joy_2_right"),
];

/// An action by the name it is kept with.
fn action(name: &str) -> Option<&'static str> {
    let name = ALIASES.iter().find(|(alias, _)| *alias == name).map_or(name, |(_, key)| key);
    KEYS.split_ascii_whitespace().chain(OTHER_ACTIONS).find(|known| *known == name)
}

/// `space+up Jump up` as it is kept.
fn binding(value: &str) -> Result<String, String> {
    let mut parts = value.split_whitespace();
    let actions = parts.next().ok_or("nothing to press")?.to_ascii_lowercase();
    let words = parts.collect::<Vec<_>>().join(" ");
    if words.chars().count() > MAX_WORDS {
        return Err(format!("its words are longer than {MAX_WORDS} characters"));
    }
    let mut out = String::new();
    if actions == "none" {
        out.push_str("none");
    } else {
        for (n, name) in actions.split('+').enumerate() {
            if n == MAX_ACTIONS {
                return Err(format!("more than {MAX_ACTIONS} actions"));
            }
            if n > 0 {
                out.push('+');
            }
            out.push_str(action(name).ok_or("a key or action that Rust-DOS doesn't have")?);
        }
    }
    if !words.is_empty() {
        out.push(' ');
        out.push_str(&words);
    }
    Ok(out)
}

/// Where `key`'s line goes, and its name as it is kept.
fn place(key: &str) -> Option<(usize, String)> {
    let key = key.to_ascii_lowercase();
    if let Some(n) = key.strip_prefix("wheel_") {
        let n: u32 = n.parse().ok().filter(|n| (1..=MAX_WHEEL).contains(n))?;
        return Some((INPUTS.len() + n as usize, format!("wheel_{n}")));
    }
    let after = INPUTS.len() + MAX_WHEEL as usize + 1;
    let all = INPUTS.iter().enumerate();
    let rest = MOUSE_WHEEL.iter().chain(&SPEEDS).enumerate().map(|(i, name)| (after + i, name));
    all.chain(rest).find(|(_, name)| **name == key).map(|(at, name)| (at, name.to_string()))
}

/// An error if `lines` are longer than `MAX_TEXT`.
fn fits(lines: &[String]) -> Result<(), String> {
    let length: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
    if length > MAX_TEXT {
        return Err(format!("the gamepad mapping is longer than {MAX_TEXT} characters"));
    }
    Ok(())
}

/// A mapping's lines as they are kept: in one order, the keys by one name
/// each. Empty for none. An error says which line can't be taken, and why:
/// a mapping is taken whole or not at all.
pub fn normalize(lines: &[String]) -> Result<Vec<String>, String> {
    fits(lines)?;
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut presses = false;
    for (n, line) in lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).enumerate() {
        let wrong = |why: &str| Err(format!("line {} of the gamepad mapping: {why}", n + 1));
        if n == MAX_LINES {
            return Err(format!("the gamepad mapping has more than {MAX_LINES} lines"));
        }
        if line.chars().count() > MAX_LINE {
            return wrong(&format!("longer than {MAX_LINE} characters"));
        }
        // No control characters, and none that turn the text's direction
        // or can't be seen.
        if !line.chars().all(|c| matches!(c, ' '..='~') || c.is_alphanumeric()) {
            return wrong("a character that isn't a letter, a digit or one of the PC's keyboard");
        }
        let Some((key, value)) = line.split_once('=') else {
            return wrong("no = in it");
        };
        let Some((at, key)) = place(key.trim()) else {
            return wrong("not an input of the gamepad");
        };
        if out.iter().any(|(a, _)| *a == at) {
            return wrong(&format!("a second one for {key}"));
        }
        let value = if SPEEDS.contains(&key.as_str()) {
            match value.trim().trim_end_matches('%').parse::<u32>() {
                Ok(v @ 10..=1000) => v.to_string(),
                _ => return wrong("a speed is 10 to 1000 percent"),
            }
        } else {
            match binding(value) {
                Ok(v) => v,
                Err(why) => return wrong(&why),
            }
        };
        presses |= at < INPUTS.len() && !value.starts_with("none");
        out.push((at, format!("{key}={value}")));
    }
    if !out.is_empty() && !presses {
        return Err("the gamepad mapping gives no button anything to press".to_string());
    }
    out.sort();
    let out: Vec<String> = out.into_iter().map(|(_, line)| line).collect();
    // The names it is kept with can be longer (`alt`, `leftalt`), and what
    // is kept has to pass again: in Rust-DOS, and when staff edit it.
    fits(&out)?;
    Ok(out)
}

/// What `lines`, as `normalize` gives them, press, without the words that
/// say what it does: two players' mappings are the same if this is.
pub fn presses(lines: &[String]) -> Vec<&str> {
    lines.iter().map(|l| l.split_once(' ').map_or(l.as_str(), |(actions, _)| actions)).collect()
}

/// The lines of a text field. No more are copied than show `normalize` that
/// there are too many.
pub fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).take(MAX_LINES + 1).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(text: &str) -> Result<Vec<String>, String> {
        normalize(&lines(text))
    }

    #[test]
    fn a_mapping_is_kept_in_one_form() {
        let kept = norm("Start = ESC  Open   the Menu\nwheel_02=2 Pistol\nx=Ctrl+space\npadmousespeed=150%\nl=wheel\nr2=none\n").unwrap();
        assert_eq!(kept, ["x=leftctrl+space", "l=wheel", "r2=none", "start=escape Open the Menu", "wheel_2=2 Pistol", "padmousespeed=150"]);
        assert_eq!(normalize(&kept).unwrap(), kept);
        assert_eq!(presses(&kept)[3..5], ["start=escape", "wheel_2=2"]);
        assert_eq!(norm("\n \n").unwrap(), Vec::<String>::new());
        assert_eq!(norm("a=space Прыжок").unwrap(), ["a=space Прыжок"]);
        // Two names of one action don't make two mappings.
        assert_eq!(norm("a=joy_hat_up Look").unwrap(), ["a=joy_2_up Look"]);
    }

    #[test]
    fn what_rust_dos_has_no_name_for_is_refused() {
        for bad in [
            "x",
            "x=",
            "turbo=space",
            "x=nosuchkey",
            "x=a+b+c+d+e",
            "x=a+",
            "x=screenshot",
            "x=C:\\GAME.EXE",
            "x=a\nX=b",
            "x=a\nwheel_0=1",
            "x=a\nwheel_17=1",
            "x=a\npadmousespeed=5000",
            "x=a\nmousespeed=-10",
            "x=a Jump\u{7}",
            "x=a \u{202E}pmuJ",
            "x=none Nothing",
            "wheel_1=1 Fists",
        ] {
            assert!(norm(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_long_mapping_is_refused() {
        assert!(norm(&format!("x=a {}", "w".repeat(MAX_WORDS))).is_ok());
        assert!(norm(&format!("x=a {}", "w".repeat(MAX_WORDS + 1))).is_err());
        let error = normalize(&vec!["nonsense".repeat(10); 60]).unwrap_err();
        assert!(error.contains(&MAX_TEXT.to_string()), "before any line is read: {error}");
        assert!(normalize(&vec!["x=a".to_string(); MAX_LINES + 1]).is_err());
        assert_eq!(lines(&"x=a\n".repeat(100_000)).len(), MAX_LINES + 1);
        // Short enough as it comes, and too long with its keys' full names.
        let wheel = (1..=MAX_WHEEL).map(|n| format!("wheel_{n}"));
        let short: Vec<String> = INPUTS
            .iter()
            .chain(&MOUSE_WHEEL)
            .map(|key| key.to_string())
            .chain(wheel)
            .map(|key| format!("{key}=alt+alt+mouse_middle_click+mouse_middle_click {}", "w".repeat(MAX_WORDS)))
            .collect();
        assert!(short.iter().map(|l| l.len() + 1).sum::<usize>() <= MAX_TEXT);
        assert!(normalize(&short).unwrap_err().contains(&MAX_TEXT.to_string()));
        // Every input, the whole wheel and the rest fit.
        let all: Vec<String> = INPUTS
            .iter()
            .map(|i| format!("{i}=leftctrl+leftalt+space Look at it"))
            .chain((1..=MAX_WHEEL).map(|n| format!("wheel_{n}=kpmultiply Weapon {n}")))
            .chain(MOUSE_WHEEL.map(|w| format!("{w}=pageup")))
            .chain(SPEEDS.map(|s| format!("{s}=100")))
            .collect();
        assert_eq!(normalize(&all).unwrap(), all);
    }
}

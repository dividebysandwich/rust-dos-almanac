//! What a Rust-DOS up to 1.11.0 sent without anybody having chosen it.
//!
//! Those versions report the value of every setting the almanac knows. A
//! value that was their default says nothing: the player may never have
//! seen the setting, and a later Rust-DOS can have a better default. The
//! defaults are those that the released programs write into a
//! configuration file of their own.
//!
//! Released versions don't change, so migrations can use this as well as
//! the server, which gets reports of these versions for a long time.

type Version = (u32, u32, u32);

const V1_8_0: Version = (1, 8, 0);
const V1_9_0: Version = (1, 9, 0);
const V1_9_2: Version = (1, 9, 2);
const V1_9_3: Version = (1, 9, 3);
const V1_9_4: Version = (1, 9, 4);
const V1_10_0: Version = (1, 10, 0);
const V1_10_2: Version = (1, 10, 2);
const V1_11_0: Version = (1, 11, 0);

const RELEASES: [Version; 14] = [
    V1_8_0,
    (1, 8, 1),
    (1, 8, 2),
    (1, 8, 3),
    V1_9_0,
    (1, 9, 1),
    V1_9_2,
    V1_9_3,
    V1_9_4,
    (1, 9, 5),
    V1_10_0,
    (1, 10, 1),
    V1_10_2,
    V1_11_0,
];

/// Section, key, the first version that reports it, and its default, or
/// None where that depends on the version or on other settings
/// (`default_of`).
type Sent = (&'static str, &'static str, Version, Option<&'static str>);

const SENT: [Sent; 46] = [
    ("emulator", "machine", V1_8_0, Some("svga")),
    ("emulator", "cpu", V1_8_0, None),
    ("emulator", "core", V1_8_0, Some("auto")),
    ("emulator", "fpu", V1_8_0, Some("exact")),
    ("emulator", "cycles", V1_8_0, Some("auto")),
    ("emulator", "memsize", V1_8_0, None),
    ("emulator", "ems", V1_8_0, Some("true")),
    ("emulator", "umb", V1_8_0, Some("true")),
    ("emulator", "dpmi", V1_8_0, Some("true")),
    ("emulator", "dos_high", V1_8_0, Some("true")),
    ("emulator", "dos_version", V1_8_0, Some("5.00")),
    ("emulator", "builtin_windows", V1_8_0, None),
    ("emulator", "windows_version", V1_8_0, Some("95")),
    ("emulator", "windows_color_depth", V1_9_0, Some("auto")),
    ("emulator", "windows_resolution", V1_9_0, None),
    ("emulator", "windows_locale", V1_9_0, Some("en-US")),
    ("emulator", "windows_shims", V1_11_0, Some("none")),
    ("emulator", "voodoo", V1_8_0, Some("false")),
    ("emulator", "voodoo_model", V1_8_0, Some("voodoo1")),
    ("emulator", "voodoo_memory", V1_8_0, Some("12")),
    ("emulator", "powervr", V1_8_0, Some("off")),
    ("emulator", "composite", V1_8_0, Some("auto")),
    ("emulator", "monochrome", V1_8_0, Some("off")),
    ("emulator", "hard_disk_speed", V1_8_0, Some("maximum")),
    ("emulator", "floppy_disk_speed", V1_8_0, Some("maximum")),
    ("emulator", "fps_cap", V1_9_0, Some("auto")),
    ("emulator", "renderer", V1_9_4, Some("auto")),
    ("emulator", "cd_pregap", V1_10_0, Some("zeros")),
    ("emulator", "cd_speed", V1_10_2, Some("max")),
    ("sound", "sbtype", V1_8_0, Some("sb16")),
    ("sound", "sbbase", V1_8_0, Some("220")),
    ("sound", "irq", V1_8_0, Some("7")),
    ("sound", "dma", V1_8_0, Some("1")),
    ("sound", "hdma", V1_8_0, Some("5")),
    ("sound", "awe32ram", V1_8_0, Some("512")),
    ("sound", "opl", V1_8_0, None),
    ("sound", "gus", V1_8_0, Some("true")),
    ("sound", "gusbase", V1_8_0, Some("240")),
    ("sound", "gusirq", V1_8_0, Some("5")),
    ("sound", "gusdma", V1_8_0, Some("3")),
    ("sound", "midisynth", V1_8_0, Some("auto")),
    ("sound", "mt32model", V1_8_0, Some("auto")),
    ("sound", "adlibgold", V1_9_2, Some("false")),
    ("sound", "lpt_dac", V1_8_0, Some("none")),
    ("sound", "tandy", V1_8_0, Some("auto")),
    ("joystick", "joysticktype", V1_8_0, Some("auto")),
];

fn release(version: &str) -> Option<Version> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    (parts.next().is_none() && RELEASES.contains(&version)).then_some(version)
}

/// The memory of a machine whose `memsize` isn't set, from 1.9.0 on.
fn memory(cpu: &str, toadforce: bool) -> Option<&'static str> {
    Some(match (cpu, toadforce) {
        // No more than the processor takes.
        ("386", true) => "64",
        ("386" | "486" | "pentium", false) => "16",
        ("pentium_mmx" | "k6_2" | "pentium_pro", false) => "32",
        ("pentium_ii", false) => "64",
        ("pentium_iii", false) => "128",
        ("486" | "pentium" | "pentium_mmx" | "k6_2" | "pentium_pro" | "pentium_ii" | "pentium_iii", true) => "128",
        _ => return None,
    })
}

/// The `machine`, `cpu` and `memsize` that a Rust-DOS runs with when nobody
/// chose them, given what the game's settings say: 1.11.1's defaults, since
/// the reports ran with those or are answered with them from then on. Where
/// `windows` (`builtin_windows=true`), that is 64 MB or more. Earlier
/// versions had less there, and 1.8 always had 16 MB.
pub fn hardware(machine: Option<&str>, cpu: Option<&str>, windows: bool) -> [(&'static str, Option<&'static str>); 3] {
    let toadforce = machine == Some("svga_toadforce");
    let default_cpu = if toadforce { "pentium_iii" } else { "486" };
    let memsize = match memory(cpu.unwrap_or(default_cpu), toadforce) {
        Some("16" | "32") if windows => Some("64"),
        memsize => memsize,
    };
    [("machine", Some("svga")), ("cpu", Some(default_cpu)), ("memsize", memsize)]
}

/// The default of `key` in a report of `version`, `emulator` giving the
/// value the report has for a key of `[emulator]`.
fn default_of<'a>(
    version: Version,
    sent: &Sent,
    emulator: impl Fn(&str) -> Option<&'a str>,
) -> Option<&'static str> {
    let toadforce = || emulator("machine") == Some("svga_toadforce");
    match sent.1 {
        // The processor and the memory were fixed in 1.8.
        "cpu" if version < V1_9_0 => Some("486"),
        "cpu" => Some(if toadforce() { "pentium_iii" } else { "486" }),
        "memsize" if version < V1_9_0 => Some("16"),
        "memsize" => {
            let unset = if toadforce() { "pentium_iii" } else { "486" };
            memory(emulator("cpu").unwrap_or(unset), toadforce())
        }
        "builtin_windows" => Some(if version < V1_10_2 { "false" } else { "auto" }),
        "windows_resolution" if version < V1_10_2 => Some("640x480"),
        "windows_resolution" if version == V1_10_2 && emulator("windows_version") == Some("95") => Some("640x480"),
        "windows_resolution" => Some("800x600"),
        "opl" => Some(if version < V1_9_3 { "opl3" } else { "auto" }),
        _ => sent.3,
    }
}

/// `[emulator]` settings that have no value until somebody chooses one.
const UNSET: [&str; 3] = ["cpu", "memsize", "windows_resolution"];

/// The settings (section, key) of a report that its Rust-DOS had at their
/// default. `settings` are the report's, normalised and under their
/// current names. None for a report that doesn't say: of no version, or of
/// one not listed here, or without some setting that its version sends,
/// so that somebody wrote it by hand. A configuration file that Rust-DOS
/// saved, which the website takes, has no line for a processor, memory or
/// Windows resolution that nobody chose (`UNSET`).
pub fn unchosen(version: Option<&str>, settings: &[(String, String, String)]) -> Option<Vec<(String, String)>> {
    let version = release(version?)?;
    let value = |section: &str, key: &str| {
        let found = settings.iter().find(|(s, k, _)| s == section && k == key);
        found.map(|(_, _, value)| value.as_str())
    };
    let mut out = Vec::new();
    for sent in SENT.iter().filter(|sent| sent.2 <= version) {
        let (section, key, ..) = *sent;
        let Some(reported) = value(section, key) else {
            if UNSET.contains(&key) {
                continue;
            }
            return None;
        };
        if default_of(version, sent, |key| value("emulator", key)) == Some(reported) {
            out.push((section.to_string(), key.to_string()));
        }
    }
    // A build made after a release still says that release's version, and
    // sends settings that came later. Nobody chose one at the default it
    // came with either.
    for sent in SENT.iter().filter(|sent| sent.2 > version) {
        let (section, key, ..) = *sent;
        let default = default_of(version, sent, |key| value("emulator", key));
        if default.is_some() && value(section, key) == default {
            out.push((section.to_string(), key.to_string()));
        }
    }
    // The same for builds after 1.11.0, until reports say what was chosen
    // (`chosen_only`).
    if version == V1_11_0 && value("emulator", "window_timers") == Some("fast") {
        out.push(("emulator".to_string(), "window_timers".to_string()));
    }
    Some(out)
}

/// What a Rust-DOS of `version` with its default settings reports.
pub fn all_defaults(version: &str) -> Option<Vec<(String, String, String)>> {
    let version = release(version)?;
    let base = |key: &str| match key {
        "machine" => Some("svga"),
        "cpu" => Some("486"),
        "windows_version" => Some("95"),
        _ => None,
    };
    let sent = SENT.iter().filter(|sent| sent.2 <= version);
    sent.map(|s| Some((s.0.to_string(), s.1.to_string(), default_of(version, s, base)?.to_string()))).collect()
}

/// The versions whose reports name every setting, chosen or not.
pub fn versions() -> impl Iterator<Item = String> {
    RELEASES.iter().map(|(a, b, c)| format!("{a}.{b}.{c}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(mut settings: Vec<(String, String, String)>, changes: &[(&str, &str)]) -> Vec<(String, String, String)> {
        for (key, value) in changes {
            settings.iter_mut().find(|(_, k, _)| k == key).unwrap().2 = value.to_string();
        }
        settings
    }

    /// The keys that stay in the report.
    fn chosen(version: &str, changes: &[(&str, &str)]) -> Vec<String> {
        let settings = with(all_defaults(version).unwrap(), changes);
        let out = unchosen(Some(version), &settings).unwrap();
        let kept = settings.into_iter().filter(|(s, k, _)| !out.contains(&(s.clone(), k.clone())));
        kept.map(|(_, k, v)| format!("{k}={v}")).collect()
    }

    #[test]
    fn a_saved_file_without_a_processor_is_whole() {
        let mut settings = with(all_defaults("1.11.0").unwrap(), &[("cycles", "10000")]);
        settings.retain(|(_, key, _)| !UNSET.contains(&key.as_str()));
        let out = unchosen(Some("1.11.0"), &settings).unwrap();
        assert_eq!(out.len(), settings.len() - 1);
        settings.retain(|(_, key, _)| key != "opl");
        assert_eq!(unchosen(Some("1.11.0"), &settings), None);
    }

    #[test]
    fn a_report_of_the_defaults_chose_nothing() {
        for version in versions() {
            assert!(chosen(&version, &[]).is_empty(), "{version}");
        }
        let sent = |version| all_defaults(version).unwrap().len();
        assert_eq!([sent("1.8.0"), sent("1.9.0"), sent("1.9.2"), sent("1.9.5")], [37, 41, 42, 43]);
        assert_eq!([sent("1.10.0"), sent("1.10.2"), sent("1.11.0")], [44, 45, 46]);
    }

    #[test]
    fn a_default_is_that_of_the_reports_version() {
        assert_eq!(chosen("1.9.2", &[("opl", "auto")]), ["opl=auto"]);
        assert_eq!(chosen("1.9.3", &[("opl", "opl3")]), ["opl=opl3"]);
        assert_eq!(chosen("1.10.1", &[("builtin_windows", "auto")]), ["builtin_windows=auto"]);
        assert_eq!(chosen("1.10.2", &[("builtin_windows", "false")]), ["builtin_windows=false"]);
        assert_eq!(chosen("1.11.0", &[("windows_resolution", "640x480")]), ["windows_resolution=640x480"]);
        let se = ("windows_version", "98se");
        assert_eq!(chosen("1.10.2", &[se, ("windows_resolution", "800x600")]), ["windows_version=98se"]);
        assert_eq!(chosen("1.10.1", &[se]), ["windows_version=98se"]);
    }

    #[test]
    fn the_processor_and_the_memory_follow_the_card() {
        let toadforce = ("machine", "svga_toadforce");
        let with = |cpu, memsize| chosen("1.11.0", &[toadforce, ("cpu", cpu), ("memsize", memsize)]);
        assert_eq!(with("pentium_iii", "128"), ["machine=svga_toadforce"]);
        assert_eq!(with("486", "128"), ["machine=svga_toadforce", "cpu=486"]);
        assert_eq!(with("386", "64"), ["machine=svga_toadforce", "cpu=386"]);
        assert_eq!(with("pentium_ii", "64"), ["machine=svga_toadforce", "cpu=pentium_ii", "memsize=64"]);
        assert_eq!(chosen("1.9.0", &[("cpu", "pentium_ii"), ("memsize", "64")]), ["cpu=pentium_ii"]);
        // 1.8 had 16 MB with every processor.
        assert_eq!(chosen("1.8.3", &[("cpu", "pentium_ii")]), ["cpu=pentium_ii"]);
        let more = [("cpu", "pentium_ii"), ("memsize", "64")];
        assert_eq!(chosen("1.8.3", &more), ["cpu=pentium_ii", "memsize=64"]);
    }

    #[test]
    fn a_report_that_doesnt_say_is_left_alone() {
        let all = all_defaults("1.11.0").unwrap();
        for version in [None, Some("1.11.1"), Some("1.7.9"), Some("1.11"), Some("1.11.0-dev"), Some("x")] {
            assert_eq!(unchosen(version, &all), None, "{version:?}");
        }
        for missing in 0..all.len() {
            let mut some = all.clone();
            if UNSET.contains(&some.remove(missing).1.as_str()) {
                continue;
            }
            assert_eq!(unchosen(Some("1.11.0"), &some), None);
        }
        assert_eq!(unchosen(Some("1.11.0"), &[]), None);
    }

    #[test]
    fn a_build_after_a_release_reports_later_settings() {
        let kept = |value: &str| {
            let mut settings = all_defaults("1.10.1").unwrap();
            settings.push(("emulator".into(), "cd_speed".into(), value.into()));
            settings.push(("emulator".into(), "windows_shims".into(), "none".into()));
            let out = unchosen(Some("1.10.1"), &settings).unwrap();
            settings.retain(|(s, k, _)| !out.contains(&(s.clone(), k.clone())));
            settings.into_iter().map(|(_, k, v)| format!("{k}={v}")).collect::<Vec<_>>()
        };
        assert!(kept("max").is_empty());
        assert_eq!(kept("2x"), ["cd_speed=2x"]);
    }

    #[test]
    fn a_build_after_1_11_0_reports_its_window_timers() {
        let timers = |value: &str| {
            let mut settings = all_defaults("1.11.0").unwrap();
            settings.push(("emulator".into(), "window_timers".into(), value.into()));
            unchosen(Some("1.11.0"), &settings).unwrap().iter().any(|(_, key)| key == "window_timers")
        };
        assert!(timers("fast") && !timers("win98"));
    }
}

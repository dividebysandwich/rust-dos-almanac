//! Data shared by the API, the server functions and the browser.

use crate::speed_range::SpeedRange;
use crate::touch::Touch;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `{section: {key: value}}`, as Rust-DOS config files group them.
pub type SettingsMap = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Green,
    Yellow,
    Red,
}

impl Rating {
    pub const ALL: [Rating; 3] = [Rating::Green, Rating::Yellow, Rating::Red];

    pub fn as_str(self) -> &'static str {
        match self {
            Rating::Green => "green",
            Rating::Yellow => "yellow",
            Rating::Red => "red",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "green" => Some(Rating::Green),
            "yellow" => Some(Rating::Yellow),
            "red" => Some(Rating::Red),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Rating::Green => "Runs great",
            Rating::Yellow => "Playable, some problems",
            Rating::Red => "Not playable",
        }
    }
}

/// The system a version of a game runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    /// A DOS program (MZ, COM or batch).
    Dos,
    /// A Windows 3.1 program (NE), run on Rust-DOS's built-in Windows.
    Win16,
    /// A Windows 95/98 program (PE), run on Rust-DOS's built-in Windows.
    Win32,
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Dos, Platform::Win16, Platform::Win32];

    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Dos => "dos",
            Platform::Win16 => "win16",
            Platform::Win32 => "win32",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dos" => Some(Platform::Dos),
            "win16" | "win3" | "win31" | "ne" => Some(Platform::Win16),
            "win32" | "win9x" | "win95" | "pe" => Some(Platform::Win32),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Platform::Dos => "DOS",
            Platform::Win16 => "Windows 3.1",
            Platform::Win32 => "Windows 95/98",
        }
    }

    /// Short text for a badge.
    pub fn badge(self) -> &'static str {
        match self {
            Platform::Dos => "DOS",
            Platform::Win16 => "Win 3.1",
            Platform::Win32 => "Win 9x",
        }
    }

    /// Whether it needs Rust-DOS's built-in Windows (`builtin_windows=true`).
    pub fn is_windows(self) -> bool {
        matches!(self, Platform::Win16 | Platform::Win32)
    }
}

/// What a game search keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlatformFilter {
    #[default]
    All,
    Dos,
    /// Windows 3.1 or 95/98.
    Windows,
}

impl PlatformFilter {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "all" => Some(PlatformFilter::All),
            "dos" => Some(PlatformFilter::Dos),
            "windows" | "win" => Some(PlatformFilter::Windows),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PlatformFilter::All => "all",
            PlatformFilter::Dos => "dos",
            PlatformFilter::Windows => "windows",
        }
    }

    /// The stored platform values it keeps; None keeps everything.
    pub fn platforms(self) -> Option<&'static [&'static str]> {
        match self {
            PlatformFilter::All => None,
            PlatformFilter::Dos => Some(&["dos"]),
            PlatformFilter::Windows => Some(&["win16", "win32"]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    Moderator,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Moderator => "moderator",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "admin" => Some(Role::Admin),
            "moderator" | "mod" => Some(Role::Moderator),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserAdminInfo {
    pub id: i64,
    pub username: String,
    pub role: Role,
    pub disabled: bool,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RatingSummary {
    pub green: u32,
    pub yellow: u32,
    pub red: u32,
    /// The colour most reports give; on a tie, the worse one. None without reports.
    pub overall: Option<Rating>,
}

impl RatingSummary {
    pub fn from_ratings(ratings: impl IntoIterator<Item = Rating>) -> Self {
        let mut s = RatingSummary::default();
        for r in ratings {
            match r {
                Rating::Green => s.green += 1,
                Rating::Yellow => s.yellow += 1,
                Rating::Red => s.red += 1,
            }
        }
        let counts = [(Rating::Red, s.red), (Rating::Yellow, s.yellow), (Rating::Green, s.green)];
        // Worse colours come first, so max_by_key's "last maximum wins" is wrong here: pick by hand.
        let mut best: Option<(Rating, u32)> = None;
        for (r, n) in counts {
            if n > 0 && best.is_none_or(|(_, b)| n > b) {
                best = Some((r, n));
            }
        }
        s.overall = best.map(|(r, _)| r);
        s
    }

    pub fn total(&self) -> u32 {
        self.green + self.yellow + self.red
    }
}

/// How many games run how well, each by its overall colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameTally {
    pub green: u32,
    pub yellow: u32,
    pub red: u32,
    /// Games without a report.
    pub unrated: u32,
}

impl GameTally {
    pub fn add(&mut self, overall: Option<Rating>) {
        match overall {
            Some(Rating::Green) => self.green += 1,
            Some(Rating::Yellow) => self.yellow += 1,
            Some(Rating::Red) => self.red += 1,
            None => self.unrated += 1,
        }
    }

    pub fn rated(&self) -> u32 {
        self.green + self.yellow + self.red
    }

    pub fn total(&self) -> u32 {
        self.rated() + self.unrated
    }
}

/// A platform's games; one with versions for two platforms is in both.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlatformStats {
    /// None for games whose platform nobody gave.
    pub platform: Option<Platform>,
    pub games: GameTally,
}

/// The eras games are counted by: the first year of each, and its name.
pub const ERAS: &[(i32, &str)] =
    &[(i32::MIN, "Before 1985"), (1985, "1985 to 1989"), (1990, "1990 to 1994"), (1995, "1995 to 1999"), (2000, "2000 and later")];

/// The place in [`ERAS`] of a game from `year`.
pub fn era_of(year: i32) -> usize {
    ERAS.iter().rposition(|(from, _)| year >= *from).unwrap_or(0)
}

/// The games of an era, by the year they came out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EraStats {
    /// The era's place in [`ERAS`]; None for games without a year.
    pub era: Option<usize>,
    pub games: GameTally,
}

/// How many games a setting is recommended for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingCount {
    pub section: String,
    pub key: String,
    pub games: u32,
}

/// What games run with in one setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingValues {
    pub section: String,
    pub key: String,
    /// The games of which it is known: the sum of `values`.
    pub games: u32,
    /// Each value and its games, most first.
    pub values: Vec<ValueCount>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValueCount {
    pub value: StatValue,
    pub games: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StatValue {
    /// A value as recommended, or a range of speeds for `cycles`.
    Set(String),
    /// Nobody had to choose one.
    Default,
    /// All values rarer than those listed.
    Other,
}

/// The statistics page, from public games and reports only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub games: GameTally,
    pub reports: u32,
    pub platforms: Vec<PlatformStats>,
    /// The eras that have games, oldest first.
    pub eras: Vec<EraStats>,
    /// Games whose reports say which settings to use.
    pub games_with_settings: u32,
    /// The settings recommended for the most games, most first.
    pub most_set: Vec<SettingCount>,
    pub values: Vec<SettingValues>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameSummary {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub year: Option<i32>,
    pub publisher: Option<String>,
    pub hidden: bool,
    pub rating: RatingSummary,
    /// The platforms of its visible versions that have one.
    #[serde(default)]
    pub platforms: Vec<Platform>,
    #[serde(default)]
    pub box_shot: Option<ImageInfo>,
    pub updated_at: i64,
}

/// One page of the front page's game list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GamePage {
    pub games: Vec<GameSummary>,
    /// How many games match on all pages together.
    pub total: u64,
    /// Which page this is, from 1: the last one if a later one was asked for.
    pub page: u64,
    /// How many pages there are, at least 1.
    pub pages: u64,
}

/// The largest picture file taken, in bytes.
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// What a game's picture shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageKind {
    Box,
    Screenshot,
}

impl ImageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ImageKind::Box => "box",
            ImageKind::Screenshot => "screenshot",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [ImageKind::Box, ImageKind::Screenshot].into_iter().find(|k| k.as_str() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            ImageKind::Box => "Box shot",
            ImageKind::Screenshot => "Screenshot",
        }
    }
}

/// A box shot or screenshot of a game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageInfo {
    pub id: i64,
    pub kind: ImageKind,
    /// Paths on this server.
    pub url: String,
    pub thumb_url: String,
    pub width: i32,
    pub height: i32,
    /// Whether everybody sees it. An anonymous one waits for staff first.
    pub approved: bool,
    pub created_at: i64,
    /// Where it came from, for staff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// A picture that waits for staff, with its game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModImage {
    pub game_slug: String,
    pub game_name: String,
    pub image: ImageInfo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameDetail {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub year: Option<i32>,
    pub publisher: Option<String>,
    pub hidden: bool,
    pub versions: Vec<VersionInfo>,
    pub rating: RatingSummary,
    /// The platforms of its versions that have one.
    #[serde(default)]
    pub platforms: Vec<Platform>,
    #[serde(default)]
    pub box_shot: Option<ImageInfo>,
    #[serde(default)]
    pub screenshots: Vec<ImageInfo>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VersionInfo {
    pub id: i64,
    pub label: String,
    pub hidden: bool,
    /// None when nobody said.
    #[serde(default)]
    pub platform: Option<Platform>,
    pub files: Vec<FileInfo>,
    /// RetroAchievements-style archive hashes, as Rust-DOS computes them.
    pub ra_md5: Vec<String>,
    pub rating: RatingSummary,
    /// How Rust-DOS starts this version; None when nobody said.
    #[serde(default)]
    pub launch: Option<LaunchInfo>,
}

/// Whether a version's `[launch]` paths start it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LaunchKind {
    /// Rust-DOS's `[launch]`, with `game` and `installer`, starts it.
    Structured,
    /// It needs more than the two paths (a menu program on the CD, a batch
    /// file, a `SET`): `notes` says what, for a person to write the
    /// `[autoexec]` from.
    Custom,
}

impl LaunchKind {
    pub const ALL: [LaunchKind; 2] = [LaunchKind::Structured, LaunchKind::Custom];

    pub fn as_str(self) -> &'static str {
        match self {
            LaunchKind::Structured => "structured",
            LaunchKind::Custom => "custom",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "structured" => Some(LaunchKind::Structured),
            "custom" => Some(LaunchKind::Custom),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LaunchKind::Structured => "Rust-DOS's [launch] starts it",
            LaunchKind::Custom => "Needs its own [autoexec]",
        }
    }
}

/// The program a version starts with and the installer that puts it there,
/// as DOS paths for Rust-DOS's `[launch]` section. The almanac keeps only
/// these paths and the notes: Rust-DOS writes the commands itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchInfo {
    /// The game's program, such as `C:\PROGRA~1\MICROS~1\MONSTE~1\MONSTER.EXE`.
    #[serde(default)]
    pub game: Option<String>,
    /// The installer, such as `D:\SETUP.EXE`; None for a game that needs no
    /// install.
    #[serde(default)]
    pub installer: Option<String>,
    #[serde(default)]
    pub kind: Option<LaunchKind>,
    /// What a custom launch needs, or anything else worth knowing.
    #[serde(default)]
    pub notes: Option<String>,
}

/// Most characters a path in `LaunchInfo` may have.
pub const MAX_LAUNCH_PATH: usize = 260;
/// Most characters `LaunchInfo::notes` may have.
pub const MAX_LAUNCH_NOTES: usize = 2000;

/// `value` as a DOS path to a file, as Rust-DOS's `[launch]` takes it
/// (`dos_path` in its `src/launch.rs`): a drive, `:\`, then the path;
/// forward slashes read as backslashes; in upper case. No whitespace, as
/// `IF EXIST` takes the path as one word, none of the characters DOS names
/// can't hold, and no `\` at the end. Rust-DOS refuses all of these, so the
/// almanac never hands out a path it would refuse. Beyond what Rust-DOS
/// checks, the path is printable ASCII and at most 260 characters.
pub fn dos_path(value: &str) -> Result<String, String> {
    let shown = value.trim();
    let path = shown.trim_matches('"').replace('/', "\\").to_ascii_uppercase();
    // First, so that no answer quotes an overlong value back.
    if path.chars().count() > MAX_LAUNCH_PATH {
        return Err(format!("the path is longer than {MAX_LAUNCH_PATH} characters"));
    }
    let bytes = path.as_bytes();
    if bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || bytes[2] != b'\\'
    {
        return Err(format!(
            "'{shown}' isn't a full DOS path, such as C:\\GAME\\GAME.EXE"
        ));
    }
    if path.contains(char::is_whitespace) {
        return Err(format!(
            "'{shown}' has a space: write its folders' short names (PROGRA~1 for Program Files)"
        ));
    }
    if !path.chars().all(|c| c.is_ascii_graphic()) {
        return Err(format!(
            "'{shown}' has a character that isn't printable ASCII"
        ));
    }
    // The drive's colon is the only one a full path holds.
    if let Some(c) = path[2..].chars().find(|c| r#"*?"<>|,;=+[]:"#.contains(*c)) {
        return Err(format!("'{shown}' has a '{c}', which DOS names can't hold"));
    }
    if path.ends_with('\\') {
        return Err(format!("'{shown}' is a folder, not a program"));
    }
    Ok(path)
}

impl LaunchInfo {
    /// The launch as stored: paths checked with `dos_path`, empty fields
    /// None, and None for the whole when no field is set. A structured
    /// launch needs `game`; a custom one needs `notes`; with an installer,
    /// `game` needs its extension, as Rust-DOS tests for it before it runs
    /// the installer.
    pub fn checked(&self) -> Result<Option<LaunchInfo>, String> {
        let path = |field: &str, v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(|v| dos_path(v).map_err(|e| format!("launch {field}: {e}")))
                .transpose()
        };
        let game = path("game", &self.game)?;
        let installer = path("installer", &self.installer)?;
        let refused = |c: char| {
            (c.is_control() && !matches!(c, '\n' | '\r' | '\t')) || matches!(c, '\u{2028}' | '\u{2029}')
        };
        let notes = match self.notes.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            None => None,
            Some(n) if n.chars().count() > MAX_LAUNCH_NOTES => {
                return Err(format!(
                    "the launch notes are longer than {MAX_LAUNCH_NOTES} characters"
                ));
            }
            // U+2028 and U+2029 end a line in some readers, as a lone
            // `\r` does: `to_ini` has to see every line break to keep each
            // line of the notes behind its `#`.
            Some(n) if n.chars().any(refused) => {
                return Err("the launch notes contain control characters or line separators".into());
            }
            Some(n) => Some(n.replace("\r\n", "\n").replace('\r', "\n")),
        };
        let out = LaunchInfo { game, installer, kind: self.kind, notes };
        if out == LaunchInfo::default() {
            return Ok(None);
        }
        match out.kind {
            Some(LaunchKind::Structured) if out.game.is_none() => {
                return Err("a structured launch needs the game's program".into());
            }
            Some(LaunchKind::Custom) if out.notes.is_none() => {
                return Err("a custom launch needs notes on what it needs".into());
            }
            _ => {}
        }
        if let (Some(game), Some(_)) = (&out.game, &out.installer) {
            let name = game.rsplit('\\').next().unwrap_or("");
            if !name.contains('.') {
                return Err(format!(
                    "launch game: {game} needs its extension (.EXE), as Rust-DOS tests for it \
                     before it runs the installer"
                ));
            }
        }
        Ok(Some(out))
    }

    /// The `[launch]` section, or comment lines, a configuration fragment
    /// gets: a structured launch gives `[launch]` with `game=` and
    /// `installer=`; a custom one only its notes, as `#` lines, for a
    /// person to write the `[autoexec]` from. Notes come as `#` lines before
    /// a structured section too. Empty when there is nothing to write.
    pub fn to_ini(&self) -> String {
        let mut out = String::new();
        let notes = |out: &mut String| {
            // Every character that may end a line, so that no reader of the
            // fragment finds a line of the notes outside its comment.
            for line in self.notes.iter().flat_map(|n| n.split(['\n', '\r', '\u{2028}', '\u{2029}'])) {
                let line = line.trim_end();
                out.push_str(&if line.is_empty() { "#\n".into() } else { format!("# {line}\n") });
            }
        };
        match (self.kind, &self.game) {
            (Some(LaunchKind::Structured), Some(game)) => {
                notes(&mut out);
                out.push_str(&format!("[launch]\ngame={game}\n"));
                if let Some(installer) = &self.installer {
                    out.push_str(&format!("installer={installer}\n"));
                }
            }
            (Some(LaunchKind::Custom), _) if self.notes.is_some() => {
                out.push_str("# [launch]: this game needs its own [autoexec]:\n");
                notes(&mut out);
            }
            _ => {}
        }
        out
    }
}

/// For a field that is set, cleared with `null`, or left alone when it is
/// missing: `#[serde(default, deserialize_with = "set_or_clear")]` on an
/// `Option<Option<T>>`. Without it, serde reads `null` as missing.
fn set_or_clear<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileInfo {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crc32: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub md5: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub section: String,
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReportInfo {
    pub id: i64,
    pub game_id: i64,
    pub version_id: Option<i64>,
    pub version_label: Option<String>,
    pub rating: Rating,
    pub description: Option<String>,
    /// The player's own words about how it went.
    #[serde(default)]
    pub notes: Option<String>,
    pub rust_dos_version: Option<String>,
    pub settings: Vec<Setting>,
    pub hidden: bool,
    pub blessed: bool,
    /// Username of the staff member who wrote it; None for anonymous reports.
    pub author: Option<String>,
    /// The hashed source address. Only sent to staff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub created_at: i64,
    /// When it last changed: its sender's key replaced it, or staff edited it.
    #[serde(default)]
    pub updated_at: i64,
    /// The `[launch]` of the profile it was sent from. Only sent to staff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<LaunchInfo>,
    /// The Rust-DOS game fixes that applied in the run it reports, by
    /// name, sorted.
    #[serde(default)]
    pub game_fixes: Vec<String>,
    /// `settings` are those somebody chose; what it leaves out was at
    /// Rust-DOS's default. Without this, it leaves out what it doesn't
    /// know.
    #[serde(default, skip_serializing_if = "is_false")]
    pub chosen_only: bool,
    /// The player's own gamepad mapping (`gamepad::normalize`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gamepad: Vec<String>,
    /// The least speed the game was worth playing at, and the one it ran as
    /// it should at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_range: Option<SpeedRange>,
    /// How the player plays the game with a finger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touch: Option<Touch>,
}

/// What `POST /reports` answers: the report, and whether it replaced the
/// one its key sent before rather than adding one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReportSaved {
    #[serde(flatten)]
    pub report: ReportInfo,
    pub replaced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Drawn from reports for the requested version.
    Version,
    /// Drawn from reports for any version of the game.
    Game,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RecommendationSource {
    /// A staff member picked one report's settings.
    Blessed { report_id: i64, blessed_by: Option<String> },
    /// The most common value per setting across reports.
    Consensus { reports: u32 },
    /// Nobody has reported settings yet.
    None,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecommendedSetting {
    pub section: String,
    pub key: String,
    pub value: String,
    /// Reports that chose this value (consensus only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agree: Option<u32>,
    /// Reports that say something of this key: those that set it, and those
    /// that had it at the default (`chosen_only`) (consensus only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voters: Option<u32>,
    /// Not from reports: the version's platform calls for it (a Windows
    /// program needs `builtin_windows=true`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub implied: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recommendation {
    pub game: String,
    pub version_id: Option<i64>,
    pub scope: Scope,
    pub source: RecommendationSource,
    pub rating: RatingSummary,
    pub settings: Vec<RecommendedSetting>,
    /// The settings as a Rust-DOS config fragment, with `launch` as
    /// `LaunchInfo::to_ini` writes it.
    pub ini: String,
    /// What players and staff wrote about it: the blessed report's, or
    /// those of the reports the consensus came from, newest first.
    #[serde(default)]
    pub notes: Vec<ReportNote>,
    /// How Rust-DOS starts the game: the requested version's launch, or
    /// without a version, the one every visible version that has a launch
    /// agrees on. None when there is none, or the versions differ.
    #[serde(default)]
    pub launch: Option<LaunchInfo>,
    /// The version `launch` came from; None for the one the versions agree on.
    #[serde(default)]
    pub launch_version_id: Option<i64>,
    /// The game's gamepad mapping, the lines of a profile's `[gamepad]`
    /// section: one report's, for all versions. None without one.
    #[serde(default)]
    pub gamepad: Option<Vec<String>>,
    /// The speeds to run the game between, for a Rust-DOS that has
    /// `cycles=auto 10000-60000`. None without any, or where `settings`
    /// has another speed than `auto`. Older ones don't read it.
    #[serde(default)]
    pub speed_range: Option<SpeedRange>,
    /// How to play the game with a finger, for all versions, where the
    /// device has a touchscreen. None without one.
    #[serde(default)]
    pub touch: Option<Touch>,
    /// Defaults of the `[emulator]` settings `machine`, `cpu` and `memsize`
    /// that `settings` leaves out and a report had at the default, for the
    /// clients of `settings_schema::wants_hardware`.
    #[serde(skip)]
    pub hardware: Vec<(String, String)>,
}

/// One report's notes, as `Recommendation` carries them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReportNote {
    pub report_id: i64,
    pub version_id: Option<i64>,
    pub rating: Rating,
    /// The player's own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Staff's description of the experience.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub rust_dos_version: Option<String>,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewVersion {
    pub label: String,
    #[serde(default)]
    pub platform: Option<Platform>,
    #[serde(default)]
    pub files: Vec<FileInfo>,
    #[serde(default)]
    pub ra_md5: Option<String>,
    /// The adder's key (see `NewReport::key`), with which they may correct
    /// the version until staff edit it. In `NewGame`, the game's key is
    /// taken when this is missing.
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub launch: Option<LaunchInfo>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewGame {
    pub name: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub version: Option<NewVersion>,
    /// The adder's key (see `NewReport::key`): their reports may correct
    /// the year and publisher until staff edit the game.
    #[serde(default)]
    pub key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewReport {
    /// The game's slug.
    pub game: String,
    #[serde(default)]
    pub version_id: Option<i64>,
    pub rating: Rating,
    #[serde(default)]
    pub settings: SettingsMap,
    #[serde(default)]
    pub rust_dos_version: Option<String>,
    /// Staff only; ignored for anonymous submissions.
    #[serde(default)]
    pub description: Option<String>,
    /// The player's own words about how it went, shown with the report.
    #[serde(default)]
    pub notes: Option<String>,
    /// A secret of the sender's, such as a Rust-DOS game profile's UUID
    /// (see `valid_key`): a report with a key replaces the one sent with
    /// the same key on the same game before. Only its SHA-256 is stored.
    #[serde(default)]
    pub key: Option<String>,
    /// The game's year and publisher as the sender knows them: they fill
    /// in what the game lacks, and correct what the sender's key added.
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub publisher: Option<String>,
    /// The `[launch]` of the profile it is sent from (`kind` structured).
    /// It fills in the version's launch when that has none, and is kept
    /// with the report for staff to compare.
    #[serde(default)]
    pub launch: Option<LaunchInfo>,
    /// The names of the Rust-DOS game fixes that applied in the run it
    /// reports (`rust-dos/src/game_fixes.rs`), shown with it. Information
    /// only: a recommendation never sets them.
    #[serde(default)]
    pub game_fixes: Vec<String>,
    /// `settings` are those somebody chose, and every other setting was at
    /// Rust-DOS's default: the report votes for leaving those out.
    #[serde(default)]
    pub chosen_only: bool,
    /// The gamepad mapping the player made for the game: the lines of the
    /// profile's `[gamepad]` section (`gamepad::normalize`).
    #[serde(default)]
    pub gamepad: Vec<String>,
    /// The two speeds of the profile's `cycles=auto 10000-60000`, where the
    /// player played the game at both. `settings` says `cycles=auto` then,
    /// or nothing of it.
    #[serde(default)]
    pub speed_range: Option<SpeedRange>,
    /// How the player plays the game with a finger, if they chose that.
    #[serde(default)]
    pub touch: Option<Touch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GamePatch {
    pub name: Option<String>,
    pub year: Option<Option<i32>>,
    pub publisher: Option<Option<String>>,
    pub aliases: Option<Vec<String>>,
    /// Staff only.
    pub hidden: Option<bool>,
    /// Without a staff login: the key the game was added with.
    #[serde(default)]
    pub key: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VersionPatch {
    pub label: Option<String>,
    /// Staff only.
    pub hidden: Option<bool>,
    /// Some(None), `null` in JSON, clears it.
    #[serde(default, deserialize_with = "set_or_clear", skip_serializing_if = "Option::is_none")]
    pub platform: Option<Option<Platform>>,
    /// Replaces the version's files.
    pub files: Option<Vec<FileInfo>>,
    /// Replaces the version's archive hashes.
    pub ra_md5: Option<Vec<String>>,
    /// Without a staff login: the key the version was added with.
    #[serde(default)]
    pub key: Option<String>,
    /// Replaces the version's launch, every field of it; Some(None), `null`
    /// in JSON, clears it.
    #[serde(default, deserialize_with = "set_or_clear", skip_serializing_if = "Option::is_none")]
    pub launch: Option<Option<LaunchInfo>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReportPatch {
    pub rating: Option<Rating>,
    pub version_id: Option<Option<i64>>,
    pub description: Option<Option<String>>,
    pub notes: Option<Option<String>>,
    /// Replaces all settings.
    pub settings: Option<SettingsMap>,
    pub rust_dos_version: Option<Option<String>>,
    pub hidden: Option<bool>,
    /// Replaces the names of the game fixes that applied
    /// (`NewReport::game_fixes`); `[]` clears them.
    #[serde(default)]
    pub game_fixes: Option<Vec<String>>,
    /// Replaces the gamepad mapping; `[]` clears it.
    #[serde(default)]
    pub gamepad: Option<Vec<String>>,
    /// Replaces the speed range; `null` clears it.
    #[serde(default, deserialize_with = "given", skip_serializing_if = "Option::is_none")]
    pub speed_range: Option<Option<SpeedRange>>,
    /// Replaces how it is played with a finger; `null` clears it.
    #[serde(default, deserialize_with = "given", skip_serializing_if = "Option::is_none")]
    pub touch: Option<Option<Touch>>,
}

/// A field that is there, `null` too: a missing one is the default.
fn given<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(d).map(Some)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LookupRequest {
    #[serde(default)]
    pub ra_md5: Option<String>,
    #[serde(default)]
    pub files: Vec<FileInfo>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LookupMatch {
    pub game: String,
    pub name: String,
    pub version_id: i64,
    pub version_label: String,
    #[serde(default)]
    pub platform: Option<Platform>,
    pub score: u32,
    pub ra_match: bool,
    /// Files that matched by name and checksum.
    pub hash_matches: u32,
    /// Files that matched by name only (one side had no checksum).
    pub name_matches: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModLogEntry {
    pub id: i64,
    pub user: String,
    pub action: String,
    pub target_type: String,
    pub target_id: i64,
    pub detail: Option<String>,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModReport {
    pub report: ReportInfo,
    pub game_slug: String,
    pub game_name: String,
    /// The launch of the report's version, to compare with the report's.
    #[serde(default)]
    pub version_launch: Option<LaunchInfo>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchemaSetting {
    pub section: String,
    pub key: String,
    pub label: String,
    /// Where the report form shows it: machine, windows, sound or input.
    #[serde(default)]
    pub group: String,
    /// The accepted values, or None where any value in range is accepted (cycles).
    pub options: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchemaInfo {
    pub version: u32,
    pub settings: Vec<SchemaSetting>,
}

pub fn schema_info() -> SchemaInfo {
    SchemaInfo {
        version: crate::settings_schema::SCHEMA_VERSION,
        settings: crate::settings_schema::SETTINGS
            .iter()
            .map(|d| SchemaSetting {
                section: d.section.into(),
                key: d.key.into(),
                label: d.label.into(),
                group: d.group().into(),
                options: d.options(),
            })
            .collect(),
    }
}

/// Whether `key` can be a report's key: 16 to 64 letters, digits and
/// dashes, as a UUID is. Shorter ones would be guessed.
pub fn valid_key(key: &str) -> bool {
    (16..=64).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// What a pasted Rust-DOS game profile (`games/<id>.conf`) or
/// configuration file gives a form: `[game]`'s name, year, publisher,
/// notes and UUID, and the settings the almanac knows, normalised.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PastedConfig {
    pub name: Option<String>,
    pub year: Option<i32>,
    pub publisher: Option<String>,
    pub notes: Option<String>,
    /// `[game]`'s `uuid`, the report's key.
    pub key: Option<String>,
    /// (section, key, value), in the schema's order.
    pub settings: Vec<(String, String, String)>,
    /// `[gamepad]`'s lines (`gamepad::normalize`).
    pub gamepad: Vec<String>,
    /// The speeds of `cycles=auto 10000-60000`, where `settings` has `auto`.
    pub speed_range: Option<SpeedRange>,
    /// What `[touch]` says.
    pub touch: Option<Touch>,
    /// Settings of the machine's sections that the almanac doesn't take
    /// (host matters such as `scale`), as `section.key`.
    pub ignored: Vec<String>,
    /// Lines that couldn't be taken, and why.
    pub problems: Vec<String>,
    /// Settings whose value came under an old name, as `section.key`, so a
    /// later line under the current name replaces it.
    from_old: Vec<String>,
}

/// Read a Rust-DOS configuration text as `PastedConfig`. Section and key
/// names are case-insensitive, `#` and `;` start comments, and sections
/// the almanac doesn't take (`[drives]`, `[autoexec]`, ...) are skipped,
/// but for the `-pregap` option of a `[drives]` line (`drive_pregap`): a
/// drive's last line counts, as in Rust-DOS, and any drive's `-pregap
/// unreadable` gives `cd_pregap=unreadable`, over an `[emulator]` line
/// too, as Rust-DOS reports it. `renderer` and the old lines it replaced
/// are read as Rust-DOS reads them (`settings_schema::renderer_of`).
/// `key=default` says that nobody chose a value: it gives none, and takes
/// back the lines before it that set the same setting.
pub fn parse_config(text: &str) -> PastedConfig {
    use crate::settings_schema::{old_renderer_value, renderer_of, renderer_old_name};
    let mut out = PastedConfig::default();
    let mut section = String::new();
    // The last `renderer` line's value, the old lines' after it, and the
    // line that last set each card's.
    let mut renderer: Option<String> = None;
    let mut old_renderer: [Option<&str>; 2] = [None, None];
    let mut renderer_lines: [usize; 2] = [0, 0];
    // Each drive's `-pregap`, from its last line Rust-DOS takes: a later
    // line for the same drive replaces an earlier one there.
    let mut drives_pregap: Vec<(String, String)> = Vec::new();
    // Rust-DOS made the profile from a package or another configuration.
    let mut came_with_game = false;
    let mut touch = String::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        let opt = || (!value.is_empty()).then(|| value.to_string());
        if section == "game" {
            match key.as_str() {
                "name" => out.name = opt(),
                "publisher" => out.publisher = opt(),
                "notes" => out.notes = opt(),
                "uuid" if valid_key(value) => out.key = Some(value.to_string()),
                "uuid" => out.problems.push(format!("line {}: '{value}' isn't a UUID", n + 1)),
                "year" if value.is_empty() => {}
                "year" => match value.parse() {
                    Ok(y) => out.year = Some(y),
                    Err(_) => out.problems.push(format!("line {}: the year '{value}' isn't a number", n + 1)),
                },
                "source" | "checked" => came_with_game |= !value.is_empty(),
                _ => {}
            }
            continue;
        }
        if section == "gamepad" {
            // An input's last line counts, as in Rust-DOS.
            let same = |l: &String| l.split_once('=').is_some_and(|(k, _)| k == key);
            out.gamepad.retain(|l| !same(l));
            out.gamepad.push(format!("{key}={value}"));
            continue;
        }
        if section == "touch" {
            touch.push_str(&format!("{key}={value}\n"));
            continue;
        }
        if section == "drives" {
            // Rust-DOS reserves Z: and takes no line for it.
            let drive = key.trim_end_matches(':').trim().to_string();
            if drive == "z" {
                continue;
            }
            match drive_pregap(value) {
                Ok(pregap) => {
                    drives_pregap.retain(|(d, _)| *d != drive);
                    if let Some(v) = pregap {
                        drives_pregap.push((drive, v));
                    }
                }
                Err(Some(e)) => out.problems.push(format!("line {}: {e}", n + 1)),
                Err(None) => {}
            }
            continue;
        }
        if !crate::settings_schema::SECTIONS.contains(&section.as_str()) {
            continue;
        }
        if value.eq_ignore_ascii_case("default")
            && let Some(def) = crate::settings_schema::find(&section, &key)
        {
            if def.section == "emulator" && def.key == "renderer" {
                renderer = None;
                old_renderer = [None, None];
            }
            out.settings.retain(|(s, k, _)| !(s == def.section && k == def.key));
            out.from_old.retain(|id| *id != def.id());
            continue;
        }
        if let Some(which) = renderer_old_name(&section, &key) {
            match old_renderer_value(which, value) {
                Ok(v) => {
                    old_renderer[which] = Some(v);
                    renderer_lines[which] = n + 1;
                }
                Err(e) => out.problems.push(format!("line {}: {e}", n + 1)),
            }
            continue;
        }
        if section == "emulator" && key == "renderer" {
            match crate::settings_schema::find(&section, &key).map(|d| d.normalize(value)) {
                Some(Ok(v)) => {
                    renderer = Some(v);
                    old_renderer = [None, None];
                    renderer_lines = [n + 1, n + 1];
                }
                Some(Err(e)) => out.problems.push(format!("line {}: {e}", n + 1)),
                None => {}
            }
            continue;
        }
        let Some(def) = crate::settings_schema::find(&section, &key) else {
            out.ignored.push(format!("{section}.{key}"));
            continue;
        };
        // Under an old name, a value already given under the current one stays.
        let old = crate::settings_schema::is_old_name(&section, &key);
        if old && out.settings.iter().any(|(s, k, _)| s == def.section && k == def.key) && !out.from_old.contains(&def.id()) {
            continue;
        }
        let range = SpeedRange::of_cycles(value).filter(|_| def.key == "cycles");
        let value = if range.is_some() { "auto" } else { value };
        match range.transpose().and_then(|range| Ok((range, def.normalize(value)?))) {
            Ok((range, v)) => {
                if def.key == "cycles" {
                    out.speed_range = range;
                }
                if old {
                    out.from_old.push(def.id());
                } else {
                    out.from_old.retain(|id| *id != def.id());
                }
                out.settings.retain(|(s, k, _)| !(s == def.section && k == def.key));
                out.settings.push((def.section.to_string(), def.key.to_string(), v));
            }
            Err(e) => out.problems.push(format!("line {}: {e}", n + 1)),
        }
    }
    match renderer_of(renderer.as_deref(), old_renderer[0], old_renderer[1]) {
        Ok(Some(v)) => out.settings.push(("emulator".into(), "renderer".into(), v.into())),
        Ok(None) => {}
        Err(e) => {
            let (a, b) = (renderer_lines[0].min(renderer_lines[1]), renderer_lines[0].max(renderer_lines[1]));
            out.problems.push(format!("lines {a} and {b} {e}"));
        }
    }
    // As Rust-DOS reports it (`almanac::with_drives_pregap`): a drive's
    // `-pregap unreadable` makes it `unreadable`, over an `[emulator]` line
    // too, and otherwise the `[emulator]` line, or `zeros` from the drives.
    let has_key = out.settings.iter().any(|(s, k, _)| s == "emulator" && k == "cd_pregap");
    let pregap = if drives_pregap.iter().any(|(_, v)| v == "unreadable") {
        Some("unreadable")
    } else if has_key {
        None
    } else {
        drives_pregap.first().map(|_| "zeros")
    };
    if let Some(v) = pregap {
        out.settings.retain(|(s, k, _)| !(s == "emulator" && k == "cd_pregap"));
        out.settings.push(("emulator".into(), "cd_pregap".into(), v.into()));
    }
    out.settings.sort_by_key(|(s, k, _)| crate::settings_schema::order(s, k));
    // A `cycles=default` took the line back.
    if !out.settings.iter().any(|(_, k, v)| k == "cycles" && v == "auto") {
        out.speed_range = None;
    }
    // So may the mapping have, and then it isn't the player's to report:
    // Rust-DOS doesn't send it by itself either (`almanac::OwnPad`).
    if came_with_game && !out.gamepad.is_empty() {
        out.gamepad.clear();
        let why = "the gamepad mapping, as the profile came with its game (if you made the mapping, copy its lines into the report)";
        out.problems.push(why.into());
    }
    // Nor are a package's touch settings.
    out.touch = Touch::parse(&touch).checked();
    if came_with_game && out.touch.take().is_some() {
        let why = "the touch settings, as the profile came with its game (if they are yours, choose them in the report)";
        out.problems.push(why.into());
    }
    match crate::gamepad::normalize(&out.gamepad) {
        Ok(lines) => out.gamepad = lines,
        Err(e) => {
            out.gamepad.clear();
            out.problems.push(e);
        }
    }
    out
}

/// The `-pregap` option of a `[drives]` line's value (`D = "disc.cue" cdrom
/// -pregap unreadable`), as `cd_pregap` takes it, or None for a line
/// without it. Only the option is read: the paths stay with the player. A
/// quoted path is one word, so a path with ` -pregap ` in it isn't taken
/// for the option. Given twice, the last one counts, as in Rust-DOS's
/// `MOUNT`. An error is a line Rust-DOS doesn't mount, with the problem
/// to show when it is the option's.
fn drive_pregap(value: &str) -> Result<Option<String>, Option<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for c in value.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    // Rust-DOS doesn't mount a line with an unterminated quote.
    if quoted {
        return Err(None);
    }
    words.push(word);
    let Some(def) = crate::settings_schema::find("emulator", "cd_pregap") else { return Err(None) };
    let mut pregap = None;
    let mut words = words.iter();
    while let Some(w) = words.next() {
        if !w.eq_ignore_ascii_case("-pregap") {
            continue;
        }
        pregap = Some(match words.next().filter(|w| !w.is_empty()) {
            Some(v) => def.normalize(v).map_err(|_| Some(format!("-pregap takes zeros or unreadable, not '{v}'")))?,
            None => return Err(Some("-pregap needs zeros or unreadable".into())),
        });
    }
    Ok(pregap)
}

/// `games/<slug>`: lowercase ASCII words joined by dashes.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Text to search on: lowercase letters and digits, single spaces.
pub fn search_key(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Files typed one per line: `NAME [SIZE] [CRC32] [MD5] [SHA1]`. Hashes are
/// told apart by length (8, 32, 40 hex digits); `size=`, `crc32=`, `md5=`
/// and `sha1=` prefixes make a token explicit.
pub fn parse_file_lines(text: &str) -> Result<Vec<FileInfo>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        let Some(name) = words.next() else { continue };
        let mut f = FileInfo { name: name.to_string(), ..Default::default() };
        for w in words {
            let lower = w.to_ascii_lowercase();
            let (tag, v) = lower.split_once('=').map_or((None, lower.as_str()), |(t, v)| (Some(t), v));
            let hex = !v.is_empty() && v.bytes().all(|b| b.is_ascii_hexdigit());
            let decimal = !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
            let unclear = || format!("line {}: can't tell what '{w}' is", n + 1);
            match (tag, v.len()) {
                (Some("size"), _) | (None, _) if decimal && (tag.is_some() || v.len() != 8) => {
                    f.size = Some(v.parse().map_err(|_| unclear())?);
                }
                (Some("crc32"), 1..=8) | (None, 8) if hex => f.crc32 = Some(v.to_string()),
                (Some("md5") | None, 32) if hex => f.md5 = Some(v.to_string()),
                (Some("sha1") | None, 40) if hex => f.sha1 = Some(v.to_string()),
                _ => return Err(unclear()),
            }
        }
        out.push(f);
    }
    Ok(out)
}

pub fn file_lines(files: &[FileInfo]) -> String {
    files
        .iter()
        .map(|f| {
            let mut parts = vec![f.name.clone()];
            if let Some(s) = f.size {
                parts.push(format!("size={s}"));
            }
            parts.extend([&f.crc32, &f.md5, &f.sha1].into_iter().flatten().cloned());
            parts.join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// "2026-10-25" for a Unix timestamp, without a date library.
pub fn format_date(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_majority_and_ties() {
        use Rating::*;
        assert_eq!(RatingSummary::from_ratings([Green, Green, Red]).overall, Some(Green));
        assert_eq!(RatingSummary::from_ratings([Green, Yellow]).overall, Some(Yellow));
        assert_eq!(RatingSummary::from_ratings([Green, Red]).overall, Some(Red));
        assert_eq!(RatingSummary::from_ratings([]).overall, None);
    }

    #[test]
    fn slugs_and_dates() {
        assert_eq!(slugify("Commander Keen 4: Secret of the Oracle"), "commander-keen-4-secret-of-the-oracle");
        assert_eq!(slugify("  DOOM II "), "doom-ii");
        assert_eq!(search_key("Duke Nukem 3D (Atomic)"), "duke nukem 3d atomic");
        assert_eq!(format_date(0), "1970-01-01");
        assert_eq!(format_date(1_792_886_400), "2026-10-25");
    }

    #[test]
    fn file_lines_round_trip() {
        let text = "KEEN4E.EXE 263046 1a2b3c4d\nDATA.DAT size=12345678 d41d8cd98f00b204e9800998ecf8427e\n\n";
        let files = parse_file_lines(text).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].size, Some(263046));
        assert_eq!(files[0].crc32.as_deref(), Some("1a2b3c4d"));
        assert_eq!(files[1].size, Some(12_345_678));
        assert_eq!(files[1].md5.as_deref(), Some("d41d8cd98f00b204e9800998ecf8427e"));
        assert_eq!(parse_file_lines(&file_lines(&files)).unwrap(), files);
        assert!(parse_file_lines("A.EXE xyz").is_err());
    }

    #[test]
    fn a_pasted_profile_gives_its_game_and_the_settings_the_almanac_takes() {
        let text = "\
[game]
name=Commander Keen 4
Year = 1991
publisher=Apogee
notes=Smooth with the Gravis
uuid=0f8fad5b-d9cb-469f-a165-70867728950e
overlay=true

[emulator]
; a comment
CPU=586
memsize=16MB
scale=3
cycles=auto 20000

[Sound]
sbbase=0x220
sbtype=sb99

[drives]
c=/home/someone/keen

[autoexec]
KEEN4E
";
        let p = parse_config(text);
        assert_eq!(p.name.as_deref(), Some("Commander Keen 4"));
        assert_eq!(p.year, Some(1991));
        assert_eq!(p.publisher.as_deref(), Some("Apogee"));
        assert_eq!(p.notes.as_deref(), Some("Smooth with the Gravis"));
        assert_eq!(p.key.as_deref(), Some("0f8fad5b-d9cb-469f-a165-70867728950e"));
        let settings: Vec<String> = p.settings.iter().map(|(s, k, v)| format!("{s}.{k}={v}")).collect();
        assert_eq!(settings, ["emulator.cpu=pentium", "emulator.cycles=auto 20000", "emulator.memsize=16", "sound.sbbase=220"]);
        assert_eq!(p.ignored, ["emulator.scale"]);
        assert_eq!(p.problems.len(), 1, "{:?}", p.problems);
        assert!(p.problems[0].contains("sb99"));
    }

    #[test]
    fn a_pasted_drive_s_pregap_option_is_taken_as_cd_pregap() {
        let settings = |text: &str| parse_config(text).settings.into_iter().map(|(s, k, v)| format!("{s}.{k}={v}")).collect::<Vec<_>>();
        assert_eq!(settings("[drives]\nD=\"~/games/disc 1.cue\" cdrom -pregap unreadable\n"), ["emulator.cd_pregap=unreadable"]);
        assert_eq!(settings("[drives]\nd = disc.cue -PREGAP Zeros\n"), ["emulator.cd_pregap=zeros"]);
        // Any drive that can't read its pregap wins over one that can.
        assert_eq!(settings("[drives]\nd=a.cue -pregap unreadable\ne=b.cue -pregap zeros\n"), ["emulator.cd_pregap=unreadable"]);
        // As Rust-DOS reports it, a drive's -pregap unreadable wins over an
        // [emulator] line, which wins over a drive's -pregap zeros.
        assert_eq!(settings("[drives]\nd=a.cue -pregap unreadable\n[emulator]\ncd_pregap=zeros\n"), ["emulator.cd_pregap=unreadable"]);
        assert_eq!(settings("[emulator]\ncd_pregap=unreadable\n[drives]\nd=a.cue -pregap zeros\n"), ["emulator.cd_pregap=unreadable"]);
        assert_eq!(settings("[emulator]\ncd_pregap=zeros\n[drives]\nd=a.cue\n"), ["emulator.cd_pregap=zeros"]);
        // No option, or one inside a quoted path, gives nothing.
        assert!(settings("[drives]\nc=/home/someone/keen\nd=\"/x -pregap unreadable/a.cue\" cdrom\n").is_empty());
        // As in Rust-DOS, a drive's last line and a line's last option
        // count, and it mounts no Z: and no line with an open quote.
        assert!(settings("[drives]\nd=a.cue -pregap unreadable\nD:=b.cue\n").is_empty());
        assert_eq!(settings("[drives]\nd=a.cue -pregap unreadable -pregap zeros\n"), ["emulator.cd_pregap=zeros"]);
        assert!(settings("[drives]\nz=a.cue -pregap unreadable\nd=\"a.cue -pregap unreadable\n").is_empty());
        assert_eq!(settings("[drives]\nd=a.cue -pregap unreadable\nd=\"b.cue\n"), ["emulator.cd_pregap=unreadable"]);
        let p = parse_config("[drives]\nd=a.cue -pregap maybe\ne=b.cue -pregap\n");
        assert!(p.settings.is_empty());
        assert_eq!(p.problems.len(), 2, "{:?}", p.problems);
        assert!(p.problems[0].starts_with("line 2:") && p.problems[0].contains("maybe"), "{:?}", p.problems);
        assert!(p.problems.iter().all(|e| !e.contains("a.cue")), "{:?}", p.problems);
    }

    #[test]
    fn a_pasted_voodoo_fps_cap_is_taken_as_fps_cap() {
        let settings = |text: &str| parse_config(text).settings.into_iter().map(|(s, k, v)| format!("{s}.{k}={v}")).collect::<Vec<_>>();
        assert_eq!(settings("[emulator]\nvoodoo_fps_cap=60\n"), ["emulator.fps_cap=60"]);
        assert_eq!(settings("[emulator]\nfps_cap=off\nvoodoo_fps_cap=60\n"), ["emulator.fps_cap=off"]);
        assert_eq!(settings("[emulator]\nvoodoo_fps_cap=60\nfps_cap=off\n"), ["emulator.fps_cap=off"]);
        assert_eq!(settings("[emulator]\nvoodoo_fps_cap=30\nvoodoo_fps_cap=60\n"), ["emulator.fps_cap=60"]);
        let p = parse_config("[emulator]\nfps_cap=300\n");
        assert!(p.settings.is_empty());
        assert_eq!(p.problems.len(), 1);
    }

    /// Rust-DOS writes `default` for each setting that nobody chose.
    #[test]
    fn a_pasted_default_gives_no_value() {
        let settings = |text: &str| {
            let p = parse_config(text);
            assert!(p.problems.is_empty(), "{text}: {:?}", p.problems);
            p.settings.into_iter().map(|(s, k, v)| format!("{s}.{k}={v}")).collect::<Vec<_>>()
        };
        let whole: String = crate::settings_schema::SETTINGS.iter().map(|d| format!("[{}]\n{}=default\n", d.section, d.key)).collect();
        assert!(settings(&whole).is_empty());
        // It takes back a line above it, under an old name too, and a line
        // below it counts.
        assert!(settings("[emulator]\ncpu=386\ncpu=Default\nwin32=true\nbuiltin_windows=default\n").is_empty());
        assert_eq!(settings("[emulator]\ncpu=default\ncpu=386\nfps_cap=default\nvoodoo_fps_cap=60\n"), ["emulator.cpu=386", "emulator.fps_cap=60"]);
        assert!(settings("[emulator]\nrenderer=opengl\ntoadforce_renderer=software\nrenderer=default\n").is_empty());
        assert_eq!(settings("[emulator]\nrenderer=default\nvoodoo_renderer=opengl\n"), ["emulator.renderer=opengl"]);
    }

    /// `renderer` (rust-dos#2081), and the `voodoo_renderer` and
    /// `toadforce_renderer` it replaced, read as Rust-DOS reads one file.
    #[test]
    fn a_pasted_renderer_old_or_new_is_taken_as_rust_dos_reads_it() {
        let renderer = |lines: &str| {
            let p = parse_config(&format!("[emulator]\nmachine=svga_toadforce\n{lines}voodoo=true\n"));
            assert!(p.ignored.is_empty(), "{lines}: {:?}", p.ignored);
            let value = p.settings.iter().find(|(s, k, _)| s == "emulator" && k == "renderer").map(|(_, _, v)| v.clone());
            (value, p.problems)
        };
        let ok = |lines: &str, want: &str| assert_eq!(renderer(lines), (Some(want.to_string()), vec![]), "{lines}");
        ok("renderer=OpenGL\n", "opengl");
        ok("renderer=auto\n", "auto");
        // One old line gives its value.
        ok("voodoo_renderer=software\n", "software");
        ok("voodoo_renderer=opengl\n", "opengl");
        ok("toadforce_renderer=auto\n", "auto");
        ok("toadforce_renderer=opengl\n", "opengl");
        // Both, as an earlier settings window wrote them.
        ok("voodoo_renderer=software\ntoadforce_renderer=software\n", "software");
        ok("voodoo_renderer=software\ntoadforce_renderer=auto\n", "auto");
        ok("voodoo_renderer=software\ntoadforce_renderer=opengl\n", "auto");
        ok("voodoo_renderer=opengl\ntoadforce_renderer=auto\n", "opengl");
        ok("voodoo_renderer=opengl\ntoadforce_renderer=opengl\n", "opengl");
        // A renderer line takes back the old lines before it; old lines after it go over it for their card.
        ok("voodoo_renderer=opengl\ntoadforce_renderer=software\nrenderer=software\n", "software");
        ok("renderer=opengl\nvoodoo_renderer=software\n", "auto");
        ok("renderer=opengl\ntoadforce_renderer=auto\n", "opengl");
        ok("renderer=auto\nvoodoo_renderer=opengl\n", "opengl");
        // Two renderers, which Rust-DOS refuses.
        for lines in [
            "voodoo_renderer=opengl\ntoadforce_renderer=software\n",
            "toadforce_renderer=software\nvoodoo_renderer=opengl\n",
            "renderer=opengl\ntoadforce_renderer=software\n",
            "renderer=software\nvoodoo_renderer=opengl\n",
        ] {
            let (value, problems) = renderer(lines);
            assert_eq!(value, None, "{lines}");
            assert_eq!(problems.len(), 1, "{lines}");
            assert!(problems[0].starts_with("lines 3 and 4 ask for two renderers"), "{}", problems[0]);
        }
        // Values the old settings didn't take.
        let (value, problems) = renderer("voodoo_renderer=auto\n");
        assert_eq!((value, problems.len()), (None, 1));
        let (value, problems) = renderer("renderer=vulkan\nvoodoo_renderer=opengl\n");
        assert_eq!((value.as_deref(), problems.len()), (Some("opengl"), 1));
    }

    #[test]
    fn launch_paths_are_dos_paths_as_rust_dos_takes_them() {
        assert_eq!(
            dos_path(r"c:\Progra~1\Micros~1\Monste~1\Monster.exe").as_deref(),
            Ok(r"C:\PROGRA~1\MICROS~1\MONSTE~1\MONSTER.EXE")
        );
        assert_eq!(dos_path(" d:/setup/install.exe ").as_deref(), Ok(r"D:\SETUP\INSTALL.EXE"));
        assert_eq!(dos_path(r#""C:\100%\GAME.EXE""#).as_deref(), Ok(r"C:\100%\GAME.EXE"));
        for (value, part) in [
            ("GAME.EXE", "full DOS path"),
            (r"C:GAME.EXE", "full DOS path"),
            (r"1:\GAME.EXE", "full DOS path"),
            (r"C:\Program Files\Game\GAME.EXE", "space"),
            ("C:\\GAME\\\tGAME.EXE", "space"),
            (r"C:\GAME\", "folder"),
            (r"C:\GAME>NUL\GAME.EXE", "can't hold"),
            (r"C:\GAME\A;B.EXE", "can't hold"),
            (r"C:\GAME\A:B.EXE", "can't hold"),
            (r"C:\SPIEL\ÜBER.EXE", "ASCII"),
        ] {
            let e = dos_path(value).unwrap_err();
            assert!(e.contains(part), "{value}: {e}");
        }
        let long = format!(r"C:\{}.EXE", "A".repeat(MAX_LAUNCH_PATH));
        assert!(dos_path(&long).unwrap_err().contains("longer"));
    }

    #[test]
    fn a_launch_is_checked_and_written_as_a_section() {
        let launch = |game: &str, installer: &str, kind: Option<LaunchKind>, notes: &str| {
            let opt = |s: &str| (!s.is_empty()).then(|| s.to_string());
            LaunchInfo { game: opt(game), installer: opt(installer), kind, notes: opt(notes) }
        };
        use LaunchKind::*;
        let l = launch(r"c:/games/doom/doom.exe", r"d:\install.exe", Some(Structured), "")
            .checked()
            .unwrap()
            .unwrap();
        assert_eq!(l.game.as_deref(), Some(r"C:\GAMES\DOOM\DOOM.EXE"));
        assert_eq!(l.to_ini(), "[launch]\ngame=C:\\GAMES\\DOOM\\DOOM.EXE\ninstaller=D:\\INSTALL.EXE\n");
        assert_eq!(launch(" ", "", None, " ").checked(), Ok(None));
        assert!(launch("", r"D:\SETUP.EXE", Some(Structured), "").checked().is_err());
        assert!(launch("", "", Some(Custom), "").checked().is_err());
        let e = launch(r"C:\GAME\GAME", r"D:\SETUP.EXE", None, "").checked().unwrap_err();
        assert!(e.contains("extension"), "{e}");
        assert!(launch(r"C:\GAME\GAME", "", Some(Structured), "").checked().unwrap().is_some());

        let custom = launch("", "", Some(Custom), "Start it from the CD's menu:\r\n\r\nD:\\AUTOPLAY.EXE");
        let custom = custom.checked().unwrap().unwrap();
        assert_eq!(
            custom.to_ini(),
            "# [launch]: this game needs its own [autoexec]:\n# Start it from the CD's menu:\n#\n# D:\\AUTOPLAY.EXE\n"
        );
        // A lone `\r` ends a line for some readers: it can't carry a line of
        // the notes out of its comment.
        let custom = launch("", "", Some(Custom), "a\r[autoexec]\rC:\\X.EXE").checked().unwrap().unwrap();
        assert_eq!(custom.notes.as_deref(), Some("a\n[autoexec]\nC:\\X.EXE"));
        assert!(custom.to_ini().lines().all(|l| l.starts_with('#')), "{}", custom.to_ini());
        assert!(launch("", "", Some(Custom), "a\u{2028}b").checked().is_err());
        // Nobody said whether the paths are enough: no section.
        assert_eq!(launch(r"C:\A.EXE", "", None, "").to_ini(), "");
    }

    #[test]
    fn a_version_patch_tells_null_from_missing() {
        let p: VersionPatch = serde_json::from_str(r#"{"launch": null, "platform": null}"#).unwrap();
        assert_eq!((p.launch, p.platform), (Some(None), Some(None)));
        let p: VersionPatch = serde_json::from_str(r#"{"label": "CD"}"#).unwrap();
        assert_eq!((p.launch, p.platform), (None, None));
        let p: VersionPatch = serde_json::from_str(r#"{"launch": {"game": "C:\\A.EXE"}, "platform": "dos"}"#).unwrap();
        assert_eq!(p.platform, Some(Some(Platform::Dos)));
        assert_eq!(p.launch.unwrap().unwrap().game.as_deref(), Some(r"C:\A.EXE"));
    }

    #[test]
    fn a_pasted_profile_gives_its_gamepad_mapping() {
        let p = parse_config("[game]\nname=Doom\n[GamePad]\n; mine\nX=ctrl\nstart = esc Menu\nx=space Use\n");
        assert_eq!((p.gamepad, p.problems.len()), (vec!["x=space Use".to_string(), "start=escape Menu".to_string()], 0));
        // Taken whole or not at all, and the rest of the profile is.
        let p = parse_config("[gamepad]\nx=space\ny=nosuchkey\n[emulator]\ncpu=486\n");
        assert_eq!((p.gamepad.len(), p.problems.len(), p.settings.len()), (0, 1, 1));
        // One that came with a game or in a package isn't the player's.
        for mark in ["source=brought", "checked=true"] {
            let p = parse_config(&format!("[gamepad]\nx=space\n[game]\n{mark}\n[emulator]\ncpu=486\n"));
            assert_eq!((p.gamepad.len(), p.problems.len(), p.settings.len()), (0, 1, 1), "{mark}");
        }
        assert!(parse_config("[game]\nsource=brought\n").problems.is_empty(), "nothing is left out");
    }

    #[test]
    fn a_pasted_profile_gives_its_touch_settings() {
        let of = |text: &str| parse_config(text).touch;
        let both = Some(Touch::new("on", "right"));
        assert_eq!(of("[touch]\ndirect_touch=on\ntouch_hold=right\ntouch_new=2\n"), both);
        // An input's last line counts, and an unknown value none.
        assert_eq!(of("[touch]\ndirect_touch=off\ndirect_touch=on\ntouch_hold=right\n"), both);
        assert_eq!(of("[touch]\ndirect_touch=maybe\n"), None);
        let p = parse_config("[game]\nsource=brought\n[touch]\ndirect_touch=on\n");
        assert_eq!((p.touch, p.problems.len()), (None, 1), "left out, and said so");
    }

    #[test]
    fn a_pasted_profile_gives_its_speed_range() {
        let of = |cycles: &str| {
            let p = parse_config(&format!("[emulator]\n{cycles}\n"));
            let set = p.settings.first().map(|(_, _, v)| v.clone());
            (p.speed_range.map(|r| r.to_string()), set, p.problems.len())
        };
        let auto = Some("auto".to_string());
        assert_eq!(of("cycles=auto 10000-60000"), (Some("10000-60000".to_string()), auto.clone(), 0));
        assert_eq!(of("cycles=auto 10000-60000\ncycles=auto"), (None, auto, 0));
        assert_eq!(of("cycles=auto 10000-60000\ncycles=8000"), (None, Some("8000".to_string()), 0));
        assert_eq!(of("cycles=auto 10000-60000\ncycles=default"), (None, None, 0));
        assert_eq!(of("cycles=auto 60000-10000"), (None, None, 1));
    }

    #[test]
    fn keys_are_long_and_plain() {
        assert!(valid_key("0f8fad5b-d9cb-469f-a165-70867728950e"));
        assert!(!valid_key("short"));
        assert!(!valid_key("0f8fad5b d9cb 469f a165 70867728950e"));
        let p = parse_config("[game]\nuuid=abc\n");
        assert_eq!(p.key, None);
        assert_eq!(p.problems.len(), 1);
    }
}

//! The two speeds a game is played at: the least at which it is worth
//! playing, and the one at which it runs as it should. Rust-DOS runs the
//! game at the second, or at the most a computer holds under it
//! (`cycles=auto 10000-60000`).
//!
//! They have a field of their own beside the settings. A Rust-DOS before
//! ranges can't read one in `cycles`, and an almanac before them refuses it.

use crate::settings_schema::{MAX_CYCLES, MIN_CYCLES};
use serde::{Deserialize, Serialize};

/// Below this many reports with a range for a version, those for every
/// version count.
pub const MIN_VERSION_RANGES: usize = 3;

/// In instructions per millisecond, as `cycles` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedRange {
    pub minimum: u32,
    pub ideal: u32,
}

impl SpeedRange {
    /// The range, or why Rust-DOS wouldn't take it.
    pub fn checked(self) -> Result<Self, String> {
        let speeds = MIN_CYCLES..=MAX_CYCLES;
        if !speeds.contains(&self.minimum) || !speeds.contains(&self.ideal) {
            return Err(format!("a speed range's two speeds are from {MIN_CYCLES} to {MAX_CYCLES}"));
        }
        if self.minimum > self.ideal {
            return Err("a speed range's minimum is no more than its ideal".into());
        }
        Ok(self)
    }

    /// `10000-60000`, as `Display` writes it; None for an empty text.
    pub fn parse(text: &str) -> Result<Option<Self>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let bad = || format!("a speed range looks like 10000-60000, not '{text}'");
        let (minimum, ideal) = text.split_once('-').ok_or_else(bad)?;
        let speed = |s: &str| s.trim().parse::<u32>().map_err(|_| bad());
        Self { minimum: speed(minimum)?, ideal: speed(ideal)? }.checked().map(Some)
    }

    /// The range of a configuration's `cycles=auto 10000-60000`; None for any
    /// other value of `cycles`.
    pub fn of_cycles(value: &str) -> Option<Result<Self, String>> {
        let value = value.trim().to_ascii_lowercase();
        let range = value.strip_prefix("auto ").filter(|r| r.contains('-'))?;
        Self::parse(range).transpose()
    }

    /// One range from those of several reports: the median minimum and the
    /// median ideal, the lower of the middle two where their count is even.
    /// So each is a speed that somebody played at, an odd report moves
    /// neither, and the minimum stays under the ideal, as it is in each.
    pub fn median(ranges: &[Self]) -> Option<Self> {
        let middle = |of: fn(&Self) -> u32| {
            let mut speeds: Vec<u32> = ranges.iter().map(of).collect();
            speeds.sort_unstable();
            speeds.get(speeds.len().checked_sub(1)? / 2).copied()
        };
        Some(Self { minimum: middle(|r| r.minimum)?, ideal: middle(|r| r.ideal)? })
    }
}

impl std::fmt::Display for SpeedRange {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}-{}", self.minimum, self.ideal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(minimum: u32, ideal: u32) -> SpeedRange {
        SpeedRange { minimum, ideal }
    }

    #[test]
    fn a_range_is_two_speeds_of_rust_dos_in_order() {
        assert_eq!(SpeedRange::parse(" 10000 - 60000 "), Ok(Some(range(10_000, 60_000))));
        assert_eq!(SpeedRange::parse(" "), Ok(None));
        for bad in ["60000-10000", "99-60000", "10000-2000001", "10000", "-", "a-b", "1e4-6e4", "-5-10000"] {
            assert!(SpeedRange::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(SpeedRange::of_cycles("AUTO 500-900"), Some(Ok(range(500, 900))));
        assert!(SpeedRange::of_cycles("auto 900-500").is_some_and(|r| r.is_err()));
        assert!(["auto", "auto 500", "max", "500"].iter().all(|v| SpeedRange::of_cycles(v).is_none()));
    }

    #[test]
    fn several_ranges_give_their_medians() {
        assert_eq!(SpeedRange::median(&[]), None);
        let (a, b, odd) = (range(10_000, 60_000), range(20_000, 40_000), range(100, 2_000_000));
        assert_eq!(SpeedRange::median(&[a]), Some(a));
        assert_eq!(SpeedRange::median(&[a, b]), Some(range(10_000, 40_000)));
        assert_eq!(SpeedRange::median(&[a, b, odd]), Some(range(10_000, 60_000)));
        // The medians of ranges that don't overlap are a range too.
        let apart = [range(100, 200), range(5000, 5000), range(300, 90_000), range(7000, 8000)];
        assert!(SpeedRange::median(&apart).unwrap().checked().is_ok());
    }
}

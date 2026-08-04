//! Cross-repo state: where it lives, and how we talk about time.
//!
//! Per-repo data stays in `<repo>/.pudding/`. Anything that spans repos — the
//! registry of known repositories, live session locks — needs a single
//! machine-wide location, which is platform-specific.

use anyhow::{Context, Result};
use std::path::PathBuf;

/// Machine-wide state directory, created on first use.
///
/// `state_dir()` only exists on Linux (`$XDG_STATE_HOME`), so everywhere else we
/// fall back to the local data directory. Both are the right answer for data
/// that should survive a reboot but is not worth backing up.
pub fn state_dir() -> Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("ltd", "nunya", "pudding")
        .context("could not determine a state directory for this platform")?;
    let dir = dirs
        .state_dir()
        .unwrap_or_else(|| dirs.data_local_dir())
        .to_path_buf();
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

pub fn sessions_dir() -> Result<PathBuf> {
    let dir = state_dir()?.join("sessions");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// UTC timestamp as RFC 3339, from Unix seconds.
///
/// Hand-rolled rather than pulling in a date library: the payload needs exactly
/// one format, and a 44 MB binary does not need another dependency — nor another
/// crate's MSRV floor, which has already bitten this project twice.
pub fn iso8601(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let (h, m, s) = (secs_of_day / 3600, (secs_of_day % 3600) / 60, secs_of_day % 60);
    let (y, mo, d) = civil_from_days(days);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// Howard Hinnant's `civil_from_days` — days since the Unix epoch to Y/M/D.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_instants() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(1_000_000_000), "2001-09-09T01:46:40Z");
        // A leap day, to exercise the calendar arithmetic.
        assert_eq!(iso8601(1_709_164_800), "2024-02-29T00:00:00Z");
        // Year boundaries, both sides.
        assert_eq!(iso8601(1_735_689_599), "2024-12-31T23:59:59Z");
        assert_eq!(iso8601(1_735_689_600), "2025-01-01T00:00:00Z");
        assert_eq!(iso8601(1_785_800_042), "2026-08-03T23:34:02Z");
    }

    #[test]
    fn state_dir_is_creatable_and_absolute() -> Result<()> {
        let d = state_dir()?;
        assert!(d.is_absolute(), "{d:?}");
        assert!(d.exists());
        Ok(())
    }
}

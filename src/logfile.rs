//! A log on disk for bug reports: `%APPDATA%\DeskBridge\logs\deskbridge.log`,
//! rotated at 1 MB, keeping three old files.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 1024 * 1024;
const KEEP: usize = 3;

static LOG: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);

pub fn dir() -> PathBuf {
    crate::identity::data_dir().join("logs")
}

fn path() -> PathBuf {
    dir().join("deskbridge.log")
}

/// Opens the log and records crashes in it. Safe to call more than once.
pub fn init() {
    let _ = fs::create_dir_all(dir());
    if let Ok(mut slot) = LOG.lock() {
        if slot.is_none() {
            if let Ok(f) = OpenOptions::new().create(true).append(true).open(path()) {
                *slot = Some((path(), f));
            }
        }
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write(&format!("CRASH: {info}"));
        previous(info);
    }));
    write(&format!(
        "DeskBridge {} started ({} {})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
}

/// Appends one line with a UTC timestamp. Never fails loudly.
pub fn write(line: &str) {
    let Ok(mut slot) = LOG.lock() else { return };
    let Some((p, f)) = slot.as_mut() else { return };
    let _ = writeln!(f, "{} {line}", timestamp(SystemTime::now()));
    if f.metadata().map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        rotate(p);
        if let Ok(nf) = OpenOptions::new().create(true).append(true).open(&*p) {
            *f = nf;
        }
    }
}

fn rotate(p: &PathBuf) {
    for i in (1..KEEP).rev() {
        let _ = fs::rename(
            p.with_extension(format!("{i}.log")),
            p.with_extension(format!("{}.log", i + 1)),
        );
    }
    let _ = fs::rename(p, p.with_extension("1.log"));
}

/// `2026-11-28 13:45:07Z`, computed without a date library.
pub fn timestamp(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Opens the log folder in Explorer.
pub fn open_folder() {
    let _ = fs::create_dir_all(dir());
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(dir()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn timestamps_are_utc_dates() {
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01 00:00:00Z");
        let t = UNIX_EPOCH + Duration::from_secs(1_795_872_307);
        assert_eq!(timestamp(t), "2026-11-28 13:25:07Z");
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400); // 2000-02-29
        assert_eq!(timestamp(leap), "2000-02-29 00:00:00Z");
    }
}

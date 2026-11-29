//! Time spent on each machine, per day. The PC records every switch; the
//! time is split at local midnight and kept for 30 days in `stats.json`.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

/// Days kept.
const KEEP_DAYS: i64 = 30;

/// Machine key for this PC.
pub const HERE: &str = "";

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Stats {
    /// "YYYY-MM-DD" -> machine fingerprint ("" = this PC) -> seconds.
    pub days: BTreeMap<String, BTreeMap<String, u64>>,
    /// The machine with the keyboard and since when (Unix seconds).
    #[serde(skip)]
    current: Option<(String, i64)>,
}

fn day_key(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

impl Stats {
    pub fn load(path: &Path) -> Stats {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec(self)?)?;
        Ok(())
    }

    /// The keyboard moved to `key` at `now`.
    pub fn switched(&mut self, key: &str, now: DateTime<Local>) {
        self.flush(now);
        self.current = Some((key.to_string(), now.timestamp()));
    }

    /// Counts the time up to `now` (call regularly and before saving).
    pub fn flush(&mut self, now: DateTime<Local>) {
        let Some((key, since)) = self.current.clone() else {
            return;
        };
        let Some(start) = Local.timestamp_opt(since, 0).single() else {
            return;
        };
        self.add(&key, start, now);
        self.current = Some((key, now.timestamp()));
        self.prune(now.date_naive());
    }

    /// Adds `from..to`, split at local midnights.
    fn add(&mut self, key: &str, mut from: DateTime<Local>, to: DateTime<Local>) {
        while from < to {
            let next_midnight = (from.date_naive() + Duration::days(1))
                .and_hms_opt(0, 0, 0)
                .and_then(|n| Local.from_local_datetime(&n).earliest())
                .unwrap_or(to);
            let end = next_midnight.min(to);
            let secs = (end - from).num_seconds().max(0) as u64;
            if secs > 0 {
                *self
                    .days
                    .entry(day_key(from.date_naive()))
                    .or_default()
                    .entry(key.to_string())
                    .or_default() += secs;
            }
            if end <= from {
                break;
            }
            from = end;
        }
    }

    fn prune(&mut self, today: NaiveDate) {
        let oldest = day_key(today - Duration::days(KEEP_DAYS - 1));
        self.days.retain(|d, _| *d >= oldest);
    }

    /// A copy that includes the time since the last switch, for showing.
    pub fn view(&self, now: DateTime<Local>) -> Stats {
        let mut c = self.clone();
        c.flush(now);
        c
    }

    /// Seconds per machine on one day.
    pub fn day(&self, date: NaiveDate) -> BTreeMap<String, u64> {
        self.days.get(&day_key(date)).cloned().unwrap_or_default()
    }

    /// Seconds per machine over the last `n` days, today included.
    pub fn last_days(&self, today: NaiveDate, n: i64) -> BTreeMap<String, u64> {
        let mut out = BTreeMap::new();
        for i in 0..n {
            for (k, v) in self.day(today - Duration::days(i)) {
                *out.entry(k).or_default() += v;
            }
        }
        out
    }
}

/// "6h 40m", "12m", "40s".
pub fn human(secs: u64) -> String {
    let (h, m) = (secs / 3600, secs % 3600 / 60);
    match (h, m) {
        (0, 0) => format!("{secs}s"),
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m:02}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(d: u32, h: u32, m: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 11, d, h, m, 0)
            .earliest()
            .unwrap()
    }

    fn date(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
    }

    #[test]
    fn time_is_counted_per_machine() {
        let mut s = Stats::default();
        s.switched(HERE, at(20, 9, 0));
        s.switched("LAPTOP", at(20, 9, 30));
        s.switched(HERE, at(20, 12, 0));
        s.flush(at(20, 12, 10));
        let d = s.day(date(20));
        assert_eq!(d[HERE], 40 * 60);
        assert_eq!(d["LAPTOP"], 150 * 60);
    }

    #[test]
    fn midnight_splits_the_time() {
        let mut s = Stats::default();
        s.switched("LAPTOP", at(20, 23, 0));
        s.flush(at(21, 1, 0));
        assert_eq!(s.day(date(20))["LAPTOP"], 3600);
        assert_eq!(s.day(date(21))["LAPTOP"], 3600);
        assert_eq!(s.last_days(date(21), 2)["LAPTOP"], 7200);
    }

    #[test]
    fn flushing_twice_does_not_double_count() {
        let mut s = Stats::default();
        s.switched(HERE, at(20, 10, 0));
        s.flush(at(20, 10, 30));
        s.flush(at(20, 10, 30));
        s.flush(at(20, 11, 0));
        assert_eq!(s.day(date(20))[HERE], 3600);
    }

    #[test]
    fn old_days_are_dropped_and_saved_data_round_trips() {
        let mut s = Stats::default();
        s.switched(HERE, at(1, 10, 0));
        s.flush(at(1, 11, 0));
        s.switched(HERE, at(30, 10, 0));
        s.flush(at(30, 10, 1));
        assert!(s.days.contains_key("2026-11-30"));
        assert!(s.days.contains_key("2026-11-01"));
        // 29 days later than the 1st is still kept; a month later is not.
        let mut later = s;
        later.switched(
            HERE,
            Local
                .with_ymd_and_hms(2026, 12, 15, 9, 0, 0)
                .earliest()
                .unwrap(),
        );
        later.flush(
            Local
                .with_ymd_and_hms(2026, 12, 15, 9, 1, 0)
                .earliest()
                .unwrap(),
        );
        assert!(!later.days.contains_key("2026-11-01"));
        let path = std::env::temp_dir().join(format!("db-stats-{}.json", std::process::id()));
        later.save(&path).unwrap();
        assert_eq!(Stats::load(&path).days, later.days);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(human(40), "40s");
        assert_eq!(human(12 * 60), "12m");
        assert_eq!(human(6 * 3600 + 40 * 60), "6h 40m");
    }
}

//! Self-updater backed by GitHub Releases.
//!
//! Each release (`vX.Y.Z` tag, built by `.github/workflows/release.yml`)
//! carries `deskbridge.exe` and `deskbridge.exe.sha256`. The updater checks
//! the latest release, and to install it: downloads the exe, verifies its
//! SHA-256, renames the running exe out of the way (Windows allows renaming,
//! not deleting, a running exe), moves the new one into place and restarts.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Context;
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const REPO: &str = "thomastabs/deskbridge";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_PAGE: &str = "https://github.com/thomastabs/deskbridge/releases";

const EXE_ASSET: &str = "deskbridge.exe";
const SUM_ASSET: &str = "deskbridge.exe.sha256";
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const MAX_DOWNLOAD: u64 = 128 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// A release that can be installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    pub size: u64,
    exe_url: String,
    sum_url: String,
}

/// `v1.2.3`, `1.2.3` or `1.2.3-beta` → (1, 2, 3). Pre-release suffixes are
/// ignored; pre-releases are never offered anyway.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let v = (
        parts.next()??,
        parts.next().unwrap_or(Some(0))?,
        parts.next().unwrap_or(Some(0))?,
    );
    parts.next().is_none().then_some(v)
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Turns the API response into an installable release, if it has both assets.
fn pick(r: GhRelease) -> Option<Release> {
    if r.draft || r.prerelease {
        return None;
    }
    let exe = r
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(EXE_ASSET))?;
    let sum = r
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(SUM_ASSET))?;
    Some(Release {
        version: r.tag_name.trim_start_matches('v').to_string(),
        notes: r.body.unwrap_or_default(),
        page: r.html_url,
        size: exe.size,
        exe_url: exe.browser_download_url.clone(),
        sum_url: sum.browser_download_url.clone(),
    })
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(format!("DeskBridge/{CURRENT_VERSION}"))
        .build()
        .into()
}

/// Returns the latest release if it is newer than this build.
pub fn check() -> anyhow::Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut resp = match agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(r) => r,
        // No release published yet.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(e).context("asking GitHub for the latest release"),
    };
    let release: GhRelease = resp
        .body_mut()
        .read_json()
        .context("reading the release information")?;
    Ok(pick(release).filter(|r| is_newer(&r.version, CURRENT_VERSION)))
}

/// The hex digest from a `sha256sum`-style line (`<hex>  <file>`).
fn parse_checksum(text: &str) -> Option<String> {
    let token = text.split_whitespace().next()?.to_ascii_lowercase();
    (token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit())).then_some(token)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn download(url: &str, limit: u64) -> anyhow::Result<Vec<u8>> {
    let mut resp = agent()
        .get(url)
        .call()
        .with_context(|| format!("downloading {url}"))?;
    Ok(resp.body_mut().with_config().limit(limit).read_to_vec()?)
}

/// Sibling paths used while swapping the exe: `<stem>.new.exe`, `<stem>.old.exe`.
fn swap_paths(exe: &Path) -> (PathBuf, PathBuf) {
    let stem = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("deskbridge");
    let dir = exe.parent().unwrap_or_else(|| Path::new("."));
    (
        dir.join(format!("{stem}.new.exe")),
        dir.join(format!("{stem}.old.exe")),
    )
}

/// Downloads, verifies and swaps in the new exe. Returns the exe path to start.
pub fn install(release: &Release) -> anyhow::Result<PathBuf> {
    let expected = parse_checksum(&String::from_utf8_lossy(&download(&release.sum_url, 4096)?))
        .context("the release's checksum file is malformed")?;
    let bytes = download(&release.exe_url, MAX_DOWNLOAD)?;
    let actual = sha256_hex(&bytes);
    if actual != expected {
        anyhow::bail!(
            "checksum mismatch: expected {expected}, got {actual}; the update was not installed"
        );
    }

    let exe = std::env::current_exe().context("finding the running exe")?;
    let (new_path, old_path) = swap_paths(&exe);
    std::fs::write(&new_path, &bytes).with_context(|| format!("writing {}", new_path.display()))?;
    let _ = std::fs::remove_file(&old_path);
    std::fs::rename(&exe, &old_path)
        .with_context(|| format!("moving the running exe to {}", old_path.display()))?;
    if let Err(e) = std::fs::rename(&new_path, &exe) {
        // Put the original back so the app still starts next time.
        let _ = std::fs::rename(&old_path, &exe);
        return Err(e).context("moving the new exe into place");
    }
    Ok(exe)
}

/// Starts the given exe and exits this process.
pub fn restart(exe: &Path, background: bool) -> ! {
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--after-update");
    if background {
        cmd.arg("--background");
    }
    let _ = cmd.spawn();
    std::process::exit(0);
}

/// Removes the previous exe left behind by an update.
pub fn cleanup_old() {
    if let Ok(exe) = std::env::current_exe() {
        let (new_path, old_path) = swap_paths(&exe);
        let _ = std::fs::remove_file(old_path);
        let _ = std::fs::remove_file(new_path);
    }
}

// ------------------------------------------------------------------ worker

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Installing(String),
    Failed(String),
}

pub enum UpdateCmd {
    CheckNow,
    Install,
    /// (check automatically, install automatically)
    Settings(bool, bool),
}

/// Shared flags the worker reads before installing on its own.
#[derive(Clone, Default)]
pub struct UpdateGuards {
    /// Keyboard and mouse are on the other machine: never restart then.
    pub busy: Arc<AtomicBool>,
    /// The main window is hidden, so restart hidden too.
    pub hidden: Arc<AtomicBool>,
}

/// Runs checks in the background: at start, then every 6 hours.
pub fn spawn_worker(
    check_auto: bool,
    install_auto: bool,
    guards: UpdateGuards,
    report: impl Fn(UpdateState) + Send + 'static,
) -> Sender<UpdateCmd> {
    let (tx, rx) = mpsc::channel::<UpdateCmd>();
    thread::Builder::new()
        .name("deskbridge-updater".into())
        .spawn(move || {
            let (mut check_auto, mut install_auto) = (check_auto, install_auto);
            let mut available: Option<Release> = None;
            // First automatic check shortly after start, then every CHECK_EVERY.
            let mut next_check = Instant::now() + Duration::from_secs(10);

            let do_check = |available: &mut Option<Release>| {
                report(UpdateState::Checking);
                match check() {
                    Ok(Some(r)) => {
                        *available = Some(r.clone());
                        report(UpdateState::Available(r));
                    }
                    Ok(None) => {
                        *available = None;
                        report(UpdateState::UpToDate);
                    }
                    Err(e) => report(UpdateState::Failed(format!("{e:#}"))),
                }
            };
            let do_install = |r: &Release, background: bool| {
                report(UpdateState::Installing(r.version.clone()));
                match install(r) {
                    Ok(exe) => restart(&exe, background),
                    Err(e) => report(UpdateState::Failed(format!("{e:#}"))),
                }
            };

            loop {
                let wait = next_check.saturating_duration_since(Instant::now());
                match rx.recv_timeout(if check_auto {
                    wait
                } else {
                    Duration::from_secs(3600)
                }) {
                    Ok(UpdateCmd::CheckNow) => do_check(&mut available),
                    Ok(UpdateCmd::Install) => {
                        if available.is_none() {
                            do_check(&mut available);
                        }
                        if let Some(r) = available.clone() {
                            do_install(&r, guards.hidden.load(Ordering::SeqCst));
                        }
                    }
                    Ok(UpdateCmd::Settings(c, i)) => {
                        check_auto = c;
                        install_auto = i;
                        continue;
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if !check_auto {
                            continue;
                        }
                        next_check = Instant::now() + CHECK_EVERY;
                        do_check(&mut available);
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                if install_auto && !guards.busy.load(Ordering::SeqCst) {
                    if let Some(r) = available.clone() {
                        do_install(&r, true);
                    }
                }
            }
        })
        .expect("spawning the updater thread");
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v0.10.2"), Some((0, 10, 2)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("banana"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(!is_newer("nonsense", "0.2.0"));
    }

    fn sample(prerelease: bool, with_sum: bool) -> GhRelease {
        let mut json = serde_json::json!({
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/thomastabs/deskbridge/releases/tag/v0.3.0",
            "body": "Notes",
            "draft": false,
            "prerelease": prerelease,
            "assets": [
                {"name": "deskbridge.exe", "browser_download_url": "https://example.invalid/deskbridge.exe", "size": 7000000}
            ]
        });
        if with_sum {
            json["assets"].as_array_mut().unwrap().push(serde_json::json!(
                {"name": "deskbridge.exe.sha256", "browser_download_url": "https://example.invalid/sum", "size": 81}
            ));
        }
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn picks_complete_stable_releases_only() {
        let r = pick(sample(false, true)).expect("complete release");
        assert_eq!(r.version, "0.3.0");
        assert_eq!(r.size, 7000000);
        assert!(
            pick(sample(true, true)).is_none(),
            "pre-releases are skipped"
        );
        assert!(
            pick(sample(false, false)).is_none(),
            "a checksum is required"
        );
    }

    #[test]
    fn checksum_lines_are_parsed_and_verified() {
        let digest = sha256_hex(b"hello");
        assert_eq!(
            digest,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        let line = format!("{}  deskbridge.exe\n", digest.to_uppercase());
        assert_eq!(parse_checksum(&line).as_deref(), Some(digest.as_str()));
        assert!(parse_checksum("not-a-hash deskbridge.exe").is_none());
    }

    #[test]
    fn swap_paths_sit_next_to_the_exe() {
        let (new, old) = swap_paths(Path::new("C:/Tools/deskbridge.exe"));
        assert_eq!(new, Path::new("C:/Tools/deskbridge.new.exe"));
        assert_eq!(old, Path::new("C:/Tools/deskbridge.old.exe"));
    }
}

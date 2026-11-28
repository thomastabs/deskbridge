//! Installing DeskBridge as a regular per-user Windows app: the exe goes to
//! `%LOCALAPPDATA%\Programs\DeskBridge`, a Start menu shortcut makes it show
//! up in Start and Windows Search, and an entry in Settings > Apps lets it be
//! uninstalled. No administrator rights are needed.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::*;

use std::path::Path;

/// Case-insensitive path comparison, as Windows paths are.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        std::fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .to_lowercase()
            .replace('/', "\\")
    };
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_compare_without_case() {
        assert!(same_path(
            Path::new("C:/Users/X/App.EXE"),
            Path::new("c:\\users\\x\\app.exe")
        ));
        assert!(!same_path(Path::new("C:/a.exe"), Path::new("C:/b.exe")));
    }
}

//! Keeps windows where they were while monitors come and go.
//!
//! When a monitor switches to another machine, Windows sees it unplugged and
//! moves its windows onto the remaining screens. Before switching away,
//! DeskBridge records every app window's placement; when the monitors are back
//! it puts them back.

#[derive(Clone, Default)]
pub struct Snapshot {
    /// Monitors present when the snapshot was taken.
    pub monitors: i32,
    #[cfg(windows)]
    windows: Vec<(
        isize,
        windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT,
    )>,
}

impl Snapshot {
    #[cfg(windows)]
    pub fn len(&self) -> usize {
        self.windows.len()
    }

    #[cfg(not(windows))]
    pub fn len(&self) -> usize {
        0
    }
}

#[cfg(windows)]
mod imp {
    use super::Snapshot;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetSystemMetrics, GetWindow, GetWindowLongPtrW, GetWindowPlacement,
        GetWindowTextLengthW, IsWindow, IsWindowVisible, SetWindowPlacement, GWL_EXSTYLE, GW_OWNER,
        SM_CMONITORS, WINDOWPLACEMENT, WS_EX_TOOLWINDOW,
    };

    pub fn monitor_count() -> i32 {
        unsafe { GetSystemMetrics(SM_CMONITORS) }
    }

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam as *mut Vec<(isize, WINDOWPLACEMENT)>);
        // Ordinary app windows only: visible, top-level, titled, not tool windows.
        if IsWindowVisible(hwnd) == 0
            || !GetWindow(hwnd, GW_OWNER).is_null()
            || GetWindowTextLengthW(hwnd) == 0
            || (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW != 0
        {
            return 1;
        }
        let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
        wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(hwnd, &mut wp) != 0 {
            out.push((hwnd as isize, wp));
        }
        1
    }

    pub fn snapshot() -> Snapshot {
        let mut windows: Vec<(isize, WINDOWPLACEMENT)> = Vec::new();
        unsafe {
            EnumWindows(Some(collect), &mut windows as *mut _ as LPARAM);
        }
        Snapshot {
            monitors: monitor_count(),
            windows,
        }
    }

    /// Puts windows back. Returns how many were restored. Windows that have
    /// closed are skipped; elevated windows refuse (Windows' rule) and are
    /// skipped too.
    pub fn restore(s: &Snapshot) -> usize {
        let mut n = 0;
        for (h, wp) in &s.windows {
            let hwnd = *h as HWND;
            unsafe {
                if IsWindow(hwnd) != 0 && SetWindowPlacement(hwnd, wp) != 0 {
                    n += 1;
                }
            }
        }
        n
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Snapshot;

    pub fn monitor_count() -> i32 {
        1
    }

    pub fn snapshot() -> Snapshot {
        Snapshot {
            monitors: monitor_count(),
        }
    }

    pub fn restore(_s: &Snapshot) -> usize {
        0
    }
}

pub use imp::{monitor_count, restore, snapshot};

/// Waits (up to 30 s) until at least as many monitors as in the snapshot
/// are back, lets Windows settle, then restores. Runs on its own thread.
pub fn restore_when_back(s: Snapshot, report: impl Fn(String) + Send + 'static) {
    if s.len() == 0 {
        return;
    }
    std::thread::spawn(move || {
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + Duration::from_secs(30);
        while monitor_count() < s.monitors && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(250));
        }
        // Windows rearranges for a moment after a monitor appears.
        std::thread::sleep(Duration::from_millis(1500));
        let n = restore(&s);
        report(format!("restored {n} of {} window positions", s.len()));
    });
}

//! Running DeskBridge with administrator rights.
//!
//! Windows does not let a normal program type into windows that run as
//! administrator (Task Manager, installers, admin terminals). Running
//! DeskBridge elevated fixes that on the machine being driven. It still
//! cannot reach the secure desktop (UAC prompts, Ctrl+Alt+Del, the lock
//! screen): only a service running as SYSTEM can, see docs/HELP.md.
//!
//! "Start with Windows as administrator" uses a scheduled task with highest
//! privileges, which starts elevated at sign-in without a UAC prompt.

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

    const TASK: &str = "DeskBridge";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn is_elevated() -> bool {
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut e as *mut _ as *mut _,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            );
            CloseHandle(token);
            ok != 0 && e.TokenIsElevated != 0
        }
    }

    /// Runs `file` with `params` through a UAC prompt. Returns once the
    /// prompt was accepted (the program then runs on its own).
    fn run_as_admin(file: &str, params: &str, show: i32) -> anyhow::Result<()> {
        let verb = wide("runas");
        let file = wide(file);
        let params = wide(params);
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                show,
            )
        };
        // Values above 32 mean success; 5 is "access denied" (prompt declined).
        if r as isize > 32 {
            Ok(())
        } else if r as isize == 5 {
            anyhow::bail!("the administrator prompt was declined")
        } else {
            anyhow::bail!("could not start as administrator (error {})", r as isize)
        }
    }

    /// Starts an elevated copy of DeskBridge (it waits for this one to exit).
    pub fn restart_elevated() -> anyhow::Result<()> {
        let exe = std::env::current_exe()?;
        run_as_admin(&exe.to_string_lossy(), "--restarted", SW_SHOWNORMAL)
    }

    /// Allows DeskBridge through Windows Firewall on private networks (one
    /// administrator prompt).
    pub fn add_firewall_rule() -> anyhow::Result<()> {
        let exe = std::env::current_exe()?;
        let params = format!(
            "advfirewall firewall add rule name=\"DeskBridge\" dir=in action=allow program=\"{}\" enable=yes profile=private,domain",
            exe.display()
        );
        run_as_admin("netsh.exe", &params, SW_HIDE)
    }

    pub fn autostart_enabled() -> bool {
        Command::new("schtasks")
            .args(["/Query", "/TN", TASK])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    /// Creates or deletes the sign-in task. Asks for administrator rights.
    pub fn set_autostart(enabled: bool) -> anyhow::Result<()> {
        let params = if enabled {
            let exe = std::env::current_exe()?;
            format!(
                "/Create /F /TN {TASK} /SC ONLOGON /RL HIGHEST /TR \"\\\"{}\\\" --background\"",
                exe.display()
            )
        } else {
            format!("/Delete /F /TN {TASK}")
        };
        run_as_admin("schtasks.exe", &params, SW_HIDE)
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_elevated() -> bool {
        false
    }

    pub fn restart_elevated() -> anyhow::Result<()> {
        anyhow::bail!("only available on Windows")
    }

    pub fn autostart_enabled() -> bool {
        false
    }

    pub fn add_firewall_rule() -> anyhow::Result<()> {
        anyhow::bail!("only available on Windows")
    }

    pub fn set_autostart(_enabled: bool) -> anyhow::Result<()> {
        anyhow::bail!("only available on Windows")
    }
}

pub use imp::{add_firewall_rule, autostart_enabled, is_elevated, restart_elevated, set_autostart};

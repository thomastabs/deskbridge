//! Muting this machine's speakers while the keyboard is on another one.

/// What the controller needs from the sound system (a fake in tests).
pub trait Audio: Send + Sync {
    /// Sets the default output's mute; returns whether it was muted before.
    fn set_muted(&self, muted: bool) -> anyhow::Result<bool>;
}

/// The real default output device.
pub struct System;

impl Audio for System {
    fn set_muted(&self, muted: bool) -> anyhow::Result<bool> {
        imp::set_muted(muted)
    }
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    pub fn set_muted(muted: bool) -> anyhow::Result<bool> {
        unsafe {
            // Harmless when COM is already set up on this thread.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let was = volume.GetMute()?.as_bool();
            volume.SetMute(muted, std::ptr::null())?;
            Ok(was)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set_muted(_muted: bool) -> anyhow::Result<bool> {
        anyhow::bail!("muting is only available on Windows")
    }
}

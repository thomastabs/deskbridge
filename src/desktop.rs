//! Questions about this machine's desktop: is a full-screen app in front,
//! and a screenshot of every screen.

use std::path::{Path, PathBuf};

/// RGBA pixels, top row first.
#[derive(Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Image({}x{})", self.width, self.height)
    }
}

/// Saves `img` as a PNG.
pub fn save_png(img: &Image, path: &Path) -> anyhow::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&img.rgba)?;
    Ok(())
}

/// PNG bytes of `img`.
pub fn png_bytes(img: &Image) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&img.rgba)?;
    }
    Ok(out)
}

pub fn decode_png(bytes: &[u8]) -> anyhow::Result<Image> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info()?;
    let mut buf = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut buf)?;
    anyhow::ensure!(info.color_type == png::ColorType::Rgba, "not an RGBA image");
    buf.truncate(info.buffer_size());
    Ok(Image {
        width: info.width,
        height: info.height,
        rgba: buf,
    })
}

/// A smaller copy at most `max_w` wide (each pixel averages a block).
pub fn thumbnail(img: &Image, max_w: u32) -> Image {
    if img.width <= max_w || img.width == 0 {
        return Image {
            width: img.width,
            height: img.height,
            rgba: img.rgba.clone(),
        };
    }
    let step = img.width.div_ceil(max_w);
    let (w, h) = (img.width / step, img.height / step);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for dy in 0..step {
                for dx in 0..step {
                    let i = (((y * step + dy) * img.width + x * step + dx) * 4) as usize;
                    for (acc, v) in sum.iter_mut().zip(&img.rgba[i..i + 4]) {
                        *acc += *v as u32;
                    }
                }
            }
            let n = step * step;
            rgba.extend(sum.iter().map(|v| (v / n) as u8));
        }
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}

/// Small picture of all screens, as PNG bytes, for the live preview.
pub fn preview_png(max_w: u32) -> anyhow::Result<Vec<u8>> {
    png_bytes(&thumbnail(&imp::capture()?, max_w))
}

/// Takes a screenshot of all screens and saves it in the temp folder.
pub fn screenshot_file() -> anyhow::Result<PathBuf> {
    let img = imp::capture()?;
    let dir = std::env::temp_dir().join("DeskBridge");
    std::fs::create_dir_all(&dir)?;
    let stamp = crate::logfile::timestamp(std::time::SystemTime::now());
    let name = format!(
        "Screenshot {}.png",
        stamp.trim_end_matches('Z').replace(':', "-")
    );
    let path = dir.join(name);
    save_png(&img, &path)?;
    Ok(path)
}

pub use imp::{clipboard_is_private, foreground_is_fullscreen};

#[cfg(windows)]
mod imp {
    use super::Image;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, GetMonitorInfoW, MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetSystemMetrics,
        GetWindowRect, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    /// True when the window in front covers its whole monitor (a game or a
    /// full-screen video), not counting the desktop itself.
    pub fn foreground_is_fullscreen() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() || hwnd == GetShellWindow() || hwnd == GetDesktopWindow() {
                return false;
            }
            let mut class = [0u16; 64];
            let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
            let class = String::from_utf16_lossy(&class[..n]);
            // The desktop behind the icons, and the taskbar.
            if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
                return false;
            }
            let mut r: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut r) == 0 {
                return false;
            }
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(mon, &mut mi) == 0 {
                return false;
            }
            let m = mi.rcMonitor;
            r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
        }
    }

    /// Password managers mark what they copy as private; it is left out of
    /// the clipboard history.
    pub fn clipboard_is_private() -> bool {
        use windows_sys::Win32::System::DataExchange::{
            IsClipboardFormatAvailable, RegisterClipboardFormatW,
        };
        let names = [
            "ExcludeClipboardContentFromMonitorProcessing",
            "Clipboard Viewer Ignore",
        ];
        names.iter().any(|n| {
            let w: Vec<u16> = n.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let f = RegisterClipboardFormatW(w.as_ptr());
                f != 0 && IsClipboardFormatAvailable(f) != 0
            }
        })
    }

    pub fn capture() -> anyhow::Result<Image> {
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            anyhow::ensure!(w > 0 && h > 0, "no screen to capture");
            let screen = GetDC(null_mut());
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bmp);
            let ok = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
            SelectObject(mem, old);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(
                mem,
                bmp,
                0,
                h as u32,
                px.as_mut_ptr() as *mut _,
                &mut info,
                DIB_RGB_COLORS,
            );
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            anyhow::ensure!(ok && lines == h, "the screen could not be captured");
            // BGRA -> RGBA, opaque.
            for p in px.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
                p[3] = 255;
            }
            Ok(Image {
                width: w as u32,
                height: h as u32,
                rgba: px,
            })
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Image;

    pub fn foreground_is_fullscreen() -> bool {
        false
    }

    pub fn clipboard_is_private() -> bool {
        false
    }

    #[cfg(not(test))]
    pub fn capture() -> anyhow::Result<Image> {
        anyhow::bail!("screenshots are only available on Windows")
    }

    /// Tests get a small gradient.
    #[cfg(test)]
    pub fn capture() -> anyhow::Result<Image> {
        let (w, h) = (1280u32, 720u32);
        let rgba = (0..w * h)
            .flat_map(|i| [(i % w * 255 / w) as u8, (i / w * 255 / h) as u8, 80, 255])
            .collect();
        Ok(Image {
            width: w,
            height: h,
            rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_shrink_and_average() {
        let img = Image {
            width: 4,
            height: 2,
            rgba: [[0u8, 0, 0, 255], [100, 100, 100, 255]]
                .iter()
                .cycle()
                .take(8)
                .flatten()
                .copied()
                .collect(),
        };
        let t = thumbnail(&img, 2);
        assert_eq!((t.width, t.height), (2, 1));
        assert_eq!(&t.rgba[..4], &[50, 50, 50, 255]);
        let small = thumbnail(&img, 10);
        assert_eq!(small.width, 4);
        let back = decode_png(&png_bytes(&t).unwrap()).unwrap();
        assert_eq!(back.rgba, t.rgba);
    }

    #[test]
    fn png_round_trip() {
        let img = Image {
            width: 3,
            height: 2,
            rgba: (0..24).map(|i| (i * 10) as u8).collect(),
        };
        let path = std::env::temp_dir().join(format!("db-png-{}.png", std::process::id()));
        save_png(&img, &path).unwrap();
        let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let mut reader = dec.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (3, 2));
        assert_eq!(&buf[..info.buffer_size()], &img.rgba[..]);
        std::fs::remove_file(path).unwrap();
    }
}

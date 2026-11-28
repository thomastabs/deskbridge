//! Small on-screen messages: a brief label when the keyboard arrives on this
//! machine ("LAPTOP"), and a notice in the corner when files arrive (click it
//! to open the folder). Each message is its own little window on its own
//! thread, so it shows even while DeskBridge's window is hidden.

use std::path::PathBuf;

/// A large label in the middle of the main screen for about a second.
/// It never takes focus or clicks.
pub fn flash(text: impl Into<String>) {
    imp::show(imp::Kind::Flash, text.into(), None);
}

/// A notice in the bottom-right corner for a few seconds. Clicking it opens
/// `open` (a file is shown selected in Explorer).
pub fn notify(text: impl Into<String>, open: Option<PathBuf>) {
    imp::show(imp::Kind::Notice, text.into(), open);
}

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};
    use std::sync::Once;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
        SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
        DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_END_ELLIPSIS, DT_SINGLELINE, DT_VCENTER,
        DT_WORDBREAK, FW_NORMAL, FW_SEMIBOLD, OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
        GetMessageW, GetSystemMetrics, GetWindowLongPtrW, LoadCursorW, PostQuitMessage,
        RegisterClassExW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, ShowWindow,
        SystemParametersInfoW, TranslateMessage, CREATESTRUCTW, GWLP_USERDATA, IDC_HAND, LWA_ALPHA,
        MSG, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SW_SHOWNOACTIVATE, WM_DESTROY,
        WM_LBUTTONUP, WM_NCCREATE, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    #[derive(Clone, Copy, PartialEq)]
    pub enum Kind {
        Flash,
        Notice,
    }

    struct Data {
        kind: Kind,
        text: Vec<u16>,
        open: Option<PathBuf>,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const CLASS: &str = "DeskBridgeOsd";

    fn register() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| unsafe {
            let name = wide(CLASS);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(proc_),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(null()),
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);
            // The class keeps a pointer to the name.
            std::mem::forget(name);
        });
    }

    unsafe fn data<'a>(hwnd: HWND) -> Option<&'a Data> {
        (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Data).as_ref()
    }

    unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_NCCREATE => {
                let cs = &*(lp as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut rc);
                let bg = CreateSolidBrush(0x0028_2828);
                FillRect(dc, &rc, bg);
                DeleteObject(bg);
                if let Some(d) = data(hwnd) {
                    let (height, weight, format) = match d.kind {
                        Kind::Flash => (56, FW_SEMIBOLD, DT_CENTER | DT_VCENTER | DT_SINGLELINE),
                        Kind::Notice => (19, FW_NORMAL, DT_WORDBREAK | DT_END_ELLIPSIS),
                    };
                    let face = wide("Segoe UI");
                    let font = CreateFontW(
                        height,
                        0,
                        0,
                        0,
                        weight as i32,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        OUT_DEFAULT_PRECIS as u32,
                        CLIP_DEFAULT_PRECIS as u32,
                        CLEARTYPE_QUALITY as u32,
                        DEFAULT_PITCH as u32,
                        face.as_ptr(),
                    );
                    let old = SelectObject(dc, font);
                    SetBkMode(dc, TRANSPARENT as i32);
                    SetTextColor(dc, 0x00FF_FFFF);
                    let mut text_rc = rc;
                    if d.kind == Kind::Notice {
                        text_rc.left += 16;
                        text_rc.right -= 16;
                        text_rc.top += 12;
                        text_rc.bottom -= 12;
                    }
                    DrawTextW(dc, d.text.as_ptr(), -1, &mut text_rc, format);
                    SelectObject(dc, old);
                    DeleteObject(font);
                }
                EndPaint(hwnd, &ps);
                0
            }
            WM_TIMER => {
                DestroyWindow(hwnd);
                0
            }
            WM_LBUTTONUP => {
                if let Some(path) = data(hwnd).and_then(|d| d.open.clone()) {
                    super::open_path(&path);
                }
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Data;
                if !p.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(p));
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    pub fn show(kind: Kind, text: String, open: Option<PathBuf>) {
        let _ = std::thread::Builder::new()
            .name("deskbridge-osd".into())
            .spawn(move || unsafe {
                register();
                let (w, h, x, y, ms, ex) = match kind {
                    Kind::Flash => {
                        let (sw, sh) =
                            (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
                        let (w, h) = (460, 120);
                        // Click-through: it must never get in the way.
                        (w, h, (sw - w) / 2, (sh - h) / 2, 1100, WS_EX_TRANSPARENT)
                    }
                    Kind::Notice => {
                        let mut work: RECT = std::mem::zeroed();
                        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut _, 0);
                        let (w, h) = (380, 86);
                        (w, h, work.right - w - 16, work.bottom - h - 16, 6000, 0)
                    }
                };
                let data = Box::into_raw(Box::new(Data {
                    kind,
                    text: wide(&text),
                    open,
                }));
                let class = wide(CLASS);
                let hwnd = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | ex,
                    class.as_ptr(),
                    class.as_ptr(),
                    WS_POPUP,
                    x,
                    y,
                    w,
                    h,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    data as *const _,
                );
                if hwnd.is_null() {
                    drop(Box::from_raw(data));
                    return;
                }
                SetLayeredWindowAttributes(hwnd, 0, 230, LWA_ALPHA);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetTimer(hwnd, 1, ms, None);
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;

    #[derive(Clone, Copy)]
    pub enum Kind {
        Flash,
        Notice,
    }

    pub fn show(_kind: Kind, _text: String, _open: Option<PathBuf>) {}
}

/// Opens a folder, or shows a file selected in Explorer.
pub fn open_path(path: &std::path::Path) {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer");
        if path.is_file() {
            cmd.arg(format!("/select,{}", path.display()));
        } else {
            cmd.arg(path);
        }
        let _ = cmd.spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

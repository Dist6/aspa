use std::{os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut, sync::Mutex};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*},
        UI::{Controls::Dialogs::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
// winit keeps WS_CAPTION for normal top-level windows, including undecorated ones.
// Filter style changes too: Windows may repaint the native caption during restore.
const NATIVE_FRAME: u32 = WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZEBOX;
unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        // The client fills the entire window. Do not let Win32 draw an
        // activation caption over the software surface (also on tray restore).
        match msg {
            WM_NCCALCSIZE | WM_NCPAINT => return 0,
            WM_NCACTIVATE => return 1,
            _ => {}
        }
        if msg == WM_STYLECHANGING && w as i32 == GWL_STYLE && l != 0 {
            let style = &mut (*(l as *mut STYLESTRUCT)).styleNew;
            *style = (*style & !NATIVE_FRAME) | WS_POPUP;
        }
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(frame_proc), id);
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if msg == WM_SIZE && w == SIZE_RESTORED as usize {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        result
    }
}
fn without_caption(hwnd: HWND) {
    unsafe {
        SetWindowSubclass(hwnd, Some(frame_proc), 0x41535041, 0);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if style & NATIVE_FRAME != 0 || style & WS_POPUP == 0 {
            SetWindowLongW(hwnd, GWL_STYLE, ((style & !NATIVE_FRAME) | WS_POPUP) as i32);
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }
}
#[cfg(feature = "preview")]
pub fn check_frame(window: &slint::Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle();
    let RawWindowHandle::Win32(h) = handle.window_handle().unwrap().as_raw() else {
        panic!()
    };
    let hwnd = h.hwnd.get() as HWND;
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        assert_eq!(
            style & (NATIVE_FRAME | WS_POPUP),
            WS_POPUP,
            "style {style:X}"
        );
        assert_eq!(IsIconic(hwnd), 0);
        assert_eq!(SendMessageW(hwnd, WM_NCACTIVATE, 0, 0), 1);
        assert_eq!(SendMessageW(hwnd, WM_NCACTIVATE, 1, 0), 1);
        assert_eq!(SendMessageW(hwnd, WM_NCPAINT, 1, 0), 0);
        let mut outer = RECT::default();
        let mut inner = RECT::default();
        assert_ne!(GetWindowRect(hwnd, &mut outer), 0);
        assert_ne!(GetClientRect(hwnd, &mut inner), 0);
        assert_eq!(outer.bottom - outer.top, inner.bottom);
        assert_eq!(outer.right - outer.left, inner.right);
    }
}
// Frameless software windows do not consistently receive DWM corner clipping.
// Windows owns the region after SetWindowRgn succeeds.
pub fn round_corners(window: &slint::Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};
    let handle = window.window_handle();
    if let Ok(hwnd) = handle.window_handle()
        && let RawWindowHandle::Win32(h) = hwnd.as_raw()
    {
        without_caption(h.hwnd.get() as HWND);
        let size = window.size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let diameter = (28. * window.scale_factor()).round() as i32;
        unsafe {
            let region = CreateRoundRectRgn(
                0,
                0,
                size.width as i32 + 1,
                size.height as i32 + 1,
                diameter,
                diameter,
            );
            if !region.is_null() && SetWindowRgn(h.hwnd.get() as HWND, region, 1) == 0 {
                DeleteObject(region);
            }
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn file(export: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 4096];
    let mut info = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as _,
        hwndOwner: unsafe { GetForegroundWindow() },
        lpstrFilter: w!("Aspa profile\0*.json\0"),
        lpstrDefExt: w!("json"),
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as _,
        Flags: OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if export {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let ok = unsafe {
        if export {
            GetSaveFileNameW(&mut info)
        } else {
            GetOpenFileNameW(&mut info)
        }
    };
    if ok == 0 {
        return None;
    }
    Some(std::ffi::OsString::from_wide(&buf[..buf.iter().position(|&c| c == 0)?]).into())
}
pub fn launch(on: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let data = wide(&format!("\"{}\"", exe.display()));
    unsafe {
        let mut key = null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_SET_VALUE,
            &mut key,
        ) != 0
        {
            return false;
        }
        let result = if on {
            RegSetValueExW(
                key,
                w!("Aspa"),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(key, w!("Aspa"))
        };
        RegCloseKey(key);
        result == 0 || (!on && result == ERROR_FILE_NOT_FOUND)
    }
}
// Keep large user libraries out of the Win32 popup. The final item opens
// the full list instead. IDs 1, 2 and usize::MAX belong to window actions.
pub const MORE_PROFILES: usize = 12;
const FIRST_PROFILE: usize = 3;
struct MenuItems {
    generation: u64,
    entries: Vec<String>,
}
impl MenuItems {
    fn update(&mut self, entries: Vec<String>) {
        if self.entries != entries {
            self.entries = entries;
            self.generation = self.generation.wrapping_add(1);
        }
    }
    fn accepts(&self, id: usize, generation: Option<u64>) -> bool {
        matches!(id, 1 | 2 | usize::MAX)
            || (generation == Some(self.generation)
                && (FIRST_PROFILE..FIRST_PROFILE + self.entries.len()).contains(&id))
    }
}
static ITEMS: Mutex<MenuItems> = Mutex::new(MenuItems {
    generation: 0,
    entries: Vec::new(),
});
static EVENTS: Mutex<Vec<(usize, Option<u64>)>> = Mutex::new(Vec::new());
fn menu_entries<'a>(demo: bool, names: impl Iterator<Item = &'a str>) -> Vec<String> {
    names
        .take(MORE_PROFILES + 1)
        .enumerate()
        .map(|(i, name)| {
            if i == MORE_PROFILES {
                return "More profiles…".to_owned();
            }
            let label = name.replace('&', "&&");
            if demo {
                format!("Demo · {label}")
            } else {
                format!("Review {label}…")
            }
        })
        .collect()
}
pub fn profiles<'a>(demo: bool, names: impl Iterator<Item = &'a str>) {
    ITEMS.lock().unwrap().update(menu_entries(demo, names));
}
pub fn events() -> Vec<usize> {
    let pending = std::mem::take(&mut *EVENTS.lock().unwrap());
    if pending.is_empty() {
        return Vec::new();
    }
    // Entries may have moved while TrackPopupMenu was blocking on the
    // tray thread. Never resolve a stale ID against a different profile.
    let current = ITEMS.lock().unwrap();
    pending
        .into_iter()
        .filter_map(|(id, generation)| current.accepts(id, generation).then_some(id))
        .collect()
}
#[test]
fn tray_commands_require_the_matching_profile_list() {
    let mut menu = MenuItems {
        generation: 0,
        entries: Vec::new(),
    };
    menu.update(menu_entries(false, ["A&B", "Quit"].into_iter()));
    assert_eq!(menu.entries, ["Review A&&B…", "Review Quit…"]);
    let shown = Some(menu.generation);
    assert!(menu.accepts(3, shown));
    assert!(!menu.accepts(5, shown));
    menu.update(menu_entries(false, ["Quit"].into_iter()));
    assert!(!menu.accepts(3, shown));
    assert!(menu.accepts(2, None));
    assert!(menu.accepts(usize::MAX, None));
    assert!(!menu.accepts(0, None));
    let many = menu_entries(true, std::iter::repeat("profile"));
    assert_eq!(many.len(), MORE_PROFILES + 1);
    assert_eq!(many[MORE_PROFILES], "More profiles…");
}
const EVENT: u32 = WM_APP + 10;
const READD: u32 = WM_APP + 11;
const STOP: u32 = WM_APP + 12;
const UPDATE_AVAILABLE: u32 = WM_APP + 13;
const FAN_STATUS: u32 = WM_APP + 14;
pub fn fan_status(hwnd: isize, warning: bool) {
    unsafe {
        PostMessageW(hwnd as HWND, FAN_STATUS, warning as usize, 0);
    }
}
pub fn notify_update(hwnd: isize) {
    unsafe {
        PostMessageW(hwnd as HWND, UPDATE_AVAILABLE, 0, 0);
    }
}
static RESUMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn resumed() -> bool {
    RESUMED.swap(false, std::sync::atomic::Ordering::AcqRel)
}
static RESTART: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_POWERBROADCAST && w as u32 == PBT_APMRESUMEAUTOMATIC {
            RESUMED.store(true, std::sync::atomic::Ordering::Release);
            return 1;
        }
        if msg != 0 && msg == RESTART.load(std::sync::atomic::Ordering::Relaxed) {
            PostMessageW(hwnd, READD, 0, 0);
            return 0;
        }
        if msg == WM_CLOSE {
            return 0;
        }
        if msg != EVENT {
            return DefWindowProcW(hwnd, msg, w, l);
        }
        let mut generation = None;
        let id = match l as u32 {
            WM_LBUTTONUP => 1,
            NIN_BALLOONUSERCLICK => usize::MAX,
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return 0;
                }
                AppendMenuW(menu, MF_STRING, 1, w!("Open Aspa"));
                {
                    let items = ITEMS.lock().unwrap();
                    generation = Some(items.generation);
                    if !items.entries.is_empty() {
                        AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
                    }
                    for (i, name) in items.entries.iter().enumerate() {
                        AppendMenuW(menu, MF_STRING, FIRST_PROFILE + i, wide(name).as_ptr());
                    }
                }
                AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
                AppendMenuW(menu, MF_STRING, 2, w!("Quit"));
                let mut pt = POINT::default();
                GetCursorPos(&mut pt);
                SetForegroundWindow(hwnd);
                let id = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    pt.x,
                    pt.y,
                    0,
                    hwnd,
                    null_mut(),
                );
                DestroyMenu(menu);
                id as usize
            }
            _ => 0,
        };
        if id != 0 {
            EVENTS.lock().unwrap().push((id, generation));
        }
        0
    }
}
pub struct Tray(isize, Option<std::thread::JoinHandle<()>>);
struct Icon(NOTIFYICONDATAW);
impl Tray {
    pub fn hwnd(&self) -> isize {
        self.0
    }
    pub fn new(mark: slint::Image) -> Option<Self> {
        let pixels = mark.to_rgba8_premultiplied()?;
        if pixels.width() != 32 || pixels.height() != 32 {
            return None;
        }
        let mut bgra = pixels.as_bytes().to_vec();
        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        // TrackPopupMenu runs a blocking Windows loop. Keep it off the
        // Slint thread so opening the menu cannot starve the board heartbeat.
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || {
                let Some(mut icon) = Icon::create(&bgra) else {
                    return;
                };
                if tx.send(icon.0.hWnd as isize).is_err() {
                    return;
                }
                unsafe {
                    RESTART.store(
                        RegisterWindowMessageW(w!("TaskbarCreated")),
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        if msg.message == STOP && msg.hwnd == icon.0.hWnd {
                            break;
                        }
                        if msg.message == FAN_STATUS && msg.hwnd == icon.0.hWnd {
                            let tip = wide(if msg.wParam != 0 {
                                "Aspa · Check fan speed in Settings"
                            } else {
                                "Aspa"
                            });
                            icon.0.szTip.fill(0);
                            icon.0.szTip[..tip.len()].copy_from_slice(&tip);
                            let mut info = icon.0;
                            info.uFlags = NIF_TIP;
                            Shell_NotifyIconW(NIM_MODIFY, &info);
                        }
                        if msg.message == UPDATE_AVAILABLE && msg.hwnd == icon.0.hWnd {
                            let mut info = icon.0;
                            info.uFlags = NIF_INFO;
                            let title = wide("Aspa update available");
                            let body =
                                wide("A new stable version is ready. Open Updates to review it.");
                            info.szInfoTitle[..title.len()].copy_from_slice(&title);
                            info.szInfo[..body.len()].copy_from_slice(&body);
                            info.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
                            Shell_NotifyIconW(NIM_MODIFY, &info);
                        }
                        if msg.message == READD {
                            Shell_NotifyIconW(NIM_ADD, &icon.0);
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .ok()?;
        Some(Self(rx.recv().ok()?, Some(thread)))
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            PostMessageW(self.0 as HWND, WM_CANCELMODE, 0, 0);
            PostMessageW(self.0 as HWND, STOP, 0, 0);
        }
        if let Some(t) = self.1.take() {
            let _ = t.join();
        }
    }
}
impl Icon {
    fn create(bgra: &[u8]) -> Option<Self> {
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: GetModuleHandleW(null_mut()),
                lpszClassName: w!("Aspa.Tray"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                0,
                class.lpszClassName,
                w!("Aspa tray"),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                class.hInstance,
                null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }
            let mut d = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as _,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: EVENT,
                hIcon: CreateIcon(
                    class.hInstance,
                    32,
                    32,
                    1,
                    32,
                    [0u8; 128].as_ptr(),
                    bgra.as_ptr(),
                ),
                ..Default::default()
            };
            d.szTip[..5].copy_from_slice(&wide("Aspa"));
            if d.hIcon.is_null() || Shell_NotifyIconW(NIM_ADD, &d) == 0 {
                DestroyIcon(d.hIcon);
                DestroyWindow(hwnd);
                return None;
            }
            Some(Self(d))
        }
    }
}
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.0);
            DestroyIcon(self.0.hIcon);
            DestroyWindow(self.0.hWnd);
        }
    }
}

// One foreground application per Windows session. A second launch signals the
// existing event loop, even when the tray icon isn't available.
pub struct Instance(HANDLE);
impl Instance {
    pub fn acquire(demo: bool) -> std::io::Result<Option<Self>> {
        use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
        let name = if demo {
            w!("Local\\Aspa.Demo.Show")
        } else {
            w!("Local\\Aspa.Live.Show")
        };
        unsafe {
            let event = CreateEventW(null_mut(), 0, 0, name);
            if event.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let held = GetLastError() == ERROR_ALREADY_EXISTS;
            let owner = Self(event);
            if held {
                if SetEvent(event) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                return Ok(None);
            }
            Ok(Some(owner))
        }
    }
    pub fn requested(&self) -> bool {
        unsafe {
            windows_sys::Win32::System::Threading::WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0
        }
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
#[test]
fn second_demo_launch_signals_once() {
    // Never interact with a running UI in tests.
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
    unsafe {
        let event = CreateEventW(null_mut(), 0, 0, std::ptr::null());
        assert!(!event.is_null());
        let owner = Instance(event);
        assert!(!owner.requested());
        SetEvent(event);
        assert!(owner.requested());
        assert!(!owner.requested());
    }
}

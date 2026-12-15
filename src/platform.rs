use std::path::{Path, PathBuf};
use eframe::egui::{self, ViewportCommand, viewport::ResizeDirection};

pub fn current_date() -> Option<String> {
    #[cfg(windows)]
    let (year, month, day, hour, minute) = {
        use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
        let mut time = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut time); }
        (time.wYear % 100, time.wMonth, time.wDay, time.wHour, time.wMinute)
    };
    #[cfg(unix)]
    let (year, month, day, hour, minute) = {
        let epoch = unsafe { libc::time(std::ptr::null_mut()) };
        if epoch == -1 { return None; }
        let mut time = std::mem::MaybeUninit::uninit();
        if unsafe { libc::localtime_r(&epoch, time.as_mut_ptr()) }.is_null() { return None; }
        let time = unsafe { time.assume_init() };
        (time.tm_year.rem_euclid(100), time.tm_mon + 1, time.tm_mday, time.tm_hour, time.tm_min)
    };
    Some(format!("{day:02}.{month:02}.{year:02} {hour:02}:{minute:02}"))
}

#[derive(Default)]
pub struct WindowChrome {
    #[cfg(windows)]
    native: Option<native_window::Hook>,
}

impl WindowChrome {
    pub fn sync(&mut self, window: &winit::window::Window, ctx: &egui::Context, decorated: bool) {
        #[cfg(windows)]
        {
            if self.native.is_none() { self.native = native_window::Hook::attach(window, ctx); }
            if let Some(native) = &self.native && native.set_borderless(!decorated) && !decorated {
                use winit::platform::windows::WindowExtWindows as _;
                window.set_undecorated_shadow(false);
            }
        }
        #[cfg(not(windows))]
        let _ = ctx;
        if window.is_decorated() != decorated { window.set_decorations(decorated); }
    }

    pub fn enable_document_paste(&self, enabled: bool) {
        #[cfg(windows)]
        if let Some(native) = &self.native { native.enable_document_paste(enabled); }
        #[cfg(not(windows))]
        let _ = enabled;
    }

    pub fn take_paste_requests(&self) -> u32 {
        #[cfg(windows)]
        if let Some(native) = &self.native { return native.take_paste_requests(); }
        0
    }

    pub fn update_caption(&self, ctx: &egui::Context, maximize: Option<egui::Rect>) {
        #[cfg(windows)]
        if let Some(native) = &self.native {
            native.update(ctx, maximize);
            return;
        }
        let _ = maximize;
        let screen = ctx.content_rect();
        let (point, pressed, maximized) = ctx.input(|input| (input.pointer.interact_pos(),
            input.pointer.button_pressed(egui::PointerButton::Primary), input.viewport().maximized == Some(true)));
        if !maximized && let Some(point) = point && screen.contains(point) &&
            let Some(direction) = resize_direction(point - screen.min, screen.size(), 5.0)
        {
            use egui::CursorIcon;
            ctx.set_cursor_icon(match direction {
                ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
                ResizeDirection::West | ResizeDirection::East => CursorIcon::ResizeHorizontal,
                ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
                _ => CursorIcon::ResizeNeSw,
            });
            if pressed { ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction)); }
        }
    }

    pub fn maximize_hovered(&self) -> bool {
        #[cfg(windows)]
        if let Some(native) = &self.native { return native.hovered(); }
        false
    }
}

fn resize_direction(point: egui::Vec2, size: egui::Vec2, border: f32) -> Option<ResizeDirection> {
    use ResizeDirection::*;
    match (point.x < border, point.x >= size.x - border, point.y < border, point.y >= size.y - border) {
        (true, _, true, _) => Some(NorthWest),
        (_, true, true, _) => Some(NorthEast),
        (true, _, _, true) => Some(SouthWest),
        (_, true, _, true) => Some(SouthEast),
        (_, _, true, _) => Some(North),
        (_, _, _, true) => Some(South),
        (true, _, _, _) => Some(West),
        (_, true, _, _) => Some(East),
        _ => None,
    }
}

#[cfg(windows)]
mod native_window {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::{cell::Cell, ptr};
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        UI::{Input::KeyboardAndMouse::{GetKeyState, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
                VK_CONTROL, VK_MENU, VK_V},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*},
    };

    struct State {
        ctx: egui::Context,
        regions: Cell<Option<egui::Rect>>,
        border: Cell<f32>,
        hovered: Cell<bool>,
        pressed: Cell<bool>,
        borderless: Cell<bool>,
        document_paste: Cell<bool>,
        paste_key_down: Cell<bool>,
        paste_requests: Cell<u32>,
    }

    pub struct Hook { hwnd: HWND, state: Box<State> }

    impl Hook {
        pub fn attach(window: &winit::window::Window, ctx: &egui::Context) -> Option<Self> {
            let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None; };
            let hwnd = handle.hwnd.get() as HWND;
            let state = Box::new(State { ctx: ctx.clone(), regions: Cell::new(None),
                border: Cell::new(0.0), hovered: Cell::new(false), pressed: Cell::new(false),
                borderless: Cell::new(false), document_paste: Cell::new(false),
                paste_key_down: Cell::new(false), paste_requests: Cell::new(0) });
            let data = ptr::from_ref(state.as_ref()) as usize;
            // The window and the subclass run on the UI thread, and Hook owns the callback data.
            (unsafe { SetWindowSubclass(hwnd, Some(proc), 1, data) } != 0).then(|| Self { hwnd, state })
        }

        pub fn update(&self, ctx: &egui::Context, maximize: Option<egui::Rect>) {
            let scale = ctx.pixels_per_point();
            self.state.regions.set(maximize.map(|rect| egui::Rect::from_min_max(rect.min * scale, rect.max * scale)));
            let native_scale = ctx.input(|input| input.viewport().native_pixels_per_point).unwrap_or(scale);
            self.state.border.set((5.0 * native_scale).round());
        }

        pub fn hovered(&self) -> bool { self.state.hovered.get() }

        pub fn set_borderless(&self, borderless: bool) -> bool {
            if !borderless {
                self.state.hovered.set(false);
                self.state.pressed.set(false);
            }
            self.state.borderless.replace(borderless) != borderless
        }

        pub fn enable_document_paste(&self, enabled: bool) { self.state.document_paste.set(enabled); }

        pub fn take_paste_requests(&self) -> u32 { self.state.paste_requests.replace(0) }
    }

    impl Drop for Hook {
        fn drop(&mut self) {
            unsafe { RemoveWindowSubclass(self.hwnd, Some(proc), 1); }
        }
    }

    unsafe extern "system" fn proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, id: usize, data: usize) -> LRESULT {
        // The pointer remains stable until the subclass is removed.
        let state = unsafe { &*(data as *const State) };
        match message {
            // egui-winit consumes Paste on key-down and only forwards clipboard text.
            WM_KEYDOWN if w == VK_V as WPARAM && state.document_paste.get() &&
                unsafe { GetKeyState(VK_CONTROL.into()) < 0 && GetKeyState(VK_MENU.into()) >= 0 } =>
            {
                state.paste_key_down.set(true);
                state.paste_requests.set(state.paste_requests.get().saturating_add(1));
                state.ctx.request_repaint();
                return 0;
            }
            WM_CHAR if w == 0x16 && state.paste_key_down.get() => return 0,
            WM_KEYUP if w == VK_V as WPARAM && state.paste_key_down.replace(false) => return 0,
            WM_KILLFOCUS => state.paste_key_down.set(false),
            WM_NCHITTEST if state.borderless.get() => {
                let hit = unsafe { DefSubclassProc(hwnd, message, w, l) };
                if hit != HTCLIENT as LRESULT { return hit; }
                let mut point = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
                let mut client = RECT::default();
                if unsafe { ScreenToClient(hwnd, &mut point) != 0 && GetClientRect(hwnd, &mut client) != 0 } {
                    let point = egui::pos2(point.x as f32, point.y as f32);
                    if unsafe { IsZoomed(hwnd) == 0 } && let Some(edge) = resize_direction(point.to_vec2(),
                        egui::vec2(client.right as f32, client.bottom as f32), state.border.get())
                    {
                        return match edge {
                            ResizeDirection::North => HTTOP, ResizeDirection::South => HTBOTTOM,
                            ResizeDirection::East => HTRIGHT, ResizeDirection::West => HTLEFT,
                            ResizeDirection::NorthEast => HTTOPRIGHT, ResizeDirection::NorthWest => HTTOPLEFT,
                            ResizeDirection::SouthEast => HTBOTTOMRIGHT, ResizeDirection::SouthWest => HTBOTTOMLEFT,
                        } as LRESULT;
                    }
                    if state.regions.get().is_some_and(|rect| rect.contains(point)) { return HTMAXBUTTON as LRESULT; }
                }
                return hit;
            }
            WM_NCMOUSEMOVE if state.borderless.get() => {
                let over = w == HTMAXBUTTON as WPARAM;
                if state.hovered.replace(over) != over { state.ctx.request_repaint(); }
                if over {
                    let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe { TrackMouseEvent(&mut track); }
                }
            }
            WM_MOUSEMOVE | WM_NCMOUSELEAVE => {
                if state.hovered.replace(false) { state.ctx.request_repaint(); }
            }
            WM_NCLBUTTONDOWN if state.borderless.get() && w == HTMAXBUTTON as WPARAM => { state.pressed.set(true); return 0; }
            WM_NCLBUTTONUP if state.pressed.replace(false) && w == HTMAXBUTTON as WPARAM => {
                let command = if unsafe { IsZoomed(hwnd) } != 0 { SC_RESTORE } else { SC_MAXIMIZE };
                unsafe { PostMessageW(hwnd, WM_SYSCOMMAND, command as WPARAM, 0); }
                return 0;
            }
            WM_LBUTTONUP | WM_CANCELMODE => state.pressed.set(false),
            WM_NCDESTROY => { unsafe { RemoveWindowSubclass(hwnd, Some(proc), id); } }
            _ => {}
        }
        unsafe { DefSubclassProc(hwnd, message, w, l) }
    }
}

pub fn preferences() -> Option<PathBuf> {
    #[cfg(windows)]
    let root = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "linux")]
    let root = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    #[cfg(target_os = "macos")]
    let root = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"));
    root.map(|root| root.join("lilypad"))
}

#[cfg(windows)]
pub fn file_dialog(save: bool, suggested: Option<&Path>, image: bool) -> Result<Option<PathBuf>, String> {
    use std::{mem::size_of, os::windows::ffi::{OsStrExt, OsStringExt}};
    use windows_sys::Win32::UI::{
        Controls::Dialogs::{
            CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OPENFILENAMEW,
            OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
        },
        WindowsAndMessaging::GetForegroundWindow,
    };
    let mut buffer = vec![0u16; 32768];
    if save {
        let suggested = suggested.and_then(Path::file_name).unwrap_or_else(|| std::ffi::OsStr::new("Untitled.md"));
        for (destination, source) in buffer.iter_mut().zip(suggested.encode_wide()) { *destination = source; }
    }
    let directory = suggested.and_then(Path::parent).map(|p| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>());
    let filter = if image { "Images\0*.png;*.jpg;*.jpeg;*.gif;*.webp;*.bmp;*.ico\0All files (*.*)\0*.*\0\0" }
        else { "Markdown documents (*.md;*.markdown)\0*.md;*.markdown\0All files (*.*)\0*.*\0\0" };
    let filter: Vec<_> = filter.encode_utf16().collect();
    let extension = [b'm' as u16, b'd' as u16, 0];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: unsafe { GetForegroundWindow() },
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        lpstrInitialDir: directory.as_ref().map_or(std::ptr::null(), |dir| dir.as_ptr()),
        lpstrDefExt: if image { std::ptr::null() } else { extension.as_ptr() },
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST |
            if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    let result = unsafe { if save { GetSaveFileNameW(&mut dialog) } else { GetOpenFileNameW(&mut dialog) } };
    if result == 0 {
        let error = unsafe { CommDlgExtendedError() };
        return if error == 0 { Ok(None) } else { Err(format!("Windows file dialog failed ({error:#x}).")) };
    }
    let len = buffer.iter().position(|&ch| ch == 0).unwrap_or(buffer.len());
    Ok(Some(std::ffi::OsString::from_wide(&buffer[..len]).into()))
}

#[cfg(target_os = "linux")]
pub fn file_dialog(save: bool, suggested: Option<&Path>, image: bool) -> Result<Option<PathBuf>, String> {
    use std::{os::unix::ffi::OsStringExt, process::Command};
    let mut cmd = Command::new("zenity");
    let filter = if image { "--file-filter=Images | *.png *.jpg *.jpeg *.gif *.webp *.bmp *.ico" }
        else { "--file-filter=Markdown | *.md *.markdown" };
    cmd.args(["--file-selection", filter, "--file-filter=All files | *"]);
    if save { cmd.args(["--save", "--confirm-overwrite"]); }
    if let Some(path) = suggested { cmd.arg("--filename").arg(path); }
    let output = cmd.output().map_err(|error| format!("Could not launch the file dialog (zenity): {error}"))?;
    if !output.status.success() { return Ok(None); }
    let path = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
    Ok(Some(std::ffi::OsString::from_vec(path.to_vec()).into()))
}

#[cfg(target_os = "macos")]
pub fn file_dialog(save: bool, _suggested: Option<&Path>, _image: bool) -> Result<Option<PathBuf>, String> {
    use std::{os::unix::ffi::OsStringExt, process::Command};
    let script = if save { "POSIX path of (choose file name default name \"Untitled.md\")" }
        else { "POSIX path of (choose file)" };
    let output = Command::new("osascript").args(["-e", script]).output().map_err(|err| err.to_string())?;
    if !output.status.success() { return Ok(None); }
    let path = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
    Ok(Some(std::ffi::OsString::from_vec(path.to_vec()).into()))
}

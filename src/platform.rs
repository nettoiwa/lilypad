use std::path::{Path, PathBuf};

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

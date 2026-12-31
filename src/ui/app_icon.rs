//! The app icon follows the accent colour: the logo inside the app, the window and
//! taskbar icon, the desktop / Start menu shortcuts (Windows) and the menu icon (Linux).
//!
//! The icons are made by `tools/accent_icons.py` (assets/accent/) and, on Windows,
//! embedded as icon resources 101.. (see assets/tinytube.rc).
use gpui_kit::*;

/// Accent colours with a ready-made icon, in resource order (101, 102, ...).
pub const ACCENTS: [u32; 7] = [0xFF0033, 0xF0307E, 0xAB47BC, 0x3EA6FF, 0x00BFA5, 0x2BA640, 0xFFA000];
/// The brand colour: YouTube/TinyTube red.
pub const BRAND: u32 = 0xFF0033;

/// The closest accent that has an icon.
pub fn icon_accent(accent: u32) -> u32 {
    if ACCENTS.contains(&accent) {
        return accent;
    }
    let d = |a: u32, b: u32| {
        let c = |s: u32| ((a >> s) & 255) as i32 - ((b >> s) & 255) as i32;
        c(16).pow(2) + c(8).pow(2) + c(0).pow(2)
    };
    *ACCENTS.iter().min_by_key(|a| d(**a, accent)).unwrap_or(&BRAND)
}

/// The logo SVG styled for `dark` mode and `accent` (served as `brand/logo-<dark|light>-<rrggbb>.svg`).
/// Per `logo.md`: the `t` glyph adapts to theme (`#FFFFFF` in dark mode, `#18181B` in light mode)
/// while the Play triangle uses pure `#FF0000` for the default red brand accent or the active accent.
pub fn logo_svg(accent: u32, dark: bool) -> String {
    let base = include_str!("../../assets/logo.svg");
    let t_hex = if dark { "#FFFFFF" } else { "#18181B" };
    let play_hex = if accent == BRAND {
        "#FF0000".to_string()
    } else {
        format!("#{accent:06X}")
    };
    base.replace(r##"color="#18181B""##, &format!(r#"color="{t_hex}""#))
        .replace(r#"fill="currentColor""#, &format!(r#"fill="{t_hex}""#))
        .replace(r##"fill="#FF0000""##, &format!(r#"fill="{play_hex}""#))
}

/// Applies the icon for the current accent everywhere outside the app's own UI.
pub fn apply(cx: &mut App) {
    #[cfg(not(windows))]
    let _ = cx;
    #[cfg(any(windows, target_os = "linux"))]
    let accent = icon_accent(crate::store::settings_snapshot().accent);
    #[cfg(windows)]
    {
        for w in cx.windows() {
            let _ = w.update(cx, |_, window, _| set_window_icon(window, accent));
        }
        update_shortcuts(accent);
    }
    #[cfg(target_os = "linux")]
    update_menu_icon(accent);
}

#[cfg(windows)]
pub(crate) fn resource_id(accent: u32) -> u16 {
    ACCENTS.iter().position(|a| *a == accent).map(|i| 101 + i as u16).unwrap_or(1)
}

#[cfg(windows)]
pub fn set_window_icon(window: &Window, accent: u32) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "user32")]
    unsafe extern "system" {
        fn LoadImageW(hinst: isize, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> isize;
        fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetSystemMetrics(i: i32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }
    const IMAGE_ICON: u32 = 1;
    const LR_SHARED: u32 = 0x0000_8000;
    const WM_SETICON: u32 = 0x0080;
    const SM_CXICON: i32 = 11;
    const SM_CXSMICON: i32 = 49;
    let Ok(h) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(w) = h.as_raw() else { return };
    let id = resource_id(accent) as usize as *const u16; // MAKEINTRESOURCE
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let big_size = GetSystemMetrics(SM_CXICON).max(32);
        let small_size = GetSystemMetrics(SM_CXSMICON).max(16);
        let big = LoadImageW(inst, id, IMAGE_ICON, big_size, big_size, LR_SHARED);
        let small = LoadImageW(inst, id, IMAGE_ICON, small_size, small_size, LR_SHARED);
        if big != 0 {
            SendMessageW(w.hwnd.get(), WM_SETICON, 1, big);
        }
        if small != 0 {
            SendMessageW(w.hwnd.get(), WM_SETICON, 0, small);
        }
    }
}

/// Points the app's shortcuts (desktop, Start menu, taskbar pin) at the matching icon.
#[cfg(windows)]
fn update_shortcuts(accent: u32) {
    if crate::store::is_portable() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    // an update reinstalls the shortcuts with the default icon, so the version and
    // the exe's timestamp are part of what "already done" means
    let built = std::fs::metadata(&exe).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let exe = exe.display().to_string();
    let key = format!("{exe}|{accent:06x}|{}|{built}", crate::APP_VERSION);
    if crate::store::kv_get("shortcut_icon").as_deref() == Some(key.as_str()) {
        return;
    }
    let id = resource_id(accent);
    crate::ui::spawn_blocking(move || {
        // .lnk files are COM objects; PowerShell's WScript.Shell edits them simply
        let script = format!(
            r#"$exe = '{exe}'
$shell = New-Object -ComObject WScript.Shell
$dirs = @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'), (Join-Path $env:APPDATA 'Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar'))
foreach ($d in $dirs) {{
  if (-not (Test-Path $d)) {{ continue }}
  Get-ChildItem -Path $d -Filter *.lnk -Recurse -Depth 1 -ErrorAction SilentlyContinue | ForEach-Object {{
    $l = $shell.CreateShortcut($_.FullName)
    if ($l.TargetPath -ieq $exe) {{ $l.IconLocation = "$exe,-{id}"; $l.Save() }}
  }}
}}"#,
            exe = exe.replace('\'', "''"),
        );
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script]);
        crate::api::streams::hide_window(&mut c);
        if c.output().map(|o| o.status.success()).unwrap_or(false) {
            crate::store::kv_set("shortcut_icon", &key);
            // ask Explorer to redraw icons
            #[link(name = "shell32")]
            unsafe extern "system" {
                fn SHChangeNotify(event: i32, flags: u32, a: *const std::ffi::c_void, b: *const std::ffi::c_void);
            }
            const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) };
        }
    });
}

/// The user's icon theme folder wins over the system one, so the menu icon can follow the accent.
#[cfg(target_os = "linux")]
fn update_menu_icon(accent: u32) {
    if crate::store::is_portable() {
        return;
    }
    let png: &[u8] = match accent {
        0xFF0033 => include_bytes!("../../assets/accent/ff0033.png"),
        0xAB47BC => include_bytes!("../../assets/accent/ab47bc.png"),
        0x3EA6FF => include_bytes!("../../assets/accent/3ea6ff.png"),
        0x00BFA5 => include_bytes!("../../assets/accent/00bfa5.png"),
        0x2BA640 => include_bytes!("../../assets/accent/2ba640.png"),
        0xFFA000 => include_bytes!("../../assets/accent/ffa000.png"),
        _ => include_bytes!("../../assets/accent/f0307e.png"),
    };
    let Some(base) = dirs::data_dir() else { return };
    std::thread::spawn(move || {
        let dir = base.join("icons/hicolor/256x256/apps");
        let path = dir.join("tinytube.png");
        if std::fs::read(&path).map(|b| b == png).unwrap_or(false) {
            return;
        }
        let _ = std::fs::create_dir_all(&dir);
        if std::fs::write(&path, png).is_ok() {
            // icon caches look at the folder's modification time
            let _ = std::process::Command::new("touch").arg(base.join("icons/hicolor")).status();
            let _ = std::process::Command::new("gtk-update-icon-cache")
                .args(["-q", "-t", "-f"])
                .arg(base.join("icons/hicolor"))
                .status();
        }
    });
}

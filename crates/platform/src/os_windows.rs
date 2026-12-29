use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::Media::Control::{GlobalSystemMediaTransportControlsSessionManager, GlobalSystemMediaTransportControlsSessionPlaybackStatus};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
use windows::core::{BOOL, HSTRING};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::SystemInformation::{GetTickCount, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, HWINEVENTHOOK, IUIAutomation, IUIAutomationValuePattern, SetWinEventHook, TreeScope_Descendants,
    UIA_ControlTypePropertyId, UIA_EditControlTypeId, UIA_HyperlinkControlTypeId, UIA_ValuePatternId, UnhookWinEvent,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits, GetObjectW};
use windows::Win32::UI::Shell::{
    ExtractIconExW, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DestroyIcon, DispatchMessageW, EnumChildWindows, EVENT_OBJECT_NAMECHANGE, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetIconInfo, GetMessageW, HICON, ICONINFO,
    GetWindowTextW, GetWindowThreadProcessId, MSG, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT,
};
use windows::core::{PCWSTR, PWSTR};

use crate::{ForegroundWindow, Playing};

static ON_CHANGE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

thread_local! {
    static TITLE_HOOK: Cell<(u32, HWINEVENTHOOK)> = Cell::new((0, HWINEVENTHOOK::default()));
}

pub fn watch(on_change: impl Fn() + Send + Sync + 'static) {
    if ON_CHANGE.set(Box::new(on_change)).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("winevent-hook".into())
        .spawn(|| unsafe {
            SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
            hook_titles_of(GetForegroundWindow());
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
        })
        .expect("spawn hook thread");
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, id_object: i32, id_child: i32, _: u32, _: u32) {
    unsafe {
        if event == EVENT_SYSTEM_FOREGROUND {
            hook_titles_of(hwnd);
        } else if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || hwnd != GetForegroundWindow() {
            return;
        }
    }
    if let Some(f) = ON_CHANGE.get() {
        f();
    }
}

unsafe fn hook_titles_of(hwnd: HWND) {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    TITLE_HOOK.with(|cell| {
        let (old_pid, old_hook) = cell.get();
        if pid == old_pid {
            return;
        }
        unsafe {
            if !old_hook.is_invalid() {
                let _ = UnhookWinEvent(old_hook);
            }
            let hook = if pid == 0 {
                HWINEVENTHOOK::default()
            } else {
                SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, None, Some(on_event), pid, 0, WINEVENT_OUTOFCONTEXT)
            };
            cell.set((pid, hook));
        }
    });
}

pub fn foreground() -> Option<ForegroundWindow> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut path = process_path(pid);
        if path.as_deref().is_some_and(|p| file_name(p).eq_ignore_ascii_case("ApplicationFrameHost.exe")) {
            let mut state = (pid, 0u32);
            let _ = EnumChildWindows(Some(hwnd), Some(other_process_child), LPARAM(&mut state as *mut _ as isize));
            if let Some(p) = process_path(state.1).filter(|_| state.1 != 0) {
                path = Some(p);
            }
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
        Some(ForegroundWindow {
            handle: hwnd.0 as isize,
            process: path.as_deref().map_or_else(|| "unknown".into(), |p| file_name(p).to_string()),
            path: path.unwrap_or_default(),
            title: String::from_utf16_lossy(&buf[..n]),
            fullscreen: fullscreen_app_running(),
        })
    }
}

unsafe extern "system" fn other_process_child(child: HWND, lp: LPARAM) -> BOOL {
    let state = unsafe { &mut *(lp.0 as *mut (u32, u32)) };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(child, Some(&mut pid)) };
    if pid != 0 && pid != state.0 {
        state.1 = pid;
        return BOOL(0);
    }
    BOOL(1)
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn fullscreen_app_running() -> bool {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(s) => s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE,
        Err(_) => false,
    }
}

pub fn idle_ms() -> u64 {
    let mut li = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut li).as_bool() {
            return 0;
        }
        GetTickCount().wrapping_sub(li.dwTime) as u64
    }
}

pub fn total_ram() -> u64 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.map_or(0, |_| m.ullTotalPhys)
}

thread_local! {
    static UIA: Option<IUIAutomation> = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
    };
}

pub fn browser_url(handle: isize) -> Option<String> {
    UIA.with(|uia| unsafe {
        let uia = uia.as_ref()?;
        let root = uia.ElementFromHandle(HWND(handle as _)).ok()?;
        let is_edit = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &int_variant(UIA_EditControlTypeId.0)).ok()?;
        let edit = root.FindFirst(TreeScope_Descendants, &is_edit).ok()?;
        if !String::try_from(edit.CurrentClassName().ok()?).ok()?.contains("Omnibox") {
            return None;
        }
        let value: IUIAutomationValuePattern = edit.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        String::try_from(value.CurrentValue().ok()?).ok()
    })
}

pub fn now_playing() -> Vec<Playing> {
    let read = || -> windows::core::Result<Vec<Playing>> {
        let sessions = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?.GetSessions()?;
        let mut out = Vec::new();
        for i in 0..sessions.Size()? {
            let s = sessions.GetAt(i)?;
            let Ok(info) = s.TryGetMediaPropertiesAsync().and_then(|p| p.join()) else { continue };
            let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
            out.push(Playing { title: info.Title()?.to_string_lossy(), artist: info.Artist()?.to_string_lossy(), playing });
        }
        Ok(out)
    };
    read().unwrap_or_default()
}

pub fn youtube_channel(handle: isize) -> Option<String> {
    UIA.with(|uia| unsafe {
        let uia = uia.as_ref()?;
        let root = uia.ElementFromHandle(HWND(handle as _)).ok()?;
        let is_link = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &int_variant(UIA_HyperlinkControlTypeId.0)).ok()?;
        let links = root.FindAll(TreeScope_Descendants, &is_link).ok()?;
        for i in 0..links.Length().ok()? {
            let Ok(link) = links.GetElement(i) else { continue };
            let Some(href) = link.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok().and_then(|v| v.CurrentValue().ok()) else { continue };
            let href = String::try_from(href).unwrap_or_default();
            if !(href.contains("youtube.com/@") || href.contains("youtube.com/channel/")) {
                continue;
            }
            let class = link.CurrentClassName().ok().and_then(|c| String::try_from(c).ok()).unwrap_or_default();
            if !class.contains("yt-formatted-string") {
                continue;
            }
            let name = link.CurrentName().ok().and_then(|n| String::try_from(n).ok()).unwrap_or_default();
            let name = name.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
        None
    })
}

fn int_variant(v: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: v },
            }),
        },
    }
}

pub fn exe_icon(path: &str) -> Option<Vec<u8>> {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut icon = HICON::default();
    unsafe {
        if ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(&mut icon), None, 1) == 0 || icon.is_invalid() {
            return None;
        }
        let png = icon_png(icon);
        let _ = DestroyIcon(icon);
        png
    }
}

unsafe fn icon_png(icon: HICON) -> Option<Vec<u8>> {
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let rgba = unsafe {
        let mut bm = BITMAP::default();
        let ok = GetObjectW(info.hbmColor.into(), size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as _)) != 0;
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        let mut px = vec![0u8; (w.max(0) * h.max(0) * 4) as usize];
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let rows = if ok && w > 0 && h > 0 { GetDIBits(dc, info.hbmColor, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS) } else { 0 };
        let _ = DeleteDC(dc);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        (rows == h && rows > 0).then_some((w as u32, h as u32, px))
    };
    let (w, h, mut px) = rgba?;
    let opaque = px.chunks(4).all(|p| p[3] == 0);
    for p in px.chunks_mut(4) {
        p.swap(0, 2);
        if opaque {
            p[3] = 255;
        }
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().ok()?.write_image_data(&px).ok()?;
    Some(out)
}

pub fn find_exe(name: &str) -> Option<String> {
    running_exe(name).or_else(|| app_path(name)).or_else(|| installed_exe(name))
}

fn running_exe(name: &str) -> Option<String> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(snap, &mut entry).is_ok();
        while more && found.is_none() {
            let n = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..n]).eq_ignore_ascii_case(name) {
                found = process_path(entry.th32ProcessID);
            }
            more = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

fn app_path(name: &str) -> Option<String> {
    let sub = format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{name}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .filter_map(|root| reg_str(root, &sub, ""))
        .map(|p| p.trim_matches('"').to_string())
        .find(|p| Path::new(p).is_file())
}

fn installed_exe(name: &str) -> Option<String> {
    const UNINSTALL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    const UNINSTALL_32: &str = "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let mut dirs: Vec<PathBuf> = Vec::new();
    for (root, path) in [(HKEY_CURRENT_USER, UNINSTALL), (HKEY_LOCAL_MACHINE, UNINSTALL), (HKEY_LOCAL_MACHINE, UNINSTALL_32)] {
        for sub in subkeys(root, path) {
            let sub = format!("{path}\\{sub}");
            let location = reg_str(root, &sub, "InstallLocation").map(|p| PathBuf::from(p.trim_matches('"')));
            let icon = reg_str(root, &sub, "DisplayIcon").and_then(|p| icon_folder(&p));
            for dir in [location, icon].into_iter().flatten() {
                if !dir.as_os_str().is_empty() && !dirs.iter().any(|d| d.as_os_str().eq_ignore_ascii_case(dir.as_os_str())) {
                    dirs.push(dir);
                }
            }
        }
    }
    dirs.iter().find_map(|d| find_in(d, name, 3)).map(|p| p.to_string_lossy().into_owned())
}

fn icon_folder(display_icon: &str) -> Option<PathBuf> {
    let s = display_icon.trim();
    let file = match s.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => s.split(',').next()?,
    };
    Path::new(file.trim()).parent().map(Path::to_path_buf)
}

fn find_in(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let mut subdirs = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_file() && entry.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            return Some(entry.path());
        }
        if kind.is_dir() && depth > 0 {
            subdirs.push(entry.path());
        }
    }
    subdirs.iter().find_map(|d| find_in(d, name, depth - 1))
}

fn reg_str(root: HKEY, sub: &str, value: &str) -> Option<String> {
    let mut buf = [0u16; 2048];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(root, &HSTRING::from(sub), &HSTRING::from(value), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut len)) };
    if r.is_err() {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..len as usize / 2]);
    let s = s.trim_end_matches('\0').trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let mut key = HKEY::default();
    let mut out = Vec::new();
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key).is_err() {
            return out;
        }
        for i in 0.. {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            if RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        let _ = RegCloseKey(key);
    }
    out
}

pub fn browser_favicon(domain: &str) -> Option<Vec<u8>> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    ["Naver\\Naver Whale", "Google\\Chrome", "Microsoft\\Edge"]
        .iter()
        .flat_map(|b| profiles(&local.join(b).join("User Data")))
        .find_map(|p| cached_favicon(&p.join("Favicons"), domain))
}

fn profiles(user_data: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(user_data)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| n == "Default" || n.starts_with("Profile ")))
        .map(|e| e.path())
        .collect()
}

fn cached_favicon(db: &Path, domain: &str) -> Option<Vec<u8>> {
    if !db.is_file() {
        return None;
    }
    let tmp = std::env::temp_dir().join(format!("privatei-favicons-{}", std::process::id()));
    let png = std::fs::copy(db, &tmp).ok().and_then(|_| favicon_from(&tmp, domain));
    for ext in ["", "-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", tmp.display()));
    }
    png
}

fn favicon_from(db: &Path, domain: &str) -> Option<Vec<u8>> {
    let conn = rusqlite::Connection::open(db).ok()?;
    let [a, b, c, d] = ["https://", "https://www.", "http://", "http://www."].map(|p| format!("{p}{domain}/"));
    conn.query_row(
        "SELECT b.image_data FROM icon_mapping m JOIN favicon_bitmaps b ON b.icon_id = m.icon_id
         WHERE (substr(m.page_url, 1, length(?1)) = ?1 OR substr(m.page_url, 1, length(?2)) = ?2
             OR substr(m.page_url, 1, length(?3)) = ?3 OR substr(m.page_url, 1, length(?4)) = ?4)
           AND substr(b.image_data, 1, 8) = x'89504E470D0A1A0A'
         ORDER BY abs(b.width - 32) LIMIT 1",
        [a, b, c, d],
        |r| r.get(0),
    )
    .ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_exes_and_survives_unknown_favicons() {
        let explorer = super::find_exe("explorer.exe").unwrap();
        assert!(explorer.to_lowercase().ends_with("\\explorer.exe"));
        assert!(super::find_exe("no-such-program-privatei.exe").is_none());
        assert!(super::browser_favicon("no-such-site.privatei.invalid").is_none());
    }

    #[test]
    fn explorer_icon_is_a_png() {
        let windir = std::env::var("SystemRoot").unwrap();
        let png = super::exe_icon(&format!("{windir}\\explorer.exe")).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert!(super::exe_icon("C:\\no\\such.exe").is_none());
    }
}

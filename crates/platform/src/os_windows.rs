use std::cell::Cell;
use std::sync::OnceLock;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::core::BOOL;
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

use crate::ForegroundWindow;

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

#[cfg(test)]
mod tests {
    #[test]
    fn explorer_icon_is_a_png() {
        let windir = std::env::var("SystemRoot").unwrap();
        let png = super::exe_icon(&format!("{windir}\\explorer.exe")).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert!(super::exe_icon("C:\\no\\such.exe").is_none());
    }
}

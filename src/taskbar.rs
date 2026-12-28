use crate::{apps::*, config, wallpaper::Rgba};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, Diagnostics::Debug::*, Memory::*, ProcessStatus::*, Registry::*, TaskScheduler::*, Threading::*, Variant::VARIANT},
        UI::{Accessibility::*, Controls::*, Shell::*, WindowsAndMessaging::*},
    },
};

// asked for by name, going through all windows takes much longer
pub fn bars() -> Vec<HWND> {
    let mut v = vec![];
    for c in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = None;
        while let Ok(h) = unsafe { FindWindowExW(None, last, c, None) } {
            // the list can change while we go through it
            if v.contains(&h) || v.len() > 32 {
                break;
            }
            v.push(h);
            last = Some(h);
        }
    }
    v
}

fn state() -> u32 {
    let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 }
}
fn set_state(s: u32) {
    unsafe {
        let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default(), lParam: LPARAM(s as isize), ..Default::default() };
        SHAppBarMessage(ABM_SETSTATE, &mut d);
    }
}

fn note() -> std::path::PathBuf {
    config::dir().join("windows-taskbar.txt")
}

// Explorer shows its taskbar again whenever something opens or blinks.
// So it is also made see-through: when it pops up, there is nothing to see or click.
const VEIL: i32 = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as i32;

fn veiled(h: HWND) -> bool {
    let mut a = 255;
    unsafe { GetWindowLongW(h, GWL_EXSTYLE) & VEIL == VEIL && GetLayeredWindowAttributes(h, None, Some(&mut a), None).is_ok() && a == 0 }
}
fn veil(h: HWND) {
    unsafe {
        SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) | VEIL);
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
    }
}
fn unveil(h: HWND, layered: bool) {
    unsafe {
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        let off = if layered { WS_EX_TRANSPARENT.0 as i32 } else { VEIL };
        SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) & !off);
        let _ = RedrawWindow(Some(h), None, None, RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
    }
}

// The old state is kept on disk so it can always be put back.
static HIDE: AtomicBool = AtomicBool::new(false);

pub fn hide() {
    HIDE.store(true, Ordering::Relaxed);
    // right after signing in Explorer may not have one yet, then this runs again
    if bars().is_empty() {
        return;
    }
    if !note().exists() {
        let layered = bars().first().is_some_and(|h| !veiled(*h) && unsafe { GetWindowLongW(*h, GWL_EXSTYLE) } & WS_EX_LAYERED.0 as i32 != 0);
        let _ = std::fs::write(note(), format!("{} {}", state(), layered as u8));
    }
    hide_again();
}

pub fn hide_again() {
    bars().into_iter().for_each(hide_one);
}
fn hide_one(h: HWND) {
    unsafe {
        if !veiled(h) {
            veil(h);
        }
        if IsWindowVisible(h).as_bool() {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

// hears about every window Explorer shows, and sends the taskbar away at once
pub fn watch() {
    thread_local!(static HOOK: std::cell::Cell<HWINEVENTHOOK> = const { std::cell::Cell::new(HWINEVENTHOOK(std::ptr::null_mut())) });
    unsafe extern "system" fn shown(_: HWINEVENTHOOK, _: u32, h: HWND, what: i32, _: i32, _: u32, _: u32) {
        if what == 0 && matches!(class(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") && HIDE.load(Ordering::Relaxed) {
            hide_one(h);
        }
    }
    unsafe {
        let mut pid = 0;
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), None) {
            GetWindowThreadProcessId(h, Some(&mut pid));
        }
        let old = HOOK.replace(SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(shown), pid, 0, WINEVENT_OUTOFCONTEXT));
        if !old.is_invalid() {
            let _ = UnhookWinEvent(old);
        }
    }
}

pub fn restore() {
    HIDE.store(false, Ordering::Relaxed);
    crate::toast::restore();
    let n = std::fs::read_to_string(note()).unwrap_or_default();
    let mut n = n.split_whitespace().map(|v| v.parse::<u32>().unwrap_or(0));
    let (was, layered) = (n.next(), n.next() == Some(1));
    let _ = std::fs::remove_file(note());
    for h in bars() {
        unveil(h, layered);
    }
    if let Some(s) = was {
        // older versions turned auto-hide on
        if s != state() {
            set_state(s);
        }
        give_space_back();
        crate::desktop::give_back();
    }
    for h in bars() {
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNA);
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

pub fn missing() -> bool {
    is_hidden_by_us() || bars().iter().any(|h| veiled(*h) || !unsafe { IsWindowVisible(*h) }.as_bool())
}

pub fn is_hidden_by_us() -> bool {
    note().exists()
}

// a tiny second process that brings the taskbar back if the bar dies
pub fn spawn_guard() {
    if let Ok(exe) = std::env::current_exe() {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new(exe).args(["--guard", &std::process::id().to_string()]).creation_flags(0x08000000).spawn();
    }
}

pub fn guard(pid: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, INFINITE);
            let _ = CloseHandle(p);
        }
        std::thread::sleep(std::time::Duration::from_millis(1500));
        // signing out: leave it hidden, so it doesn't show up first next time
        if GetSystemMetrics(SM_SHUTTINGDOWN) != 0 {
            return;
        }
        // a fresh bar may have taken over already
        if FindWindowW(w!("EdgelumeBar"), None).is_err() {
            if is_hidden_by_us() {
                restore();
            }
            crate::desktop::show_icons();
            crate::toast::restore();
        }
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const TASK: &str = "Edgelume";

// Windows holds normal startup programs back for many seconds, a sign-in task starts at once
pub fn autostart(on: bool) {
    if crate::dry(&format!("start with Windows {on}")) {
        return;
    }
    let exe = std::env::current_exe().unwrap_or_default().display().to_string();
    let ok = if on { set_task(TASK, &exe, "--bar") } else { drop_task(TASK) };
    unsafe {
        if on && ok.is_err() {
            let v: Vec<u16> = format!("\"{exe}\" --bar").encode_utf16().chain([0]).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Edgelume"), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Edgelume"));
        }
    }
}
fn in_run_list() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Edgelume"), RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}
pub fn autostart_on() -> bool {
    in_run_list() || tasks().is_ok_and(|f| unsafe { f.GetTask(&BSTR::from(TASK)).is_ok() })
}
// older versions were in the slow list
pub fn start_sooner() {
    if in_run_list() {
        autostart(true);
    }
}

fn tasks() -> Result<ITaskFolder> {
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let no = VARIANT::default();
        s.Connect(&no, &no, &no, &no)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}
fn set_task(name: &str, exe: &str, args: &str) -> Result<()> {
    let sid = crate::start::sid().ok_or(Error::empty())?;
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<RegistrationInfo><Description>Shows the Edgelume taskbar when you sign in</Description></RegistrationInfo>
<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers>
<Principals><Principal id="Me"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority></Settings>
<Actions Context="Me"><Exec><Command>{}</Command><Arguments>{}</Arguments></Exec></Actions>
</Task>"#,
        safe(exe),
        safe(args)
    );
    let no = VARIANT::default();
    unsafe { tasks()?.RegisterTask(&BSTR::from(name), &BSTR::from(xml), TASK_CREATE_OR_UPDATE.0, &no, &no, TASK_LOGON_INTERACTIVE_TOKEN, &no).map(drop) }
}
fn drop_task(name: &str) -> Result<()> {
    unsafe { tasks()?.DeleteTask(&BSTR::from(name), 0) }
}

fn info(m: HMONITOR) -> (RECT, RECT) {
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(m, &mut i);
    }
    (i.rcMonitor, i.rcWork)
}
// gives an edge the Windows taskbar sits on back to the screen, or to the taskbar
fn edge_of(m: HMONITOR, mon: RECT, work: &mut RECT, taken: bool) {
    for h in bars() {
        let mut r = RECT::default();
        unsafe {
            if MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) != m || GetWindowRect(h, &mut r).is_err() {
                continue;
            }
        }
        let flat = r.right - r.left > r.bottom - r.top;
        let first = if flat { r.top - mon.top < mon.bottom - r.bottom } else { r.left - mon.left < mon.right - r.right };
        match (flat, first) {
            (true, true) => work.top = if taken { r.bottom } else { mon.top },
            (true, false) => work.bottom = if taken { r.top } else { mon.bottom },
            (false, true) => work.left = if taken { r.right } else { mon.left },
            (false, false) => work.right = if taken { r.left } else { mon.right },
        }
    }
}

// Keeps maximized windows above the bar. Windows is not asked to tell everybody about it:
// the desktop would lay out all its icons again, with other gaps
pub fn reserve(mon: RECT, height: i32) {
    let m = unsafe { MonitorFromPoint(POINT { x: mon.left, y: mon.top }, MONITOR_DEFAULTTONEAREST) };
    let (mon, old) = info(m);
    let mut new = old;
    edge_of(m, mon, &mut new, false);
    new.bottom = mon.bottom - height;
    set_work(m, old, new);
}
fn give_space_back() {
    let auto = state() & ABS_AUTOHIDE != 0;
    let mut done = vec![];
    for h in bars() {
        let m = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
        if done.contains(&m) {
            continue;
        }
        done.push(m);
        let (mon, old) = info(m);
        let mut new = RECT { bottom: mon.bottom, ..old };
        edge_of(m, mon, &mut new, !auto);
        set_work(m, old, new);
    }
}
fn set_work(m: HMONITOR, old: RECT, new: RECT) {
    if old == new {
        return;
    }
    unsafe {
        let mut r = new;
        if SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut r as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_err() {
            return;
        }
        // windows that stood on the old edge follow it
        for h in all_windows() {
            let mut f = RECT::default();
            let mut r = RECT::default();
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || MonitorFromWindow(h, MONITOR_DEFAULTTONULL) != m {
                continue;
            }
            if GetWindowLongW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 == 0 || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
                continue;
            }
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut f as *mut _ as _, 16).is_err() || GetWindowRect(h, &mut r).is_err() {
                continue;
            }
            let snapped = (f.bottom - f.top) * 3 > old.bottom - old.top;
            if (f.bottom - old.bottom).abs() < 2 && (IsZoomed(h).as_bool() || snapped) {
                let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
                let _ = SetWindowPos(h, None, 0, 0, r.right - r.left, r.bottom - r.top + new.bottom - old.bottom, flags);
            }
        }
    }
}

// icons Windows itself puts in the tray. We have our own drawings for them
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Own {
    No,
    Net,
    Sound,
    Blue,
    Safe,
    Power,
    Eject,
    Meet,
}

#[derive(Clone)]
pub struct TrayIcon {
    pub hwnd: isize,
    pub id: u32,
    pub msg: u32,
    pub ver: u32,
    pub tip: String,
    pub img: Option<Arc<Rgba>>,
    pub path: String,
    pub own: Own,
    // the program it belongs to, for a big sharp icon
    pub exe: String,
}

// Windows 10 keeps tray icons in plain toolbars, so they can be read from there.
// Windows 11 draws them itself, so there we list the running apps it has written down.
pub fn tray_icons() -> Vec<TrayIcon> {
    from_toolbars().filter(|v| !v.is_empty()).unwrap_or_else(|| from_registry(w!("Control Panel\\NotifyIconSettings")))
}

fn from_registry(root: PCWSTR) -> Vec<TrayIcon> {
    let running = running();
    let mut out: Vec<TrayIcon> = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, root, None, KEY_READ, &mut k) != ERROR_SUCCESS {
            return out;
        }
        for i in 0..500 {
            let mut name = [0u16; 128];
            let mut n = 128;
            if RegEnumKeyExW(k, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            let mut b = [0u16; 520];
            let mut len = 1040u32;
            if RegGetValueW(k, PCWSTR(name.as_ptr()), w!("ExecutablePath"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut len)) != ERROR_SUCCESS {
                continue;
            }
            // paths may start with a folder id, so compare the end
            let p = String::from_utf16_lossy(&b[..(len as usize / 2).saturating_sub(1)]).to_lowercase();
            let tail = if p.starts_with('{') { p.split_once('}').map(|x| x.1).unwrap_or("") } else { &p };
            let Some(path) = running.iter().find(|r| !tail.is_empty() && r.to_lowercase().ends_with(tail)) else { continue };
            if out.iter().all(|t| t.path != *path) {
                let img = icon(path, 160).map(Arc::new);
                out.push(TrayIcon { hwnd: 0, id: 0, msg: 0, ver: 0, tip: app_name(path), img, path: path.clone(), own: Own::No, exe: path.clone() });
            }
        }
        let _ = RegCloseKey(k);
    }
    out
}

// full paths of every running program
fn running() -> Vec<String> {
    unsafe {
        let mut ids = [0u32; 4096];
        let mut n = 0;
        let _ = K32EnumProcesses(ids.as_mut_ptr(), std::mem::size_of_val(&ids) as u32, &mut n);
        let mut v = vec![];
        for id in &ids[..n as usize / 4] {
            if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, *id) {
                let mut b = [0u16; 520];
                let mut len = 520;
                if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut len).is_ok() {
                    v.push(String::from_utf16_lossy(&b[..len as usize]));
                }
                let _ = CloseHandle(p);
            }
        }
        v
    }
}

fn from_toolbars() -> Option<Vec<TrayIcon>> {
    unsafe {
        let tray = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        let notify = FindWindowExW(Some(tray), None, w!("TrayNotifyWnd"), None).ok()?;
        let mut bars = vec![];
        if let Ok(p) = FindWindowExW(Some(notify), None, w!("SysPager"), None) {
            if let Ok(t) = FindWindowExW(Some(p), None, w!("ToolbarWindow32"), None) {
                bars.push(t);
            }
        }
        if let Ok(o) = FindWindowW(w!("NotifyIconOverflowWindow"), None) {
            if let Ok(t) = FindWindowExW(Some(o), None, w!("ToolbarWindow32"), None) {
                bars.push(t);
            }
        }
        if bars.is_empty() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(tray, Some(&mut pid));
        let p = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ, false, pid).ok()?;
        let mem = VirtualAllocEx(p, None, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        let mut out = vec![];
        if !mem.is_null() {
            for t in bars {
                let n = SendMessageW(t, TB_BUTTONCOUNT, None, None).0;
                for i in 0..n.min(80) {
                    if SendMessageW(t, TB_GETBUTTON, Some(WPARAM(i as usize)), Some(LPARAM(mem as isize))).0 == 0 {
                        continue;
                    }
                    let mut b = [0u8; 32];
                    if ReadProcessMemory(p, mem, b.as_mut_ptr() as _, 32, None).is_err() {
                        continue;
                    }
                    let u = |a: &[u8], i: usize| u64::from_le_bytes(a[i..i + 8].try_into().unwrap());
                    let (data, text) = (u(&b, 16), u(&b, 24));
                    let mut d = [0u8; 40];
                    if data == 0 || ReadProcessMemory(p, data as _, d.as_mut_ptr() as _, 40, None).is_err() {
                        continue;
                    }
                    let w = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap());
                    let hwnd = u(&d, 0) as isize;
                    if !IsWindow(Some(HWND(hwnd as _))).as_bool() {
                        continue;
                    }
                    let mut tip = [0u16; 128];
                    if text > 0xffff {
                        let _ = ReadProcessMemory(p, text as _, tip.as_mut_ptr() as _, 256, None);
                    }
                    let len = tip.iter().position(|c| *c == 0).unwrap_or(0);
                    let tip = String::from_utf16_lossy(&tip[..len]);
                    let img = from_hicon(HICON(u(&d, 24) as _)).map(Arc::new);
                    let (own, exe) = whose(HWND(hwnd as _), w(8), &tip);
                    out.push(TrayIcon { hwnd, id: w(8), msg: w(12), ver: w(20), tip, img, path: String::new(), own, exe });
                }
            }
            let _ = VirtualFreeEx(p, mem, 0, MEM_RELEASE);
        }
        let _ = CloseHandle(p);
        // a program with several icons shows something in each of them, so those keep their own pictures
        let many: Vec<String> = out.iter().map(|t: &TrayIcon| t.exe.clone()).collect();
        for t in &mut out {
            if many.iter().filter(|e| **e == t.exe).count() > 1 {
                t.exe.clear();
            }
        }
        Some(out)
    }
}

fn whose(h: HWND, id: u32, tip: &str) -> (Own, String) {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let exe = of_process(pid).map(|p| p.1).unwrap_or_default();
    let low = exe.to_lowercase();
    if low.ends_with("\\securityhealthsystray.exe") {
        return (Own::Safe, exe);
    }
    if !low.ends_with("\\explorer.exe") {
        return (Own::No, exe);
    }
    let c = class(h);
    let own = match c.as_str() {
        "BluetoothNotificationAreaIconWindowClass" => Own::Blue,
        "SystemTray_Main" if tip.contains('%') => Own::Power,
        "SystemTray_Main" => Own::Eject,
        "TrayNotifyWnd" => Own::Meet,
        c if c.starts_with("ATL:") && id == 100 => Own::Sound,
        c if c.starts_with("ATL:") => Own::Net,
        _ => Own::No,
    };
    (own, String::new())
}

pub fn tray_click(t: &TrayIcon, right: bool, double: bool) {
    if crate::dry("tray icon") {
        return;
    }
    if !t.path.is_empty() {
        return run(&t.path);
    }
    unsafe {
        let h = HWND(t.hwnd as _);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let send = |m: u32| {
            let (w, l) = if t.ver >= 4 { ((p.x as u16 as usize) | ((p.y as u16 as usize) << 16), (m & 0xffff) as isize | ((t.id as isize) << 16)) } else { (t.id as usize, m as isize) };
            let _ = PostMessageW(Some(h), t.msg, WPARAM(w), LPARAM(l));
        };
        if right {
            send(WM_RBUTTONDOWN);
            send(WM_RBUTTONUP);
            if t.ver >= 3 {
                send(WM_CONTEXTMENU);
            }
        } else {
            send(WM_LBUTTONDOWN);
            send(WM_LBUTTONUP);
            if t.ver >= 3 {
                send(NIN_SELECT);
            }
            if double {
                send(WM_LBUTTONDBLCLK);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // saves the tray icons of this PC to look at them
    #[test]
    #[ignore]
    fn dump_tray() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        for (n, t) in tray_icons().iter().enumerate() {
            println!("{n} {:?} exe {:?} img {:?}", t.own, t.exe, t.img.as_ref().map(|i| (i.w, i.h)));
            for (k, r) in [("a", t.img.clone()), ("b", icon(&t.exe, 256).map(Arc::new))] {
                let Some(r) = r else { continue };
                let out: Vec<u8> = [r.w, r.h].iter().flat_map(|v| v.to_le_bytes()).chain(r.px.iter().copied()).collect();
                std::fs::write(format!("{}{n}{k}", std::env::var("EDGELUME_OUT").unwrap()), out).unwrap();
            }
        }
    }
    // a pretend copy of the Windows 11 list, removed again at the end
    #[test]
    fn eleven() {
        let me = std::env::current_exe().unwrap().display().to_string();
        let root = w!("Software\\EdgelumeTest");
        unsafe {
            let tail: String = me.chars().skip(2).collect();
            for (i, p) in [me.clone(), format!("{{6D809377-6AF0-444B-8957-A3773F02200E}}{tail}"), "C:\\not\\running.exe".into()].iter().enumerate() {
                let v: Vec<u16> = p.encode_utf16().chain([0]).collect();
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("Software\\EdgelumeTest\\{i}")), w!("ExecutablePath"), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2);
            }
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let v = from_registry(root);
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, root);
            assert_eq!(v.len(), 1);
            assert_eq!(v[0].path.to_lowercase(), me.to_lowercase());
        }
    }
    // makes a sign-in task that does nothing, and removes it again
    #[test]
    fn sign_in_task() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let name = format!("Edgelume test {}", std::process::id());
        let find = || unsafe { tasks().unwrap().GetTask(&BSTR::from(&name)) };
        set_task(&name, "C:\\Tools & <more>\\nothing.exe", "--bar").unwrap();
        let mut path = BSTR::default();
        unsafe { find().unwrap().Definition().unwrap().Actions().unwrap().get_Item(1).unwrap().cast::<IExecAction>().unwrap().Path(&mut path).unwrap() };
        drop_task(&name).unwrap();
        assert!(find().is_err());
        assert_eq!(path.to_string(), "C:\\Tools & <more>\\nothing.exe");
    }
}

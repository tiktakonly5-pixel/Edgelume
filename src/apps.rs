use crate::{config::Pin, wallpaper::Rgba};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{mpsc::*, Arc, Condvar, Mutex, OnceLock},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*, Imaging::*},
        Storage::{EnhancedStorage::*, FileSystem::*, Packaging::Appx::*},
        System::{Com::*, LibraryLoader::*, Registry::*, Threading::*},
        UI::{
            Shell::{PropertiesSystem::*, *},
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, PartialEq, Debug)]
pub struct Win {
    pub hwnd: isize,
    pub key: String,
    pub title: String,
}

#[derive(Clone, Debug)]
pub struct StartApp {
    pub name: String,
    pub low: String,
    pub path: String,
    // how often it was started, Windows counts that
    pub runs: u32,
    // "cmd" for cmd.exe
    pub exe: String,
}

#[derive(Default)]
pub struct Apps {
    pub wins: Vec<Win>,
    pub names: HashMap<String, (String, String)>,
    pub icons: HashMap<String, Option<Arc<Rgba>>>,
    pub index: Vec<StartApp>,
}

enum Req {
    Scan,
    Run(String, &'static str),
}

pub static APPS: Mutex<Option<Apps>> = Mutex::new(None);
static REQ: OnceLock<Mutex<Sender<Req>>> = OnceLock::new();
// icons still to load, the last one goes first
static ICONS: (Mutex<Vec<(String, String)>>, Condvar) = (Mutex::new(vec![]), Condvar::new());

pub fn with<T>(f: impl FnOnce(&mut Apps) -> T) -> T {
    f(APPS.lock().unwrap().get_or_insert_with(Apps::default))
}

fn req(r: Req) {
    if let Some(t) = REQ.get() {
        let _ = t.lock().unwrap().send(r);
    }
}
pub fn scan() {
    req(Req::Scan)
}
pub fn want_icon(key: &str, path: &str) {
    let mut v = ICONS.0.lock().unwrap();
    // what is on the screen now comes before what was scrolled away
    if v.last().is_some_and(|x| x.0 == key) {
        return;
    }
    v.retain(|x| x.0 != key);
    v.push((key.into(), path.into()));
    ICONS.1.notify_one();
}
// loads the icons of all apps while nothing else is wanted, so the long list has them at once
pub fn all_icons() {
    let list: Vec<(String, String)> = with(|a| a.index.iter().map(|s| (format!("find:{}", s.path), s.path.clone())).filter(|s| !a.icons.contains_key(&s.0)).collect());
    let mut v = ICONS.0.lock().unwrap();
    let new: Vec<_> = list.into_iter().rev().filter(|s| !v.iter().any(|x| x.0 == s.0)).collect();
    v.splice(0..0, new);
    ICONS.1.notify_one();
}
pub fn run(path: &str) {
    req(Req::Run(path.into(), "open"))
}
pub fn run_as_admin(path: &str) {
    req(Req::Run(path.into(), "runas"))
}
pub fn show_in_folder(path: &str) {
    req(Req::Run(target(path).map(|t| t.0).unwrap_or(path.into()), "folder"))
}

fn launch(path: &str, how: &str) {
    let (mut file, mut args) = (real(path), String::new());
    if how == "folder" {
        (file, args) = ("explorer.exe".into(), format!("/select,\"{file}\""));
    } else if how == "runas" {
        (file, args) = target(path).unwrap_or((file, args));
    }
    let verb = HSTRING::from(if how == "folder" { "open" } else { how });
    unsafe { ShellExecuteW(None, &verb, &HSTRING::from(file), &HSTRING::from(args), None, SW_SHOWNORMAL) };
}

// Discord and friends live in a folder that is renamed with every update.
// They are kept as folder\name.exe, and this finds the newest real one
pub fn real(path: &str) -> String {
    let p = Path::new(path);
    if path.starts_with("shell:") || path.contains("//") || !path.to_lowercase().ends_with(".exe") || p.exists() {
        return path.into();
    }
    let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else { return path.into() };
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("app-"))
        .map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.path().join(name)))
        .filter(|e| e.1.exists())
        .collect();
    v.sort();
    v.pop().map(|e| e.1.display().to_string()).unwrap_or(path.into())
}
fn steady(exe: &str) -> String {
    let p = Path::new(exe);
    let (Some(name), Some(dir)) = (p.file_name(), p.parent()) else { return exe.into() };
    match dir.parent() {
        Some(root) if dir.file_name().is_some_and(|d| d.to_string_lossy().starts_with("app-")) && root.join("Update.exe").exists() => root.join(name).display().to_string(),
        _ => exe.into(),
    }
}

// the program and arguments behind an entry of the apps folder
pub fn target(path: &str) -> Option<(String, String)> {
    if !path.starts_with("shell:") {
        return Some((real(path), String::new()));
    }
    unsafe {
        let i: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let get = |fmt: u128, pid: u32| {
            let p = i.GetString(&PROPERTYKEY { fmtid: GUID::from_u128(fmt), pid }).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s.filter(|s| !s.is_empty())
        };
        let exe = get(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25, 2)?;
        Some((exe, get(0x436F2667_14E2_4FEB_B30A_146C53B5B674, 100).unwrap_or_default()))
    }
}

// makes a bar pin out of an entry of the apps folder, with the key its windows will have
pub fn pin_of(name: &str, path: &str) -> Pin {
    let id = path.trim_start_matches("shell:AppsFolder\\");
    let mut key = path.to_lowercase();
    if path.starts_with("shell:") {
        key = format!("id:{}", id.to_lowercase());
        if !id.contains('!') {
            if let Some((exe, args)) = target(path) {
                key = exe.to_lowercase();
                if let Some(real) = args.split("--processStart").nth(1).and_then(|a| a.split_whitespace().next()) {
                    key = Path::new(&exe).with_file_name(real.trim_matches('"')).display().to_string().to_lowercase();
                }
            }
        }
    }
    Pin { key, name: name.into(), path: path.into() }
}

pub fn start() {
    let (tx, rx) = channel();
    let _ = REQ.set(Mutex::new(tx));
    let _ = std::thread::Builder::new().name("apps".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut cache = HashMap::new();
        while let Ok(r) = rx.recv() {
            match r {
                Req::Scan => {
                    let v = windows_now(&mut cache);
                    let new = with(|a| {
                        let c = a.wins != v;
                        a.wins = v;
                        c
                    });
                    if new {
                        crate::live::poke();
                    }
                }
                Req::Run(p, how) if crate::dry(&format!("{how} {p}")) => {}
                Req::Run(p, how) => {
                    std::thread::spawn(move || {
                        unsafe {
                            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                        }
                        launch(&p, how)
                    });
                }
            }
        }
    });
    let _ = std::thread::Builder::new().name("icons".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut told = std::time::Instant::now();
        loop {
            let mut v = ICONS.0.lock().unwrap();
            while v.is_empty() {
                v = ICONS.1.wait(v).unwrap();
            }
            let (k, p) = v.pop().unwrap();
            let last = v.is_empty();
            drop(v);
            let list = k.starts_with("find:");
            if !with(|a| a.icons.contains_key(&k)) {
                // a long list must not slow down what moves on the screen
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), if list { THREAD_PRIORITY_BELOW_NORMAL } else { THREAD_PRIORITY_NORMAL });
                }
                // lists show icons small, so they need less memory
                let i = icon(&p, if list { 72 } else { 160 }).map(Arc::new);
                with(|a| a.icons.insert(k, i));
            } else if !last {
                continue;
            }
            // each call paints the bars, so many icons share one
            if !list {
                crate::live::poke();
            } else if last || told.elapsed().as_millis() > 120 {
                told = std::time::Instant::now();
                crate::live::poke_key(crate::live::WM_LIVE, 1);
            }
        }
    });
    reindex();
}

// reads the list of installed apps again, it takes a moment
pub fn reindex() {
    let _ = std::thread::Builder::new().name("index".into()).spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if let Ok(v) = start_apps() {
            with(|a| a.index = v);
            crate::live::poke();
        }
    });
}

// Old installers write Cyrillic names with the wrong letters: "Çîâ" is really "Зов"
pub fn mend(s: &str) -> String {
    let odd = |c: char| ('\u{C0}'..='\u{FF}').contains(&c);
    if !s.split(|c: char| !c.is_alphanumeric()).any(|w| w.chars().count() > 2 && w.chars().all(odd)) {
        return s.into();
    }
    s.chars()
        .map(|c| match c {
            c if odd(c) => char::from_u32(c as u32 - 0xC0 + 0x410).unwrap_or(c),
            '¨' => 'Ё',
            '¸' => 'ё',
            '²' => 'І',
            '³' => 'і',
            '¯' => 'Ї',
            '¿' => 'ї',
            'ª' => 'Є',
            'º' => 'є',
            c => c,
        })
        .collect()
}

// manuals, web links and folders are in the list too, but they are not apps
fn is_app(low: &str, id: &str) -> bool {
    let id = id.to_lowercase();
    let doc = [".html", ".htm", ".chm", ".pdf", ".txt", ".rtf", ".url", ".md", ".ini", ".log"].iter().any(|e| id.ends_with(e));
    let folder = id.contains('\\') && !id.rsplit('\\').next().unwrap_or("").contains('.');
    !(doc || folder || id.starts_with("http") || low.contains("uninstall") || low.starts_with("remove "))
}

// how often each app was started, Explorer keeps count
fn runs() -> HashMap<String, u32> {
    let mut out = HashMap::new();
    unsafe {
        let mut k = HKEY::default();
        let at = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist\\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\\Count");
        if RegOpenKeyExW(HKEY_CURRENT_USER, at, None, KEY_READ, &mut k) != ERROR_SUCCESS {
            return out;
        }
        for i in 0..4000 {
            let mut n = [0u16; 600];
            let mut b = [0u8; 200];
            let (mut nl, mut bl) = (600u32, 200u32);
            match RegEnumValueW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut nl, None, None, Some(b.as_mut_ptr()), Some(&mut bl)) {
                ERROR_SUCCESS if bl >= 8 => {
                    let turn = |c: char| match c {
                        'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
                        'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
                        c => c,
                    };
                    let id: String = String::from_utf16_lossy(&n[..nl as usize]).chars().map(turn).collect();
                    out.insert(id.to_lowercase(), u32::from_le_bytes([b[4], b[5], b[6], b[7]]));
                }
                ERROR_SUCCESS | ERROR_MORE_DATA => {}
                _ => break,
            }
        }
        let _ = RegCloseKey(k);
    }
    out
}

// what people type for tools that hide their file name
const SHORT: &[(&str, &str)] = &[
    ("command prompt", "cmd"),
    ("registry editor", "regedit"),
    ("task manager", "taskmgr"),
    ("calculator", "calc"),
    ("file explorer", "explorer"),
    ("paint", "mspaint"),
    ("control panel", "control"),
    ("snipping tool", "snippingtool"),
    ("system configuration", "msconfig"),
    ("terminal", "wt"),
    ("windows terminal", "wt"),
    ("visual studio code", "code"),
];

fn exe_name(low: &str, id: &str) -> String {
    if let Some(s) = SHORT.iter().find(|s| s.0 == low) {
        return s.1.into();
    }
    let f = id.rsplit('\\').next().unwrap_or("").to_lowercase();
    [".exe", ".msc", ".cpl"].iter().find_map(|e| f.strip_suffix(e)).unwrap_or("").into()
}

// a program somebody typed by its file name, like in the Run box
pub fn typed(q: &str) -> Option<(String, String)> {
    if q.len() < 2 || !q.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return None;
    }
    let stem = q.strip_suffix(".exe").unwrap_or(q);
    let win = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()));
    let ends: &[&str] = if q.ends_with(".msc") || q.ends_with(".cpl") { &[""] } else { &[".exe", ".msc", ".cpl"] };
    let own = ends.iter().flat_map(|e| [win.join("System32").join(format!("{stem}{e}")), win.join(format!("{stem}{e}"))]).find(|p| p.is_file());
    let path = own.map(|p| p.display().to_string()).or_else(|| {
        // programs can register a short name
        let k = HSTRING::from(format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{stem}.exe"));
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|r| unsafe {
            let (mut b, mut n) = ([0u16; 520], 1040u32);
            let ok = RegGetValueW(r, &k, PCWSTR::null(), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) == ERROR_SUCCESS;
            ok.then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]).trim_matches('"').to_string()).filter(|p| Path::new(p).is_file())
        })
    })?;
    Some((Path::new(&path).file_name()?.to_string_lossy().to_string(), path))
}

pub fn start_apps() -> Result<Vec<StartApp>> {
    unsafe {
        let f: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let e: IEnumShellItems = f.BindToHandler(None, &BHID_EnumItems)?;
        let mut out: Vec<StartApp> = vec![];
        let (runs, mut seen) = (runs(), HashSet::new());
        loop {
            let mut it = [None];
            if e.Next(&mut it, None).is_err() {
                break;
            }
            let Some(i) = it[0].take() else { break };
            let s = |k| i.GetDisplayName(k).ok().and_then(|p| {
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as _));
                s
            });
            if let (Some(name), Some(id)) = (s(SIGDN_NORMALDISPLAY), s(SIGDN_PARENTRELATIVEPARSING)) {
                let name = mend(&name);
                let low = name.to_lowercase();
                if is_app(&low, &id) && seen.insert(id.to_lowercase()) {
                    let runs = runs.get(&id.to_lowercase()).copied().unwrap_or(0);
                    let exe = exe_name(&low, &id);
                    out.push(StartApp { low, name, path: format!("shell:AppsFolder\\{id}"), runs, exe });
                }
            }
        }
        out.sort_by(|a, b| a.low.cmp(&b.low));
        Ok(out)
    }
}

pub fn title(h: HWND) -> String {
    let mut b = [0u16; 300];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}
pub fn class(h: HWND) -> String {
    let mut b = [0u16; 120];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}

// the same rules Windows uses for its own taskbar
fn on_taskbar(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if ex.contains(WS_EX_APPWINDOW) {
            return !cloaked(h);
        }
        if ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
            return false;
        }
        !cloaked(h)
    }
}
pub fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as _, 4);
    }
    c != 0
}

fn window_id(h: HWND) -> Option<String> {
    unsafe {
        let s: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = s.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
        (!v.is_empty()).then_some(v)
    }
}

// key and launch path of the app in this window
pub fn who(h: HWND) -> Option<(String, String)> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    owner(h, pid)
}
// key and launch path of the app that owns a window
fn owner(h: HWND, pid: u32) -> Option<(String, String)> {
    if class(h) == "ApplicationFrameWindow" {
        return window_id(h).map(store);
    }
    let web = window_id(h).filter(|i| i.contains("_crx_"));
    if let Some(i) = web {
        return Some(store(i));
    }
    of_process(pid)
}

fn store(id: String) -> (String, String) {
    (format!("id:{}", id.to_lowercase()), format!("shell:AppsFolder\\{id}"))
}

pub fn of_process(pid: u32) -> Option<(String, String)> {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return locked_process(pid).map(|e| (e.to_lowercase(), e));
        };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let exe = String::from_utf16_lossy(&b[..n as usize]);
        let mut id = None;
        if exe.contains("\\WindowsApps\\") {
            let mut b = [0u16; 512];
            let mut n = b.len() as u32;
            if GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS {
                id = Some(String::from_utf16_lossy(&b[..n as usize - 1]));
            }
        }
        let _ = CloseHandle(p);
        if let Some(i) = id {
            return Some(store(i));
        }
        ok.then(|| steady(&exe)).map(|e| (e.to_lowercase(), e))
    }
}

// Services do not let us look at them, but Windows still tells where their program is
fn locked_process(pid: u32) -> Option<String> {
    #[repr(C)]
    struct Ask {
        pid: usize,
        len: u16,
        max: u16,
        text: *mut u16,
    }
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("ntdll.dll")).ok()?, s!("NtQuerySystemInformation"))?;
        let f: extern "system" fn(u32, *mut Ask, u32, *mut u32) -> i32 = std::mem::transmute(f);
        let mut b = [0u16; 1024];
        let mut a = Ask { pid: pid as usize, len: 0, max: 2046, text: b.as_mut_ptr() };
        if f(88, &mut a, std::mem::size_of::<Ask>() as u32, std::ptr::null_mut()) != 0 {
            return None;
        }
        // \Device\HarddiskVolume3\... -> C:\...
        let s = String::from_utf16_lossy(&b[..a.len as usize / 2]);
        for c in b'A'..=b'Z' {
            let d = [c as u16, b':' as u16, 0];
            let mut t = [0u16; 300];
            let n = QueryDosDeviceW(PCWSTR(d.as_ptr()), Some(&mut t)) as usize;
            let t = String::from_utf16_lossy(&t[..n]);
            let t = t.split('\0').next().unwrap_or("");
            if let Some(r) = s.strip_prefix(t).filter(|r| !t.is_empty() && r.starts_with('\\')) {
                return Some(format!("{}:{r}", c as char));
            }
        }
        None
    }
}

// from the front to the back
pub fn all_windows() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
    }
    all
}

// open windows, the last used ones first
pub fn by_use(used: &[isize], front: isize) -> Vec<Win> {
    let known = with(|a| a.wins.clone());
    let me = std::process::id();
    let mut out: Vec<Win> = all_windows()
        .into_iter()
        .filter(|h| on_taskbar(*h))
        .filter_map(|h| {
            let n = h.0 as isize;
            if let Some(w) = known.iter().find(|w| w.hwnd == n) {
                return Some(Win { title: title(h), ..w.clone() });
            }
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            let (key, path) = owner(h, pid).filter(|_| pid != me)?;
            if with(|a| !a.names.contains_key(&key)) {
                let name = app_name(&path);
                with(|a| a.names.insert(key.clone(), (name, path)));
            }
            Some(Win { hwnd: n, key, title: title(h) })
        })
        .collect();
    out.sort_by_key(|w| if w.hwnd == front { 0 } else { used.iter().position(|u| *u == w.hwnd).map(|i| i + 1).unwrap_or(usize::MAX) });
    out
}

fn windows_now(cache: &mut HashMap<(isize, u32), (String, String)>) -> Vec<Win> {
    let all = all_windows();
    let me = std::process::id();
    let mut out = vec![];
    for h in all {
        if !on_taskbar(h) {
            continue;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid == me {
            continue;
        }
        let k = (h.0 as isize, pid);
        if !cache.contains_key(&k) {
            let Some(o) = owner(h, pid) else { continue };
            cache.insert(k, o);
        }
        let (key, path) = cache[&k].clone();
        if with(|a| !a.names.contains_key(&key)) {
            let n = app_name(&path);
            with(|a| a.names.insert(key.clone(), (n, path)));
        }
        out.push(Win { hwnd: h.0 as isize, key, title: title(h) });
    }
    // keep a steady order, EnumWindows sorts by what was used last
    out.sort_by_key(|w| w.hwnd);
    out
}

pub fn app_name(path: &str) -> String {
    mend(&app_name_of(&real(path)))
}
fn app_name_of(path: &str) -> String {
    let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if path.starts_with("shell:") {
        let r = (|| -> Result<String> {
            unsafe {
                let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
                Ok(i.GetDisplayName(SIGDN_NORMALDISPLAY)?.to_string()?)
            }
        })();
        return r.unwrap_or(stem);
    }
    if path.to_lowercase().ends_with(".lnk") {
        return stem;
    }
    unsafe {
        let p = HSTRING::from(path);
        let n = GetFileVersionInfoSizeW(&p, None);
        if n > 0 {
            let mut b = vec![0u8; n as usize];
            if GetFileVersionInfoW(&p, None, n, b.as_mut_ptr() as _).is_ok() {
                let (mut q, mut l) = (std::ptr::null_mut(), 0u32);
                if VerQueryValueW(b.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut q, &mut l).as_bool() && l >= 4 {
                    let t = *(q as *const [u16; 2]);
                    let k = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]));
                    if VerQueryValueW(b.as_ptr() as _, &k, &mut q, &mut l).as_bool() && l > 1 {
                        let s = String::from_utf16_lossy(std::slice::from_raw_parts(q as *const u16, l as usize - 1));
                        let s = s.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string();
                        if !s.is_empty() && s.len() < 48 {
                            return s;
                        }
                    }
                }
            }
        }
    }
    stem
}

pub fn icon(path: &str, size: u32) -> Option<Rgba> {
    let path = &real(path);
    let store = path.starts_with("shell:AppsFolder\\");
    if store {
        if let Some(r) = store_logo(path) {
            return trim(&r, size);
        }
    }
    unsafe {
        let i: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let get = |n: i32| {
            let b = i.GetImage(SIZE { cx: n, cy: n }, SIIGBF_ICONONLY).ok()?;
            let r = from_hbitmap(b);
            let _ = DeleteObject(b.into());
            r
        };
        let mut r = get(256)?;
        if framed(&r) {
            r = get(48)?;
        }
        if store {
            unplate(&mut r);
        }
        trim(&r, size)
    }
}

// old programs only have small icons. Windows puts those in the middle of an empty box with a thin line around
fn framed(r: &Rgba) -> bool {
    let n = r.w as usize;
    if n < 100 || r.h != r.w {
        return false;
    }
    let a = |x: usize, y: usize| r.px[(y * n + x) * 4 + 3];
    let ring = |d: usize| (n / 8..n - n / 8).step_by(4).flat_map(move |i| [(i, d), (i, n - 1 - d), (d, i), (n - 1 - d, i)]);
    (0..4).any(|d| ring(d).all(|p| a(p.0, p.1) > 24)) && (6..24).step_by(6).all(|d| ring(d).all(|p| a(p.0, p.1) < 24))
}

// Windows puts store app logos on a coloured square. The app's folder has them without it
fn store_logo(path: &str) -> Option<Rgba> {
    let (dir, logo, wic) = unsafe {
        let i: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let get = |fmt: u128, pid: u32| {
            let p = i.GetString(&PROPERTYKEY { fmtid: GUID::from_u128(fmt), pid }).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s
        };
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        (get(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3, 15)?, get(0x86D40B4D_9069_443C_819A_2A54090DCCEC, 2)?, wic)
    };
    let full = std::path::Path::new(&dir).join(logo);
    let stem = full.file_stem()?.to_string_lossy().to_lowercase() + ".targetsize-";
    let mut best: Option<(u32, String)> = None;
    for e in std::fs::read_dir(full.parent()?).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let Some((size, "altform-unplated.png")) = n.strip_prefix(&stem).and_then(|r| r.split_once('_')) else { continue };
        let size: u32 = size.parse().unwrap_or(0);
        if best.as_ref().is_none_or(|b| size > b.0) {
            best = Some((size, e.path().to_string_lossy().to_string()));
        }
    }
    let (size, file) = best?;
    (size >= 48).then(|| crate::wallpaper::decode(&wic, &file, 256).ok())?
}

// takes away a one-colour square behind a logo
fn unplate(r: &mut Rgba) {
    let (w, n) = (r.w as usize, r.px.len() / 4);
    let at = |i: usize| [r.px[i * 4], r.px[i * 4 + 1], r.px[i * 4 + 2], r.px[i * 4 + 3]];
    let c = at(0);
    // some are drawn a little uneven
    let far = |p: [u8; 4]| (0..4).map(|i| p[i].abs_diff(c[i])).max().unwrap_or(0) as f32;
    if c[3] == 255 && [w - 1, n - w, n - 1].iter().all(|i| far(at(*i)) < 8.0) {
        for p in r.px.chunks_exact_mut(4) {
            let k = ((far([p[0], p[1], p[2], p[3]]) - 16.0) / 44.0).clamp(0.0, 1.0);
            p.iter_mut().for_each(|v| *v = (*v as f32 * k) as u8);
        }
    }
}

pub fn from_hbitmap(b: HBITMAP) -> Option<Rgba> {
    unsafe {
        let mut m = BITMAP::default();
        GetObjectW(b.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _));
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let solid = px.chunks_exact(4).all(|p| p[3] == 0);
        let raw = px.chunks_exact(4).any(|p| p[0].max(p[1]).max(p[2]) > p[3]) && !solid;
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2);
            if solid {
                p[3] = 255;
            } else if raw {
                let a = p[3] as u32;
                for c in 0..3 {
                    p[c] = (p[c] as u32 * a / 255) as u8;
                }
            }
        }
        Some(Rgba { w: w as u32, h: h as u32, px })
    }
}

pub fn from_hicon(h: HICON) -> Option<Rgba> {
    unsafe {
        let mut i = ICONINFO::default();
        GetIconInfo(h, &mut i).ok()?;
        let r = from_hbitmap(i.hbmColor);
        let _ = DeleteObject(i.hbmColor.into());
        let _ = DeleteObject(i.hbmMask.into());
        r
    }
}

// cut empty borders and scale to a square, so every icon looks equally big
pub fn trim(s: &Rgba, size: u32) -> Option<Rgba> {
    let (w, h) = (s.w as usize, s.h as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if s.px[(y * w + x) * 4 + 3] > 24 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 <= x0 {
        return None;
    }
    // big ones get smaller, small ones stay as they are
    let side = (x1 - x0).max(y1 - y0);
    let size = size.min(side as u32);
    let half = side as f32 / 2.0;
    let px = crate::art::resize(&s.px, w, h, (x0 + x1) as f32 / 2.0 - half, (y0 + y1) as f32 / 2.0 - half, side as f32, size as usize);
    Some(Rgba { w: size, h: size, px })
}

// what the user has pinned to the Windows taskbar, in the same order
pub fn windows_pins() -> Vec<Pin> {
    let dir = std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let blob = unsafe {
        let k = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband");
        let mut n = 0u32;
        let _ = RegGetValueW(HKEY_CURRENT_USER, k, w!("Favorites"), RRF_RT_REG_BINARY, None, None, Some(&mut n));
        let mut b = vec![0u8; n as usize];
        let _ = RegGetValueW(HKEY_CURRENT_USER, k, w!("Favorites"), RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut n));
        b
    };
    let find = |s: &str| {
        let u: Vec<u8> = s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        blob.windows(u.len()).position(|w| w == u).unwrap_or(usize::MAX)
    };
    let mut v: Vec<(usize, Pin)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let f = p.file_name()?.to_string_lossy().to_string();
            if !f.to_lowercase().ends_with(".lnk") {
                return None;
            }
            let mut n = pin_from(&p.to_string_lossy())?;
            n.name = p.file_stem()?.to_string_lossy().to_string();
            Some((find(&f), n))
        })
        .collect();
    // store apps only live in the registry blob
    for off in 0..2 {
        let u: Vec<u16> = blob.get(off..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let mut i = 0;
        while i < u.len() {
            let s = i;
            while i < u.len() && (33..127).contains(&u[i]) {
                i += 1;
            }
            if i - s > 16 {
                let t = String::from_utf16_lossy(&u[s..i]);
                if let Some(b) = t.find('!') {
                    if b > 14 && t.as_bytes()[b - 14] == b'_' && !t.contains('\\') && !v.iter().any(|x| x.1.path.ends_with(&t)) {
                        let path = format!("shell:AppsFolder\\{t}");
                        v.push((s * 2 + off, Pin { key: format!("id:{}", t.to_lowercase()), name: app_name(&path), path }));
                    }
                }
            }
            i += 1;
        }
    }
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

pub fn pin_from(path: &str) -> Option<Pin> {
    if !path.to_lowercase().ends_with(".lnk") {
        return Some(Pin { key: path.to_lowercase(), name: app_name(path), path: path.into() });
    }
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        let _ = l.GetPath(&mut b, std::ptr::null_mut(), 0);
        let n = b.iter().position(|c| *c == 0).unwrap_or(0);
        let mut t = String::from_utf16_lossy(&b[..n]).to_lowercase();
        if t.is_empty() || t.contains("\\windowsapps\\") {
            let id = l.cast::<IPropertyStore>().ok().and_then(|s| s.GetValue(&PKEY_AppUserModel_ID).ok()).map(|v| v.to_string()).unwrap_or_default();
            t = if id.contains('!') { format!("id:{}", id.to_lowercase()) } else { t };
        }
        let name = Path::new(path).file_stem()?.to_string_lossy().to_string();
        if t.ends_with("\\update.exe") {
            // the real program is in the arguments
            let mut b = [0u16; 512];
            let _ = l.GetArguments(&mut b);
            let a = String::from_utf16_lossy(&b).to_lowercase();
            if let Some(x) = a.split("--processstart").nth(1).and_then(|a| a.trim_matches(['\0', ' ']).split_whitespace().next()) {
                t = Path::new(&t).with_file_name(x.trim_matches(['"', '\0'])).display().to_string();
            }
        }
        if t.is_empty() {
            let w = std::env::var("WINDIR").unwrap_or("C:\\Windows".into()).to_lowercase();
            t = format!("{w}\\explorer.exe");
            return Some(Pin { key: t.clone(), name, path: t });
        }
        Some(Pin { key: t, name, path: path.into() })
    }
}

pub fn activate(h: isize) {
    if crate::dry("bring window to front") {
        return;
    }
    go(h, false)
}
fn go(h: isize, bring: bool) {
    // on its way out it is still open for a moment
    let here = !unsafe { IsIconic(HWND(h as _)).as_bool() } && crate::fly::heads(h) != Some(true);
    if here || !crate::fly::ask(h, false, bring) {
        activate_now(h, bring);
    }
}
// without a trip out of the icon
pub fn activate_now(h: isize, bring: bool) {
    if bring && !crate::testing() {
        crate::bar::fresh_input();
    }
    let h = HWND(h as _);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        if !SetForegroundWindow(h).as_bool() {
            SwitchToThisWindow(h, true);
        }
    }
}
// the same, but we are not the program that is in use right now
pub fn bring(h: isize) {
    if !crate::dry("bring window to front") {
        go(h, true);
    }
}
// what a click on its icon does: true = it goes away. A window on its way turns around
pub fn leaves(h: isize, front: bool) -> bool {
    crate::fly::heads(h).map_or_else(|| front && !unsafe { IsIconic(HWND(h as _)).as_bool() }, |away| !away)
}
pub fn minimize(h: isize) {
    if !crate::dry("minimize window") && !crate::fly::ask(h, true, false) {
        minimize_now(h);
    }
}
pub fn minimize_now(h: isize) {
    unsafe {
        let _ = ShowWindowAsync(HWND(h as _), SW_MINIMIZE);
    }
}
#[cfg(debug_assertions)]
pub fn back(h: isize) {
    go(h, false)
}
#[cfg(debug_assertions)]
pub fn away(h: isize) {
    if !crate::fly::ask(h, true, false) {
        minimize_now(h);
    }
}
pub fn close(h: isize) {
    if crate::dry("close window") {
        return;
    }
    unsafe {
        let _ = PostMessageW(Some(HWND(h as _)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // saves an icon to look at: set EDGELUME_ICON to its path and EDGELUME_OUT to a file
    #[test]
    #[ignore]
    fn dump_icon() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let paths = std::env::var("EDGELUME_ICON").unwrap();
        for (i, p) in paths.split(';').enumerate() {
            let r = icon(p, 256).unwrap();
            let out: Vec<u8> = [r.w, r.h].iter().flat_map(|v| v.to_le_bytes()).chain(r.px.iter().copied()).collect();
            std::fs::write(format!("{}{i}", std::env::var("EDGELUME_OUT").unwrap()), out).unwrap();
        }
    }
    #[test]
    fn names() {
        assert_eq!(mend("S.T.A.L.K.E.R. - Çîâ Ïðèïÿòè"), "S.T.A.L.K.E.R. - Зов Припяти");
        assert_eq!(mend("Édition Spéciale à Übersee"), "Édition Spéciale à Übersee");
        assert_eq!(mend("µTorrent"), "µTorrent");
    }
    #[test]
    fn only_apps() {
        for (name, id, yes) in [
            ("steam", "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\\Steam\\Steam.exe", true),
            ("among us", "steam://rungameid/945360", true),
            ("services", "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\services.msc", true),
            ("claude", "Claude_pzs8sxrjxfjjc!Claude", true),
            ("discord", "com.squirrel.Discord.Discord", true),
            ("7-zip help", "{6D809377-6AF0-444B-8957-A3773F02200E}\\7-Zip\\7-zip.chm", false),
            ("node.js website", "https://nodejs.org/", false),
            ("inno setup example scripts", "{6D809377-6AF0-444B-8957-A3773F02200E}\\Inno\\Examples", false),
            ("uninstall node.js", "Microsoft.AutoGenerated.{A3659468}", false),
        ] {
            assert_eq!(is_app(name, id), yes, "{name}");
        }
    }
    // apps that rename their folder with every update
    #[test]
    fn moving_apps() {
        let d = std::env::temp_dir().join(format!("edgelume-test-{}", std::process::id()));
        for v in ["app-1.0.1", "app-1.0.2"] {
            std::fs::create_dir_all(d.join(v)).unwrap();
            std::fs::write(d.join(v).join("Talk.exe"), v).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        std::fs::write(d.join("Update.exe"), "").unwrap();
        let new = d.join("app-1.0.2").join("Talk.exe").display().to_string();
        let kept = steady(&new);
        assert_eq!(kept, d.join("Talk.exe").display().to_string());
        assert_eq!(real(&kept), new);
        assert_eq!(real("shell:AppsFolder\\Chrome"), "shell:AppsFolder\\Chrome");
        std::fs::remove_dir_all(&d).unwrap();
    }
}

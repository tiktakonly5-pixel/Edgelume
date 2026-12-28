// Notifications. Windows still makes them, but its banner stays invisible and ours shows the same.
// What is clicked on ours is pressed on the one from Windows, so every program gets its answer as usual
use crate::{apps, config, live, pics, wallpaper::*};
use std::{
    cell::Cell,
    collections::HashMap,
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        Storage::Packaging::Appx::*,
        System::{Com::*, LibraryLoader::*, Registry::*, Threading::*},
        UI::{Accessibility::*, Notifications::*, Shell::*, WindowsAndMessaging::*},
    },
    UI::Notifications::Management::UserNotificationListener,
};

pub const WM_TOAST: u32 = WM_APP + 8;

// ---- what a notification looks like ----

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Kind {
    #[default]
    Normal,
    // these stay until somebody answers
    Reminder,
    Alarm,
    Call,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Look {
    pub size: f32,
    pub weight: u16,
    pub dim: bool,
    // 0 left, 1 middle, 2 right
    pub side: u8,
    pub most: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Part {
    Text(String, Look),
    // its address, round, small as it is
    Pic(String, bool, bool),
    // how wide each column is, and what is in it
    Cols(Vec<(f32, Vec<Part>)>),
    // none = nobody knows how long it takes
    Progress { title: String, value: Option<f32>, right: String, left: String },
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Input {
    pub id: String,
    pub title: String,
    pub hint: String,
    pub value: String,
    // empty = free text
    pub list: Vec<(String, String)>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Button {
    pub label: String,
    pub pic: String,
    pub args: String,
    pub how: String,
    // number of the input it stands next to
    pub at: Option<usize>,
    // 1 = green, 2 = red
    pub tone: u8,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Toast {
    pub id: u32,
    pub aumid: String,
    pub app: String,
    pub icon: String,
    pub tag: String,
    // seconds since 1970
    pub at: u64,
    pub kind: Kind,
    pub long: bool,
    pub launch: String,
    pub how: String,
    pub hero: String,
    pub logo: String,
    pub round: bool,
    pub parts: Vec<Part>,
    pub via: String,
    pub inputs: Vec<Input>,
    pub buttons: Vec<Button>,
    pub menu: Vec<Button>,
}

impl Toast {
    pub fn words(&self) -> Vec<&str> {
        self.parts.iter().filter_map(|p| if let Part::Text(s, _) = p { Some(s.as_str()) } else { None }).collect()
    }
    pub fn stays(&self) -> bool {
        self.kind != Kind::Normal
    }
}

// ---- reading the text programs send to Windows ----

#[derive(Clone, Default, PartialEq, Debug)]
struct Node {
    name: String,
    at: Vec<(String, String)>,
    text: String,
    kids: Vec<Node>,
}

impl Node {
    fn get(&self, k: &str) -> &str {
        self.at.iter().find(|a| a.0.eq_ignore_ascii_case(k)).map(|a| a.1.as_str()).unwrap_or("")
    }
    fn kid(&self, n: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name.eq_ignore_ascii_case(n))
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.find(';').filter(|e| *e < 12);
        let c = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => n.strip_prefix("#x").or(n.strip_prefix("#X")).map(|h| u32::from_str_radix(h, 16)).or(n.strip_prefix('#').map(|d| d.parse())).and_then(|v| char::from_u32(v.ok()?)),
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn xml(s: &str) -> Option<Node> {
    let mut open = vec![Node::default()];
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        open.last_mut()?.text += &unescape(&rest[..i]);
        rest = &rest[i..];
        let skip = |to: &str| rest.find(to).map(|e| e + to.len());
        if rest.starts_with("<!--") {
            rest = &rest[skip("-->")?..];
        } else if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let e = r.find("]]>")?;
            open.last_mut()?.text += &r[..e];
            rest = &r[e + 3..];
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            rest = &rest[skip(">")?..];
        } else if rest.starts_with("</") {
            rest = &rest[skip(">")?..];
            if open.len() < 2 {
                return None;
            }
            let n = open.pop()?;
            open.last_mut()?.kids.push(n);
        } else {
            // the end of a tag, not one inside of quotes
            let mut quote = None;
            let end = rest.char_indices().find(|(_, c)| {
                match quote {
                    Some(q) if q == *c => quote = None,
                    None if matches!(c, '"' | '\'') => quote = Some(*c),
                    None if *c == '>' => return true,
                    _ => {}
                }
                false
            })?;
            let mut tag = &rest[1..end.0];
            rest = &rest[end.0 + 1..];
            let closed = tag.ends_with('/');
            tag = tag.trim_end_matches('/').trim();
            let cut = tag.find(char::is_whitespace).unwrap_or(tag.len());
            let mut n = Node { name: tag[..cut].into(), ..Default::default() };
            let mut a = tag[cut..].trim();
            while let Some(eq) = a.find('=') {
                let k = a[..eq].trim().to_string();
                let v = a[eq + 1..].trim_start();
                let q = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
                let e = v[1..].find(q)?;
                n.at.push((k, unescape(&v[1..=e])));
                a = v[e + 2..].trim_start();
            }
            if closed {
                open.last_mut()?.kids.push(n);
            } else {
                open.push(n);
            }
        }
    }
    let mut root = open.pop().filter(|_| open.is_empty())?;
    (!root.kids.is_empty()).then(|| root.kids.remove(0))
}

// {name} stands for a value that can change while the notification is there
fn fill(n: &mut Node, data: &HashMap<String, String>) {
    let put = |s: &mut String| {
        if let Some(v) = s.trim().strip_prefix('{').and_then(|v| v.strip_suffix('}')).and_then(|k| data.get(k)) {
            *s = v.clone();
        }
    };
    put(&mut n.text);
    n.at.iter_mut().for_each(|a| put(&mut a.1));
    n.kids.iter_mut().for_each(|k| fill(k, data));
}

fn look(n: &Node) -> Look {
    let s = n.get("hint-style").to_lowercase();
    let dim = s.ends_with("subtle");
    let (size, weight) = match s.trim_end_matches("subtle").trim_end_matches("numeral") {
        "caption" => (11.5, 500),
        "base" => (13.0, 600),
        "subtitle" => (16.0, 500),
        "title" => (20.0, 500),
        "subheader" => (24.0, 500),
        "header" => (30.0, 500),
        _ => (12.5, 500),
    };
    let side = match n.get("hint-align").to_lowercase().as_str() {
        "center" => 1,
        "right" => 2,
        _ => 0,
    };
    Look { size, weight, dim, side, most: n.get("hint-maxlines").parse().unwrap_or(6) }
}

fn words(n: &Node) -> String {
    n.text.trim().to_string()
}

fn columns(g: &Node, at: &dyn Fn(&str) -> String) -> Part {
    let sub: Vec<&Node> = g.kids.iter().filter(|k| k.name == "subgroup").collect();
    let given: f32 = sub.iter().filter_map(|s| s.get("hint-weight").parse::<f32>().ok()).sum();
    let free = sub.iter().filter(|s| s.get("hint-weight").is_empty()).count().max(1) as f32;
    let wide = if given > 0.0 { (100.0 - given).max(20.0) / free } else { 1.0 };
    let cols = sub.iter().map(|s| {
        let v = s.kids.iter().filter_map(|k| match k.name.as_str() {
            "text" if !words(k).is_empty() => Some(Part::Text(words(k), look(k))),
            "image" => Some(Part::Pic(at(k.get("src")), k.get("hint-crop") == "circle", true)),
            _ => None,
        });
        (s.get("hint-weight").parse().unwrap_or(wide).max(1.0), v.collect())
    });
    Part::Cols(cols.collect())
}

// at = turns the address of a picture into something that can be loaded
fn toast(root: &Node, at: &dyn Fn(&str) -> String) -> Option<Toast> {
    if root.name != "toast" {
        return None;
    }
    let v = root.kid("visual")?;
    // old kinds have other names, the newest one wins
    let b = v.kids.iter().filter(|k| k.name == "binding").max_by_key(|k| k.get("template") == "ToastGeneric")?;
    let mut t = Toast { launch: root.get("launch").into(), how: root.get("activationtype").to_lowercase(), long: root.get("duration") == "long", ..Default::default() };
    let old = b.get("template") != "ToastGeneric";
    for k in &b.kids {
        match k.name.as_str() {
            "text" if k.get("placement") == "attribution" => t.via = words(k),
            "text" if !words(k).is_empty() => {
                let first = t.words().is_empty();
                let l = if first { Look { size: 13.5, weight: 600, most: 2, ..Default::default() } } else { Look { size: 12.5, weight: 500, dim: true, most: 5, ..Default::default() } };
                let most = k.get("hint-maxlines").parse().unwrap_or(l.most);
                t.parts.push(Part::Text(words(k), Look { most, side: look(k).side, ..l }));
            }
            "image" if !k.get("src").is_empty() => {
                let (src, round) = (at(k.get("src")), k.get("hint-crop") == "circle");
                match k.get("placement") {
                    _ if src.is_empty() => {}
                    "hero" => t.hero = src,
                    "appLogoOverride" => (t.logo, t.round) = (src, round),
                    _ if old && t.logo.is_empty() => (t.logo, t.round) = (src, false),
                    _ => t.parts.push(Part::Pic(src, round, false)),
                }
            }
            "group" => t.parts.push(columns(k, at)),
            "progress" => t.parts.push(Part::Progress {
                title: k.get("title").into(),
                value: k.get("value").parse().ok(),
                right: match (k.get("valuestringoverride"), k.get("value").parse::<f32>()) {
                    ("", Ok(v)) => format!("{:.0}%", v.clamp(0.0, 1.0) * 100.0),
                    (s, _) => s.into(),
                },
                left: k.get("status").into(),
            }),
            _ => {}
        }
    }
    if let Some(a) = root.kid("actions") {
        for k in a.kids.iter().filter(|k| k.name == "input") {
            let mut i = Input { id: k.get("id").into(), title: k.get("title").into(), hint: k.get("placeholdercontent").into(), value: k.get("defaultinput").into(), ..Default::default() };
            if k.get("type") == "selection" {
                i.list = k.kids.iter().filter(|s| s.name == "selection").map(|s| (s.get("id").into(), s.get("content").into())).collect();
                if i.value.is_empty() {
                    i.value = i.list.first().map(|v: &(String, String)| v.0.clone()).unwrap_or_default();
                }
            }
            t.inputs.push(i);
        }
        for k in a.kids.iter().filter(|k| k.name == "action") {
            let pic = Some(k.get("imageuri")).filter(|s| !s.is_empty()).map(at).unwrap_or_default();
            let to = k.get("hint-inputid");
            // for snoozing it only says how long, the button stays below
            let how = k.get("activationtype").to_lowercase();
            let b = Button {
                label: k.get("content").into(),
                pic,
                args: k.get("arguments").into(),
                at: t.inputs.iter().position(|i| !to.is_empty() && i.id == to && i.list.is_empty() && how != "system"),
                how,
                tone: match k.get("hint-buttonstyle").to_lowercase().as_str() {
                    "success" => 1,
                    "critical" => 2,
                    _ => 0,
                },
            };
            if k.get("placement").eq_ignore_ascii_case("contextmenu") { t.menu.push(b) } else { t.buttons.push(b) }
        }
    }
    t.kind = match root.get("scenario").to_lowercase().as_str() {
        "alarm" => Kind::Alarm,
        "incomingcall" => Kind::Call,
        // Windows shows it like any other when there is nothing to press
        "reminder" if !t.buttons.is_empty() => Kind::Reminder,
        _ => Kind::Normal,
    };
    Some(t)
}

// ---- pictures ----

// where a picture is on this PC or in the web, empty = nowhere we want to go
fn address(src: &str, aumid: &str) -> String {
    let s = src.trim();
    let low = s.to_lowercase();
    let plain = |s: &str| {
        let b = s.as_bytes();
        let mut out = vec![];
        let mut i = 0;
        while i < b.len() {
            match (b[i], b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) {
                (b'%', Some(v)) => {
                    out.push(v);
                    i += 3;
                }
                (b'/', _) => {
                    out.push(b'\\');
                    i += 1;
                }
                (c, _) => {
                    out.push(c);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).to_string()
    };
    let family = aumid.split_once('!').map(|a| a.0).unwrap_or("");
    let path = if low.starts_with("https://") || low.starts_with("http://") {
        return s.into();
    } else if low.starts_with("file:///") {
        plain(&s[8..])
    } else if low.starts_with("ms-appdata:///") {
        let (kind, rest) = s[14..].split_once('/').unwrap_or(("", ""));
        let dir = match kind.to_lowercase().as_str() {
            "local" => "LocalState",
            "roaming" => "RoamingState",
            "temp" => "TempState",
            _ => return String::new(),
        };
        format!("{}\\Packages\\{family}\\{dir}\\{}", std::env::var("LOCALAPPDATA").unwrap_or_default(), plain(rest))
    } else if low.starts_with("ms-appx://") {
        let rest = s[10..].split_once('/').map(|r| r.1).unwrap_or("");
        match folder(family) {
            Some(d) => format!("{d}\\{}", plain(rest)),
            None => return String::new(),
        }
    } else if s.as_bytes().get(1) == Some(&b':') {
        s.into()
    } else {
        return String::new();
    };
    // only files on this PC, nothing from the network
    if path.as_bytes().get(1) != Some(&b':') || path.contains("..") {
        return String::new();
    }
    if std::path::Path::new(&path).is_file() { path } else { scaled(&path).unwrap_or_default() }
}

// store apps keep a picture in several sizes: logo.scale-200.png
fn scaled(path: &str) -> Option<String> {
    let p = std::path::Path::new(path);
    let (stem, ext) = (p.file_stem()?.to_string_lossy().to_lowercase() + ".", ".".to_string() + &p.extension()?.to_string_lossy().to_lowercase());
    let all = std::fs::read_dir(p.parent()?).ok()?.flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let mid = n.strip_prefix(&stem)?.strip_suffix(&ext)?.to_string();
        if mid.contains("contrast") {
            return None;
        }
        let size: u32 = mid.split(['-', '_', '.']).filter_map(|v| v.parse().ok()).next().unwrap_or(1);
        Some((size.min(400), e.path().to_string_lossy().to_string()))
    });
    all.max().map(|a| a.1)
}

fn folder(family: &str) -> Option<String> {
    unsafe {
        let f = HSTRING::from(family);
        let (mut n, mut len) = (0, 0);
        let _ = GetPackagesByPackageFamily(&f, &mut n, None, &mut len, None);
        if n == 0 || len == 0 {
            return None;
        }
        let (mut names, mut buf) = (vec![PWSTR::null(); n as usize], vec![0u16; len as usize]);
        GetPackagesByPackageFamily(&f, &mut n, Some(names.as_mut_ptr()), &mut len, Some(PWSTR(buf.as_mut_ptr()))).ok().ok()?;
        let mut path = [0u16; 520];
        let mut len = 520;
        GetPackagePathByFullName(PCWSTR(names[0].0), &mut len, Some(PWSTR(path.as_mut_ptr()))).ok().ok()?;
        Some(String::from_utf16_lossy(&path[..(len.max(1) - 1) as usize]))
    }
}

// the last few pictures, programs often write new ones into the same file
static PICS: Mutex<Vec<(String, Option<Arc<Rgba>>)>> = Mutex::new(vec![]);

pub fn forget() {
    PICS.lock().unwrap().retain(|p| p.1.as_ref().is_some_and(|a| Arc::strong_count(a) > 1));
}

fn load(at: &str) -> Option<Arc<Rgba>> {
    let w = pics::wic().ok()?;
    let r = if at.starts_with("http") { decode_bytes(&w, &live::load(at, "", None).ok()?, 760) } else { decode(&w, at, 760) };
    r.ok().map(Arc::new)
}
fn keep(at: &str, p: Option<Arc<Rgba>>) {
    let mut v = PICS.lock().unwrap();
    v.retain(|e| e.0 != at);
    if v.len() > 40 {
        v.remove(0);
    }
    v.push((at.into(), p));
}
pub fn picture(at: &str) -> Option<Arc<Rgba>> {
    if at.is_empty() {
        return None;
    }
    if let Some(p) = PICS.lock().unwrap().iter().find(|e| e.0 == at) {
        return p.1.clone();
    }
    later(at.into());
    None
}
fn later(at: String) {
    keep(&at, None);
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Some(p) = load(&at) {
            keep(&at, Some(p));
            live::poke_with(WM_TOAST);
        }
    });
}
// before a banner shows up: files are read at once, the web may take longer
fn fetch(t: &Toast) {
    let mut v: Vec<&String> = vec![&t.hero, &t.logo, &t.icon];
    v.extend(t.buttons.iter().map(|b| &b.pic));
    for p in &t.parts {
        match p {
            Part::Pic(a, ..) => v.push(a),
            Part::Cols(c) => v.extend(c.iter().flat_map(|c| &c.1).filter_map(|p| if let Part::Pic(a, ..) = p { Some(a) } else { None })),
            _ => {}
        }
    }
    for a in v.into_iter().filter(|a| !a.is_empty()) {
        if a.starts_with("http") {
            if !PICS.lock().unwrap().iter().any(|e| e.0 == *a && e.1.is_some()) {
                later(a.clone());
            }
        } else {
            keep(a, load(a));
        }
    }
}

// ---- the list Windows keeps ----

type Fn1<A, R> = unsafe extern "C" fn(A) -> R;
type Fn2<R> = unsafe extern "C" fn(*mut c_void, i32) -> R;
struct Lite {
    open: unsafe extern "C" fn(*const u8, *mut *mut c_void, i32, *const u8) -> i32,
    prepare: unsafe extern "C" fn(*mut c_void, *const u8, i32, *mut *mut c_void, *mut *const u8) -> i32,
    step: Fn1<*mut c_void, i32>,
    text: Fn2<*const u8>,
    bytes: Fn2<i32>,
    end: Fn1<*mut c_void, i32>,
    close: Fn1<*mut c_void, i32>,
    wait: Fn2<i32>,
}

fn lite() -> Option<&'static Lite> {
    static L: OnceLock<Option<Lite>> = OnceLock::new();
    L.get_or_init(|| unsafe {
        let m = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        macro_rules! f {
            ($n:literal) => {
                std::mem::transmute(GetProcAddress(m, PCSTR(concat!("sqlite3_", $n, "\0").as_ptr()))?)
            };
        }
        Some(Lite { open: f!("open_v2"), prepare: f!("prepare_v2"), step: f!("step"), text: f!("column_text"), bytes: f!("column_bytes"), end: f!("finalize"), close: f!("close"), wait: f!("busy_timeout") })
    })
    .as_ref()
}

struct Db(*mut c_void, &'static Lite);
impl Drop for Db {
    fn drop(&mut self) {
        unsafe { (self.1.close)(self.0) };
    }
}
impl Db {
    // only for reading, nothing is ever changed in there
    fn open() -> Option<Db> {
        let l = lite()?;
        let path = format!("{}\\Microsoft\\Windows\\Notifications\\wpndatabase.db\0", std::env::var("LOCALAPPDATA").ok()?);
        let mut d = Db(std::ptr::null_mut(), l);
        unsafe {
            if (l.open)(path.as_ptr(), &mut d.0, 1, std::ptr::null()) != 0 {
                return None;
            }
            (l.wait)(d.0, 150);
        }
        Some(d)
    }
    fn ask<const N: usize>(&self, sql: &str) -> Vec<[String; N]> {
        let (l, sql) = (self.1, format!("{sql}\0"));
        let (mut q, mut out) = (std::ptr::null_mut(), vec![]);
        unsafe {
            if (l.prepare)(self.0, sql.as_ptr(), -1, &mut q, std::ptr::null_mut()) != 0 {
                return out;
            }
            while (l.step)(q) == 100 {
                out.push(std::array::from_fn(|i| {
                    let p = (l.text)(q, i as i32);
                    if p.is_null() { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p, (l.bytes)(q, i as i32).max(0) as usize)).trim_start_matches('\u{feff}').to_string() }
                }));
            }
            (l.end)(q);
        }
        out
    }

    // the newest ones first
    fn toasts(&self, most: usize) -> Vec<Toast> {
        let rows = self.ask::<8>(&format!(
            "SELECT n.Id, h.PrimaryId, n.Payload, n.ArrivalTime, n.Tag, n.\"Group\", (SELECT AssetValue FROM HandlerAssets a WHERE a.HandlerId = h.RecordId AND a.AssetKey = 'DisplayName'), n.\"Order\" \
             FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast' ORDER BY n.ArrivalTime DESC LIMIT {most}"
        ));
        rows.into_iter().filter_map(|r| self.one(r)).collect()
    }
    fn one(&self, [id, aumid, body, at, tag, group, name, order]: [String; 8]) -> Option<Toast> {
        let mut n = xml(&body)?;
        if body.contains("=\"{") || body.contains(">{") {
            let v = self.ask::<2>(&format!("SELECT Key, Value FROM NotificationData WHERE NotificationId IN ({}, {})", id.parse::<u32>().ok()?, order.parse::<u32>().unwrap_or(0)));
            fill(&mut n, &v.into_iter().map(|[k, v]| (k, v)).collect());
        }
        let mut t = toast(&n, &|s| address(s, &aumid))?;
        t.id = id.parse().ok()?;
        let who = who(&aumid);
        t.app = Some(name).filter(|n| !n.is_empty() && !n.starts_with("ms-resource") && !n.starts_with('@')).unwrap_or(who.0);
        t.icon = who.1;
        t.at = (at.parse::<u64>().unwrap_or(0) / 10_000_000).saturating_sub(11_644_473_600);
        t.tag = if tag.is_empty() { String::new() } else { format!("{group}\n{tag}") };
        t.aumid = aumid;
        Some(t)
    }
}

fn text_of(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 600];
    let mut n = 1200;
    let r = unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) };
    (r == ERROR_SUCCESS && n > 2).then(|| String::from_utf16_lossy(&b[..n as usize / 2 - 1]))
}

fn item(aumid: &str) -> Option<IShellItem2> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{aumid}")), None).ok() }
}

// name and own picture of a program
fn who(aumid: &str) -> (String, String) {
    static KNOWN: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);
    if let Some(v) = KNOWN.lock().unwrap().get_or_insert_with(HashMap::new).get(aumid) {
        return v.clone();
    }
    let key = format!("Software\\Classes\\AppUserModelId\\{aumid}");
    let get = |n: &str| text_of(HKEY_CURRENT_USER, &key, n).or_else(|| text_of(HKEY_LOCAL_MACHINE, &key, n)).filter(|s| !s.is_empty() && !s.starts_with('@') && !s.starts_with("ms-resource"));
    let shell = || unsafe {
        let p = item(aumid)?.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    };
    // without any name: the last part of its id
    let last = || aumid.rsplit(['\\', '!', '/']).next().unwrap_or(aumid).trim_end_matches(".exe").to_string();
    let v = (shell().or_else(|| get("DisplayName")).unwrap_or_else(last), if item(aumid).is_some() { String::new() } else { get("IconUri").map(|s| address(&s, aumid)).unwrap_or_default() });
    KNOWN.lock().unwrap().get_or_insert_with(HashMap::new).insert(aumid.into(), v.clone());
    v
}

// ---- the banner from Windows ----

// Windows draws nothing of it, and clicks go through
const VEIL: i32 = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as i32;

fn veil(h: HWND, on: bool) {
    unsafe {
        let old = GetWindowLongW(h, GWL_EXSTYLE);
        if on {
            SetWindowLongW(h, GWL_EXSTYLE, old | VEIL);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        } else if old & VEIL == VEIL {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongW(h, GWL_EXSTYLE, old & !VEIL);
        }
    }
}
fn away(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as _, 4).is_err() || c != 0 }
}

// the name of its window is in the language of the PC, so it is learned from the first one
fn file(n: &str) -> std::path::PathBuf {
    config::dir().join(n)
}
fn title() -> String {
    std::fs::read_to_string(file("banner.txt")).ok().filter(|s| !s.is_empty()).unwrap_or("New notification".into())
}
fn windows(class: PCWSTR) -> Vec<HWND> {
    let (mut v, mut last) = (vec![], None);
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, class, None) {
            v.push(h);
            last = Some(h);
            if v.len() > 400 {
                break;
            }
        }
    }
    v
}
const BANNER: PCWSTR = w!("Windows.UI.Core.CoreWindow");

fn from_shell(h: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    apps::of_process(pid).is_some_and(|p| p.1.to_lowercase().ends_with("\\shellexperiencehost.exe"))
}

// How long Windows leaves a banner there. Ours counts by itself and waits for the mouse, so its one must not leave first
const LONG: u32 = 300;
fn stay() -> u32 {
    let mut v = 5u32;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETMESSAGEDURATION, 0, Some(&mut v as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    v
}
fn set_stay(v: u32) {
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETMESSAGEDURATION, 0, Some(v as usize as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
}
static SECONDS: AtomicU32 = AtomicU32::new(5);
// seconds a normal and a long one stay, as set in Windows
pub fn life(long: bool) -> f32 {
    let s = SECONDS.load(Relaxed) as f32;
    if long { s.max(25.0) } else { s + 2.0 }
}

fn begin() {
    let (now, old) = (stay(), std::fs::read_to_string(file("windows-notes.txt")).ok().and_then(|s| s.trim().parse().ok()));
    let was = if now == LONG { old.unwrap_or(5) } else { now };
    SECONDS.store(was, Relaxed);
    let _ = std::fs::write(file("windows-notes.txt"), was.to_string());
    set_stay(LONG);
}

// Windows shows its own banners again. The guard calls this too when the bar has died
pub fn restore() {
    if let Ok(s) = std::fs::read_to_string(file("windows-notes.txt")) {
        set_stay(s.trim().parse().unwrap_or(5));
        let t = title();
        windows(BANNER).into_iter().filter(|h| apps::title(*h) == t).for_each(|h| veil(h, false));
        let _ = std::fs::remove_file(file("windows-notes.txt"));
    }
}

struct Item {
    id: String,
    name: String,
    kind: i32,
    el: IUIAutomationElement,
}

struct Reader {
    ua: IUIAutomation,
    all: IUIAutomationCondition,
    cache: IUIAutomationCacheRequest,
}

// what is on the banner right now
struct Seen {
    view: IUIAutomationElement,
    name: String,
    list: Vec<Item>,
}

impl Seen {
    fn of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Item> + 'a {
        self.list.iter().filter(move |i| i.id == id)
    }
    fn text(&self, id: &str) -> String {
        self.of(id).next().map(|i| i.name.trim().to_string()).unwrap_or_default()
    }
}

impl Reader {
    fn new() -> Result<Reader> {
        unsafe {
            let ua: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // Windows can be busy, but we don't wait forever
            if let Ok(u) = ua.cast::<IUIAutomation2>() {
                let _ = u.SetConnectionTimeout(1500);
                let _ = u.SetTransactionTimeout(1500);
            }
            let cache = ua.CreateCacheRequest()?;
            for p in [UIA_AutomationIdPropertyId, UIA_NamePropertyId, UIA_ControlTypePropertyId] {
                cache.AddProperty(p)?;
            }
            Ok(Reader { all: ua.CreateTrueCondition()?, ua, cache })
        }
    }
    fn parts(&self, h: HWND) -> Result<Vec<Item>> {
        unsafe {
            let v = self.ua.ElementFromHandle(h)?.FindAllBuildCache(TreeScope_Descendants, &self.all, &self.cache)?;
            Ok((0..v.Length()?).filter_map(|i| v.GetElement(i).ok()).map(|el| Item { id: el.CachedAutomationId().unwrap_or_default().to_string(), name: el.CachedName().unwrap_or_default().to_string(), kind: el.CachedControlType().unwrap_or_default().0, el }).collect())
        }
    }
    fn look(&self, h: HWND) -> Option<Seen> {
        let mut v = self.parts(h).ok()?;
        let i = v.iter().position(|i| i.id.ends_with("ToastView"))?;
        let (view, name) = (v[i].el.clone(), v[i].name.clone());
        v.drain(..=i);
        // a second one below belongs to somebody else
        if let Some(n) = v.iter().position(|i| i.id.ends_with("ToastView")) {
            v.truncate(n);
        }
        v.iter().any(|i| i.id == "TitleText" || i.id == "SenderName").then_some(Seen { view, name, list: v })
    }
}

fn press(e: &IUIAutomationElement) -> bool {
    unsafe {
        // the program that gets the answer may come to the front
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|p| p.Invoke()).is_ok()
    }
}

fn same(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

// finds the notification in the list that belongs to the banner
fn match_up(s: &Seen, list: Vec<Toast>, shown: &[u32]) -> Toast {
    let (head, body) = (s.text("TitleText"), s.text("MessageText"));
    let fits = |t: &Toast| {
        let w = t.words();
        let rest = w.iter().skip(1).copied().collect::<Vec<_>>().join(" ");
        same(w.first().unwrap_or(&""), &head) && (body.is_empty() || rest.is_empty() || same(&rest, &body))
    };
    let mut v: Vec<Toast> = list.into_iter().filter(fits).collect();
    // they come one after the other, so it is the oldest that wasn't there yet
    let new = v.iter().rposition(|t| !shown.contains(&t.id)).unwrap_or(0);
    let mut t = if new < v.len() { v.swap_remove(new) } else { from_banner(s) };
    let app = s.text("SenderName");
    if !app.is_empty() {
        t.app = app;
    }
    if t.via.is_empty() {
        t.via = s.text("AttributionText");
    }
    // Windows has its own words for some buttons, like Snooze
    let names: Vec<&str> = s.of("VerbButton").map(|i| i.name.as_str()).collect();
    for (b, n) in t.buttons.iter_mut().filter(|b| b.at.is_none()).zip(names) {
        if b.label.is_empty() && b.pic.is_empty() {
            b.label = n.into();
        }
    }
    t
}

// Only what the banner itself shows, for the ones that are not in the list
fn from_banner(s: &Seen) -> Toast {
    let mut t = Toast { at: now(), ..Default::default() };
    for (id, l) in [("TitleText", Look { size: 13.5, weight: 600, most: 2, ..Default::default() }), ("MessageText", Look { size: 12.5, weight: 500, dim: true, most: 6, ..Default::default() })] {
        let s = s.text(id);
        if !s.is_empty() {
            t.parts.push(Part::Text(s, l));
        }
    }
    t.inputs = s.list.iter().filter(|i| i.kind == UIA_EditControlTypeId.0).map(|i| Input { hint: i.name.clone(), ..Default::default() }).collect();
    let n = t.inputs.len();
    t.buttons = s.of("BuddyButton").take(n).enumerate().map(|(i, b)| Button { label: b.name.clone(), at: Some(i), ..Default::default() }).collect();
    t.buttons.extend(s.of("VerbButton").map(|b| Button { label: b.name.clone(), ..Default::default() }));
    if s.list.iter().any(|i| i.id == "PriorityToastView") {
        t.kind = Kind::Reminder;
    }
    t
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---- what the bar sees and asks for ----

#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    Body,
    // number of the button, and what was typed and chosen: one text for every input
    Press(usize, Vec<String>),
    // goes to the list of notifications
    Away,
    // number of the entry in its menu
    Menu(usize),
    // no more from this program
    Mute,
}

#[derive(Clone)]
pub struct Shown {
    // another number = another notification
    pub n: u64,
    pub rev: u32,
    pub t: Arc<Toast>,
}

static NOW: Mutex<Option<Shown>> = Mutex::new(None);
static ORDERS: Mutex<Vec<(u64, Do)>> = Mutex::new(vec![]);
static LIST: Mutex<Option<Arc<Vec<Toast>>>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
// the open panel wants to know at once
static OPEN: crate::panel::Watch = crate::panel::Watch::new();

pub fn looking() {
    if !OPEN.open() {
        wake();
    }
    OPEN.touch();
}

// for things that move without an end
pub fn beat() -> f32 {
    static FROM: OnceLock<Instant> = OnceLock::new();
    FROM.get_or_init(Instant::now).elapsed().as_secs_f32()
}

// notifications of our own: reminders, breaks, websites that are down
static OWN: Mutex<Vec<Toast>> = Mutex::new(vec![]);
static RING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// true once after a new one came
pub fn ring() -> bool {
    RING.swap(false, std::sync::atomic::Ordering::Relaxed)
}

// stays = until somebody answers. The tag says who gets the answer
pub fn say(title: &str, text: &str, buttons: &[&str], tag: &str, stays: bool) {
    let look = |size, weight, dim, most| Look { size, weight, dim, most, ..Default::default() };
    let t = Toast {
        app: "Edgelume".into(),
        at: crate::ai::unix() as u64,
        tag: tag.into(),
        kind: if stays { Kind::Reminder } else { Kind::Normal },
        parts: vec![Part::Text(title.into(), look(14.0, 600, false, 3)), Part::Text(text.into(), look(12.5, 500, true, 4))],
        buttons: buttons.iter().map(|l| Button { label: l.to_string(), ..Default::default() }).collect(),
        ..Default::default()
    };
    OWN.lock().unwrap().push(t);
    RING.store(true, std::sync::atomic::Ordering::Relaxed);
    live::poke_with(WM_TOAST);
}
pub fn next_own() -> Option<Toast> {
    let mut v = OWN.lock().unwrap();
    (!v.is_empty()).then(|| v.remove(0))
}
pub fn has_own() -> bool {
    !OWN.lock().unwrap().is_empty()
}
// what the user did with one of them
pub fn answered(tag: &str, d: &Do) {
    if crate::dry(&format!("answer {tag} {d:?}")) {
        return;
    }
    let (who, n) = tag.split_once(':').unwrap_or((tag, ""));
    let n = n.parse().unwrap_or(0);
    match who {
        "todo" => crate::notes::answered(n, d),
        "day" => crate::cal::answered(n, d),
        "break" => crate::screen::answered(d),
        "update" => crate::update::answered(d),
        _ => {}
    }
}

pub fn current() -> Option<Shown> {
    NOW.lock().unwrap().clone()
}
pub fn list() -> Arc<Vec<Toast>> {
    LIST.lock().unwrap().clone().unwrap_or_default()
}
#[cfg(debug_assertions)]
pub fn put(now: Option<Shown>, list: Option<Vec<Toast>>) {
    *NOW.lock().unwrap() = now;
    if let Some(l) = list {
        *LIST.lock().unwrap() = Some(Arc::new(l));
    }
}
#[cfg(debug_assertions)]
pub fn demo() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let v = [
        ("Chat", "Alex", "Are we still on for tonight? I can bring the cables.", 20),
        ("Mail", "Your order is on its way", "It should arrive on Monday between 9 and 12. You can follow it on the map as soon as the driver has left the depot, and change the place where it is dropped off.", 700),
        ("Snipping Tool", "Screenshot saved", "", 9000),
        ("Calendar", "Dentist at 14:30, do not forget to bring the papers that they asked for last time", "Tomorrow", 90000),
    ];
    let one = |(i, (app, a, b, ago)): (usize, &(&str, &str, &str, u64))| {
        let words = [a, b].into_iter().filter(|s| !s.is_empty()).map(|s| Part::Text(s.to_string(), Look::default())).collect();
        Toast { id: i as u32 + 1, app: app.to_string(), aumid: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(), at: now - ago, parts: words, ..Default::default() }
    };
    put(None, Some(v.iter().enumerate().map(one).collect()));
}
#[cfg(debug_assertions)]
pub fn parse(s: &str) -> Option<Toast> {
    let t = toast(&xml(s)?, &|a| address(a, ""))?;
    fetch(&t);
    Some(t)
}

pub fn order(n: u64, d: Do) {
    if crate::dry(&format!("notification {d:?}")) {
        return;
    }
    ORDERS.lock().unwrap().push((n, d));
    wake();
}
pub fn wake() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}

// on = ours instead of the ones from Windows
pub fn run(on: bool) {
    let on = on && !crate::testing();
    if ON.swap(on, Relaxed) == on && THREAD.load(Relaxed) != 0 {
        return;
    }
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let _ = std::thread::Builder::new().name("notes".into()).spawn(|| {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                THREAD.store(GetCurrentThreadId(), Relaxed);
            }
            if work().is_err() {
                restore();
            }
        });
    });
    wake();
}

thread_local!(static CAME: Cell<bool> = const { Cell::new(false) });
thread_local!(static NAME: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });

// Windows says that a window shows up. The faster it is made invisible, the better
unsafe extern "system" fn on_cloak(_: HWINEVENTHOOK, _: u32, h: HWND, what: i32, _: i32, _: u32, _: u32) {
    if what == 0 && ON.load(Relaxed) && apps::class(h) == "Windows.UI.Core.CoreWindow" {
        if NAME.with_borrow(|n| *n == apps::title(h)) {
            veil(h, true);
        }
        CAME.set(true);
    }
}

fn work() -> Result<()> {
    let r = Reader::new()?;
    NAME.set(title());
    let _hook = unsafe { SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, None, Some(on_cloak), 0, 0, WINEVENT_OUTOFCONTEXT) };
    let mut b = Banner { r, on: false, h: HWND::default(), seen: None, shown: vec![], n: 0, bad: None, looked: Instant::now(), db: None, ver: String::new() };
    let mut poll = Instant::now();
    // one can be on the screen already
    b.step();
    loop {
        let t = match () {
            _ if b.on && b.up() => 70,
            _ if live::wanted("bell") || OPEN.open() => 1200,
            _ if live::badges() => 2000,
            _ => INFINITE,
        };
        unsafe {
            MsgWaitForMultipleObjectsEx(None, t, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        b.step();
        if (live::wanted("bell") || live::badges() || OPEN.open()) && (poll.elapsed().as_millis() > 1000 || LIST.lock().unwrap().is_none()) {
            poll = Instant::now();
            b.news();
        }
    }
}

struct Banner {
    r: Reader,
    on: bool,
    h: HWND,
    seen: Option<Seen>,
    // the ones that were on the screen already
    shown: Vec<u32>,
    n: u64,
    // since when nothing can be read from it
    bad: Option<Instant>,
    looked: Instant,
    db: Option<Db>,
    ver: String,
}

impl Banner {
    fn up(&self) -> bool {
        !self.h.is_invalid() && unsafe { IsWindow(Some(self.h)) }.as_bool() && !away(self.h)
    }

    fn step(&mut self) {
        let on = ON.load(Relaxed);
        if on != self.on {
            self.on = on;
            if on {
                begin();
                let t = title();
                if let Some(h) = windows(BANNER).into_iter().find(|h| apps::title(*h) == t && from_shell(*h)) {
                    self.h = h;
                    veil(h, true);
                }
                // what is in the list already doesn't come again
                if let Some(d) = Db::open() {
                    self.shown = d.ask::<1>("SELECT Id FROM Notification WHERE Type = 'toast'").into_iter().filter_map(|[i]| i.parse().ok()).collect();
                }
            } else {
                self.gone();
                restore();
            }
        }
        if !on {
            return;
        }
        for (n, d) in std::mem::take(&mut *ORDERS.lock().unwrap()) {
            if n == self.n && self.seen.is_some() {
                let front = unsafe { GetForegroundWindow() };
                self.act(d);
                give_back(front);
            }
        }
        if CAME.take() {
            self.find();
        }
        if !self.up() {
            if self.seen.is_some() || self.bad.is_some() {
                self.gone();
                veil(self.h, true);
            }
            return;
        }
        self.read();
    }

    // which of the windows that just showed up is the banner
    fn find(&mut self) {
        let name = NAME.with_borrow(|n| n.clone());
        for h in windows(BANNER) {
            if away(h) || h == self.h || !from_shell(h) {
                continue;
            }
            let t = apps::title(h);
            if t == name || self.r.look(h).is_some() {
                self.h = h;
                veil(h, true);
                if t != name {
                    let _ = std::fs::write(file("banner.txt"), &t);
                    NAME.set(t);
                }
                return;
            }
        }
    }

    fn gone(&mut self) {
        (self.seen, self.bad) = (None, None);
        if NOW.lock().unwrap().take().is_some() {
            live::poke_with(WM_TOAST);
        }
    }

    fn read(&mut self) {
        // the same one as before, and nothing on it has changed
        if let Some(s) = &self.seen {
            if self.looked.elapsed().as_millis() < 200 {
                return;
            }
            self.looked = Instant::now();
            if unsafe { s.view.CurrentName() }.is_ok_and(|n| n == s.name.as_str()) && unsafe { s.view.CurrentIsOffscreen() }.is_ok_and(|o| !o.as_bool()) {
                return;
            }
        }
        let Some(s) = self.r.look(self.h) else {
            if self.seen.is_some() {
                self.gone();
            }
            // can't be read for a while: better the one from Windows than none
            let bad = *self.bad.get_or_insert_with(Instant::now);
            if bad.elapsed().as_millis() > 1500 {
                veil(self.h, false);
            }
            return;
        };
        self.bad = None;
        let was = NOW.lock().unwrap().clone();
        let still = self.seen.as_ref().is_some_and(|o| unsafe { self.r.ua.CompareElements(&o.view, &s.view) }.is_ok_and(|b| b.as_bool()));
        let mut list = Db::open().map(|d| d.toasts(40)).unwrap_or_default();
        // it is on the banner before it is in the list
        if !still && !list.iter().any(|t| !self.shown.contains(&t.id)) {
            std::thread::sleep(Duration::from_millis(60));
            list = Db::open().map(|d| d.toasts(40)).unwrap_or_default();
        }
        let shown: Vec<u32> = if still { self.shown.iter().copied().filter(|i| Some(*i) != was.as_ref().map(|w| w.t.id)).collect() } else { self.shown.clone() };
        let t = match_up(&s, list, &shown);
        self.seen = Some(s);
        self.looked = Instant::now();
        if t.id != 0 && !self.shown.contains(&t.id) {
            self.shown.push(t.id);
            if self.shown.len() > 500 {
                self.shown.drain(..250);
            }
        }
        fetch(&t);
        // a newer version of the same one changes in place
        let update = was.as_ref().filter(|w| still || !t.tag.is_empty() && w.t.tag == t.tag && w.t.aumid == t.aumid);
        let next = match update {
            Some(w) if *w.t == t => return,
            Some(w) => Shown { n: w.n, rev: w.rev + 1, t: Arc::new(t) },
            None => {
                self.n += 1;
                Shown { n: self.n, rev: 0, t: Arc::new(t) }
            }
        };
        *NOW.lock().unwrap() = Some(next);
        live::poke_with(WM_TOAST);
    }

    fn act(&mut self, d: Do) {
        let Some(s) = &self.seen else { return };
        let one = |id: &str, n: usize| s.of(id).nth(n).map(|i| i.el.clone());
        match d {
            Do::Body => drop(press(&s.view)),
            Do::Away => {
                if !one("DismissButton", 0).is_some_and(|e| press(&e)) {
                    self.close();
                }
            }
            Do::Press(n, typed) => {
                let Some(t) = NOW.lock().unwrap().as_ref().map(|s| s.t.clone()) else { return };
                self.type_in(&t, &typed);
                let Some(b) = t.buttons.get(n) else { return };
                let before = t.buttons[..n].iter().filter(|o| o.at.is_some() == b.at.is_some()).count();
                if let Some(e) = one(if b.at.is_some() { "BuddyButton" } else { "VerbButton" }, before) {
                    press(&e);
                }
            }
            Do::Menu(n) => {
                let label = NOW.lock().unwrap().as_ref().and_then(|s| s.t.menu.get(n).map(|b| b.label.clone()));
                if let Some(l) = label {
                    self.menu(Some(&l));
                }
            }
            Do::Mute => self.menu(None),
        }
    }

    // puts the answers into the fields of the real one
    fn type_in(&self, t: &Toast, typed: &[String]) {
        let Some(s) = &self.seen else { return };
        let mut edits = s.list.iter().filter(|i| i.kind == UIA_EditControlTypeId.0);
        let mut picks = s.list.iter().filter(|i| i.kind == UIA_ComboBoxControlTypeId.0);
        for (i, v) in t.inputs.iter().zip(typed) {
            unsafe {
                if i.list.is_empty() {
                    if let Some(p) = edits.next().and_then(|e| e.el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok()) {
                        let _ = p.SetValue(&BSTR::from(v));
                    }
                } else if let Some(e) = picks.next() {
                    if *v != i.value {
                        let n = i.list.iter().position(|l| l.0 == *v).unwrap_or(0);
                        self.choose(&e.el, n);
                    }
                }
            }
        }
    }
    unsafe fn choose(&self, e: &IUIAutomationElement, n: usize) {
        let open = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId).ok();
        let pick = || -> Option<()> {
            let v = e.FindAllBuildCache(TreeScope_Descendants, &self.r.all, &self.r.cache).ok()?;
            let i = (0..v.Length().ok()?).filter_map(|i| v.GetElement(i).ok()).filter(|i| i.CachedControlType().is_ok_and(|c| c == UIA_ListItemControlTypeId)).nth(n)?;
            i.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).ok()?.Select().ok()
        };
        // the list is only there once it was open
        if pick().is_none() {
            if let Some(o) = &open {
                let _ = o.Expand();
                hide_popups();
                pick();
                let _ = o.Collapse();
            }
        }
    }

    // the menu of the banner is a small window of its own. none = its entry that turns the program off
    fn menu(&self, label: Option<&str>) {
        let Some(gear) = self.seen.as_ref().and_then(|s| s.of("SettingsButton").next()) else { return };
        if !press(&gear.el) {
            return;
        }
        let from = Instant::now();
        while from.elapsed().as_millis() < 1200 {
            for h in hide_popups() {
                let v = self.r.parts(h).unwrap_or_default();
                let v: Vec<&Item> = v.iter().filter(|i| i.kind == UIA_MenuItemControlTypeId.0).collect();
                let hit = match label {
                    // the entries from Windows have an id, the ones of the program don't
                    Some(l) => v.iter().find(|i| i.id.is_empty() && same(&i.name, l)),
                    None => v.iter().find(|i| i.id == "TurnOffNotificationsMenuItem"),
                };
                if let Some(i) = hit {
                    press(&i.el);
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn close(&self) {
        if let Some(s) = &self.seen {
            unsafe {
                let _ = s.view.GetCurrentPatternAs::<IUIAutomationWindowPattern>(UIA_WindowPatternId).and_then(|p| p.Close());
            }
        }
    }

    // looks for changes in the list of Windows
    fn news(&mut self) {
        if self.db.is_none() {
            (self.db, self.ver) = (Db::open(), String::new());
        }
        let Some(d) = &self.db else { return };
        let v = d.ask::<1>("PRAGMA data_version").pop().map(|[v]| v);
        match v {
            None => self.db = None,
            Some(v) if v != self.ver => {
                self.ver = v;
                let l = d.toasts(80);
                live::put(|s| s.bell = l.len());
                *LIST.lock().unwrap() = Some(Arc::new(l));
                live::poke_with(WM_TOAST);
            }
            _ => {}
        }
    }
}

// Windows takes the keyboard for its banner and leaves it on the desktop afterwards
fn give_back(front: HWND) {
    if front.is_invalid() || from_shell(front) {
        return;
    }
    let from = Instant::now();
    let mut lost = None;
    while from.elapsed().as_millis() < 700 {
        std::thread::sleep(Duration::from_millis(15));
        let now = unsafe { GetForegroundWindow() };
        if now == front {
            lost = None;
            continue;
        }
        if !now.is_invalid() && !from_shell(now) && apps::class(now) != "ApplicationManager_DesktopShellWindow" {
            // the program came up by itself
            return;
        }
        if lost.get_or_insert_with(Instant::now).elapsed().as_millis() > 60 {
            crate::bar::fresh_input();
            unsafe {
                let _ = SetForegroundWindow(front);
                // it still may
                let _ = AllowSetForegroundWindow(ASFW_ANY);
            }
        }
    }
}

fn hide_popups() -> Vec<HWND> {
    windows(w!("Xaml_WindowedPopupClass")).into_iter().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool() && !away(*h) && from_shell(*h)).inspect(|h| veil(*h, true)).collect()
}

// ---- the list of older ones ----

fn aside(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        f();
        wake();
    });
}

pub fn remove(ids: Vec<u32>) {
    if let Some(l) = LIST.lock().unwrap().as_mut() {
        *l = Arc::new(l.iter().filter(|t| !ids.contains(&t.id)).cloned().collect());
        let n = l.len();
        if let Some(s) = live::LIVE.lock().unwrap().as_mut() {
            s.bell = n;
        }
    }
    if crate::dry("remove notifications") {
        return;
    }
    aside(move || {
        if let Ok(l) = UserNotificationListener::Current() {
            ids.iter().for_each(|i| drop(l.RemoveNotification(*i)));
        }
    });
}

// the program does what it would do after a click in the list of Windows
pub fn open(t: &Toast) {
    if crate::dry("open notification") {
        return;
    }
    let t = t.clone();
    crate::bar::fresh_input();
    aside(move || unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if t.how == "protocol" && t.launch.contains(':') {
            ShellExecuteW(None, None, &HSTRING::from(&t.launch), None, None, SW_SHOWNORMAL);
        } else if !tell(&t.aumid, &t.launch) {
            let m: Result<IApplicationActivationManager> = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER);
            if !t.aumid.contains('!') || m.and_then(|m| m.ActivateApplication(&HSTRING::from(&t.aumid), &HSTRING::from(&t.launch), AO_NONE)).is_err() {
                apps::run(&format!("shell:AppsFolder\\{}", t.aumid));
            }
        }
        remove(vec![t.id]);
    });
}

// desktop programs say which part of them wants to hear about clicks
unsafe fn tell(aumid: &str, args: &str) -> bool {
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 26 };
    let listed = text_of(HKEY_CURRENT_USER, &format!("Software\\Classes\\AppUserModelId\\{aumid}"), "CustomActivator").and_then(|s| CLSIDFromString(&HSTRING::from(s)).ok());
    let Some(id) = listed.or_else(|| item(aumid)?.GetCLSID(&key).ok()).filter(|g| *g != GUID::zeroed()) else { return false };
    let r: Result<INotificationActivationCallback> = CoCreateInstance(&id, None, CLSCTX_LOCAL_SERVER);
    r.and_then(|c| c.Activate(&HSTRING::from(aumid), &HSTRING::from(args), &[])).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reading() {
        let s = r#"<?xml version="1.0"?><!-- hi --><toast launch="a=1&amp;b=&#x41;" duration='long'><visual><binding template="ToastText02"><text id="1">old</text></binding>
            <binding template="ToastGeneric"><text>One &lt;2&gt; > "x"</text><text>  Two
            </text><text placement="attribution">via x</text><image placement="appLogoOverride" hint-crop="circle" src="https://e.x/a.png?b=1&amp;c=2"/><progress value="{v}" status="{s}"/>
            <group><subgroup hint-weight="30"><text hint-style="captionSubtle" hint-align="right">c</text></subgroup><subgroup><text>d</text></subgroup></group></binding></visual>
            <actions><input id="t" type="text" placeHolderContent="Reply"/><input id="p" type="selection" defaultInput="2"><selection id="1" content="A"/><selection id="2" content="B"/></input>
            <action content="Send" arguments="s" hint-inputId="t"/><action content="No > yes" arguments="n"/><action content="Mute" arguments="m" placement="contextMenu"/></actions></toast>"#;
        let mut n = xml(s).unwrap();
        fill(&mut n, &[("v".into(), "0.25".into()), ("s".into(), "Going".into())].into());
        let t = toast(&n, &|s| address(s, "")).unwrap();
        assert_eq!((t.launch.as_str(), t.long, t.via.as_str(), t.round), ("a=1&b=A", true, "via x", true));
        assert_eq!(t.logo, "https://e.x/a.png?b=1&c=2");
        assert_eq!(t.words(), ["One <2> > \"x\"", "Two"]);
        assert!(t.parts.contains(&Part::Progress { title: "".into(), value: Some(0.25), right: "25%".into(), left: "Going".into() }));
        let Some(Part::Cols(c)) = t.parts.last() else { panic!() };
        assert_eq!((c[0].0, c[1].0, c.len()), (30.0, 70.0, 2));
        assert_eq!((t.inputs[0].hint.as_str(), t.inputs[1].value.as_str(), t.inputs[1].list.len()), ("Reply", "2", 2));
        assert_eq!((t.buttons[0].at, t.buttons[1].at, t.buttons[1].label.as_str(), t.menu.len()), (Some(0), None, "No > yes", 1));
    }
    #[test]
    fn broken() {
        // whatever a program sends, it must not end in a crash
        for s in ["", "<", "<toast", "<toast>", "</toast>", "<toast a=>", "<toast a='1></toast>", "<toast/>", "<a>&#xffffffff;&;&amp</a>", "<toast><visual/></toast>", "text", "<é a=\"ü\">ö</é>", "<toast><visual><binding/></visual></toast>"] {
            let _ = xml(s).and_then(|n| toast(&n, &|s| address(s, "")));
        }
        let s = r#"<toast launch="ü"><visual><binding template="ToastGeneric"><text>Grüße 👋</text></binding></visual></toast>"#;
        for i in (0..s.len()).filter(|i| s.is_char_boundary(*i)) {
            let _ = xml(&s[..i]).and_then(|n| toast(&n, &|s| address(s, "")));
        }
    }
    #[test]
    fn places() {
        // nothing from other PCs, and nothing outside of the folder
        for s in ["file://server/share/a.png", "\\\\server\\a.png", "ms-appx:///a.png", "ms-appdata:///local/../../x.png", "javascript:1", "", "file:///"] {
            assert_eq!(address(s, "x!y"), "", "{s}");
        }
        assert_eq!(address("file:///C:/Windows/win%2Eini", ""), "C:\\Windows\\win.ini");
    }
    #[test]
    fn kinds() {
        let k = |s: &str, b: &str| toast(&xml(&format!("<toast scenario='{s}'><visual><binding template='ToastGeneric'><text>a</text></binding></visual>{b}</toast>")).unwrap(), &|_| String::new()).unwrap().kind;
        let b = "<actions><action content='' activationType='system' arguments='dismiss'/></actions>";
        assert_eq!([k("alarm", b), k("incomingCall", b), k("reminder", b), k("reminder", ""), k("", b)], [Kind::Alarm, Kind::Call, Kind::Reminder, Kind::Normal, Kind::Normal]);
    }
}

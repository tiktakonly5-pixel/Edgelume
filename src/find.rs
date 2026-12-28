// Search: apps, Windows settings, files, sums and small commands
use crate::{apps, bar::*, geom::*, gfx::*, grab::Tool, icons::*, live::*, notes, panel::*, pops::*, theme::*, tools, ui::*, units, web, widgets::*};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Instant, SystemTime},
};
use windows::Win32::{System::Threading::*, UI::Input::KeyboardAndMouse::*};

#[derive(Clone)]
pub enum Found {
    App { name: String, path: String },
    File { name: String, path: String, dir: bool },
    Page { name: &'static str, icon: &'static str, path: &'static str },
    Do { icon: &'static str, label: String, hint: String, act: Quick },
}

#[derive(Clone)]
pub enum Quick {
    Copy(String),
    Timer(u32),
    Vol(f32),
    Mute,
    Theme(&'static str),
    Lock,
    Settings,
    Media(u8),
    Web(String),
    // the answer opens in the search itself
    Ask(String),
    Tool(Tool),
    Panel(PopKind),
    Note(String),
    Awake,
    Dark,
    Mic,
}

impl Quick {
    // for the button
    pub fn word(&self) -> &'static str {
        match self {
            Quick::Copy(_) => "Copy",
            Quick::Timer(_) => "Start",
            Quick::Vol(_) => "Set",
            Quick::Mute | Quick::Awake | Quick::Dark | Quick::Mic => "Switch",
            Quick::Theme(_) => "Use it",
            Quick::Lock => "Lock",
            Quick::Settings | Quick::Panel(_) => "Open",
            Quick::Tool(_) => "Start",
            Quick::Note(_) => "Add",
            Quick::Media(0) => "Play or pause",
            Quick::Media(_) => "Skip",
            Quick::Web(_) => "Search",
            Quick::Ask(_) => "Ask",
        }
    }
}

// Windows settings pages: name, other words for it, icon, address
const PAGES: &[(&str, &str, &str, &str)] = &[
    ("Windows Update", "check updates", RESTART, "ms-settings:windowsupdate"),
    ("Display", "screen resolution monitor scale brightness hdr", MONITOR, "ms-settings:display"),
    ("Night light", "blue light warm", MOON, "ms-settings:nightlight"),
    ("Refresh rate", "hz hertz advanced display", MONITOR, "ms-settings:display-advanced"),
    ("Sound", "audio speakers microphone output input", VOL2, "ms-settings:sound"),
    ("Notifications", "do not disturb focus", INFO, "ms-settings:notifications"),
    ("Power and sleep", "battery screen off", POWER, "ms-settings:powersleep"),
    ("Storage", "disk space cleanup drive", DISK, "ms-settings:storagesense"),
    ("Clipboard", "history copy paste", DOC, "ms-settings:clipboard"),
    ("Remote desktop", "rdp", MONITOR, "ms-settings:remotedesktop"),
    ("About this PC", "system specs version name rename", INFO, "ms-settings:about"),
    ("Bluetooth and devices", "headphones pair", BT, "ms-settings:bluetooth"),
    ("Printers and scanners", "print", DOC, "ms-settings:printers"),
    ("Mouse", "pointer cursor speed", MOUSE, "ms-settings:mousetouchpad"),
    ("Touchpad", "gestures", MOUSE, "ms-settings:devices-touchpad"),
    ("Typing", "keyboard autocorrect", KEYBOARD, "ms-settings:typing"),
    ("USB", "", SAVE, "ms-settings:usb"),
    ("Wi-Fi", "wireless network internet", WIFI, "ms-settings:network-wifi"),
    ("Network and internet", "connection status lan ethernet", LAN, "ms-settings:network-status"),
    ("Ethernet", "lan cable wired", LAN, "ms-settings:network-ethernet"),
    ("VPN", "", KEY, "ms-settings:network-vpn"),
    ("Mobile hotspot", "share internet", WIFI, "ms-settings:network-mobilehotspot"),
    ("Proxy", "", LAN, "ms-settings:network-proxy"),
    ("Airplane mode", "flight", WIFI_OFF, "ms-settings:network-airplanemode"),
    ("Background", "wallpaper desktop picture", PHOTO, "ms-settings:personalization-background"),
    ("Colours", "colors accent dark mode light mode theme", PALETTE, "ms-settings:colors"),
    ("Lock screen", "", LOCK, "ms-settings:lockscreen"),
    ("Themes", "", PALETTE, "ms-settings:themes"),
    ("Fonts", "", DOC, "ms-settings:fonts"),
    ("Apps and features", "uninstall remove programs installed", GRID, "ms-settings:appsfeatures"),
    ("Default apps", "browser file types open with", GRID, "ms-settings:defaultapps"),
    ("Startup apps", "autostart boot", GRID, "ms-settings:startupapps"),
    ("Optional features", "", GRID, "ms-settings:optionalfeatures"),
    ("Your account", "user picture profile", USER, "ms-settings:yourinfo"),
    ("Sign-in options", "password pin fingerprint windows hello", KEY, "ms-settings:signinoptions"),
    ("Date and time", "clock time zone", CLOCK, "ms-settings:dateandtime"),
    ("Region", "country format", WEB, "ms-settings:regionformatting"),
    ("Language", "keyboard layout input", WEB, "ms-settings:regionlanguage"),
    ("Game Mode", "gaming", GAMEPAD, "ms-settings:gaming-gamemode"),
    ("Game Bar", "gaming recording xbox", GAMEPAD, "ms-settings:gaming-gamebar"),
    ("Graphics", "gpu acceleration", GPU, "ms-settings:display-advancedgraphics"),
    ("Ease of access", "accessibility text size", EYE, "ms-settings:easeofaccess-display"),
    ("Privacy", "permissions", LOCK, "ms-settings:privacy"),
    ("Camera privacy", "webcam permission", CAMERA, "ms-settings:privacy-webcam"),
    ("Microphone privacy", "permission", LOCK, "ms-settings:privacy-microphone"),
    ("Location", "gps permission", LOCK, "ms-settings:privacy-location"),
    ("Windows Security", "virus defender antivirus", SHIELD, "windowsdefender:"),
    ("Troubleshoot", "fix problems", INFO, "ms-settings:troubleshoot"),
    ("Recovery", "reset this pc", RESTART, "ms-settings:recovery"),
    ("Developer settings", "developer mode", TERMINAL, "ms-settings:developers"),
    ("Control Panel", "", SLIDERS, "control.exe"),
    ("Device Manager", "drivers hardware", CPU, "devmgmt.msc"),
    ("Disk Management", "partition format drive", DISK, "diskmgmt.msc"),
];

// our own tools: name, what people may type for it, icon
const TOOLBOX: &[(&str, &str, &str, Quick)] = &[
    ("Copy text from the screen", "copy text|text from screen|ocr|scan text|read text|extract text", SCAN, Quick::Tool(Tool::Text)),
    ("Pick a colour from the screen", "pick a colour|pick a color|colour picker|color picker|eyedropper|hex", DROPPER, Quick::Tool(Tool::Colour)),
    ("Take a screenshot", "take a screenshot|screenshot|snip|capture|screen capture", CROP, Quick::Tool(Tool::Shot)),
    ("Clipboard history", "clipboard|copied|paste", CLIP, Quick::Panel(PopKind::Clip)),
    ("Shelf", "shelf|drop files", SHELF, Quick::Panel(PopKind::Shelf)),
    ("Notifications", "notifications|notification center|action center|messages", BELL, Quick::Panel(PopKind::Bell)),
    ("To-dos", "to-do|todo|to do|notes|tasks|reminders", NOTE, Quick::Panel(PopKind::Notes)),
    ("Calendar", "calendar|month|birthdays|special days|events", CALENDAR, Quick::Panel(PopKind::Calendar)),
    ("Screen time", "screen time|usage time|time today", MONITOR, Quick::Panel(PopKind::Screen)),
    ("Habits", "habits|streak|daily habits", HABIT, Quick::Panel(PopKind::Habits)),
    ("Toolbox", "toolbox|tools", TOOLS, Quick::Panel(PopKind::Tools)),
    ("Stay awake on or off", "stay awake|keep awake|awake|caffeine|don't sleep|no sleep", CUP, Quick::Awake),
    ("Dark mode on or off", "dark mode|light mode", MOON, Quick::Dark),
    ("Microphone on or off", "microphone|mic|mute mic|mute microphone|unmute mic", MIC, Quick::Mic),
];

struct File {
    dir: u32,
    name: Box<str>,
    folder: bool,
    // hours since 1970
    at: u32,
}
#[derive(Default)]
struct Files {
    dirs: Vec<String>,
    all: Vec<File>,
    made: Option<Instant>,
}
static FILES: Mutex<Files> = Mutex::new(Files { dirs: vec![], all: vec![], made: None });
static READING: AtomicBool = AtomicBool::new(false);

const SKIP: &[&str] = &["node_modules", "target", "__pycache__", "venv", "env", "site-packages", "appdata", "cache", "caches", "obj", "library"];

// remembers the names of the user's files, in the background and only when search is used
pub fn learn_files() {
    if crate::testing() || FILES.lock().unwrap().made.is_some_and(|m| m.elapsed().as_secs() < 600) || READING.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        }
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default());
        let roots = ["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music", "OneDrive"].map(|d| home.join(d));
        let new = walk(&roots, 40_000);
        *FILES.lock().unwrap() = new;
        READING.store(false, Ordering::Relaxed);
        poke();
    });
}

// after this time the names are read again anyway
pub fn forget() {
    let mut f = FILES.lock().unwrap();
    if f.made.is_some_and(|m| m.elapsed().as_secs() >= 600) {
        *f = Files::default();
    }
}

// level by level, so files that are easy to reach come first
fn walk(roots: &[PathBuf], most: usize) -> Files {
    let mut f = Files { made: Some(Instant::now()), ..Default::default() };
    let mut todo: std::collections::VecDeque<(PathBuf, u32)> = roots.iter().map(|r| (r.clone(), 0)).collect();
    while let Some((d, deep)) = todo.pop_front() {
        if f.all.len() >= most {
            break;
        }
        let at = f.dirs.len() as u32;
        f.dirs.push(d.display().to_string());
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let (Ok(m), name) = (e.metadata(), e.file_name().to_string_lossy().into_owned()) else { continue };
            use std::os::windows::fs::MetadataExt;
            // hidden and system things, links, and the like
            if name.starts_with(['.', '~', '$']) || m.file_attributes() & 0x406 != 0 {
                continue;
            }
            if m.is_dir() {
                if SKIP.contains(&name.to_lowercase().as_str()) {
                    continue;
                }
                if deep < 7 {
                    todo.push_back((e.path(), deep + 1));
                }
            }
            let hours = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|t| (t.as_secs() / 3600) as u32).unwrap_or(0);
            f.all.push(File { dir: at, name: name.into(), folder: m.is_dir(), at: hours });
        }
    }
    f
}

// lower is better, none = no match
fn fits(low: &str, q: &str) -> Option<i32> {
    if low == q {
        Some(0)
    } else if low.starts_with(q) {
        Some(1)
    } else if low.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q)) {
        Some(2)
    } else if q.contains(' ') && q.split_whitespace().all(|p| low.contains(p)) {
        Some(3)
    } else if low.contains(q) {
        Some(4)
    } else {
        None
    }
}

// "wifi" finds Wi-Fi too
fn fits_flat(low: &str, q: &str) -> Option<i32> {
    let flat = |s: &str| s.replace('-', "");
    let a = fits(low, q);
    if low.contains('-') || q.contains('-') { a.into_iter().chain(fits(&flat(low), &flat(q))).min() } else { a }
}

fn find_files(q: &str, n: usize) -> Vec<Found> {
    let f = FILES.lock().unwrap();
    let mut hits: Vec<(i32, u32, usize)> = f.all.iter().enumerate().filter_map(|(i, x)| fits(&x.name.to_lowercase(), q).map(|k| (k.max(1), u32::MAX - x.at, i))).collect();
    hits.sort_unstable();
    hits.into_iter()
        .take(n)
        .map(|(_, _, i)| {
            let x = &f.all[i];
            Found::File { name: x.name.to_string(), path: format!("{}\\{}", f.dirs[x.dir as usize], x.name), dir: x.folder }
        })
        .collect()
}

pub fn search(q: &str, most: usize) -> Vec<Found> {
    let q = q.trim();
    let low = q.to_lowercase();
    let d = |icon, label: String, hint: &str, act| Found::Do { icon, label, hint: hint.into(), act };
    if q.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    if let Some(v) = math(&low) {
        out.push(d(EQUALS, format!("= {v}"), "Copy the result", Quick::Copy(v)));
    } else if let Some((v, u)) = units::work(&low) {
        out.push(d(EQUALS, format!("= {v} {u}").trim_end().into(), "Copy the result", Quick::Copy(v)));
    }
    if let Some(n) = ["note ", "todo ", "to-do ", "remind me to ", "remind me "].iter().find(|p| low.starts_with(*p)).and_then(|p| q.get(p.len()..)).map(str::trim).filter(|n| !n.is_empty()) {
        let (text, at) = notes::plan(n);
        out.push(d(if at.is_empty() { NOTE } else { BELL }, format!("Add \"{text}\""), if at.is_empty() { "Note" } else { &at }, Quick::Note(n.into())));
    }
    let mut w = low.split_whitespace();
    let (a, b) = (w.next().unwrap_or(""), w.next());
    let n = b.and_then(|b| b.trim_end_matches(['%', 'm']).parse::<u32>().ok());
    match (a, n) {
        ("timer", _) => {
            let n = n.unwrap_or(5).clamp(1, 99);
            out.push(d(TIMER, format!("Start a {n} minute timer"), "Timer", Quick::Timer(n)));
        }
        ("volume" | "vol", Some(n)) => out.push(d(VOL2, format!("Set volume to {}%", n.min(100)), "Sound", Quick::Vol(n.min(100) as f32 / 100.0))),
        ("mute" | "unmute", _) => out.push(d(VOL0, "Mute or unmute".into(), "Sound", Quick::Mute)),
        ("lock", _) => out.push(d(LOCK, "Lock this PC".into(), "System", Quick::Lock)),
        ("pause" | "play", _) => out.push(d(PLAY, "Play or pause".into(), "Media", Quick::Media(0))),
        ("next" | "skip", _) => out.push(d(NEXT, "Next song".into(), "Media", Quick::Media(1))),
        ("previous" | "prev", _) => out.push(d(PREV, "Previous song".into(), "Media", Quick::Media(2))),
        ("theme", _) => {
            for t in THEMES.iter().filter(|t| b.is_none_or(|b| t.name.to_lowercase().contains(b))).take(5) {
                out.push(d(PALETTE, t.name.into(), "Theme", Quick::Theme(t.id)));
            }
        }
        _ => {}
    }
    let mine = TOOLBOX.iter().filter(|t| low.len() > 2 && t.1.split('|').any(|w| w.starts_with(&low)));
    out.extend(mine.take(3).map(|t| d(t.2, t.0.into(), "Toolbox", t.3.clone())));
    if low.len() > 2 && ("bar settings".contains(&low) || low.len() > 4 && "edgelume".starts_with(&low)) {
        out.push(d(SLIDERS, "Bar settings".into(), "Edgelume", Quick::Settings));
    }
    let mut hits: Vec<(i32, apps::StartApp)> = apps::with(|x| {
        x.index
            .iter()
            .filter_map(|s| {
                let short = || low.len() > 1 && s.low.split_whitespace().filter_map(|w| w.chars().next()).collect::<String>().starts_with(&low);
                // the program itself goes before everything that only has the word in its name
                if s.exe == low.strip_suffix(".exe").unwrap_or(&low) {
                    return Some((-10_000 + s.low.chars().count() as i32, s.clone()));
                }
                let k = fits_flat(&s.low, &low).or_else(|| (low.len() > 2 && s.exe.starts_with(&low)).then_some(2)).or_else(|| short().then_some(3))?;
                // apps that are used a lot move up
                let used = ((s.runs as f32 + 1.0).log2() * 22.0) as i32;
                Some((k * 60 + s.low.chars().count() as i32 - used, s.clone()))
            })
            .collect()
    });
    hits.sort_by_key(|h| h.0);
    // tools of Windows that are not in the app list, like ipconfig or services.msc
    if hits.first().is_none_or(|h| h.0 > -5000) && low != "edgelume" {
        // a program that registered itself is mostly in the list already, under its real name
        let own = |p: &str| p.to_lowercase().starts_with(&std::env::var("SystemRoot").unwrap_or_default().to_lowercase());
        if let Some((name, path)) = apps::typed(&low).filter(|t| hits.is_empty() || own(&t.1)) {
            hits.insert(0, (-5000, apps::StartApp { low: name.to_lowercase(), name, path, runs: 0, exe: low.clone() }));
        }
    }
    let mut pages: Vec<(i32, Found)> = PAGES
        .iter()
        .filter_map(|p| {
            let k = fits_flat(&p.0.to_lowercase(), &low).or_else(|| (low.len() > 2).then(|| fits(p.1, &low).filter(|k| *k < 4).map(|k| k.max(1) + 3)).flatten())?;
            Some((k, Found::Page { name: p.0, icon: p.2, path: p.3 }))
        })
        .collect();
    pages.sort_by_key(|p| p.0);
    let left = most.saturating_sub(out.len() + 1);
    let files = if low.chars().count() > 1 { find_files(&low, left) } else { vec![] };
    // every kind gets some room, and the rest is filled up with what is there
    let np = pages.len().min(3).min(left / 3);
    let nf = files.len().min((left - np) / 2);
    let na = hits.len().min(left - np - nf);
    let nf = files.len().min(left - np - na);
    let strong = pages.first().is_some_and(|p| p.0 < 2) && hits.first().is_none_or(|h| h.0 > 60 * 2);
    let apps = hits.into_iter().take(na).map(|h| Found::App { name: h.1.name, path: h.1.path });
    let pages = pages.into_iter().take(np).map(|p| p.1);
    if strong {
        out.extend(pages);
        out.extend(apps);
    } else {
        out.extend(apps);
        out.extend(pages);
    }
    out.extend(files.into_iter().take(nf));
    let u = crate::web::encode(&q);
    out.push(d(WEB, format!("Search the web for \"{q}\""), "Web", Quick::Web(format!("https://www.google.com/search?q={u}"))));
    out
}

pub fn go(sh: &mut Shared, f: &Found) -> Vec<Act> {
    let done = Act::Menu(MenuAct::Focus(sh.active));
    match f {
        Found::App { path, .. } | Found::File { path, .. } => vec![Act::Menu(MenuAct::Run(path.clone()))],
        Found::Page { path, .. } => vec![Act::Menu(MenuAct::Run(path.to_string()))],
        Found::Do { act, .. } => match act {
            Quick::Copy(s) => vec![Act::Menu(MenuAct::Copy(s.clone()))],
            Quick::Timer(m) => {
                sh.cw.timer_from = None;
                sh.cw.timer_to(*m as f32 * 60.0);
                sh.cw.timer_go();
                if !sh.order.iter().any(|o| o == "timer") {
                    sh.order.push("timer".into());
                    sh.save();
                }
                vec![done]
            }
            Quick::Vol(v) => vec![Act::Do(Cmd::Vol(*v)), done],
            Quick::Mute => vec![Act::Do(Cmd::Mute), done],
            Quick::Theme(t) => {
                sh.cfg.theme = t.to_string();
                sh.set_theme();
                sh.save();
                vec![done]
            }
            Quick::Lock => vec![Act::Menu(MenuAct::Lock)],
            Quick::Settings => vec![Act::Menu(MenuAct::Settings)],
            Quick::Media(n) => vec![Act::Do([Cmd::Toggle, Cmd::Next, Cmd::Prev].into_iter().nth(*n as usize).unwrap()), done],
            Quick::Web(q) => vec![Act::Menu(MenuAct::Run(q.clone()))],
            Quick::Tool(t) => vec![Act::Tool(*t)],
            // the panels do this themselves
            Quick::Ask(_) => vec![],
            Quick::Panel(k) => vec![Act::Pop(*k)],
            Quick::Note(n) => vec![Act::Say(notes::add(n))],
            Quick::Awake => vec![Act::Awake, done],
            Quick::Dark => {
                tools::set_dark(!tools::dark());
                vec![done]
            }
            Quick::Mic => vec![Act::Do(Cmd::Mic), done],
        },
    }
}

pub fn place(path: &str) -> String {
    Path::new(path).parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

// picture, name and what it is
pub fn line(ui: &mut Ui, sh: &mut Shared, th: &Theme, q: R, f: &Found, icon: f32, two: bool) {
    let x = q.x + 13.0 + icon / 2.0;
    let tx = q.x + icon + 25.0;
    let w = q.r() - tx - 12.0;
    let (name, sub) = match f {
        Found::App { name, path } => {
            sh.pic(&ui.pen, &format!("find:{path}"), name, path, R::mid(x, q.cy(), icon, icon), 1.0, 1.0);
            (name.as_str(), "App".to_string())
        }
        Found::File { name, path, dir } => {
            let k = if *dir { "find:folder".into() } else { file_key(path) };
            sh.pic(&ui.pen, &k, name, path, R::mid(x, q.cy(), icon, icon), 1.0, 1.0);
            (name.as_str(), format!("in {}", place(path)))
        }
        Found::Page { name, icon: d, .. } => {
            ui.pen.icon(d, x, q.cy(), 18.0, th.text);
            (*name, "Settings".into())
        }
        Found::Do { icon: d, label, hint, .. } => {
            ui.pen.icon(d, x, q.cy(), 18.0, th.text);
            (label.as_str(), hint.clone())
        }
    };
    if two {
        ui.pen.text_max(name, tx, q.cy() - 8.0, 13.0, 500, th.text, Al::L, w);
        ui.pen.text_max(&sub, tx, q.cy() + 9.5, 11.0, 500, th.dim, Al::L, w);
    } else {
        let sw = ui.pen.tw(&sub, 11.0, 500).min(w * 0.4);
        ui.pen.text_max(&sub, q.r() - 12.0 - sw, q.cy(), 11.0, 500, th.dim, Al::L, sw + 1.0);
        ui.pen.text_max(name, tx, q.cy(), 13.0, 500, th.text, Al::L, w - sw - 12.0);
    }
}

// files of one type share one picture
pub fn file_key(path: &str) -> String {
    let ext = Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "exe" | "lnk" | "ico" | "url" | "msi" | "scr" | "") { format!("find:{path}") } else { format!("find:.{ext}") }
}

// the small panel over the search tile
#[derive(Default)]
pub struct Search {
    q: Field,
    found: Vec<Found>,
    sel: usize,
    mouse: (f32, f32),
    ans: web::Answer,
    tall: f32,
}

// with an answer open
const BIG: (f32, f32) = (580.0, 560.0);

impl Panel for Search {
    fn kind(&self) -> PopKind {
        PopKind::Search
    }
    fn typing(&self) -> bool {
        true
    }
    fn size(&mut self, _: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        self.tall = tall;
        if self.ans.on() {
            return (BIG.0, BIG.1.min(tall));
        }
        (420.0, 54.0 + self.found.len() as f32 * 40.0 + if self.found.is_empty() { 0.0 } else { 12.0 })
    }
    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        learn_files();
        if self.q.feed(ui, 200) {
            self.found = web::offer(search(&self.q.s, 8), sh, &self.q.s);
            self.ans.typed(&self.q.s);
            self.sel = 0;
        }
        self.ans.tick();
        let big = self.ans.on();
        let mut acts = vec![];
        let (mut run, mut clear) = (None, false);
        let n = self.found.len();
        ui.keys.retain(|k| {
            match VIRTUAL_KEY(k & 255) {
                VK_ESCAPE if self.ans.on() => self.ans.close(),
                VK_RETURN if self.ans.on() => run = web::browser(&self.found),
                VK_DOWN | VK_TAB | VK_UP if self.ans.on() => {}
                VK_DOWN | VK_TAB if n > 0 => self.sel = (self.sel + 1) % n,
                VK_UP if n > 0 => self.sel = (self.sel + n - 1) % n,
                // like in Windows: with Ctrl and Shift as administrator
                VK_RETURN if k & (CTRL | SHIFT) == CTRL | SHIFT => {
                    if let Some(Found::App { path, .. }) = self.found.get(self.sel) {
                        acts.push(Act::Menu(MenuAct::RunAs(path.clone())));
                    }
                }
                VK_RETURN => run = Some(self.sel),
                VK_ESCAPE if n > 0 => clear = true,
                _ => return true,
            }
            false
        });
        if clear {
            self.q.set("");
            self.found.clear();
        }
        let n = if big { 0 } else { self.found.len() };
        let y = r.y + 27.0;
        ui.pen.icon_w(SEARCH, r.x + 27.0, y, 17.0, 2.2, th.text);
        self.q.draw(ui, th, id("search-q"), R::new(r.x + 48.0, y - 15.0, r.w - 66.0, 30.0), 14.5, "Apps, files, settings or a sum", true);
        if big {
            let q = R::new(r.x + 12.0, r.y + 52.0, r.w - 24.0, r.h - 64.0);
            let done = (r.w - BIG.0).abs() < 0.5 && r.h > BIG.1.min(self.tall) - 0.5;
            acts.extend(self.ans.draw(ui, sh, th, q, done));
        }
        let k = id("search-q");
        ui.hit(k, R::new(r.x + 44.0, y - 20.0, r.w - 54.0, 40.0));
        if n > 0 {
            ui.pen.fill(R::new(r.x + 14.0, r.y + 53.0, r.w - 28.0, 1.0), 0.0, th.track.a(0.6));
            let sy = ui.go(id("found-sel"), self.sel as f32, Feel(7.0, 1.0));
            ui.pen.fill(R::new(r.x + 7.0, r.y + 60.0 + sy * 40.0, r.w - 14.0, 38.0), soft(th, 0.75), th.hover.a(1.3));
        }
        let moved = ui.mouse_at() != std::mem::replace(&mut self.mouse, ui.mouse_at());
        for i in 0..n {
            let q = R::new(r.x + 7.0, r.y + 59.0 + i as f32 * 40.0, r.w - 14.0, 40.0);
            let k = sub(id("found"), i as u64);
            ui.hit(k, q);
            if ui.over(k) && moved {
                self.sel = i;
            }
            line(ui, sh, th, q, &self.found[i].clone(), 24.0, false);
            if ui.clicked(k) {
                run = Some(i);
            }
        }
        match run.and_then(|i| self.found.get(i)).cloned() {
            Some(Found::Do { act: Quick::Ask(q), .. }) => self.ans.ask(&q),
            Some(f) => acts.extend(go(sh, &f)),
            None => {}
        }
        acts
    }
}

// + - * / ^ % and brackets
fn math(s: &str) -> Option<String> {
    let s: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).map(|c| if c == ',' { '.' } else { c }).collect();
    if !s.iter().any(|c| c.is_ascii_digit()) || !s.iter().skip(1).any(|c| "+-*/^%x".contains(*c)) {
        return None;
    }
    fn atom(s: &[char], i: &mut usize) -> Option<f64> {
        match s.get(*i)? {
            '-' => {
                *i += 1;
                atom(s, i).map(|v| -v)
            }
            '(' => {
                *i += 1;
                let v = expr(s, i, 0)?;
                (s.get(*i) == Some(&')')).then(|| *i += 1)?;
                Some(v)
            }
            _ => {
                let a = *i;
                while *i < s.len() && (s[*i].is_ascii_digit() || s[*i] == '.') {
                    *i += 1;
                }
                s[a..*i].iter().collect::<String>().parse().ok()
            }
        }
    }
    fn expr(s: &[char], i: &mut usize, min: u8) -> Option<f64> {
        let mut a = atom(s, i)?;
        while let Some(c) = s.get(*i) {
            let p = match c {
                '+' | '-' => 1,
                '*' | '/' | '%' | 'x' => 2,
                '^' => 3,
                _ => break,
            };
            if p < min {
                break;
            }
            let c = *c;
            *i += 1;
            let b = expr(s, i, p + (c != '^') as u8)?;
            a = match c {
                '+' => a + b,
                '-' => a - b,
                '/' => a / b,
                '%' => a % b,
                '^' => a.powf(b),
                _ => a * b,
            };
        }
        Some(a)
    }
    let mut i = 0;
    let v = expr(&s, &mut i, 0)?;
    if i != s.len() || !v.is_finite() {
        return None;
    }
    let t = format!("{v:.8}");
    Some(t.trim_end_matches('0').trim_end_matches('.').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums() {
        let m = |s| math(s);
        assert_eq!(m("12*8").as_deref(), Some("96"));
        assert_eq!(m("2+3*4").as_deref(), Some("14"));
        assert_eq!(m("10-4-3").as_deref(), Some("3"));
        assert_eq!(m("(1+2)^2").as_deref(), Some("9"));
        assert_eq!(m("2^3^2").as_deref(), Some("512"));
        assert_eq!(m("7,5/2").as_deref(), Some("3.75"));
        assert_eq!(m("-4+1").as_deref(), Some("-3"));
        assert_eq!(m("1/0"), None);
        assert_eq!(m("notepad"), None);
        assert_eq!(m("7zip"), None);
        assert_eq!(m("5*"), None);
    }
    #[test]
    fn programs_first() {
        let app = |name: &str, exe: &str, runs| apps::StartApp { name: name.into(), low: name.to_lowercase(), path: format!("x\\{name}"), runs, exe: exe.into() };
        apps::with(|a| a.index = vec![app("Cmd Helper Pro", "helper", 900), app("Developer cmd for VS", "devcmd", 50), app("Command Prompt", "cmd", 0), app("Paint", "mspaint", 3)]);
        let top = |q: &str| match search(q, 8).into_iter().next() {
            Some(Found::App { name, .. }) => name,
            _ => String::new(),
        };
        assert_eq!(top("cmd"), "Command Prompt");
        assert_eq!(top("CMD.exe"), "Command Prompt");
        assert_eq!(top("mspaint"), "Paint");
        assert_eq!(top("ipconfig"), "ipconfig.exe");
        assert_eq!(top("services.msc"), "services.msc");
        assert_eq!(top("no-such-tool"), "");
        apps::with(|a| a.index.clear());
    }
    // the apps of this PC
    #[test]
    #[ignore]
    fn real_programs() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        apps::with(|a| a.index = apps::start_apps().unwrap());
        for q in ["cmd", "powershell", "regedit", "taskmgr", "calc", "notepad", "mspaint", "control", "explorer", "msconfig", "devmgmt.msc", "snippingtool", "ipconfig", "winver"] {
            let v: Vec<String> = search(q, 8).into_iter().take(2).map(|f| match f {
                Found::App { name, .. } => name,
                Found::Page { name, .. } => format!("[settings] {name}"),
                Found::Do { label, .. } => format!("[do] {label}"),
                Found::File { .. } => "[file]".into(),
            }).collect();
            println!("{q}: {v:?}");
        }
    }
    #[test]
    fn matching() {
        assert_eq!(fits("google chrome", "chr"), Some(2));
        assert_eq!(fits("google chrome", "goo"), Some(1));
        assert_eq!(fits("google chrome", "chrome goo"), Some(3));
        assert_eq!(fits("google chrome", "hrom"), Some(4));
        assert_eq!(fits("google chrome", "firefox"), None);
        assert_eq!(fits_flat("wi-fi", "wifi"), Some(0));
        assert_eq!(fits_flat("counter-strike 2", "counter st"), Some(3));
        assert_eq!(fits_flat("7-zip file manager", "7zip"), Some(1));
    }
    #[test]
    fn files() {
        let d = std::env::temp_dir().join(format!("edgelume-files-{}", std::process::id()));
        for f in ["notes/shopping list.txt", "notes/deep/Shopping 2.txt", "node_modules/shopping.js", ".hidden/shopping.txt", "other.txt"] {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let f = walk(&[d.clone()], 1000);
        let names: Vec<&str> = f.all.iter().map(|x| &*x.name).collect();
        assert!(names.contains(&"shopping list.txt") && names.contains(&"Shopping 2.txt") && names.contains(&"notes"));
        assert!(!names.contains(&"shopping.js") && !names.contains(&"shopping.txt"));
        *FILES.lock().unwrap() = f;
        assert_eq!(find_files("shopping", 5).len(), 2);
        *FILES.lock().unwrap() = Files::default();
        std::fs::remove_dir_all(&d).unwrap();
    }
}

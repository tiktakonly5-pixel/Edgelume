// The Start panel: pinned apps, all apps, recent files, search and power
use crate::{apps, bar::*, config::Pin, find, find::{Found, Quick}, geom::*, gfx::*, icons::*, live::poke, panel::*, pops::*, theme::*, ui::*, wallpaper::Rgba, widgets::*};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::SystemTime,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::ID2D1Bitmap1, Imaging::*},
        Security::{Authorization::ConvertSidToStringSidW, *},
        Storage::FileSystem::*,
        System::{Com::*, Registry::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, Shell::*},
    },
};

const W: f32 = 640.0;
const HEAD: f32 = 74.0;
const FOOT: f32 = 58.0;
const COLS: usize = 6;
const CELL: f32 = 97.0;
const LINE: f32 = 47.0;

#[derive(Clone)]
pub struct Recent {
    pub name: String,
    pub path: String,
    pub secs: u64,
}

// what is known about the person in front of the screen, read again each time the panel opens
#[derive(Default)]
pub struct Home {
    pub name: String,
    pub pic: Option<Arc<Rgba>>,
    pub recent: Vec<Recent>,
    pub new: HashSet<String>,
}
pub static HOME: Mutex<Option<Home>> = Mutex::new(None);

pub fn learn() {
    if crate::testing() && HOME.lock().unwrap().is_some() {
        return;
    }
    std::thread::spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let old = HOME.lock().unwrap().as_ref().map(|h| (h.name.clone(), h.pic.clone()));
        let (name, pic) = old.filter(|o| o.1.is_some()).unwrap_or_else(|| (user_name(), user_picture()));
        let h = Home { name, pic, recent: recent(12), new: new_apps() };
        *HOME.lock().unwrap() = Some(h);
        poke();
    });
}

fn reg(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 600];
    let mut n = 1200u32;
    let ok = unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) } == ERROR_SUCCESS;
    ok.then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])).filter(|s| !s.is_empty())
}

fn user_name() -> String {
    let me = std::env::var("USERNAME").unwrap_or_default();
    let k = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\LogonUI";
    let same = reg(HKEY_LOCAL_MACHINE, k, "LastLoggedOnSAMUser").is_some_and(|u| u.to_lowercase().ends_with(&format!("\\{}", me.to_lowercase())));
    reg(HKEY_LOCAL_MACHINE, k, "LastLoggedOnDisplayName").filter(|_| same).unwrap_or(me)
}

// the number Windows knows this account by
pub fn sid() -> Option<String> {
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
        let mut b = [0u64; 16];
        let mut n = 0;
        let ok = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), 128, &mut n).is_ok();
        let _ = CloseHandle(t);
        if !ok {
            return None;
        }
        let mut s = PWSTR::null();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s).ok()?;
        let sid = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        sid
    }
}

fn user_picture() -> Option<Arc<Rgba>> {
    unsafe {
        let sid = sid()?;
        let k = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{sid}");
        let file = ["Image192", "Image208", "Image240", "Image96"].iter().find_map(|v| reg(HKEY_LOCAL_MACHINE, &k, v))?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        crate::wallpaper::decode(&wic, &file, 192).ok().map(Arc::new)
    }
}

// what was opened lately, newest first
fn recent(most: usize) -> Vec<Recent> {
    let mut off = 1u32;
    let mut n = 4u32;
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"), w!("Start_TrackDocs"), RRF_RT_REG_DWORD, None, Some(&mut off as *mut _ as _), Some(&mut n));
    }
    if off == 0 {
        return vec![];
    }
    let dir = std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Recent");
    let mut v: Vec<(SystemTime, std::path::PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "lnk"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<Recent> = vec![];
    for (at, p) in v.into_iter().take(60) {
        let Some(path) = link_target(&p.display().to_string()) else { continue };
        // nothing on the network, it could be slow or gone
        let far = path.starts_with("\\\\") || unsafe { GetDriveTypeW(&HSTRING::from(&path[..3.min(path.len())])) } == 4;
        if far || out.iter().any(|o| o.path == path) || !std::path::Path::new(&path).is_file() {
            continue;
        }
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        out.push(Recent { name, path, secs: at.elapsed().map(|e| e.as_secs()).unwrap_or(0) });
        if out.len() >= most {
            break;
        }
    }
    out
}

fn link_target(p: &str) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(p), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        let n = b.iter().position(|c| *c == 0).unwrap_or(0);
        (n > 3).then(|| String::from_utf16_lossy(&b[..n]))
    }
}

// names of apps whose shortcut is only a few days old
fn new_apps() -> HashSet<String> {
    let mut out = HashSet::new();
    let mut dirs: Vec<std::path::PathBuf> = ["APPDATA", "PROGRAMDATA"].iter().filter_map(|v| std::env::var(v).ok()).map(|d| std::path::PathBuf::from(d).join("Microsoft\\Windows\\Start Menu\\Programs")).collect();
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let (Ok(m), p) = (e.metadata(), e.path()) else { continue };
            if m.is_dir() {
                dirs.push(p);
            } else if m.created().ok().and_then(|c| c.elapsed().ok()).is_some_and(|a| a.as_secs() < 6 * 86400) {
                out.extend(p.file_stem().map(|s| s.to_string_lossy().to_lowercase()));
            }
        }
    }
    // a fresh Windows has everything new
    if out.len() > 12 { HashSet::new() } else { out }
}

// The pinned apps of the Windows Start menu, group by group and row by row.
// Every tile is a guid, then the app, then its place. Groups are lists of those guids
pub fn windows_start() -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        let root = "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\Cache\\DefaultAccount";
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(root), None, KEY_READ, &mut k) != ERROR_SUCCESS {
            return out;
        }
        for i in 0..2000 {
            let mut n = [0u16; 256];
            let mut len = 256;
            if RegEnumKeyExW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            let name = String::from_utf16_lossy(&n[..len as usize]);
            if !name.contains("start.tilegrid$windows.data.curatedtilecollection") {
                continue;
            }
            let sub = HSTRING::from(format!("{name}\\Current"));
            let mut size = 0u32;
            let _ = RegGetValueW(k, &sub, w!("Data"), RRF_RT_REG_BINARY, None, None, Some(&mut size));
            let mut b = vec![0u8; size as usize];
            if RegGetValueW(k, &sub, w!("Data"), RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut size)) == ERROR_SUCCESS {
                out.extend(tiles(&b));
            }
        }
        let _ = RegCloseKey(k);
    }
    out
}

fn tiles(b: &[u8]) -> Vec<String> {
    let wide = |from: usize, n: usize| -> Option<String> { Some(String::from_utf16_lossy(&b.get(from..from + n * 2)?.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())) };
    let mut guids: Vec<(usize, String)> = vec![];
    let mut found: Vec<(String, String, i32, i32)> = vec![];
    let mut i = 2;
    while i + 4 < b.len() {
        // a guid is a text of 38 letters
        if b[i - 1] == 38 && b[i] == b'{' && b[i + 1] == 0 {
            if let Some(g) = wide(i, 38).filter(|g| g.ends_with('}')) {
                guids.push((i, g));
                i += 76;
                continue;
            }
        }
        if matches!(b[i], b'W' | b'P') && b[i + 1] == 0 && b[i + 2] == b'~' && b[i + 3] == 0 {
            let n = if b[i - 2] >= 128 { (b[i - 1] as usize) << 7 | (b[i - 2] as usize & 127) } else { b[i - 1] as usize };
            if let (Some(app), Some(g)) = (wide(i, n), guids.last()) {
                let mut at = i + n * 2;
                let (mut x, mut y) = (0, 0);
                if b.get(at..at + 2) == Some(&[0xca, 0x14]) {
                    at += 2;
                    while at + 1 < b.len() && matches!(b[at], 0x10 | 0x30) {
                        let v = b[at + 1] as i32 / 2;
                        if b[at] == 0x10 { x = v } else { y = v }
                        at += 2;
                    }
                }
                found.push((g.1.clone(), app[2..].to_string(), x, y));
                i = at;
                continue;
            }
        }
        i += 1;
    }
    // second time a tile's guid shows up is in the list of its group
    let mut group = 0;
    let mut seen = HashSet::new();
    let mut order: Vec<(i32, i32, i32, String)> = vec![];
    for (_, g) in &guids {
        match found.iter().find(|f| f.0 == *g) {
            Some(f) if !seen.insert(g.clone()) => order.push((group, f.3, f.2, f.1.clone())),
            Some(_) => {}
            None => group += 1,
        }
    }
    if order.len() < found.len() {
        order = found.iter().map(|f| (0, f.3, f.2, f.1.clone())).collect();
    }
    order.sort();
    order.into_iter().map(|o| o.3).collect()
}

// pins for the first time: what Windows has, or what is used most
fn first_pins(sh: &mut Shared) {
    let index = apps::with(|a| a.index.clone());
    if index.is_empty() {
        return;
    }
    let mut v: Vec<Pin> = vec![];
    let mut add = |name: &str, path: &str| {
        if v.len() < 24 && !v.iter().any(|p| p.path.eq_ignore_ascii_case(path)) {
            v.push(Pin { key: format!("find:{path}"), name: name.into(), path: path.into() });
        }
    };
    for id in windows_start() {
        let path = format!("shell:AppsFolder\\{id}");
        if let Some(a) = index.iter().find(|a| a.path.eq_ignore_ascii_case(&path)) {
            add(&a.name, &a.path);
        }
    }
    let mut most: Vec<_> = index.iter().filter(|a| a.runs > 2 && !a.path.contains("XboxGamingOverlay")).collect();
    most.sort_by_key(|a| std::cmp::Reverse(a.runs));
    let room = 12usize.saturating_sub(v.len());
    let names: HashSet<String> = v.iter().map(|p| p.path.to_lowercase()).collect();
    if v.len() < 6 {
        for a in most.into_iter().filter(|a| !names.contains(&a.path.to_lowercase())).take(room) {
            if v.len() < 24 {
                v.push(Pin { key: format!("find:{}", a.path), name: a.name.clone(), path: a.path.clone() });
            }
        }
    }
    sh.cfg.start_pins = v;
    sh.cfg.start_imported = true;
    sh.save();
}

pub struct Start {
    q: Field,
    all: bool,
    side: Spring,
    look: Spring,
    found: Vec<Found>,
    sel: usize,
    // the arrow keys are used, so show where we are
    keys: bool,
    at: usize,
    lists: [Scroll; 3],
    sheet: Option<Sheet>,
    // pin that is dragged: index, where it was taken, moving yet
    drag: Option<(usize, (f32, f32), bool)>,
    mouse: (f32, f32),
    pic: Option<ID2D1Bitmap1>,
    ans: crate::web::Answer,
    // icons of the long list are on their way
    asked: bool,
}

impl Start {
    pub fn new(_: &Shared) -> Start {
        learn();
        find::learn_files();
        if !crate::testing() {
            apps::reindex();
        }
        Start {
            q: Field::default(),
            all: false,
            side: Spring::at(0.0),
            look: Spring::at(0.0),
            found: vec![],
            sel: 0,
            keys: false,
            at: 0,
            lists: Default::default(),
            sheet: None,
            drag: None,
            mouse: (0.0, 0.0),
            pic: None,
            ans: Default::default(),
            asked: false,
        }
    }

    fn set_q(&mut self, sh: &Shared) {
        self.found = crate::web::offer(find::search(&self.q.s, 9), sh, &self.q.s);
        self.ans.typed(&self.q.s);
        self.sel = 0;
        self.lists[2] = Scroll::default();
    }

    fn app_menu(&mut self, sh: &Shared, at: (f32, f32), name: &str, path: &str) {
        let store = path.contains('!');
        let mut v = vec![e(OUT, "Open", MenuAct::Run(path.into()))];
        let exe = apps::target(path).map(|t| t.0).filter(|t| t.to_lowercase().ends_with(".exe"));
        if exe.is_some() {
            v.push(e(ADMIN, "Run as administrator", MenuAct::RunAs(path.into())));
            v.push(e(FOLDER, "Open file location", MenuAct::Where(path.into())));
        }
        v.push(e("", "", MenuAct::None));
        if sh.cfg.start_pins.iter().any(|p| p.path == path) {
            v.push(e(PIN, "Unpin from Start", MenuAct::StartUnpin(path.into())));
        } else {
            v.push(e(PIN, "Pin to Start", MenuAct::StartPin(name.into(), path.into())));
        }
        v.push(e(PIN, "Pin to bar", MenuAct::PinApp(name.into(), path.into())));
        if store || exe.is_some() {
            v.push(e("", "", MenuAct::None));
            v.push(e(TRASH, "Uninstall", MenuAct::Run("ms-settings:appsfeatures".into())));
        }
        self.sheet = Some(Sheet::new(at, v));
    }

    fn typing_keys(&mut self, ui: &mut Ui, sh: &mut Shared, acts: &mut Vec<Act>) {
        let keys = std::mem::take(&mut ui.keys);
        let looking = !self.q.s.is_empty();
        let pins = sh.cfg.start_pins.len();
        for k in keys {
            let v = VIRTUAL_KEY(k & 255);
            if self.sheet.is_some() {
                ui.keys.push(k);
                continue;
            }
            if looking {
                let n = self.found.len().max(1);
                match v {
                    VK_ESCAPE if self.ans.on() => self.ans.close(),
                    VK_RETURN if self.ans.on() => acts.extend(crate::web::browser(&self.found).map(|i| self.found[i].clone()).iter().flat_map(|f| find::go(sh, f))),
                    VK_DOWN | VK_TAB | VK_UP if self.ans.on() => {}
                    VK_DOWN | VK_TAB => self.sel = (self.sel + 1) % n,
                    VK_UP => self.sel = (self.sel + n - 1) % n,
                    VK_RETURN => {
                        if let Some(f) = self.found.get(self.sel).cloned() {
                            match &f {
                                Found::App { path, .. } if k & CTRL != 0 && k & SHIFT != 0 => acts.push(Act::Menu(MenuAct::RunAs(path.clone()))),
                                Found::Do { act: Quick::Ask(q), .. } => self.ans.ask(q),
                                _ => acts.extend(find::go(sh, &f)),
                            }
                        }
                    }
                    VK_ESCAPE => {
                        self.q.set("");
                        self.set_q(sh);
                    }
                    _ => ui.keys.push(k),
                }
                continue;
            }
            match v {
                VK_ESCAPE if self.all => self.all = false,
                VK_TAB => self.all = !self.all,
                VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if !self.all && pins > 0 => {
                    let d: i32 = match v {
                        VK_LEFT => -1,
                        VK_RIGHT => 1,
                        VK_UP => -(COLS as i32),
                        _ => COLS as i32,
                    };
                    let to = self.at as i32 + d;
                    if !self.keys {
                        self.keys = true;
                    } else if to >= 0 && to < pins as i32 {
                        self.at = to as usize;
                    }
                }
                VK_DOWN | VK_NEXT if self.all => self.lists[1].to += if v == VK_DOWN { 88.0 } else { 380.0 },
                VK_UP | VK_PRIOR if self.all => self.lists[1].to -= if v == VK_UP { 88.0 } else { 380.0 },
                VK_RETURN if self.keys && !self.all => acts.extend(sh.cfg.start_pins.get(self.at).map(|p| Act::Menu(MenuAct::Run(p.path.clone())))),
                _ => ui.keys.push(k),
            }
        }
    }

    // pinned apps on top, recent files below
    fn home(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R, acts: &mut Vec<Act>) {
        let recent: Vec<Recent> = if sh.cfg.recent { HOME.lock().unwrap().as_ref().map(|h| h.recent.clone()).unwrap_or_default() } else { vec![] };
        let n = sh.cfg.start_pins.len();
        let rows = n.div_ceil(COLS).max(1);
        let room = r.h - 38.0;
        let want = rows.min(if recent.is_empty() { 9 } else { 3 }) as f32 * CELL;
        let lines = if recent.is_empty() { 0 } else { (((room - want - 40.0) / LINE) as usize).min(recent.len().div_ceil(2)) };
        let tall = if lines == 0 { room } else { want };

        ui.pen.text("Pinned", r.x + 24.0, r.y + 15.0, 13.5, 600, th.text, Al::L);
        let v = R::new(r.x + 12.0, r.y + 38.0, r.w - 24.0, tall);
        if n == 0 {
            let s = if sh.cfg.start_imported { "Right-click an app to pin it here" } else { "Loading your apps" };
            ui.pen.text(s, v.cx(), v.y + 40.0, 12.5, 500, th.dim, Al::M);
        }
        let y0 = self.lists[0].begin(ui, v, rows as f32 * CELL);
        if self.keys {
            let y = (self.at / COLS) as f32 * CELL;
            self.lists[0].show(y, y + CELL, v.h);
        }
        let cw = v.w / COLS as f32;
        let m = ui.mouse_at();
        let place = |i: usize| (v.x + (i % COLS) as f32 * cw, (i / COLS) as f32 * CELL);
        // dragging a pin to another place
        if let Some((i, from, moving)) = self.drag {
            if ui.active == 0 {
                self.drag = None;
                if moving {
                    sh.save();
                    ui.click = 0;
                }
            } else {
                let moving = moving || (m.0 - from.0).hypot(m.1 - from.1) > 7.0;
                let mut at = i;
                if moving && i < n {
                    let c = ((m.0 - v.x) / cw).floor().clamp(0.0, COLS as f32 - 1.0) as usize;
                    let l = ((m.1 - y0) / CELL).floor().max(0.0) as usize;
                    at = (l * COLS + c).min(n - 1);
                    if at != i {
                        let p = sh.cfg.start_pins.remove(i);
                        sh.cfg.start_pins.insert(at, p);
                    }
                }
                self.drag = Some((at, from, moving));
                ui.busy = true;
            }
        }
        let held = self.drag.filter(|d| d.2).map(|d| d.0);
        let mut order: Vec<usize> = (0..n).collect();
        if let Some(h) = held {
            order.retain(|i| *i != h);
            order.push(h);
        }
        for i in order {
            let p = sh.cfg.start_pins[i].clone();
            let k = id(&p.key);
            let (tx, ty) = place(i);
            let mut x = ui.go(sub(k, 11), tx, SLIDE);
            let mut y = y0 + ui.go(sub(k, 12), ty, SLIDE);
            let up = ui.go(sub(k, 13), (held == Some(i)) as u32 as f32, POP);
            if held == Some(i) {
                (x, y) = (lerp(x, m.0 - cw / 2.0, up.min(1.0)), lerp(y, m.1 - 38.0, up.min(1.0)));
            }
            if y > v.b() || y + CELL < v.y {
                continue;
            }
            let c = R::new(x, y, cw, CELL);
            ui.hit(k, c.grow(-3.0));
            let on = if self.keys && self.at == i { 1.0 } else { 0.0 };
            let (h, d) = (ui.hover(k).max(ui.go(sub(k, 14), on, SNAP)), ui.press(k));
            let s = 1.0 + 0.05 * h - 0.06 * d + 0.08 * up;
            let q = R::mid(c.cx(), c.y + 35.0, 56.0 * s, 56.0 * s);
            if up > 0.01 {
                ui.pen.shadow(q, soft(th, 1.1), 16.0, 7.0, 0.7 * up.min(1.0));
                ui.pen.fill(q, soft(th, 1.1), C(th.pop.0, th.pop.1, th.pop.2, up.min(1.0)));
            }
            tile_box(&ui.pen, th, q, soft(th, 1.1), h * 1.1);
            let glide = 1.0 - (self.lists[0].x.v.abs() / 60.0 + h * (1.0 - h) * 8.0 + up).min(1.0);
            sh.pic(&ui.pen, &p.key, &p.name, &p.path, R::mid(q.cx(), q.cy(), 34.0 * s, 34.0 * s), 1.0, glide);
            ui.pen.text_max(&p.name, c.cx(), c.y + 77.0, 11.5, 500, th.text.mix(th.dim, 0.35 * (1.0 - h)), Al::M, cw - 4.0);
            if ui.active == k && self.drag.is_none() {
                self.drag = Some((i, m, false));
            }
            if ui.clicked(k) {
                acts.push(Act::Menu(MenuAct::Run(p.path.clone())));
            }
            if ui.rclick == k {
                ui.rclick = 0;
                self.app_menu(sh, m, &p.name, &p.path);
            }
        }
        self.lists[0].end(ui, th, id("st-l0"), v, rows as f32 * CELL);

        if lines == 0 {
            return;
        }
        let y = r.y + 38.0 + tall + 8.0;
        ui.pen.text("Recent", r.x + 24.0, y + 11.0, 13.5, 600, th.text, Al::L);
        let half = (r.w - 24.0) / 2.0;
        for (i, f) in recent.iter().take(lines * 2).enumerate() {
            let q = R::new(r.x + 12.0 + (i % 2) as f32 * half, y + 30.0 + (i / 2) as f32 * LINE, half - 4.0, LINE - 3.0);
            let k = sub(id("st-rec"), i as u64);
            glow(ui, th, k, q, soft(th, 0.8));
            sh.pic(&ui.pen, &find::file_key(&f.path), &f.name, &f.path, R::mid(q.x + 26.0, q.cy(), 26.0, 26.0), 1.0, 1.0);
            ui.pen.text_max(&f.name, q.x + 50.0, q.cy() - 8.0, 12.5, 500, th.text, Al::L, q.w - 62.0);
            ui.pen.text_max(&format!("{} · {}", find::place(&f.path), ago(f.secs)), q.x + 50.0, q.cy() + 9.0, 11.0, 500, th.dim, Al::L, q.w - 62.0);
            if ui.clicked(k) {
                acts.push(Act::Menu(MenuAct::Run(f.path.clone())));
            }
            if ui.rclick == k {
                ui.rclick = 0;
                self.sheet = Some(Sheet::new(m, vec![e(OUT, "Open", MenuAct::Run(f.path.clone())), e(FOLDER, "Show in folder", MenuAct::Where(f.path.clone())), e(DOC, "Copy path", MenuAct::Copy(f.path.clone()))]));
            }
        }
    }

    // everything, by letter
    fn every(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R, acts: &mut Vec<Act>) {
        ui.pen.text("All apps", r.x + 24.0, r.y + 15.0, 13.5, 600, th.text, Al::L);
        let list = apps::with(|a| a.index.clone());
        if !std::mem::replace(&mut self.asked, !list.is_empty()) {
            apps::all_icons();
        }
        let new = HOME.lock().unwrap().as_ref().map(|h| h.new.clone()).unwrap_or_default();
        let first = |s: &str| s.chars().find(|c| c.is_alphanumeric()).map(|c| if c.is_numeric() { '#' } else { c.to_uppercase().next().unwrap_or(c) }).unwrap_or('#');
        let mut groups: Vec<(char, Vec<&apps::StartApp>)> = vec![];
        let fresh: Vec<_> = list.iter().filter(|a| new.contains(&a.low)).take(6).collect();
        if !fresh.is_empty() {
            groups.push(('*', fresh));
        }
        let mut sorted: Vec<&apps::StartApp> = list.iter().collect();
        sorted.sort_by_key(|a| (first(&a.low) != '#', first(&a.low), &a.low));
        for a in sorted {
            let c = first(&a.low);
            match groups.last_mut() {
                Some(g) if g.0 == c => g.1.push(a),
                _ => groups.push((c, vec![a])),
            }
        }
        const N: usize = 3;
        const ROW: f32 = 42.0;
        const TITLE: f32 = 32.0;
        let tall: f32 = groups.iter().map(|g| TITLE + g.1.len().div_ceil(N) as f32 * ROW + 6.0).sum();
        let v = R::new(r.x + 12.0, r.y + 38.0, r.w - 52.0, r.h - 38.0);
        let mut y = self.lists[1].begin(ui, v, tall);
        let cw = v.w / N as f32;
        let glide = 1.0 - (self.lists[1].x.v.abs() / 60.0).min(1.0);
        let m = ui.mouse_at();
        let mut tops = vec![];
        for (c, g) in &groups {
            tops.push((*c, y - v.y + self.lists[1].x.x));
            let h = TITLE + g.len().div_ceil(N) as f32 * ROW + 6.0;
            if y + h > v.y && y < v.b() {
                let s = if *c == '*' { "New".to_string() } else { c.to_string() };
                ui.pen.text(&s, v.x + 12.0, y + 16.0, 12.0, 700, th.dim, Al::L);
                for (i, a) in g.iter().enumerate() {
                    let q = R::new(v.x + (i % N) as f32 * cw, y + TITLE + (i / N) as f32 * ROW, cw - 4.0, ROW - 2.0);
                    if q.y > v.b() || q.b() < v.y {
                        continue;
                    }
                    let k = sub(id(&a.path), *c as u64);
                    glow(ui, th, k, q, soft(th, 0.75));
                    sh.pic(&ui.pen, &format!("find:{}", a.path), &a.name, &a.path, R::mid(q.x + 23.0, q.cy(), 24.0, 24.0), 1.0, glide);
                    ui.pen.text_max(&a.name, q.x + 44.0, q.cy(), 12.5, 500, th.text, Al::L, q.w - 52.0);
                    if ui.clicked(k) {
                        acts.push(Act::Menu(MenuAct::Run(a.path.clone())));
                    }
                    if ui.rclick == k {
                        ui.rclick = 0;
                        self.app_menu(sh, m, &a.name, &a.path);
                    }
                }
            }
            y += h;
        }
        self.lists[1].end(ui, th, id("st-l1"), v, tall);
        // the letters on the right jump there
        let step = ((r.h - 38.0) / tops.len().max(1) as f32).min(19.0);
        let now = self.lists[1].x.x;
        let cur = tops.iter().rposition(|t| t.1 <= now + 24.0).unwrap_or(0);
        let y0 = r.y + 38.0 + ((r.h - 38.0) - step * tops.len() as f32) / 2.0;
        for (i, (c, top)) in tops.iter().enumerate() {
            let q = R::new(r.r() - 34.0, y0 + i as f32 * step, 24.0, step);
            let k = sub(id("st-abc"), i as u64);
            ui.hit(k, q);
            let h = ui.hover(k).max(ui.go(sub(k, 2), (i == cur) as u32 as f32, SNAP));
            if *c == '*' {
                ui.pen.dot(q.cx(), q.cy(), 2.2, th.faint.mix(th.text, h));
            } else {
                ui.pen.text(&c.to_string(), q.cx(), q.cy(), 9.5, 600, th.faint.mix(th.text, h), Al::M);
            }
            if ui.active == k || ui.clicked(k) {
                self.lists[1].to = *top;
            }
        }
    }

    fn results(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R, acts: &mut Vec<Act>) {
        let n = self.found.len();
        let v = R::new(r.x + 12.0, r.y, 352.0, r.h);
        let y = self.lists[2].begin(ui, v, n as f32 * 48.0);
        if self.keys || ui.wheel == 0.0 {
            let t = self.sel as f32 * 48.0;
            self.lists[2].show(t, t + 48.0, v.h);
        }
        let sy = ui.go(id("st-sel"), self.sel as f32, Feel(7.0, 1.0));
        ui.pen.fill(R::new(v.x, y + sy * 48.0 + 1.0, v.w - 6.0, 46.0), soft(th, 0.85), th.hover.a(1.35));
        let moved = ui.mouse_at() != std::mem::replace(&mut self.mouse, ui.mouse_at());
        for i in 0..n {
            let q = R::new(v.x, y + i as f32 * 48.0, v.w - 6.0, 48.0);
            let k = sub(id("st-res"), i as u64);
            ui.hit(k, q);
            if ui.over(k) && moved {
                self.sel = i;
            }
            let f = self.found[i].clone();
            find::line(ui, sh, th, q, &f, 28.0, true);
            if ui.clicked(k) {
                match &f {
                    Found::Do { act: Quick::Ask(q), .. } => self.ans.ask(q),
                    _ => acts.extend(find::go(sh, &f)),
                }
            }
            if ui.rclick == k {
                ui.rclick = 0;
                if let Found::App { name, path } = &f {
                    let m = ui.mouse_at();
                    self.app_menu(sh, m, name, path);
                }
            }
        }
        self.lists[2].end(ui, th, id("st-l2"), v, n as f32 * 48.0);

        // the picked one, big, with everything that can be done with it
        let Some(f) = self.found.get(self.sel).cloned() else { return };
        let c = R::new(v.r() + 12.0, r.y, r.r() - 16.0 - v.r() - 12.0, r.h - 4.0);
        ui.pen.fill(c, soft(th, 1.0), th.hover.a(0.55));
        let q = R::mid(c.cx(), c.y + 66.0, 76.0, 76.0);
        let mut word = "";
        let (name, sub_, mut todo): (String, String, Vec<Entry>) = match &f {
            Found::App { name, path } => {
                tile_box(&ui.pen, th, q, soft(th, 1.35), 0.0);
                sh.pic(&ui.pen, &format!("find:{path}"), name, path, R::mid(q.cx(), q.cy(), 48.0, 48.0), 1.0, 1.0);
                let pinned = sh.cfg.start_pins.iter().any(|p| p.path == *path);
                let mut v = vec![e(OUT, "Open", MenuAct::Run(path.clone()))];
                if !path.contains('!') && !path.contains("://") {
                    v.push(e(ADMIN, "Run as administrator", MenuAct::RunAs(path.clone())));
                    v.push(e(FOLDER, "Open file location", MenuAct::Where(path.clone())));
                }
                v.push(if pinned { e(PIN, "Unpin from Start", MenuAct::StartUnpin(path.clone())) } else { e(PIN, "Pin to Start", MenuAct::StartPin(name.clone(), path.clone())) });
                v.push(e(PIN, "Pin to bar", MenuAct::PinApp(name.clone(), path.clone())));
                (name.clone(), "App".into(), v)
            }
            Found::File { name, path, dir } => {
                let k = if *dir { "find:folder".into() } else { find::file_key(path) };
                tile_box(&ui.pen, th, q, soft(th, 1.35), 0.0);
                sh.pic(&ui.pen, &k, name, path, R::mid(q.cx(), q.cy(), 48.0, 48.0), 1.0, 1.0);
                (name.clone(), format!("in {}", find::place(path)), vec![e(OUT, "Open", MenuAct::Run(path.clone())), e(FOLDER, "Show in folder", MenuAct::Where(path.clone())), e(DOC, "Copy path", MenuAct::Copy(path.clone()))])
            }
            Found::Page { name, icon, path } => {
                tile_box(&ui.pen, th, q, soft(th, 1.35), 0.0);
                ui.pen.icon(icon, q.cx(), q.cy(), 34.0, th.text);
                (name.to_string(), "Windows settings".into(), vec![e(OUT, "Open", MenuAct::Run(path.to_string()))])
            }
            Found::Do { icon, label, hint, act } => {
                word = act.word();
                tile_box(&ui.pen, th, q, soft(th, 1.35), 0.0);
                ui.pen.icon(icon, q.cx(), q.cy(), 34.0, th.text);
                (label.clone(), hint.clone(), vec![])
            }
        };
        ui.pen.text_max(&name, c.cx(), q.b() + 24.0, 15.0, 600, th.text, Al::M, c.w - 28.0);
        ui.pen.text_max(&sub_, c.cx(), q.b() + 44.0, 11.5, 500, th.dim, Al::M, c.w - 28.0);
        let mut y = q.b() + 66.0;
        if todo.is_empty() {
            let b = R::mid(c.cx(), y + 17.0, 120.0, 32.0);
            let go = pill(ui, th, id("st-do"), b, word, 1.0);
            match &f {
                Found::Do { act: Quick::Ask(q), .. } if go => self.ans.ask(q),
                _ if go => acts.extend(find::go(sh, &f)),
                _ => {}
            }
            // the other way to look for it
            if sh.cfg.answers > 0 && matches!(&f, Found::Do { act: Quick::Web(_), .. }) {
                let s = format!("Ask {}", crate::web::who(sh));
                let w = (ui.pen.tw(&s, 12.5, 600) + 36.0).max(120.0);
                if pill(ui, th, id("st-ask"), R::mid(c.cx(), y + 57.0, w, 32.0), &s, 0.0) {
                    self.ans.ask(&self.q.s);
                }
            }
        }
        for (i, m) in todo.drain(..).enumerate() {
            if y + 34.0 > c.b() {
                break;
            }
            let b = R::new(c.x + 10.0, y, c.w - 20.0, 34.0);
            if menu_row(ui, th, sub(id("st-act"), i as u64), b, &m, soft(th, 0.7), false) == Some(true) {
                acts.push(Act::Menu(m.act));
            }
            y += 35.0;
        }
    }

    fn foot(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R, tips: &mut Tips, acts: &mut Vec<Act>) {
        ui.pen.fill(r, 0.0, th.track.a(0.16));
        ui.pen.fill(R::new(r.x, r.y, r.w, 1.0), 0.0, th.track.a(0.35));
        let (name, pic) = HOME.lock().unwrap().as_ref().map(|h| (h.name.clone(), h.pic.clone())).unwrap_or_default();
        let y = r.cy();
        let w = ui.pen.tw(&name, 13.0, 600).min(180.0);
        let b = R::new(r.x + 12.0, y - 21.0, w + 62.0, 42.0);
        glow(ui, th, id("st-me"), b, soft(th, 0.9));
        let a = R::mid(b.x + 25.0, y, 32.0, 32.0);
        let rad = if th.tr < 1.0 { 0.0 } else { 16.0 };
        if let Some(p) = &pic {
            if self.pic.is_none() {
                self.pic = sh.g.bitmap(&p.px, p.w, p.h);
            }
            if let Some(b) = &self.pic {
                let s = p.w.min(p.h) as f32;
                ui.pen.clip_round(a, rad);
                ui.pen.image_part(b, a, R::mid(p.w as f32 / 2.0, p.h as f32 / 2.0, s, s), 1.0);
                ui.pen.unclip_round();
            }
        } else {
            ui.pen.fill(a, rad, th.track);
            ui.pen.icon(USER, a.cx(), a.cy(), 18.0, th.text);
        }
        ui.pen.text_max(&name, b.x + 50.0, y, 13.0, 600, th.text, Al::L, 184.0);
        tips.add(ui, id("st-me"), b, "Your account");
        if ui.clicked(id("st-me")) {
            acts.push(Act::Open("ms-settings:yourinfo"));
        }
        let places: [(&'static str, &str, &'static str); 6] = [
            (DOC, "Documents", "shell:Personal"),
            (SAVE, "Downloads", "shell:Downloads"),
            (PHOTO, "Pictures", "shell:My Pictures"),
            (SLIDERS, "Bar settings", ""),
            (GEAR, "Windows settings", "ms-settings:"),
            (POWER, "Power", "power"),
        ];
        for (i, (d, s, p)) in places.iter().enumerate() {
            let x = r.r() - 31.0 - (5 - i) as f32 * 41.0 - if i < 3 { 14.0 } else { 0.0 };
            let k = sub(id("st-go"), i as u64);
            let hit = knob(ui, th, k, d, x, y, 36.0, 17.5, th.text);
            tips.add(ui, k, R::mid(x, y, 36.0, 36.0), if self.sheet.is_some() { "" } else { s });
            if !hit {
                continue;
            }
            match *p {
                "power" => {
                    let v = vec![e(LOCK, "Lock", MenuAct::Lock), e(MOON, "Sleep", MenuAct::Sleep), e(OUT, "Sign out", MenuAct::SignOut), e("", "", MenuAct::None), e(RESTART, "Restart", MenuAct::Restart), e(POWER, "Shut down", MenuAct::Shutdown)];
                    self.sheet = Some(Sheet::new((r.r() - 12.0, y - 24.0), v));
                }
                "" => acts.push(Act::Menu(MenuAct::Settings)),
                p => acts.push(Act::Open(p)),
            }
        }
        ui.pen.fill(R::new(r.r() - 31.0 - 3.0 * 41.0 + 13.5, y - 9.0, 1.0, 18.0), 0.0, th.track);
    }
}

impl Panel for Start {
    fn kind(&self) -> PopKind {
        PopKind::Start
    }
    fn typing(&self) -> bool {
        true
    }
    fn size(&mut self, _: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        (W, 662f32.min(tall))
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let mut acts = vec![];
        if !sh.cfg.start_imported {
            first_pins(sh);
        }
        if self.q.feed(ui, 200) {
            self.set_q(sh);
        }
        self.ans.tick();
        self.typing_keys(ui, sh, &mut acts);
        self.at = self.at.min(sh.cfg.start_pins.len().saturating_sub(1));
        let dt = ui.dt;
        ui.busy |= self.side.step(self.all as u32 as f32, SLIDE, dt) | self.look.step(!self.q.s.is_empty() as u32 as f32, Feel(4.0, 1.0), dt);
        let (side, look) = (self.side.x.clamp(0.0, 1.0), self.look.x.clamp(0.0, 1.0));

        let f = R::new(r.x + 16.0, r.y + 16.0, r.w - 32.0, 44.0);
        let k = id("st-q");
        ui.hit(k, f);
        let h = ui.hover(k);
        ui.pen.fill(f, soft(th, 0.7), th.track.a(0.42 + 0.16 * h));
        if th.bevel {
            bevel(&ui.pen, f, true);
        } else {
            ui.pen.stroke(f, soft(th, 0.7), 1.0, th.track.a(0.55));
        }
        ui.pen.icon_w(SEARCH, f.x + 22.0, f.cy(), 16.0, 2.2, th.dim.mix(th.text, look));
        self.q.draw(ui, th, k, R::new(f.x + 42.0, f.y + 4.0, f.w - 86.0, f.h - 8.0), 14.0, "Search apps, files and settings", true);
        if look > 0.01 {
            let was = ui.pen.alpha;
            ui.pen.alpha *= look;
            let (k, x) = (id("st-x"), ui.pen.snap(R::mid(f.r() - 22.0, f.cy(), 28.0, 28.0)));
            ui.hit(k, x);
            let h = ui.hover(k);
            ui.pen.fill(x, crate::float::edge(th, x.h), th.hover.a(h * 1.5));
            crate::float::x_mark(&mut ui.pen, th, x, th.dim.mix(th.text, h));
            if ui.clicked(k) {
                self.q.set("");
                self.set_q(sh);
            }
            ui.pen.alpha = was;
        }

        let body = R::new(r.x, r.y + HEAD, r.w, r.h - HEAD - FOOT - 4.0);
        let live = self.sheet.is_none();
        faded(ui, (1.0 - side) * (1.0 - look), live && !self.all && self.q.s.is_empty(), |ui| self.home(ui, sh, th, body.shift(-side * 46.0, look * 10.0), &mut acts));
        faded(ui, side * (1.0 - look), live && self.all && self.q.s.is_empty(), |ui| self.every(ui, sh, th, body.shift((1.0 - side) * 46.0, look * 10.0), &mut acts));
        // one button for both lists: it stays in place, only its name changes
        faded(ui, 1.0 - look, live && self.q.s.is_empty(), |ui| {
            let b = ui.pen.snap(R::new(body.r() - 116.0, body.y + look * 10.0, 96.0, 30.0));
            if pill(ui, th, id("st-all"), b, "", 0.0) {
                self.all = !self.all;
                ui.busy = true;
            }
            let (s, a) = if side < 0.5 { ("All apps", 1.0 - side * 2.0) } else { ("Pinned", side * 2.0 - 1.0) };
            ui.pen.text(s, b.cx(), b.cy(), 12.0, 600, th.text.a(a), Al::M);
        });
        let on = self.ans.on();
        let a = ui.go(id("st-ans"), on as u32 as f32, Feel(5.0, 1.0)).clamp(0.0, 1.0);
        faded(ui, look * (1.0 - a), live && !on && !self.q.s.is_empty(), |ui| self.results(ui, sh, th, body.shift(0.0, (1.0 - look) * -10.0), &mut acts));
        faded(ui, look * a, live && on, |ui| acts.extend(self.ans.draw(ui, sh, th, R::new(body.x + 16.0, body.y - 4.0, body.w - 32.0, body.h + 4.0), live)));
        let mut tips = Tips::default();
        self.foot(ui, sh, th, R::new(r.x, r.b() - FOOT, r.w, FOOT), &mut tips, &mut acts);
        if let Some(mut s) = self.sheet.take() {
            let (keep, act) = s.draw(ui, th, r);
            acts.extend(act.map(Act::Menu));
            if keep {
                self.sheet = Some(s);
            }
        }
        tips.draw(ui, th, r);
        acts
    }
}

#[cfg(debug_assertions)]
pub fn demo() -> Home {
    let f = |name: &str, path: &str, secs| Recent { name: name.into(), path: path.into(), secs };
    Home {
        name: "Sam Taylor".into(),
        pic: None,
        recent: vec![f("Holiday plan.docx", "C:\\Users\\Sam\\Documents\\Holiday plan.docx", 240), f("Budget.xlsx", "C:\\Users\\Sam\\Documents\\Budget.xlsx", 4000), f("beach.jpg", "C:\\Users\\Sam\\Pictures\\Summer\\beach.jpg", 9000), f("song idea.mp3", "C:\\Users\\Sam\\Music\\song idea.mp3", 90000)],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect()
    }
    // the way Windows writes it down, cut to what matters
    #[test]
    fn start_layout() {
        let g = |n: u32| format!("{{{n:08X}-0000-0000-0000-000000000000}}");
        let tile = |n: u32, app: &str, place: &[u8]| {
            let mut v = vec![38u8];
            v.extend(wide(&g(n)));
            v.extend([0x0a, 0xd2, 0x0a]);
            let len = app.len();
            if len > 127 { v.extend([(len & 127) as u8 | 128, (len >> 7) as u8]) } else { v.push(len as u8) }
            v.extend(wide(app));
            v.extend([0xca, 0x14]);
            v.extend(place);
            v.extend([0, 0xca, 0x1e, 0x10, 4, 0x30, 4, 0]);
            v
        };
        let long = format!("W~C:\\{}\\app.exe", "folder\\".repeat(20));
        let mut b = vec![2u8, 0, 0, 0];
        b.extend(tile(1, "W~Chrome", &[0x10, 4]));
        b.extend(tile(2, &long, &[0x30, 4]));
        b.extend(tile(3, "P~Store!App", &[]));
        b.extend(tile(4, "P~Other!App", &[]));
        for n in [90u32, 1, 2, 4, 91, 3] {
            b.push(38);
            b.extend(wide(&g(n)));
        }
        b.extend([0; 8]);
        assert_eq!(tiles(&b), vec!["Other!App".to_string(), "Chrome".into(), long[2..].to_string(), "Store!App".into()]);
    }
}

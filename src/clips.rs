// Remembers what was copied. Only in memory, only when the user switched it on,
// and never what a password manager marks as secret. Pinned texts are kept, locked to the Windows account
use crate::{ai, apps, bar::*, config, geom::*, gfx::*, icons::*, live, panel::*, pics::*, theme::*, ui::*, wallpaper::*, widgets::*};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, DataExchange::*, Memory::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const TEXT: u32 = 13;
const DIB: u32 = 8;
const DROP: u32 = 15;
const MOST: usize = 60;
const ROOM: usize = 80 << 20;

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Text,
    Link,
    Colour(u32),
    Files(Vec<String>),
    // size of the picture
    Picture(u32, u32),
}

pub struct Clip {
    pub id: u64,
    pub what: What,
    pub text: String,
    // the same with its fonts and colours, for programs that want it
    rich: Vec<(u32, Vec<u8>)>,
    png: Vec<u8>,
    small: Option<Arc<Rgba>>,
    exe: String,
    at: Instant,
    pin: bool,
}

impl Clip {
    fn size(&self) -> usize {
        self.text.len() + self.png.len() + self.rich.iter().map(|r| r.1.len()).sum::<usize>() + self.small.as_ref().map_or(0, |s| s.px.len())
    }
    fn same(&self, o: &Clip) -> bool {
        self.what == o.what && self.text == o.text && self.png == o.png
    }
}

static LIST: Mutex<Vec<Arc<Clip>>> = Mutex::new(vec![]);
static NEXT: AtomicU64 = AtomicU64::new(1);
static ON: AtomicBool = AtomicBool::new(false);
static RUNS: AtomicBool = AtomicBool::new(false);

// follows the switches in settings
pub fn watch(c: &config::Config) {
    if crate::harmless() {
        return;
    }
    let on = c.clips;
    crate::keys::CLIP.store(on && c.clip_key, Relaxed);
    let was = ON.swap(on, Relaxed);
    if !on {
        // off means forgotten
        LIST.lock().unwrap().clear();
        return;
    }
    if !was {
        *LIST.lock().unwrap() = pins();
    }
    if !RUNS.swap(true, Relaxed) {
        let _ = std::thread::Builder::new().name("clips".into()).spawn(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let h = crate::window(w!("EdgelumeClips"), WS_EX_TOOLWINDOW, RECT::default());
            let _ = AddClipboardFormatListener(h);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                DispatchMessageW(&m);
                if crate::events().iter().any(|e| e.msg == WM_CLIPBOARDUPDATE) && ON.load(Relaxed) {
                    if let Some(c) = look(h) {
                        keep(c);
                        live::poke();
                    }
                }
            }
        });
    }
}

fn keep(mut c: Clip) {
    let mut l = LIST.lock().unwrap();
    if let Some(i) = l.iter().position(|o| o.same(&c)) {
        let old = l.remove(i);
        (c.id, c.pin) = (old.id, old.pin);
        // when it was pasted from here, we are the last owner
        if c.exe.to_lowercase().ends_with("\\edgelume.exe") {
            c.exe = old.exe.clone();
        }
        if c.rich.is_empty() {
            c.rich = old.rich.clone();
        }
    }
    l.insert(0, Arc::new(c));
    // the oldest go first, pinned ones stay
    while l.len() > MOST || l.iter().map(|c| c.size()).sum::<usize>() > ROOM {
        let Some(i) = l.iter().rposition(|c| !c.pin).filter(|i| *i > 0) else { break };
        l.remove(i);
    }
}

fn pins() -> Vec<Arc<Clip>> {
    let v: Vec<String> = std::fs::read(config::dir().join("pins.dat")).ok().and_then(|b| ai::lock(&b, true)).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v.into_iter().map(|t| Arc::new(Clip { pin: true, ..of_text(t) })).collect()
}
fn save_pins() {
    if crate::testing() {
        return;
    }
    let v: Vec<String> = LIST.lock().unwrap().iter().filter(|c| c.pin && !c.text.is_empty()).map(|c| c.text.clone()).collect();
    let f = config::dir().join("pins.dat");
    if v.is_empty() {
        let _ = std::fs::remove_file(f);
    } else if let Some(b) = serde_json::to_vec(&v).ok().and_then(|b| ai::lock(&b, false)) {
        let _ = std::fs::write(f, b);
    }
}

fn of_text(text: String) -> Clip {
    let t = text.trim();
    let web = (t.starts_with("https://") || t.starts_with("http://")) && !t.contains(char::is_whitespace) && t.len() > 10;
    let what = if let Some(c) = colour(t) { What::Colour(c) } else if web { What::Link } else { What::Text };
    Clip { id: NEXT.fetch_add(1, Relaxed), what, text, rich: vec![], png: vec![], small: None, exe: String::new(), at: Instant::now(), pin: false }
}

// "#1e90ff" or "#fff"
pub fn colour(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    let h = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
    if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) { u32::from_str_radix(&h, 16).ok() } else { None }
}

struct Open;
impl Open {
    fn new(h: HWND) -> Option<Open> {
        // other programs may still hold it
        for _ in 0..12 {
            if unsafe { OpenClipboard(Some(h)).is_ok() } {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn format(n: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(n) }
}
unsafe fn read(f: u32, most: usize) -> Option<Vec<u8>> {
    IsClipboardFormatAvailable(f).ok()?;
    let h = HGLOBAL(GetClipboardData(f).ok()?.0);
    let n = GlobalSize(h);
    let p = GlobalLock(h) as *const u8;
    if p.is_null() || n > most {
        return None;
    }
    let v = std::slice::from_raw_parts(p, n).to_vec();
    let _ = GlobalUnlock(h);
    Some(v)
}
unsafe fn write(f: u32, b: &[u8]) {
    if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, b.len()) {
        let p = GlobalLock(h) as *mut u8;
        std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
        let _ = GlobalUnlock(h);
        if SetClipboardData(f, Some(HANDLE(h.0))).is_err() {
            let _ = GlobalFree(Some(h));
        }
    }
}

fn letters(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&u)
}

// what is on the clipboard now
fn look(h: HWND) -> Option<Clip> {
    unsafe {
        let exe = GetClipboardOwner().ok().and_then(|o| {
            let mut pid = 0;
            GetWindowThreadProcessId(o, Some(&mut pid));
            apps::of_process(pid)
        });
        let _open = Open::new(h)?;
        // password managers ask not to be remembered
        let secret = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")].iter().any(|n| IsClipboardFormatAvailable(format(*n)).is_ok());
        let no = |n| read(format(n), 64).is_some_and(|b| b.first() == Some(&0));
        if secret || no(w!("CanIncludeInClipboardHistory")) {
            return None;
        }
        let mut c = if let Some(b) = read(DROP, 4 << 20) {
            let v = files(&b);
            if v.is_empty() {
                return None;
            }
            Clip { what: What::Files(v), ..of_text(String::new()) }
        } else if let Some(t) = read(TEXT, 2 << 20).map(|b| letters(&b)).filter(|t| !t.trim().is_empty()) {
            let rich = [w!("HTML Format"), w!("Rich Text Format")].iter().filter_map(|n| read(format(*n), 1 << 20).map(|b| (format(*n), b))).collect();
            Clip { rich, ..of_text(t) }
        } else {
            let b = read(format(w!("PNG")), 40 << 20).or_else(|| read(DIB, 200 << 20).and_then(|b| bmp(&b)))?;
            drop(_open);
            let w = wic().ok()?;
            let full = decode_bytes(&w, &b, 16384).ok()?;
            let png = if b.starts_with(b"\x89PNG") { b } else { png(&full).ok()? };
            let small = decode_bytes(&w, &png, 640).ok().map(Arc::new);
            Clip { what: What::Picture(full.w, full.h), png, small, ..of_text(String::new()) }
        };
        c.exe = exe.map(|e| e.1).unwrap_or_default();
        Some(c)
    }
}

fn files(b: &[u8]) -> Vec<String> {
    let n = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])).unwrap_or(0);
    let from = n(0) as usize;
    if n(16) == 0 || from > b.len() {
        return vec![];
    }
    let u: Vec<u16> = b[from..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    u.split(|c| *c == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}
fn drop_list(v: &[String]) -> Vec<u8> {
    // DROPFILES: where the names start, no point, wide letters
    let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
    for f in v {
        b.extend(f.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()));
    }
    b.extend([0, 0]);
    b
}

// a picture from the clipboard has no file header, add one
fn bmp(b: &[u8]) -> Option<Vec<u8>> {
    let n = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let (head, bits, how, used) = (n(0)?, n(12)? >> 16, n(16)?, n(32)?);
    let table = if bits <= 8 { if used == 0 { 1 << bits } else { used } } else { used } * 4;
    let masks = if how == 3 && head == 40 { 12 } else { 0 };
    let mut f = b"BM".to_vec();
    f.extend((b.len() as u32 + 14).to_le_bytes());
    f.extend([0; 4]);
    f.extend((14 + head + masks + table).to_le_bytes());
    f.extend(b);
    Some(f)
}
fn dib(p: &Rgba) -> Vec<u8> {
    let mut b: Vec<u8> = [40u32, p.w, p.h, 1 | 32 << 16, 0, p.w * p.h * 4, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
    // from the bottom up
    for y in (0..p.h as usize).rev() {
        b.extend(p.px[y * p.w as usize * 4..][..p.w as usize * 4].chunks_exact(4).flat_map(|c| [c[2], c[1], c[0], 255]));
    }
    b
}

// puts it back on the clipboard, plain = only the letters
pub fn copy(id: u64, plain: bool) -> bool {
    let Some(c) = LIST.lock().unwrap().iter().find(|c| c.id == id).cloned() else { return false };
    if crate::dry(&format!("copy clip {:?} plain {plain}", c.what)) {
        return true;
    }
    put(&c, plain)
}

pub fn copy_picture(p: &Rgba) -> bool {
    if crate::dry("copy picture") {
        return true;
    }
    let Ok(png) = png(p) else { return false };
    put(&Clip { what: What::Picture(p.w, p.h), png, ..of_text(String::new()) }, false)
}

fn put(c: &Clip, plain: bool) -> bool {
    let full = matches!(c.what, What::Picture(..)).then(|| wic().and_then(|w| decode_bytes(&w, &c.png, 16384)).ok()).flatten();
    unsafe {
        let Some(_open) = Open::new(live::window()) else { return false };
        if EmptyClipboard().is_err() {
            return false;
        }
        match &c.what {
            What::Files(v) => {
                write(DROP, &drop_list(v));
                write(format(w!("Preferred DropEffect")), &1u32.to_le_bytes());
            }
            What::Picture(..) => {
                write(format(w!("PNG")), &c.png);
                if let Some(p) = full {
                    write(DIB, &dib(&p));
                }
            }
            _ => {
                write(TEXT, &c.text.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>());
                if !plain {
                    c.rich.iter().for_each(|(f, b)| write(*f, b));
                }
            }
        }
        true
    }
}

fn forget(id: u64) {
    LIST.lock().unwrap().retain(|c| c.id != id);
    save_pins();
}
fn pin(id: u64) {
    let mut l = LIST.lock().unwrap();
    for c in l.iter_mut().filter(|c| c.id == id) {
        *c = Arc::new(Clip { id, what: c.what.clone(), text: c.text.clone(), rich: c.rich.clone(), png: c.png.clone(), small: c.small.clone(), exe: c.exe.clone(), at: c.at, pin: !c.pin });
    }
    drop(l);
    save_pins();
}

#[derive(Default)]
pub struct Clips {
    q: Field,
    sel: usize,
    list: Scroll,
    mouse: (f32, f32),
    pics: Wholes,
}

const WIDE: f32 = 388.0;

fn one_line(s: &str) -> String {
    s.split_whitespace().take(60).collect::<Vec<_>>().join(" ").chars().take(220).collect()
}

// as much as fits on two lines
fn two_lines(ui: &Ui, s: &str, w: f32) -> String {
    let tall = |s: &str| ui.pen.g.lay(s, ui.pen.fit(12.5), 500, w, true).h;
    let most = tall("Ag") * 2.4;
    if tall(s) < most {
        return s.into();
    }
    let c: Vec<char> = s.chars().collect();
    let cut = |n: usize| c[..n].iter().collect::<String>().trim_end_matches([' ', ',', '.']).to_string() + "…";
    let (mut a, mut b) = (0, c.len());
    while b - a > 1 {
        let m = (a + b) / 2;
        if tall(&cut(m)) < most { a = m } else { b = m }
    }
    cut(a)
}

impl Clips {
    fn shown(&self) -> Vec<Arc<Clip>> {
        let q = self.q.s.trim().to_lowercase();
        let mut v: Vec<Arc<Clip>> = LIST.lock().unwrap().clone();
        v.retain(|c| {
            q.is_empty()
                || match &c.what {
                    What::Files(f) => f.iter().any(|f| f.to_lowercase().contains(&q)),
                    What::Picture(..) => "picture image screenshot".contains(&q),
                    _ => c.text.to_lowercase().contains(&q),
                }
        });
        // pinned ones first
        v.sort_by_key(|c| !c.pin);
        v
    }
    fn tall(ui: &Ui, c: &Clip) -> f32 {
        match &c.what {
            What::Picture(..) => 104.0,
            What::Text => {
                let l = ui.pen.g.lay(&one_line(&c.text), ui.pen.fit(12.5), 500, WIDE - 16.0 - 124.0, true).h;
                if l > 22.0 { 58.0 } else { 42.0 }
            }
            _ => 42.0,
        }
    }
}

impl Panel for Clips {
    fn kind(&self) -> PopKind {
        PopKind::Clip
    }
    fn typing(&self) -> bool {
        true
    }
    fn size(&mut self, ui: &Ui, sh: &Shared, tall: f32) -> (f32, f32) {
        if !sh.cfg.clips {
            return (WIDE, 214.0);
        }
        let v = self.shown();
        let h: f32 = v.iter().map(|c| Clips::tall(ui, c)).sum();
        (WIDE, (54.0 + 8.0 + h.max(76.0) + 52.0).min(tall).min(580.0))
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        if !sh.cfg.clips {
            ui.text.clear();
            ui.pen.icon_w(CLIP, r.x + 32.0, r.y + 36.0, 24.0, 1.9, th.text);
            ui.pen.text("Keep what you copy", r.x + 56.0, r.y + 36.0, 15.0, 600, th.text, Al::L);
            let s = "The last 60 texts, pictures and files you copied, one click away. They stay in this PC's memory and are gone when it turns off. What password managers copy is never kept.";
            ui.pen.para(s, r.x + 20.0, r.y + 64.0, r.w - 40.0, 12.5, 500, th.dim);
            let enter = ui.keys.iter().any(|k| *k == VK_RETURN.0);
            if pill(ui, th, id("clip-on"), R::new(r.x + 20.0, r.b() - 54.0, r.w - 40.0, 36.0), "Turn on", 1.0) || enter {
                sh.cfg.clips = true;
                sh.save();
                watch(&sh.cfg);
            }
            return vec![];
        }
        if self.q.feed(ui, 80) {
            self.sel = 0;
            self.list.to = 0.0;
        }
        let v = self.shown();
        let n = v.len();
        self.sel = self.sel.min(n.saturating_sub(1));
        let (mut take, mut drop_it, mut keyed) = (None, None, false);
        let mut clear = false;
        ui.keys.retain(|k| {
            match VIRTUAL_KEY(k & 255) {
                VK_DOWN | VK_TAB if n > 0 => (self.sel, keyed) = ((self.sel + 1) % n, true),
                VK_UP if n > 0 => (self.sel, keyed) = ((self.sel + n - 1) % n, true),
                VK_RETURN if n > 0 => take = Some((v[self.sel].id, k & SHIFT != 0)),
                VK_DELETE if n > 0 => drop_it = Some(v[self.sel].id),
                VK_ESCAPE if !self.q.s.is_empty() => clear = true,
                _ => return true,
            }
            false
        });
        if clear {
            self.q.set("");
        }
        let y = r.y + 27.0;
        ui.pen.icon_w(SEARCH, r.x + 27.0, y, 17.0, 2.2, th.text);
        let k = id("clip-q");
        ui.hit(k, R::new(r.x + 44.0, y - 20.0, r.w - 54.0, 40.0));
        self.q.draw(ui, th, k, R::new(r.x + 48.0, y - 15.0, r.w - 66.0, 30.0), 14.5, "Search what you copied", true);
        ui.pen.fill(R::new(r.x + 14.0, r.y + 53.0, r.w - 28.0, 1.0), 0.0, th.track.a(0.6));

        let f = R::new(r.x, r.b() - 44.0, r.w, 44.0);
        ui.pen.fill(R::new(r.x + 18.0, f.y, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
        ui.pen.text(if n == 0 { "" } else { "Click to paste, with Shift as plain text" }, r.x + 20.0, f.cy() + 1.0, 11.5, 500, th.dim, Al::L);
        let some = LIST.lock().unwrap().iter().any(|c| !c.pin);
        if some && self.q.s.is_empty() {
            let w = pill_w(ui, "Clear");
            if pill(ui, th, id("clip-clear"), R::new(r.r() - 12.0 - w, f.cy() - 13.0, w, 28.0), "Clear", 0.0) {
                LIST.lock().unwrap().retain(|c| c.pin);
            }
        }

        let area = R::new(r.x + 8.0, r.y + 60.0, r.w - 16.0, f.y - r.y - 66.0);
        if n == 0 {
            let (a, b) = if self.q.s.is_empty() { ("Nothing copied yet", "Copy something and it shows up here") } else { ("Nothing found", "Try another word") };
            ui.pen.text(a, r.cx(), area.cy() - 9.0, 13.0, 600, th.text, Al::M);
            ui.pen.text(b, r.cx(), area.cy() + 10.0, 11.5, 500, th.dim, Al::M);
            return vec![];
        }
        let hs: Vec<f32> = v.iter().map(|c| Clips::tall(ui, c)).collect();
        let tall: f32 = hs.iter().sum();
        if keyed {
            let a: f32 = hs[..self.sel].iter().sum();
            self.list.show(a, a + hs[self.sel], area.h);
        }
        let top = self.list.begin(ui, area, tall);
        let moved = ui.mouse_at() != std::mem::replace(&mut self.mouse, ui.mouse_at());
        let (mut at, mut stick) = (0.0, None);
        for (i, c) in v.iter().enumerate() {
            let q = R::new(area.x, top + at, area.w, hs[i] - 2.0);
            at += hs[i];
            if q.b() < area.y || q.y > area.b() {
                continue;
            }
            let k = sub(id("clip"), c.id);
            ui.hit(k, q);
            let (kp, kx) = (sub(k, 1), sub(k, 2));
            let over = ui.over(k) || ui.over(kp) || ui.over(kx);
            if over && moved {
                self.sel = i;
            }
            let s = ui.go(sub(k, 3), (self.sel == i) as u32 as f32, SNAP);
            ui.pen.fill(q, soft(th, 0.8), th.hover.a(1.3 * s));
            let ic = R::mid(q.x + 23.0, q.y + if q.h > 50.0 { 21.0 } else { q.h / 2.0 }, 22.0, 22.0);
            match &c.what {
                What::Colour(v) => {
                    ui.pen.fill(ic, if th.tr < 1.0 { 0.0 } else { 6.5 }, C::hex(*v));
                    ui.pen.stroke(ic, if th.tr < 1.0 { 0.0 } else { 6.5 }, 1.0, th.track);
                }
                What::Files(f) => sh.pic(&ui.pen, &icon_key(&f[0]), &f[0], &f[0], ic, 1.0, 1.0),
                _ if c.exe.is_empty() => ui.pen.icon(if c.what == What::Link { WEB } else { DOC }, ic.cx(), ic.cy(), 18.0, th.text),
                _ => sh.pic(&ui.pen, &format!("find:{}", c.exe), &c.exe, &c.exe, ic, 1.0, 1.0),
            }
            let tx = q.x + 46.0;
            let w = q.w - 46.0 - 78.0;
            match &c.what {
                What::Picture(w, h) => {
                    let ph = q.h - 16.0;
                    let pw = (ph * *w as f32 / (*h).max(1) as f32).clamp(60.0, 190.0);
                    let p = R::new(tx, q.y + 8.0, pw, ph);
                    ui.pen.fill(p, soft(th, 0.55), th.track);
                    if let Some(s) = &c.small {
                        self.pics.draw(&ui.pen, s, p, soft(th, 0.55));
                    }
                    ui.pen.stroke(p, soft(th, 0.55), 1.0, th.track);
                    let gone = 1.0 - s;
                    ui.pen.text(&format!("{w} × {h}"), q.r() - 14.0, q.cy(), 11.0, 500, th.dim.a(gone), Al::R);
                }
                What::Files(f) => {
                    let name = |p: &str| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(p.into());
                    let s = if f.len() == 1 { name(&f[0]) } else { format!("{} and {} more", name(&f[0]), f.len() - 1) };
                    ui.pen.text_max(&s, tx, q.cy(), 12.5, 500, th.text, Al::L, w);
                }
                What::Text if q.h > 50.0 => {
                    let t = two_lines(ui, &one_line(&c.text), w);
                    let h = ui.pen.g.lay(&t, ui.pen.fit(12.5), 500, w, true).h;
                    ui.pen.para(&t, tx, q.cy() - h / 2.0, w, 12.5, 500, th.text);
                }
                _ => {
                    ui.pen.text_max(&one_line(&c.text), tx, q.cy(), 12.5, 500, th.text, Al::L, w);
                }
            }
            let ago = c.at.elapsed().as_secs();
            let when = match ago {
                _ if c.pin => String::new(),
                0..=59 => "now".into(),
                60..=3599 => format!("{} min", ago / 60),
                _ => format!("{} h", ago / 3600),
            };
            if !matches!(c.what, What::Picture(..)) {
                ui.pen.text(&when, q.r() - 14.0, q.cy(), 11.0, 500, th.dim.a(1.0 - s), Al::R);
            }
            if c.pin {
                ui.pen.icon_w(PIN, q.r() - 19.0, q.cy(), 13.0, 2.0, th.dim.a(1.0 - s));
            }
            if s > 0.01 {
                for (kk, d, x, on) in [(kp, PIN, 48.0, c.pin), (kx, CLOSE, 20.0, false)] {
                    let b = R::mid(q.r() - x, q.cy(), 27.0, 27.0);
                    ui.hit(kk, b);
                    let h = ui.hover(kk);
                    ui.pen.fill(b, crate::float::edge(th, b.h), th.hover.a((h * 1.4 + if on { 0.7 } else { 0.0 }) * s));
                    let ink = th.dim.mix(th.text, h.max(on as u32 as f32)).a(s);
                    if d == CLOSE {
                        crate::float::x_mark(&mut ui.pen, th, b, ink);
                    } else {
                        ui.pen.icon_w(d, b.cx(), b.cy(), 14.0, 2.4, ink);
                    }
                }
            }
            if ui.clicked(kp) {
                stick = Some(c.id);
            } else if ui.clicked(kx) {
                drop_it = Some(c.id);
            } else if ui.clicked(k) {
                take = Some((c.id, unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0));
            }
        }
        self.list.end(ui, th, id("clip-l"), area, tall);
        if let Some(i) = stick {
            pin(i);
        }
        if let Some(i) = drop_it {
            forget(i);
        }
        take.map(|(i, plain)| Act::Paste(i, plain)).into_iter().collect()
    }
}

#[cfg(debug_assertions)]
pub fn demo() {
    let ago = |s: u64| Instant::now().checked_sub(Duration::from_secs(s)).unwrap_or(Instant::now());
    let t = |s: &str, exe: &str, a| Clip { exe: exe.into(), at: ago(a), ..of_text(s.into()) };
    let px: Vec<u8> = (0..320u32 * 180).flat_map(|i| { let (x, y) = (i % 320, i / 320); [(x * 255 / 320) as u8, (y * 255 / 180) as u8, 170, 255] }).collect();
    let ex = "C:\\Windows\\explorer.exe";
    *LIST.lock().unwrap() = vec![
        Arc::new(t("The meeting moved to Thursday, 14:30 in the big room. Please bring the printed plans and tell the others about it too.", "C:\\Windows\\notepad.exe", 20)),
        Arc::new(t("#1e90ff", "", 200)),
        Arc::new(Clip { small: Some(Arc::new(Rgba { w: 320, h: 180, px })), what: What::Picture(1920, 1080), ..t("", ex, 420) }),
        Arc::new(t("https://www.rust-lang.org/learn", "", 900)),
        Arc::new(Clip { what: What::Files(vec!["C:\\Windows\\win.ini".into(), "C:\\Windows\\system.ini".into()]), ..t("", ex, 4000) }),
        Arc::new(Clip { pin: true, ..t("Kind regards, Sam", "", 90000) }),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds() {
        assert_eq!(of_text("#1E90FF".into()).what, What::Colour(0x1e90ff));
        assert_eq!(of_text(" #fa0 ".into()).what, What::Colour(0xffaa00));
        assert_eq!(of_text("#hashtag".into()).what, What::Text);
        assert_eq!(of_text("https://a.example/x".into()).what, What::Link);
        assert_eq!(of_text("see https://a.example".into()).what, What::Text);
    }
    #[test]
    fn file_lists() {
        let v = vec!["C:\\a b.txt".to_string(), "D:\\ü.png".to_string()];
        assert_eq!(files(&drop_list(&v)), v);
        assert!(files(&[1, 2, 3]).is_empty());
    }
    // needs a program of its own, because it leaves the user's desktop
    #[test]
    fn clipboard() {
        let o = std::process::Command::new(std::env::current_exe().unwrap()).args(["--ignored", "--exact", "clips::tests::whole_way"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    }
    // a clipboard of its own: every window station has one, the user's is not touched
    #[test]
    #[ignore]
    fn whole_way() {
        use windows::Win32::System::StationsAndDesktops::*;
        std::thread::spawn(|| unsafe {
            let ws = CreateWindowStationW(PCWSTR::null(), 0, 0x37f, None).expect("station");
            SetProcessWindowStation(ws).expect("use it");
            let d = CreateDesktopW(w!("clips"), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), 0x1ff, None).expect("desktop");
            SetThreadDesktop(d).expect("go there");
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let h = crate::window(w!("EdgelumeClips"), WS_EX_TOOLWINDOW, RECT::default());
            live::host(h);
            let _ = AddClipboardFormatListener(h);
            // text with its look
            let mut c = of_text("hello ї".into());
            c.rich = vec![(format(w!("HTML Format")), b"<b>hello</b>".to_vec())];
            assert!(put(&c, false));
            let got = look(h).expect("text");
            assert_eq!((got.text.as_str(), got.rich.len()), ("hello ї", 1));
            assert!(put(&c, true));
            assert_eq!(look(h).unwrap().rich.len(), 0);
            // a picture
            let p = Rgba { w: 5, h: 3, px: (0..15).flat_map(|i| [i * 9, 200, i, 255]).collect() };
            assert!(put(&Clip { png: png(&p).unwrap(), what: What::Picture(5, 3), ..of_text(String::new()) }, false));
            assert!(read_dib(h) == p, "picture as others see it");
            assert_eq!(look(h).unwrap().what, What::Picture(5, 3));
            // files
            let f = What::Files(vec!["C:\\Windows\\win.ini".into()]);
            assert!(put(&Clip { what: f.clone(), ..of_text(String::new()) }, false));
            assert_eq!(look(h).unwrap().what, f);
            // a password manager
            {
                let _o = Open::new(h).unwrap();
                EmptyClipboard().unwrap();
                write(TEXT, &"secret\0".encode_utf16().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>());
                write(format(w!("ExcludeClipboardContentFromMonitorProcessing")), &[1]);
            }
            assert!(look(h).is_none());
            {
                let _o = Open::new(h).unwrap();
                EmptyClipboard().unwrap();
                write(TEXT, &"secret\0".encode_utf16().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>());
                write(format(w!("CanIncludeInClipboardHistory")), &[0; 4]);
            }
            assert!(look(h).is_none());
            // the same thing twice is kept once, pins survive
            for s in ["a", "b", "a"] {
                keep(of_text(s.into()));
            }
            assert_eq!(LIST.lock().unwrap().iter().map(|c| c.text.clone()).collect::<Vec<_>>(), ["a", "b"]);
            let b = LIST.lock().unwrap()[1].id;
            LIST.lock().unwrap().iter_mut().filter(|c| c.id == b).for_each(|c| *c = Arc::new(Clip { pin: true, id: b, ..of_text("b".into()) }));
            for i in 0..100 {
                keep(of_text(format!("n{i}")));
            }
            {
                let l = LIST.lock().unwrap();
                assert!(l.len() == MOST && l.iter().any(|c| c.text == "b") && !l.iter().any(|c| c.text == "a"));
            }
            // the watcher itself: off keeps nothing, on hears about every copy
            let mut cfg = config::Config::default();
            let wait = || std::thread::sleep(Duration::from_millis(250));
            watch(&cfg);
            assert!(LIST.lock().unwrap().is_empty());
            cfg.clips = true;
            watch(&cfg);
            wait();
            for s in ["one", "two"] {
                assert!(put(&of_text(s.into()), false));
                wait();
            }
            assert_eq!(LIST.lock().unwrap().iter().filter(|c| !c.pin).map(|c| c.text.clone()).collect::<Vec<_>>(), ["two", "one"]);
            // taking one from the list moves it up
            let id = LIST.lock().unwrap().iter().find(|c| c.text == "one").unwrap().id;
            assert!(copy(id, false));
            wait();
            assert_eq!(LIST.lock().unwrap()[0].id, id);
            cfg.clips = false;
            watch(&cfg);
            assert!(put(&of_text("three".into()), false));
            wait();
            assert!(LIST.lock().unwrap().is_empty());
        })
        .join()
        .unwrap();
    }
    unsafe fn read_dib(h: HWND) -> Rgba {
        let _o = Open::new(h).unwrap();
        decode_bytes(&wic().unwrap(), &bmp(&read(DIB, 1 << 20).unwrap()).unwrap(), 100).unwrap()
    }
}

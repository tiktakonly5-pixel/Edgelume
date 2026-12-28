use crate::{cal, habits, screen, ai, apps, bar::*, blue, clips, counts, custom::*, faces, find, float::*, geom::*, gfx::*, icons::*, inbox, live::*, notes, panel::*, shelf, sound, start, steam, theme::*, tools, tray, ui::*, widgets::*, wifi};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Direct2D::ID2D1Bitmap1,
        System::{Power::SetSuspendState, Shutdown::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

#[derive(Clone, PartialEq)]
pub enum MenuAct {
    None,
    Run(String),
    RunAs(String),
    Where(String),
    Copy(String),
    Pin(String),
    // name and path of an entry of the apps folder
    PinApp(String, String),
    Unpin(String),
    StartPin(String, String),
    StartUnpin(String),
    // a saved Wi-Fi network
    Forget(String),
    CloseAll(String),
    Focus(isize),
    Remove(String),
    // the next face of a widget, and the page with all of them
    NextFace(usize),
    Style(usize),
    Settings,
    Lock,
    Sleep,
    Restart,
    Shutdown,
    SignOut,
    EmptyBin,
    RunBox,
}

impl MenuAct {
    // asks for a second click
    pub fn risky(&self) -> bool {
        matches!(self, MenuAct::Restart | MenuAct::Shutdown | MenuAct::SignOut | MenuAct::EmptyBin | MenuAct::Forget(_))
    }
}

#[derive(Clone)]
pub struct Entry {
    pub icon: &'static str,
    pub label: String,
    pub act: MenuAct,
}

pub fn e(icon: &'static str, label: impl Into<String>, act: MenuAct) -> Entry {
    Entry { icon, label: label.into(), act }
}

pub enum Body {
    Tip(String),
    Menu(Vec<Entry>),
    Kind(PopKind),
    Panel(Box<dyn Panel>),
    Wins(String),
    // and how many seconds it stays
    Toast(String, f32),
}

pub struct Pop {
    pub body: Body,
    pub anchor: String,
    born: Spring,
    closing: bool,
    x: Spring,
    w: Spring,
    h: Spring,
    swap: Spring,
    bottom: f32,
    since: Instant,
    seen: Instant,
    armed: usize,
    art: Option<(usize, ID2D1Bitmap1)>,
    // place in the song while it is dragged, and since when it was let go
    seek: Option<(f32, Option<Instant>)>,
}

impl Pop {
    fn new(body: Body, anchor: String, x: f32) -> Pop {
        let now = Instant::now();
        Pop {
            body,
            anchor,
            born: Spring::at(0.0),
            closing: false,
            x: Spring::at(x),
            w: Spring::at(0.0),
            h: Spring::at(0.0),
            swap: Spring::at(1.0),
            bottom: 0.0,
            since: now,
            seen: now,
            armed: usize::MAX,
            art: None,
            seek: None,
        }
    }
    pub fn wants_mouse(&self) -> bool {
        matches!(self.body, Body::Menu(_) | Body::Kind(_) | Body::Panel(_))
    }
    pub fn kind(&self) -> Option<PopKind> {
        match &self.body {
            Body::Kind(k) => Some(*k),
            Body::Panel(p) => Some(p.kind()),
            _ => None,
        }
    }
    pub fn is_toast(&self) -> bool {
        matches!(self.body, Body::Toast(..))
    }
    pub fn typing(&self) -> bool {
        matches!(&self.body, Body::Panel(p) if p.typing())
    }
    pub fn is_preview(&self) -> bool {
        matches!(self.body, Body::Wins(_))
    }
    // a line of text, too small for glass
    fn small(&self) -> bool {
        matches!(self.body, Body::Tip(_) | Body::Toast(..))
    }
    pub fn is_hint(&self) -> bool {
        matches!(self.body, Body::Tip(_) | Body::Wins(_))
    }
    fn radius(&self, th: &Theme) -> Rad {
        if self.is_preview() {
            th.rad(K::PeekR)
        } else if self.small() {
            th.v(K::PopTip).into()
        } else {
            pop_radius(th, self.h.x)
        }
    }
    // what the rows inside have to fit into. Somebody who picked their own corners for them keeps those
    fn inner(&self, th: &Theme) -> Rad {
        if th.is_own(K::PopIn) { Rad::default() } else { self.radius(th) }
    }
    fn full(&self) -> R {
        R::new(self.x.x - self.w.x / 2.0, self.bottom - self.h.x, self.w.x, self.h.x)
    }
    pub fn rect(&self) -> R {
        self.full().scale_at(self.grow(), self.x.x, self.bottom)
    }
    // panels open a touch smaller, labels and previews just fade in where they belong
    fn grow(&self) -> f32 {
        if self.is_hint() || self.is_toast() { 1.0 } else { 0.975 + 0.025 * self.born.x }
    }
}

// a window in the preview: its picture, and what is around it
const HEAD: f32 = 40.0;
const EDGE: f32 = 8.0;

// how wide the cards of these windows are, and how tall their pictures
fn cards(wins: &[apps::Win], room: f32, pic: f32) -> (Vec<f32>, f32) {
    let shape: Vec<f32> = wins.iter().take(8).map(|w| crate::thumbs::shape(w.hwnd)).map(|s| (s.0 / s.1).clamp(0.9, 1.9)).collect();
    let around = shape.len() as f32 * EDGE * 2.0 + 8.0;
    let h = pic.min((room - around) / shape.iter().sum::<f32>().max(0.1)).max(60.0).round();
    (shape.iter().map(|s| (s * h).round() + EDGE * 2.0).collect(), h)
}

// icon and name of a window with an x, over the place for its picture. r = the whole card
pub fn win_head(ui: &mut Ui, sh: &mut Shared, th: &Theme, w: &apps::Win, r: R, lit: f32, ghost: bool) -> bool {
    let y = r.y + HEAD / 2.0 + 1.0;
    let i = ui.pen.snap(R::mid(r.x + EDGE + 11.0, y, 20.0, 20.0));
    sh.app_icon(&ui.pen, &w.key, i, 1.0, 1.0);
    let x = i.r() + 8.0;
    ui.pen.text_max(&w.title, x, y, 12.5, 600, th.dim.mix(th.text, lit), Al::L, r.r() - EDGE - CROSS - 6.0 - x);
    let was = std::mem::replace(&mut ui.ghost, ghost);
    let shut = cross(ui, th, sub(sub(id("card"), w.hwnd as u64), 1), r.r() - EDGE - CROSS / 2.0, y, 0.6 + 0.35 * lit);
    ui.ghost = was;
    shut && !ghost
}

impl Bar {
    // the panel with background apps waits while one of them shows its menu
    pub fn waits_for_menu(&self) -> bool {
        self.pop.as_ref().is_some_and(|p| p.kind() == Some(PopKind::Tray)) && self.menu.is_some_and(|t| self.ui.inside || t.elapsed().as_millis() < 2000)
    }

    pub fn close_pop(&mut self) {
        self.menu = None;
        if let Some(mut p) = self.pop.take() {
            if p.typing() {
                self.back = Some(Instant::now());
            }
            p.closing = true;
            self.old = Some(p);
            self.dirty = true;
            self.ui.text.clear();
            self.ui.keys.clear();
        }
    }

    pub fn open(&mut self, body: Body, anchor: &str) {
        self.close_pop();
        let x = self.tiles.iter().find(|t| t.key == anchor).map(|t| t.r.cx()).unwrap_or(if self.ui.inside { self.ui.mouse_at().0 } else { self.body.cx() });
        self.pop = Some(Pop::new(body, anchor.into(), x));
        self.raise();
        self.hover_from = None;
        self.dirty = true;
    }

    pub fn toggle(&mut self, sh: &Shared, k: PopKind, anchor: &str) {
        if self.pop.as_ref().is_some_and(|p| p.kind() == Some(k)) {
            return self.close_pop();
        }
        let body = match k {
            PopKind::Start => Body::Panel(Box::new(start::Start::new(sh))),
            PopKind::Search => Body::Panel(Box::new(find::Search::default())),
            PopKind::Tray => Body::Panel(Box::new(tray::Tray::default())),
            PopKind::Sound => Body::Panel(Box::new(sound::Sound::new())),
            PopKind::Wifi => Body::Panel(Box::new(wifi::Wifi::new())),
            PopKind::Blue => Body::Panel(Box::new(blue::Blue::new())),
            PopKind::Ai(n) => Body::Panel(Box::new(ai::Usage::new(n))),
            PopKind::Tools => Body::Panel(Box::new(tools::Tools::new())),
            PopKind::Clip => Body::Panel(Box::new(clips::Clips::default())),
            PopKind::Shelf => Body::Panel(Box::new(shelf::Shelf::default())),
            PopKind::Bell => Body::Panel(Box::new(inbox::Inbox::default())),
            PopKind::Notes => Body::Panel(Box::new(notes::Notes::default())),
            PopKind::Calendar => Body::Panel(Box::new(cal::Calendar::default())),
            PopKind::Habits => Body::Panel(Box::new(habits::Habits::default())),
            PopKind::Screen => Body::Panel(Box::new(screen::Usage::default())),
            PopKind::Steam => Body::Panel(Box::new(steam::Library::default())),
            PopKind::Num(_) => Body::Panel(Box::new(counts::Card::new(anchor))),
            k => Body::Kind(k),
        };
        self.open(body, anchor);
        if self.pop.as_ref().is_some_and(|p| p.typing()) {
            self.back = None;
            self.take_keys();
        }
    }

    // something was started: its window takes the keyboard itself, if it has one
    fn linger(&mut self) {
        if self.back.is_some() {
            self.back = Some(Instant::now() + Duration::from_millis(1500));
        }
    }

    // keys go to the open panel
    fn take_keys(&self) {
        if crate::testing() && std::env::var_os("EDGELUME_KEYS").is_none() {
            return;
        }
        fresh_input();
        unsafe {
            let _ = SetForegroundWindow(self.input);
        }
    }

    // carry out what the tiles asked for
    pub fn run(&mut self, sh: &mut Shared, acts: Vec<(Act, String)>) -> Vec<Act> {
        for (a, key) in acts {
            match a {
                Act::Pop(k) => {
                    self.toggle(sh, k, &key);
                    continue;
                }
                Act::Start if sh.cfg.own_start => {
                    self.toggle(sh, PopKind::Start, &key);
                    continue;
                }
                Act::Start => tap(&[VK_LWIN]),
                Act::Menu(m) => {
                    self.menu_do(sh, m);
                    continue;
                }
                Act::Do(c) => {
                    match c {
                        Cmd::Vol(v) => (sh.live.vol, sh.live.muted) = (v, false),
                        Cmd::Toggle => {
                            if let Some(m) = &mut sh.live.media {
                                m.playing = !m.playing;
                            }
                        }
                        Cmd::Wifi(v) => sh.live.wifi = Some(v),
                        Cmd::Bt(v) => sh.live.bt = Some(v),
                        Cmd::Mute => sh.live.muted = !sh.live.muted,
                        Cmd::Mic => sh.live.mic_off = sh.live.mic_off.map(|m| !m),
                        _ => {}
                    }
                    send(c);
                    self.dirty = true;
                    continue;
                }
                Act::Break(n) => {
                    sh.cfg.break_min = (sh.cfg.break_min as i32 + n).clamp(10, 180) as u32;
                    if !crate::dry("break") {
                        sh.save();
                    }
                    self.dirty = true;
                    continue;
                }
                Act::TrayMenu => {
                    self.menu = Some(Instant::now());
                    continue;
                }
                Act::Awake => {
                    sh.live.awake = !sh.live.awake;
                    tools::awake(sh.live.awake);
                    self.dirty = true;
                    continue;
                }
                Act::Say(s) => {
                    self.open(Body::Toast(s, 3.0), &key);
                    continue;
                }
                // the panel goes first, so it isn't in the picture
                Act::Tool(t) => {
                    sh.tool = Some((t, Instant::now()));
                    self.close_pop();
                    continue;
                }
                Act::Paste(i, plain) => {
                    if clips::copy(i, plain) {
                        sh.paste = Some(Instant::now());
                    }
                    self.close_pop();
                    continue;
                }
                Act::Open("") => {}
                Act::Open(p) => apps::run(p),
                Act::TaskView => tap(&[VK_LWIN, VK_TAB]),
                Act::NextLang => tap(&[VK_LWIN, VK_SPACE]),
            }
            self.close_pop();
            self.linger();
        }
        vec![]
    }

    pub fn menu(&mut self, sh: &Shared) {
        let p = self.ui.mouse_at();
        let key = self.tile_at(p).map(|t| t.key.clone());
        let mut v = vec![];
        match key.as_deref() {
            Some(k) if k.starts_with("app:") => {
                let k = &k[4..];
                let w = sh.wins_of(k);
                if w.len() > 1 {
                    for x in w.iter().take(8) {
                        v.push(e(WINDOW, x.title.clone(), MenuAct::Focus(x.hwnd)));
                    }
                    v.push(e("", "", MenuAct::None));
                }
                v.push(e(PLUS, if w.is_empty() { "Open" } else { "New window" }, MenuAct::Run(sh.path_of(k))));
                if sh.cfg.pins.iter().any(|p| p.key == k) {
                    v.push(e(PIN, "Unpin", MenuAct::Unpin(k.into())));
                } else {
                    v.push(e(PIN, "Pin to bar", MenuAct::Pin(k.into())));
                }
                if !w.is_empty() {
                    v.push(e(CLOSE, if w.len() > 1 { "Close all windows" } else { "Close window" }, MenuAct::CloseAll(k.into())));
                }
            }
            Some("start") => {
                v.push(e(FOLDER, "File Explorer", MenuAct::Run("explorer.exe".into())));
                v.push(e(TASKS, "Task Manager", MenuAct::Run("taskmgr.exe".into())));
                v.push(e(TERMINAL, "Run", MenuAct::RunBox));
                v.push(e(SLIDERS, "Bar settings", MenuAct::Settings));
                v.push(e("", "", MenuAct::None));
                v.push(e(LOCK, "Lock", MenuAct::Lock));
                v.push(e(MOON, "Sleep", MenuAct::Sleep));
                v.push(e(RESTART, "Restart", MenuAct::Restart));
                v.push(e(POWER, "Shut down", MenuAct::Shutdown));
            }
            k => {
                if k == Some("trash") {
                    v.push(e(FOLDER, "Open", MenuAct::Run("shell:RecycleBinFolder".into())));
                    v.push(e(TRASH, "Empty Recycle Bin", MenuAct::EmptyBin));
                    v.push(e("", "", MenuAct::None));
                }
                if let Some(i) = k.and_then(faces::slot) {
                    if faces::FACES[i].1.len() > 1 {
                        v.push(e(RESET, "Next style", MenuAct::NextFace(i)));
                    }
                    v.push(e(BRUSH, "Style and colours", MenuAct::Style(i)));
                }
                if let Some(k) = k {
                    let ai = k.strip_prefix("ai:").and_then(ai::maker).map(|m| m.1.name);
                    let ai = ai.or(counts::split(k).map(|s| s.0.name));
                    let n = crate::config::WIDGETS.iter().find(|w| w.0 == k).map(|w| w.1).or(ai).unwrap_or("this");
                    v.push(e(MINUS, format!("Remove {n}"), MenuAct::Remove(k.into())));
                }
                v.push(e(SLIDERS, "Bar settings", MenuAct::Settings));
                v.push(e(TASKS, "Task Manager", MenuAct::Run("taskmgr.exe".into())));
            }
        }
        self.open(Body::Menu(v), key.as_deref().unwrap_or(""));
    }

    fn menu_do(&mut self, sh: &mut Shared, a: MenuAct) {
        match a {
            MenuAct::None | MenuAct::Forget(_) => return,
            MenuAct::Run(p) => apps::run(&p),
            MenuAct::RunAs(p) => apps::run_as_admin(&p),
            MenuAct::Where(p) => apps::show_in_folder(&p),
            MenuAct::Copy(s) => copy(&s),
            MenuAct::Focus(h) => apps::activate(h),
            MenuAct::Pin(k) => {
                let p = crate::config::Pin { path: sh.path_of(&k), name: sh.name_of(&k), key: k };
                sh.cfg.pins.push(p);
                sh.save();
            }
            MenuAct::PinApp(name, path) => {
                let p = apps::pin_of(&name, &path);
                if !sh.cfg.pins.iter().any(|o| o.key == p.key) {
                    let k = format!("app:{}", p.key);
                    sh.cfg.pins.push(p);
                    if !sh.order.contains(&k) {
                        let at = sh.order.iter().rposition(|i| i.starts_with("app:")).or(sh.order.iter().position(|i| i == "start")).map(|i| i + 1).unwrap_or(0);
                        sh.order.insert(at, k);
                    }
                    sh.save();
                }
            }
            MenuAct::StartPin(name, path) => {
                if !sh.cfg.start_pins.iter().any(|p| p.path == path) {
                    sh.cfg.start_pins.push(crate::config::Pin { key: format!("find:{path}"), name, path });
                    sh.save();
                }
                return;
            }
            MenuAct::StartUnpin(path) => {
                sh.cfg.start_pins.retain(|p| p.path != path);
                sh.save();
                return;
            }
            MenuAct::Unpin(k) => {
                sh.cfg.pins.retain(|p| p.key != k);
                sh.refresh();
                sh.save();
            }
            MenuAct::CloseAll(k) => sh.wins_of(&k).iter().for_each(|w| apps::close(w.hwnd)),
            MenuAct::Remove(k) => {
                sh.order.retain(|o| *o != k);
                sh.save();
                want(&sh.cfg);
            }
            MenuAct::NextFace(i) => {
                let n = (sh.to.faces[i] as usize + 1) % faces::FACES[i].1.len();
                sh.cfg.custom.set_face(i, n);
                sh.set_theme();
                sh.save();
            }
            MenuAct::Style(i) => crate::open_style(i),
            MenuAct::Settings => crate::open_settings(),
            MenuAct::RunBox => tap(&[VK_LWIN, VK_R]),
            MenuAct::EmptyBin => send(Cmd::EmptyTrash),
            MenuAct::Lock | MenuAct::Sleep | MenuAct::Restart | MenuAct::Shutdown | MenuAct::SignOut if crate::dry("power") => {}
            MenuAct::Lock => unsafe {
                let _ = LockWorkStation();
            },
            MenuAct::Sleep => {
                std::thread::spawn(|| unsafe {
                    let _ = SetSuspendState(false, false, false);
                });
            }
            MenuAct::Restart => {
                let _ = std::process::Command::new("shutdown").args(["/r", "/t", "0"]).spawn();
            }
            MenuAct::Shutdown => {
                let _ = std::process::Command::new("shutdown").args(["/s", "/hybrid", "/t", "0"]).spawn();
            }
            MenuAct::SignOut => unsafe {
                let _ = ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED);
            },
        }
        self.close_pop();
        self.linger();
    }

    fn hints(&mut self, sh: &Shared) {
        if self.pop.as_ref().is_some_and(|p| !p.is_hint()) || self.drag.is_some() {
            return;
        }
        let p = self.ui.mouse_at();
        let held = self.hold.as_ref().is_some_and(|h| h.1.elapsed().as_secs_f32() > 0.3);
        let inside_pop = self.pop.as_ref().is_some_and(|q| q.is_preview() && self.ui.inside && R { h: q.rect().h + 12.0, ..q.rect() }.has(p));
        if inside_pop && !held {
            self.pop.as_mut().unwrap().seen = Instant::now();
            return;
        }
        let key = if self.ui.inside && !held { self.tile_at(p).map(|t| t.key.clone()) } else { None };
        if self.hushed != key && !held {
            self.hushed = None;
        }
        let key = key.filter(|_| self.hushed.is_none());
        let body = key.as_ref().and_then(|k| {
            let l = &sh.live;
            Some(match k.as_str() {
                k if k.starts_with("app:") => {
                    if sh.cfg.previews && !sh.wins_of(&k[4..]).is_empty() {
                        Body::Wins(k[4..].into())
                    } else {
                        Body::Tip(sh.name_of(&k[4..]))
                    }
                }
                "start" => Body::Tip("Start".into()),
                "tray" => Body::Tip("Background apps".into()),
                "tools" => Body::Tip(match (l.cam.first(), l.mic.first()) {
                    (Some(a), Some(b)) if a == b => format!("{a} uses your camera and microphone"),
                    (Some(a), _) => format!("{a} uses your camera"),
                    (_, Some(a)) => format!("{a} uses your microphone"),
                    _ if l.awake => "Toolbox, the PC stays awake".into(),
                    _ => "Toolbox".into(),
                }),
                "clip" => Body::Tip("Clipboard".into()),
                "shelf" => Body::Tip(match l.shelf {
                    0 => "Shelf, drop files here".into(),
                    1 => "1 file on the shelf".into(),
                    n => format!("{n} files on the shelf"),
                }),
                "bell" => Body::Tip(match l.bell {
                    0 => "No notifications".into(),
                    1 => "1 notification".into(),
                    n => format!("{n} notifications"),
                }),
                "lang" => Body::Tip("Keyboard language".into()),
                "volume" => Body::Tip(if l.muted { "Muted".into() } else { format!("{:.0}% · {}", l.vol * 100.0, l.speaker) }),
                "trash" => Body::Tip(if l.trash_n == 0 { "Recycle Bin is empty".into() } else { format!("{} items, {:.1} GB", l.trash_n, l.trash as f32 / 1.0e9) }),
                "rings" => Body::Tip("CPU, GPU, memory, disk".into()),
                "quick" => Body::Tip(match l.link {
                    Link::None => "Offline".into(),
                    Link::Lan => format!("Wired · {}", l.link_name),
                    Link::Wifi => format!("Wi-Fi · {}", l.link_name),
                }),
                "steam" => Body::Tip(steam::tip(&l.steam)),
                "notes" => Body::Tip(l.notes.first().cloned().unwrap_or("To-dos".into())),
                "calendar" => Body::Tip(cal::tip(l)),
                "screen" => Body::Tip(format!("Screen time today: {}", screen::long(l.screen.today))),
                "breaks" => Body::Tip(format!("Reminds you every {} min, click when you had a break", sh.cfg.break_min)),
                "habits" => Body::Tip(match l.habits { (_, 0) => "Habits".into(), (n, all) => format!("{n} of {all} habits done today") }),
                k if k.starts_with("num:") => Body::Tip(counts::tip(k, l.counts.get(k))?),
                k if k.starts_with("ai:") => Body::Tip(ai::maker(&k[3..]).map(|m| ai::tip(m.1, l.ai.get(m.1.id)))?),
                "devices" if !l.devices.is_empty() => Body::Tip(l.devices.iter().map(|d| d.name.clone()).collect::<Vec<_>>().join(", ")),
                _ => return None,
            })
        });
        match (key, body) {
            (Some(k), Some(b)) => {
                if self.hover_from.as_ref().is_none_or(|h| h.0 != k) {
                    self.hover_from = Some((k.clone(), Instant::now()));
                }
                let wait = self.hover_from.as_ref().unwrap().1.elapsed().as_secs_f32();
                match &mut self.pop {
                    Some(q) => {
                        q.seen = Instant::now();
                        let same = q.anchor == k && matches!((&q.body, &b), (Body::Tip(_), Body::Tip(_)) | (Body::Wins(_), Body::Wins(_)));
                        if !same && (!q.is_preview() || wait > 0.12) {
                            q.anchor = k;
                            q.body = b;
                            q.swap = Spring::at(0.0);
                        } else if same {
                            q.body = b;
                        }
                    }
                    None if wait > 0.38 => {
                        self.close_pop();
                        let x = self.tiles.iter().find(|t| t.key == k).map(|t| t.r.cx()).unwrap_or(0.0);
                        self.pop = Some(Pop::new(b, k, x));
                    }
                    None => self.ui.busy = true,
                }
            }
            _ => {
                self.hover_from = None;
                if let Some(q) = &self.pop {
                    if q.seen.elapsed().as_secs_f32() > if q.is_preview() { 0.22 } else { 0.06 } {
                        self.close_pop();
                    } else {
                        self.ui.busy = true;
                    }
                }
            }
        }
    }

    fn measure(&self, sh: &Shared, p: &Pop, sw: f32) -> (f32, f32) {
        match &p.body {
            Body::Tip(s) | Body::Toast(s, _) => (self.ui.pen.tw(s, 12.0, 500).min(420.0) + 26.0, 30.0),
            Body::Wins(k) => {
                let (w, h) = cards(&sh.wins_of(k), sw - 48.0, sh.th.v(K::PeekSize));
                (w.iter().sum::<f32>() + 8.0, HEAD + h + EDGE + 8.0)
            }
            Body::Menu(v) => (236.0, v.iter().map(|x| if x.label.is_empty() { 9.0 } else { 32.0 }).sum::<f32>() + 12.0),
            Body::Kind(PopKind::Weather) => (376.0, if sh.live.weather.is_some() { 330.0 } else { 60.0 }),
            Body::Kind(PopKind::Media) => (340.0, 124.0),
            Body::Kind(_) | Body::Panel(_) => (0.0, 0.0),
        }
    }

    pub fn pops(&mut self, sh: &mut Shared, th: &Theme, sw: f32, by: f32) -> Vec<(Act, String)> {
        let mut acts = vec![];
        if self.ui.rclick != 0 && self.drag.is_none() {
            let in_pop = self.pop.as_ref().is_some_and(|p| p.wants_mouse() && p.rect().has(self.ui.mouse_at()));
            if !in_pop {
                self.menu(sh);
            }
        }
        self.hints(sh);
        let dt = self.ui.dt;
        if let Some(mut p) = self.old.take() {
            if p.born.step(0.0, Feel(6.5, 1.0), dt) && p.born.x > 0.02 {
                self.ui.busy = true;
                let a = p.born.x.clamp(0.0, 1.0);
                self.shell(th, &p, a);
                self.ui.pen.alpha = a * a;
                let r = p.full();
                self.ui.pen.push(p.grow(), p.x.x, p.bottom, 0.0, 0.0);
                let hits = self.ui.hot;
                self.ui.pen.frame(r, p.inner(th));
                self.inside(sh, th, &mut p, r, &mut vec![], true);
                self.ui.pen.unframe();
                self.ui.hot = hits;
                self.ui.pen.pop();
                self.ui.pen.alpha = 1.0;
                self.old = Some(p);
            }
        }
        let Some(mut p) = self.pop.take() else {
            self.blur_pop(R::default(), Rad::default(), false);
            return acts;
        };
        let (w, h) = match &mut p.body {
            Body::Panel(q) => q.size(&self.ui, sh, by - 24.0),
            _ => self.measure(sh, &p, sw),
        };
        let ax = self.tiles.iter().find(|t| t.key == p.anchor).map(|t| t.r.cx()).unwrap_or(p.x.x);
        let x = ax.clamp((w / 2.0 + 8.0).min(sw / 2.0), (sw - w / 2.0 - 8.0).max(sw / 2.0));
        // clear of an icon that is still growing
        let lift = if p.is_hint() && p.anchor.starts_with("app:") { (th.v(K::BarH) * (sh.cfg.zoom - 1.0) - th.v(K::BarPad)).max(0.0) } else { 0.0 };
        p.bottom = by - th.v(K::PopAway) - lift;
        if p.w.x == 0.0 || !p.is_preview() && !p.wants_mouse() && p.swap.x == 0.0 {
            (p.w, p.h, p.x) = (Spring::at(w), Spring::at(h), Spring::at(x));
        }
        let b = p.born.step(1.0, if p.wants_mouse() { Feel(6.0, 1.0) } else { Feel(8.0, 1.0) }, dt) | p.w.step(w, SLIDE, dt) | p.h.step(h, SLIDE, dt) | p.x.step(x, SLIDE, dt) | p.swap.step(1.0, SNAP, dt);
        self.ui.busy |= b;
        self.pop_moves = b;
        let a = p.born.x.clamp(0.0, 1.0);
        self.shell(th, &p, a);
        let glass = th.glass && sh.to.glass;
        self.blur_pop(p.rect(), p.radius(th), glass && a > 0.45 && !p.small());
        self.ui.pen.alpha = a * a * p.swap.x.clamp(0.0, 1.0);
        let r = p.full();
        self.ui.pen.push(p.grow(), p.x.x, p.bottom, 0.0, 0.0);
        if p.wants_mouse() {
            self.ui.hit(id("pop"), r);
        }
        // nothing in Start reaches into its corners
        let rad = if p.kind() == Some(PopKind::Start) && CORNER.get() == 0 { Rad::default() } else { p.radius(th) };
        self.ui.pen.clip_round(r, rad);
        self.ui.pen.frame(r, p.inner(th));
        let todo = self.inside(sh, th, &mut p, r, &mut acts, false);
        self.ui.pen.unframe();
        self.ui.pen.unclip_round();
        self.ui.pen.pop();
        self.ui.pen.alpha = 1.0;
        let toast_over = matches!(p.body, Body::Toast(_, t) if p.since.elapsed().as_secs_f32() > t);
        if matches!(p.body, Body::Toast(..)) {
            self.ui.later = true;
        }
        let esc = self.ui.keys.iter().any(|k| k & 255 == VK_ESCAPE.0) && p.wants_mouse();
        self.pop = Some(p);
        if let Some(m) = todo {
            self.menu_do(sh, m);
        }
        if esc || self.pop.as_ref().is_some_and(|p| p.is_hint() && self.hushed.as_ref() == Some(&p.anchor)) {
            self.close_pop();
        }
        if toast_over {
            self.close_pop();
        }
        acts
    }

    fn shell(&self, th: &Theme, p: &Pop, a: f32) {
        slab(&self.ui.pen, th, p.rect(), p.radius(th), a, p.small());
    }

    // draws the content of a panel. ghost = closing, takes no input
    fn inside(&mut self, sh: &mut Shared, th: &Theme, p: &mut Pop, r: R, acts: &mut Vec<(Act, String)>, ghost: bool) -> Option<MenuAct> {
        let ui = &mut self.ui;
        match &mut p.body {
            Body::Panel(q) => {
                // a closing panel must not eat what is typed into the next one
                let keep = ghost.then(|| (std::mem::take(&mut ui.text), std::mem::take(&mut ui.keys), std::mem::take(&mut ui.wheel), ui.click, ui.rclick));
                ui.ghost = ghost;
                let v = q.draw(ui, sh, th, r);
                ui.ghost = false;
                if let Some(k) = keep {
                    (ui.text, ui.keys, ui.wheel, ui.click, ui.rclick) = k;
                } else {
                    acts.extend(v.into_iter().map(|a| (a, p.anchor.clone())));
                }
            }
            Body::Tip(s) | Body::Toast(s, _) => {
                ui.pen.text_max(s, r.cx(), r.cy(), 12.0, 500, th.text, Al::M, r.w - 20.0);
            }
            Body::Menu(v) => {
                let mut y = r.y + 6.0;
                let mut out = None;
                for (i, m) in v.iter().enumerate() {
                    if m.label.is_empty() {
                        ui.pen.fill(R::new(r.x + 14.0, y + 4.0, r.w - 28.0, 1.0), 0.0, th.track.a(0.7));
                        y += 9.0;
                        continue;
                    }
                    ui.ghost = ghost;
                    let q = R::new(r.x + 6.0, y, r.w - 12.0, 32.0);
                    match menu_row(ui, th, sub(id("menu"), i as u64), q, m, menu_in(th), p.armed == i) {
                        Some(true) if !ghost => out = Some(m.act.clone()),
                        Some(false) => p.armed = i,
                        _ => {}
                    }
                    ui.ghost = false;
                    y += 32.0;
                }
                return out;
            }
            Body::Wins(key) => {
                let wins = sh.wins_of(key);
                let (wide, tall) = cards(&wins, self.surf.w as f32 / ui.scale - 48.0, th.v(K::PeekSize));
                let mut x = r.x + 4.0;
                for (w, cw) in wins.iter().zip(wide) {
                    let q = R::new(x, r.y + 4.0, cw, HEAD + tall + EDGE);
                    x += cw;
                    let k = sub(id("card"), w.hwnd as u64);
                    if !ghost {
                        ui.hit(k, q);
                    }
                    let h = ui.hover(k).max(ui.hover(sub(k, 1)));
                    ui.pen.fill(q, p.radius(th).more(-4.0), th.hover.a(h));
                    let shut = win_head(ui, sh, th, w, q, h, ghost);
                    let area = ui.pen.snap(R::new(q.x + EDGE, q.y + HEAD, cw - EDGE * 2.0, tall));
                    let rad = th.v(K::PeekPic);
                    ui.pen.fill(area.grow(1.0), rad + 1.0, th.track.a(0.7));
                    live_picture(&mut self.thumbs, &self.surf, self.hwnd, &ui.pen, w.hwnd, area, r, rad);
                    if shut || !ghost && ui.mclick == k {
                        apps::close(w.hwnd);
                    } else if !ghost && ui.clicked(k) {
                        apps::activate(w.hwnd);
                        self.hushed = Some(p.anchor.clone());
                        acts.push((Act::Open(""), String::new()));
                    }
                }
            }
            Body::Kind(PopKind::Weather) => {
                let Some(w) = sh.live.weather.clone() else {
                    ui.pen.text(if sh.live.weather_err { "Can't reach the weather service" } else { "Loading weather" }, r.cx(), r.cy(), 12.5, 500, th.dim, Al::M);
                    return None;
                };
                sky(&mut ui.pen, th, w.code, w.day, r.x + 42.0, r.y + 44.0, 44.0);
                ui.pen.text(&deg(w.temp), r.x + 74.0, r.y + 45.0, 34.0, 400, th.text, Al::L);
                ui.pen.text(&w.city, r.r() - 20.0, r.y + 28.0, 13.5, 600, th.text, Al::R);
                ui.pen.text(weather_word(w.code), r.r() - 20.0, r.y + 46.0, 12.0, 500, th.dim, Al::R);
                let unit = if sh.cfg.fahrenheit { "mph" } else { "km/h" };
                ui.pen.text(&format!("Wind {:.0} {unit} · {:.0}% humid", w.wind, w.hum), r.r() - 20.0, r.y + 63.0, 11.0, 500, th.faint, Al::R);
                for (i, h) in w.hours.iter().step_by(2).take(6).enumerate() {
                    let x = r.x + 40.0 + i as f32 * (r.w - 80.0) / 5.0;
                    ui.pen.text(&h.label, x, r.y + 94.0, 10.5, 500, th.dim, Al::M);
                    sky(&mut ui.pen, th, h.code, h.day, x, r.y + 116.0, 20.0);
                    ui.pen.text(&deg(h.temp), x, r.y + 139.0, 12.0, 600, th.text, Al::M);
                }
                ui.pen.fill(R::new(r.x + 18.0, r.y + 156.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.6));
                let lo = w.days.iter().map(|d| d.lo).fold(f32::MAX, f32::min);
                let hi = w.days.iter().map(|d| d.hi).fold(f32::MIN, f32::max);
                for (i, d) in w.days.iter().take(6).enumerate() {
                    let y = r.y + 175.0 + i as f32 * 26.0;
                    ui.pen.text(if i == 0 { "Today" } else { &d.label }, r.x + 20.0, y, 12.0, 500, th.text, Al::L);
                    sky(&mut ui.pen, th, d.code, true, r.x + 84.0, y, 18.0);
                    ui.pen.text(&deg(d.lo), r.x + 136.0, y, 12.0, 500, th.dim, Al::R);
                    ui.pen.text(&deg(d.hi), r.r() - 20.0, y, 12.0, 600, th.text, Al::R);
                    let b = R::new(r.x + 150.0, y - 2.0, r.w - 150.0 - 58.0, 4.0);
                    let k = (hi - lo).max(1.0);
                    let grow = ui.go_from(sub(id("days"), i as u64), 0.0, 1.0, SOFT);
                    ui.pen.fill(b, 2.0, th.track);
                    ui.pen.fill(R::new(b.x + b.w * (d.lo - lo) / k, b.y, (b.w * (d.hi - d.lo) / k * grow).max(4.0), 4.0), 2.0, th.accent);
                }
            }
            Body::Kind(PopKind::Media) => {
                let Some(m) = snapshot().media else {
                    ui.pen.text("Nothing playing", r.cx(), r.cy(), 12.5, 500, th.dim, Al::M);
                    return None;
                };
                let q = R::new(r.x + 14.0, r.y + 14.0, 96.0, 96.0);
                ui.pen.fill(q, th.tr * 0.5, th.track);
                if let Some(a) = &m.art {
                    let k = std::sync::Arc::as_ptr(a) as usize;
                    if p.art.as_ref().is_none_or(|x| x.0 != k) {
                        p.art = sh.g.bitmap(&a.px, a.w, a.h).map(|b| (k, b));
                    }
                    if let Some((_, b)) = &p.art {
                        let s = a.w.min(a.h) as f32;
                        ui.pen.clip_round(q, th.tr * 0.5);
                        ui.pen.image_part(b, q, R::mid(a.w as f32 / 2.0, a.h as f32 / 2.0, s, s), 1.0);
                        ui.pen.unclip_round();
                    }
                } else {
                    ui.pen.icon(PLAY, q.cx(), q.cy(), 30.0, th.faint);
                }
                let x = q.r() + 16.0;
                let w = r.r() - 18.0 - x;
                ui.pen.text_max(&m.title, x, r.y + 25.0, 14.0, 600, th.text, Al::L, w);
                ui.pen.text_max(&m.artist, x, r.y + 43.0, 12.0, 500, th.dim, Al::L, w);
                if m.len > 1.0 {
                    let pos = m.at_now();
                    let b = R::new(x, r.y + 60.0, w, 4.0);
                    let k = id("seek");
                    if !ghost {
                        ui.hit(k, R::new(b.x - 7.0, b.cy() - 11.0, b.w + 14.0, 22.0));
                    }
                    let held = !ghost && ui.active == k;
                    if held {
                        p.seek = Some((((ui.mouse_at().0 - b.x) / b.w).clamp(0.0, 1.0), None));
                    } else if let Some((f, None)) = p.seek {
                        // let go: jump there, and wait for the player to follow
                        acts.push((Act::Do(Cmd::Seek(f * m.len)), String::new()));
                        p.seek = Some((f, Some(Instant::now())));
                    }
                    let pos = match p.seek {
                        Some((f, None)) => f * m.len,
                        Some((f, Some(t))) => {
                            let want = f * m.len + if m.playing { t.elapsed().as_secs_f32() } else { 0.0 };
                            let there = t.elapsed().as_millis() > 300 && (pos - want).abs() < 2.0;
                            if there || t.elapsed().as_secs_f32() > 2.5 {
                                p.seek = None;
                            }
                            want.min(m.len)
                        }
                        None => pos,
                    };
                    let feel = if held { Feel(14.0, 1.0) } else { Feel(5.0, 1.0) };
                    let f = ui.go(sub(k, 1), (pos / m.len).clamp(0.0, 1.0) * 1000.0, feel) / 1000.0;
                    let h = ui.hover(k).max(ui.go(sub(k, 2), held as u32 as f32, SNAP));
                    bar(&ui.pen, th, b.grow(0.8 * h), f);
                    if h > 0.01 {
                        let s = 13.0 * h;
                        ui.pen.fill(R::mid(b.x + b.w * f, b.cy(), s, s), s / 2.0 * th.v(K::SlideR), th.accent);
                    }
                    let mm = |s: f32| format!("{}:{:02}", s as u32 / 60, s as u32 % 60);
                    ui.pen.text(&mm(pos), x, r.y + 76.0, 10.0, 500, th.faint, Al::L);
                    ui.pen.text(&mm(m.len), x + w, r.y + 76.0, 10.0, 500, th.faint, Al::R);
                }
                let y = r.b() - 24.0;
                if !ghost {
                    for (i, (d, s)) in [(PREV, 16.0), (if sh.live.media.as_ref().is_some_and(|m| m.playing) { PAUSE } else { PLAY }, 20.0), (NEXT, 16.0)].iter().enumerate() {
                        if knob(ui, th, sub(id("mp"), i as u64), d, x + w / 2.0 + (i as f32 - 1.0) * 42.0, y, 32.0, *s, th.text) {
                            acts.push((Act::Do([Cmd::Prev, Cmd::Toggle, Cmd::Next].into_iter().nth(i).unwrap()), String::new()));
                        }
                    }
                }
            }
            Body::Kind(_) => {}
        }
        None
    }
}

// big panels are a little rounder, but only as long as nobody picked something else
pub fn pop_radius(th: &Theme, h: f32) -> Rad {
    let k = if th.is_own(K::PopR) { 1.0 } else { 0.94 + 0.3 * ((h - 160.0) / 240.0).clamp(0.0, 1.0) };
    th.rad(K::PopR).times(k)
}
// the lines of a menu
fn menu_in(th: &Theme) -> f32 {
    if th.is_own(K::PopIn) { th.tr } else { (pop_radius(th, 100.0).most() - 6.0).max(0.0) }
}

pub fn copy(s: &str) {
    if crate::dry("copy") {
        return;
    }
    use windows::Win32::System::{DataExchange::*, Memory::*};
    unsafe {
        if OpenClipboard(None).is_ok() {
            let _ = EmptyClipboard();
            let u: Vec<u16> = s.encode_utf16().chain([0]).collect();
            if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2) {
                let p = GlobalLock(h) as *mut u16;
                std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
                let _ = GlobalUnlock(h);
                let _ = SetClipboardData(13, Some(HANDLE(h.0)));
            }
            let _ = CloseClipboard();
        }
    }
}

pub fn paste() -> String {
    use windows::Win32::System::{DataExchange::*, Memory::*};
    let mut out = String::new();
    if crate::dry("paste") {
        return out;
    }
    unsafe {
        if OpenClipboard(None).is_ok() {
            if let Ok(h) = GetClipboardData(13) {
                let h = HGLOBAL(h.0);
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let n = GlobalSize(h) / 2;
                    let u = std::slice::from_raw_parts(p, n);
                    out = String::from_utf16_lossy(&u[..u.iter().position(|c| *c == 0).unwrap_or(n)]);
                    let _ = GlobalUnlock(h);
                }
            }
            let _ = CloseClipboard();
        }
    }
    out
}

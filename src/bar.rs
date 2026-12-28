use crate::{apps, apps::Win, art::*, blur::Blur, config::*, custom::*, geom::*, gfx::*, live::*, pops::*, taskbar, theme::*, ui::*, wallpaper::*, widgets::*};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const ROOM: f32 = 780.0;
// a bar from side to side ends this far outside, there nobody sees its bent rim
const OUT: f32 = 32.0;
// the window is always tall enough for the biggest bar, so changing the size never moves it
const BIGGEST: f32 = 1.5;

pub fn build_tag() -> HSTRING {
    HSTRING::from(concat!("Edgelume.Bar.", env!("CARGO_PKG_VERSION")))
}

pub struct Shared {
    pub g: Rc<Gfx>,
    pub cfg: Config,
    pub from: Theme,
    pub to: Theme,
    pub mix: Spring,
    pub th: Theme,
    // small changes glide for a moment, so a slider never makes the bar jump
    glide: f32,
    pub look: (Icons, Icons),
    pub skin: Skin,
    pub live: Live,
    pub wins: Vec<Win>,
    pub names: HashMap<String, (String, String)>,
    // text and quiet grey of the part that is being drawn, for apps without a picture
    pub ink: (C, C),
    pub active: isize,
    pub lang: String,
    pub cw: Clockwork,
    pub order: Vec<String>,
    pub flash: HashSet<String>,
    // the last click on every app icon that counted
    pub taps: HashMap<String, Instant>,
    pub badges: crate::badges::Badges,
    pub quiet: bool,
    // files that shall be dragged out of the shelf now
    pub out: Vec<String>,
    // waits until the panels are gone
    pub tool: Option<(crate::grab::Tool, Instant)>,
    // the answer page a panel wants to show in this frame
    pub page: Option<crate::web::Want>,
    // Ctrl + V as soon as the other window is back in front
    pub paste: Option<Instant>,
    // windows in the order they were used, the newest first
    pub mru: Vec<isize>,
    bmps: HashMap<(String, u64), Rc<Art>>,
    // icons in a shape as they were last, the ones that are out of date, and the time spent on new ones in this frame
    olds: HashMap<(String, u64, usize), Rc<Art>>,
    late: HashSet<(String, u64, usize)>,
    spent: f32,
    more: bool,
    pub quit: bool,
}

fn look_id(l: Icons) -> u64 {
    id(&format!("{l:?}"))
}

impl Shared {
    pub fn new(g: Rc<Gfx>, cfg: Config) -> Shared {
        let th = dress(find(&cfg.theme), &cfg.custom);
        let look = th.look(&cfg.icons);
        let cw = Clockwork::new(&cfg);
        let mut s = Shared {
            g,
            from: th,
            to: th,
            mix: Spring::at(1.0),
            th,
            glide: 0.0,
            look: (look, look),
            skin: Skin::of(&th),
            live: Live::default(),
            wins: vec![],
            names: HashMap::new(),
            ink: Default::default(),
            active: 0,
            lang: String::new(),
            cw,
            order: cfg.items.clone(),
            flash: HashSet::new(),
            taps: HashMap::new(),
            badges: crate::badges::Badges::new(),
            quiet: false,
            out: vec![],
            tool: None,
            page: None,
            paste: None,
            mru: vec![],
            bmps: HashMap::new(),
            olds: HashMap::new(),
            late: HashSet::new(),
            spent: 0.0,
            more: false,
            quit: false,
            cfg,
        };
        s.feel();
        if !s.cfg.imported {
            s.import();
            s.save();
        }
        s
    }

    // take over the apps pinned in Windows
    pub fn import(&mut self) {
        self.cfg.imported = true;
        self.cfg.pins = apps::windows_pins();
        let at = self.order.iter().position(|i| i == "start").map(|i| i + 1).unwrap_or(0);
        for (n, p) in self.cfg.pins.iter().enumerate() {
            self.order.insert(at + n, format!("app:{}", p.key));
        }
    }

    pub fn new_gfx(&mut self, g: Rc<Gfx>) {
        self.g = g;
        self.feel();
        self.bmps.clear();
    }

    pub fn drop_art(&mut self) {
        self.bmps.clear();
        self.olds.clear();
        self.late.clear();
    }

    pub fn save(&mut self) {
        let pins: HashSet<String> = self.cfg.pins.iter().map(|p| format!("app:{}", p.key)).collect();
        self.cfg.items = self.order.iter().filter(|i| !i.starts_with("app:") || pins.contains(*i)).cloned().collect();
        self.cfg.save();
        crate::tell_settings();
    }

    pub fn set_theme(&mut self) {
        let to = dress(find(&self.cfg.theme), &self.cfg.custom);
        let look = to.look(&self.cfg.icons);
        let skin = Skin::of(&to);
        if skin != self.skin {
            self.skin = skin;
            self.bmps.clear();
        }
        if to.id == self.to.id && to != self.to {
            (self.from, self.to) = (to, to);
            self.glide = 0.35;
            if look != self.look.1 {
                self.look = (look, look);
                self.bmps.clear();
            }
            self.feel();
        } else if to.id != self.to.id || look != self.look.1 {
            self.from = self.th;
            self.look.0 = if self.mix.x > 0.5 { self.look.1 } else { self.look.0 };
            self.to = to;
            self.look.1 = look;
            self.mix = Spring::at(0.0);
            self.feel();
        }
    }

    // what is the same for everything on the screen
    fn feel(&self) {
        let t = &self.to;
        CORNER.set(t.pick(K::Style) as u8);
        let v = t.v(K::MoveSpeed);
        MOVE.set((if v > 3.95 { 60.0 } else { v }, t.v(K::MoveSwing)));
        self.g.set_text(&self.cfg.custom.font, t.v(K::TextSize), t.v(K::TextBold).round() as i32);
    }

    pub fn tick_theme(&mut self, dt: f32) -> bool {
        // nobody asked for the ones that are left
        if self.more && self.spent == 0.0 {
            self.late.clear();
        }
        self.spent = 0.0;
        let more = std::mem::take(&mut self.more);
        self.tick(dt) || more
    }
    fn tick(&mut self, dt: f32) -> bool {
        let b = self.mix.step(1.0, Feel(1.9, 1.0), dt);
        let goal = self.from.mix(&self.to, self.mix.x);
        if !b {
            self.from = self.to;
            self.look.0 = self.look.1;
        }
        self.glide -= dt;
        if self.glide <= 0.0 {
            self.th = goal;
            return b;
        }
        let (light, glass, bevel, lines) = (goal.light, goal.glass, goal.bevel, goal.lines);
        self.th = Theme { light, glass, bevel, lines, dot: goal.dot, plate: goal.plate, own: goal.own, own_text: goal.own_text, tinted: goal.tinted, ..self.th.mix(&goal, 1.0 - (-dt * 24.0).exp()) };
        true
    }

    pub fn refresh(&mut self) {
        self.live = snapshot();
        apps::with(|a| {
            self.wins = a.wins.clone();
            self.names = a.names.clone();
        });
        let pinned: HashSet<String> = self.cfg.pins.iter().map(|p| p.key.clone()).collect();
        let running: HashSet<String> = self.wins.iter().map(|w| w.key.clone()).collect();
        self.order.retain(|i| i.strip_prefix("app:").is_none_or(|k| pinned.contains(k) || running.contains(k)));
        for w in &self.wins {
            let k = format!("app:{}", w.key);
            if !self.order.contains(&k) {
                let at = self.order.iter().rposition(|i| i.starts_with("app:")).or(self.order.iter().position(|i| i == "start")).map(|i| i + 1).unwrap_or(0);
                self.order.insert(at, k);
            }
        }
    }

    pub fn count_badges(&mut self) -> bool {
        let bar: Vec<_> = self.order.iter().filter_map(|o| o.strip_prefix("app:")).map(|k| (k.to_string(), self.name_of(k))).collect();
        let new = self.badges.count(self.cfg.badges, &self.wins, &bar, self.active, &self.flash);
        if new && cfg!(debug_assertions) {
            crate::dry(&format!("badges {:?}", self.badges.now));
        }
        new
    }

    pub fn used(&mut self, h: isize) {
        self.mru.retain(|w| *w != h);
        self.mru.insert(0, h);
        self.mru.truncate(200);
    }

    pub fn path_of(&self, key: &str) -> String {
        self.cfg.pins.iter().find(|p| p.key == key).map(|p| p.path.clone()).or(self.names.get(key).map(|n| n.1.clone())).unwrap_or(key.to_string())
    }
    pub fn name_of(&self, key: &str) -> String {
        self.names.get(key).map(|n| n.0.clone()).or(self.cfg.pins.iter().find(|p| p.key == key).map(|p| p.name.clone())).unwrap_or(key.to_string())
    }
    // false = the same icon was clicked a moment ago
    pub fn tap(&mut self, key: &str) -> bool {
        let wait = self.cfg.pause.max(0.0) as u128;
        if self.taps.get(key).is_some_and(|t| t.elapsed().as_millis() < wait) {
            return false;
        }
        self.taps.insert(key.into(), Instant::now());
        true
    }
    pub fn wins_of(&self, key: &str) -> Vec<Win> {
        self.wins.iter().filter(|w| w.key == key).cloned().collect()
    }

    pub fn bmp(&mut self, key: &str, path: &str, look: Icons) -> Option<Rc<Art>> {
        // files and folders keep their shape
        let file = key.strip_prefix("find:").filter(|f| !f.starts_with("shell:")).is_some_and(|f| f.starts_with('.') || !f.rsplit('\\').next().unwrap_or("").contains('.'));
        self.bmp_in(key, path, look, if file { Skin::default() } else { self.skin })
    }
    pub fn bmp_in(&mut self, key: &str, path: &str, look: Icons, skin: Skin) -> Option<Rc<Art>> {
        let k = (key.to_string(), sub(look_id(look), skin.id()));
        if let Some(b) = self.bmps.get(&k) {
            return Some(b.clone());
        }
        // while a slider is pulled only some of them are made anew in each frame, the others wait their turn
        let slot = (key.to_string(), look_id(look), skin.shape);
        let old = self.olds.get(&slot).cloned();
        if old.is_some() {
            let turn = self.late.is_empty() || self.late.contains(&slot);
            if !turn || self.spent > 0.003 {
                if turn {
                    self.late.insert(slot);
                }
                self.more = true;
                return old;
            }
        }
        // many new ones at once, like the list of all apps: a few in each picture
        if self.spent > 0.004 {
            self.more = true;
            return None;
        }
        let from = Instant::now();
        let raw = apps::with(|a| a.icons.get(key).cloned());
        match raw {
            Some(Some(i)) => {
                let px = skin.wear(&i.px, i.w as usize, look);
                let b = Art::new(px, i.w);
                if self.bmps.len() > 900 {
                    self.bmps.clear();
                }
                self.bmps.insert(k, b.clone());
                if skin.shape > 0 {
                    if self.olds.len() > 300 {
                        self.olds.clear();
                    }
                    self.late.remove(&slot);
                    self.olds.insert(slot, b.clone());
                }
                self.spent += from.elapsed().as_secs_f32();
                Some(b)
            }
            Some(None) => None,
            None => {
                apps::want_icon(key, path);
                None
            }
        }
    }

    // picture of anything that has a path
    pub fn pic(&mut self, pen: &Pen, key: &str, name: &str, path: &str, r: R, alpha: f32, still: f32) {
        if !self.names.contains_key(key) {
            self.names.insert(key.into(), (name.into(), path.into()));
        }
        self.app_icon(pen, key, r, alpha, still);
    }

    // draws an app icon, fading between looks while the theme changes
    pub fn app_icon(&mut self, pen: &Pen, key: &str, r: R, alpha: f32, still: f32) {
        let path = self.path_of(key);
        let t = if self.look.0 == self.look.1 { 1.0 } else { self.mix.x };
        if t < 1.0 {
            if let Some(b) = self.bmp(key, &path, self.look.0) {
                pen.art(&b, r, alpha, still);
            }
        }
        if let Some(b) = self.bmp(key, &path, self.look.1) {
            pen.art(&b, r, alpha * t, still);
        } else if apps::with(|a| matches!(a.icons.get(key), Some(None))) {
            pen.fill(r.grow(-2.0), r.w * if self.skin.shape == 1 { self.skin.round } else { 0.22 }, self.ink.1);
            let c = self.name_of(key).chars().next().unwrap_or('?').to_uppercase().to_string();
            pen.text(&c, r.cx(), r.cy(), r.w * 0.5, 600, self.ink.0.a(alpha), Al::M);
        }
    }
}

pub fn bevel(p: &Pen, r: R, down: bool) {
    let (a, b) = if down { (C::hex(0x808080), C::hex(0xffffff)) } else { (C::hex(0xffffff), C::hex(0x404040)) };
    p.fill(R::new(r.x, r.y, r.w, 1.0), 0.0, a);
    p.fill(R::new(r.x, r.y, 1.0, r.h), 0.0, a);
    p.fill(R::new(r.x, r.b() - 1.0, r.w, 1.0), 0.0, b);
    p.fill(R::new(r.r() - 1.0, r.y, 1.0, r.h), 0.0, b);
}

// the body of the bar and of every panel, without what shines through
pub fn plate(p: &Pen, th: &Theme, r: R, rad: impl Into<Rad>, panel: bool) {
    let rad = rad.into();
    if panel {
        p.fill(r, rad, th.pop);
    } else {
        p.fill2(r, rad, th.bar.0, th.bar.1);
    }
    if th.bevel {
        return bevel(p, r, false);
    }
    if th.glass && th.edge_w > 0.05 {
        p.stroke2(r.grow(-th.edge_w), rad.more(-th.edge_w), 1.0, th.edge.0.a(0.20), th.edge.0.a(0.0));
    }
    let k = if panel { 0.62 } else { 1.0 };
    p.stroke2(r, rad, th.edge_w, th.edge.0.a(k), th.edge.1.a(k));
    if th.lines {
        let mut y = r.y + 2.0;
        while y < r.b() - 1.0 {
            p.fill(R::new(r.x + 1.0, y, r.w - 2.0, 1.0), 0.0, C::k(0.22));
            y += 3.0;
        }
    }
}

// a whole panel with its shadow. a = how much of it is there, solid = nothing shines through
pub fn slab(p: &Pen, th: &Theme, r: R, rad: impl Into<Rad>, a: f32, solid: bool) {
    let rad = rad.into();
    let mut q = *th;
    if solid {
        q.pop.3 = q.pop.3.max(0.96);
    }
    for c in [&mut q.pop, &mut q.edge.0, &mut q.edge.1] {
        *c = c.a(a);
    }
    p.shadow(r, rad, 22.0, 9.0, th.shadow * a);
    if th.bevel {
        p.fill(r, 0.0, q.pop);
        if a > 0.6 {
            bevel(p, r, false);
        }
        return;
    }
    plate(p, &q, r, rad, true);
}

pub fn tile_box(p: &Pen, th: &Theme, r: R, rad: impl Into<Rad>, hover: f32) {
    let rad = rad.into();
    p.fill2(r, rad, th.tile.0, th.tile.1);
    if th.bevel && th.solid > 0.5 {
        return bevel(p, r, hover > 0.99);
    }
    p.fill(r, rad, th.hover.a(hover));
    p.stroke(r, rad, 1.0, th.tile_edge);
}

// how much of the strong blur of Windows it takes to look like this much of ours
pub fn thick(blur: f32) -> f32 {
    ((blur - 2.5) / 3.5).clamp(0.0, 1.0)
}

// height of the bar without what is around it
pub fn bar_h(th: &Theme) -> f32 {
    th.v(K::BarH) + th.v(K::BarPad) * 2.0
}

// the mark under an app that is open. n = its windows, act = 1 when it is in front
#[allow(clippy::too_many_arguments)]
pub fn mark(p: &Pen, th: &Theme, r: R, floor: f32, n: usize, run: f32, act: f32, c: Option<C>) {
    let c = c.or(th.dot).unwrap_or(th.text).a(if c.is_some() { 1.0 } else { 0.55 + 0.45 * act });
    let k = th.v(K::DotSize);
    let (y, h) = (floor - 3.4 - 1.4 * (k - 1.0), 2.8 * run * k);
    let round = if th.bevel { 0.0 } else { h / 2.0 };
    match th.pick(K::DotKind) {
        0 => p.fill(R::mid(r.cx(), y, (3.6 + 7.4 * act) * run * k, h), if th.bevel { 0.0 } else { 1.4 * k }, c),
        1 => {
            let n = n.clamp(1, 4);
            let step = 6.0 * k;
            for i in 0..n {
                p.fill(R::mid(r.cx() + (i as f32 - (n - 1) as f32 / 2.0) * step, y, h * 1.2, h * 1.2), round * 1.2, c);
            }
        }
        2 => p.fill(R::mid(r.cx(), y, (r.w * (0.45 + 0.3 * act)) * run, h), round, c),
        3 => p.stroke(r, th.rad(K::TileR), (1.2 + 0.6 * act) * k, c.a(run * (0.45 + 0.55 * act))),
        _ => {}
    }
}

// a number in a red circle, or only a dot. at = the upper right corner of the icon
fn badge(p: &Pen, at: (f32, f32), most: f32, n: u32, on: f32, k: f32, c: C) {
    let text = if n > 99 { "99+".into() } else { n.to_string() };
    let size = 10.0 * k;
    let h = if n == 0 { 9.0 } else { 15.0 } * k;
    let w = if n == 0 { h } else { (p.g.lay(&text, size, 700, 1.0e5, false).w + 7.0 * k).max(h) };
    let r = R::new((at.0 - w * 0.62).min(most - w), at.1 - h * 0.36, w, h);
    let q = R::mid(r.cx(), r.cy(), w * on, h * on);
    p.fill(q.grow(1.3 * k), q.h / 2.0 + 1.3 * k, C::hex(0).a(0.45 * on));
    p.fill(q, q.h / 2.0, c);
    if n > 0 {
        let ink = if c.0 * 0.3 + c.1 * 0.59 + c.2 * 0.11 > 0.62 { C::hex(0x101114) } else { C::w(1.0) };
        p.text(&text, r.cx(), r.cy(), size, 700, ink.a(on), Al::M);
    }
}

pub struct Tile {
    pub key: String,
    pub id: u64,
    pub x: Spring,
    pub w: Spring,
    pub born: Spring,
    pub hop: Spring,
    pub r: R,
    was: [f32; 3],
    // the number on it, stays while it fades out
    news: u32,
    // what can be clicked in it
    hits: Vec<(R, u64)>,
}

pub struct Drag {
    pub key: String,
    pub grab: f32,
    pub out: bool,
}

// everything the empty bar depends on
type BackKey = (R, f32, [f32; 2], Theme);

fn join(a: Option<RECT>, b: RECT) -> RECT {
    let a = a.unwrap_or(b);
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

fn apart(a: RECT, b: RECT) -> bool {
    a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top
}

pub struct Bar {
    pub hwnd: HWND,
    pub input: HWND,
    pub surf: Surface,
    pub ui: Ui,
    pub mon: RECT,
    pub tiles: Vec<Tile>,
    pub pop: Option<Pop>,
    pub old: Option<Pop>,
    pub drag: Option<Drag>,
    pub hold: Option<(String, Instant, (f32, f32))>,
    pub dirty: bool,
    pub ready: bool,
    pub hover_from: Option<(String, Instant)>,
    // this icon was pressed: no preview until the mouse went away from it
    pub hushed: Option<String>,
    pub body: R,
    dpi: f32,
    // both in percent
    fit: Spring,
    size: Spring,
    redock: Option<Instant>,
    top: i32,
    l: Spring,
    r: Spring,
    wave: Spring,
    wave_x: f32,
    blur: (Blur, Blur),
    // only there while the glass is made
    paper: Option<Paper>,
    lens: Option<Lens>,
    lens_key: String,
    // the empty bar as a picture, once it looked the same twice
    bare: Option<(BackKey, Option<(windows::Win32::Graphics::Direct2D::ID2D1Bitmap1, RECT)>)>,
    // only these pixels still change, all the rest is finished
    zone: Option<RECT>,
    more: bool,
    // what the last picture changed, none = everything
    drawn: Option<RECT>,
    // nothing moved in the last picture except inside of tiles
    calm: bool,
    // the open panel changes its size or place
    pub pop_moves: bool,
    cover: Spring,
    covered: bool,
    // 0 = floats, 1 = fills the bottom edge of the screen
    fill: Spring,
    // where everything sits: -1 left, 0 middle, 1 right. push = room that growing icons need at the edge
    side: Spring,
    push: f32,
    // how far down it is while it hides
    slide: f32,
    // the bar while it floats, also when it fills the edge right now
    rest: R,
    pub snug: bool,
    // it takes the whole width anyway, like on a laptop
    tight: bool,
    // when a background app was asked for its menu
    pub menu: Option<Instant>,
    pub thumbs: crate::thumbs::Thumbs,
    hide: Spring,
    pub full: bool,
    full_from: Option<Instant>,
    // a video fills the screen, no game
    video: bool,
    // the mouse can move freely over it, and since when that changed
    free: bool,
    free_from: Option<Instant>,
    // the last two windows that were in front without filling the screen
    front: [isize; 2],
    shown: bool,
    docked: i32,
    pub last: Instant,
    rgn: Vec<[i32; 4]>,
    first: bool,
    slow: u32,
    // the last picture was a slow one, and: a movement began right after it
    lazy: bool,
    fresh: bool,
    hz: f32,
    // when to hand the keyboard back to the window that had it
    pub back: Option<Instant>,
    // windows that keep pushing themselves in front: how often, since when
    rivals: HashMap<isize, (u32, Instant)>,
}

impl Bar {
    pub fn new(sh: &Shared, mon: RECT, hm: HMONITOR) -> Result<Bar> {
        unsafe {
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let dpi = crate::scale_of(dx);
            let h = ((ROOM * dpi * BIGGEST) as i32).min(mon.bottom - mon.top);
            let rc = RECT { top: mon.bottom - h, ..mon };
            let blur = (Blur::new(&sh.g, rc), Blur::new(&sh.g, rc));
            let base = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
            let hwnd = crate::window(w!("EdgelumePart"), base | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT, rc);
            let input = crate::window(w!("EdgelumeBar"), base, rc);
            SetLayeredWindowAttributes(input, COLORREF(0), 1, LWA_ALPHA)?;
            SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
            let surf = Surface::new(&sh.g, hwnd, (mon.right - mon.left) as u32, h as u32)?;
            let _ = SetPropW(input, &build_tag(), Some(HANDLE((dpi * 100.0).round() as usize as _)));
            let ui = Ui::new(Pen::new(&sh.g, &surf.dc), dpi * sh.cfg.size);
            let _ = RegisterShellHookWindow(input);
            crate::shelf::accept(input);
            Ok(Bar {
                hwnd,
                input,
                surf,
                ui,
                mon,
                tiles: vec![],
                pop: None,
                old: None,
                drag: None,
                hold: None,
                dirty: true,
                ready: false,
                hover_from: None,
                hushed: None,
                body: R::default(),
                dpi,
                fit: Spring::at(100.0),
                size: Spring::at(sh.cfg.size * 100.0),
                redock: None,
                top: rc.top,
                l: Spring::at(-60.0),
                r: Spring::at(60.0),
                wave: Spring::at(0.0),
                wave_x: 0.0,
                blur,
                paper: None,
                lens: None,
                lens_key: String::new(),
                bare: None,
                zone: None,
                more: false,
                drawn: None,
                calm: false,
                pop_moves: false,
                cover: Spring::at(0.0),
                covered: false,
                fill: Spring::at(0.0),
                snug: false,
                tight: false,
                menu: None,
                thumbs: Default::default(),
                side: Spring::at(0.0),
                push: 0.0,
                slide: 0.0,
                rest: R::default(),
                hide: Spring::at(1.0),
                full: false,
                full_from: None,
                video: false,
                free: false,
                free_from: None,
                front: [0; 2],
                shown: false,
                docked: 0,
                last: Instant::now(),
                rgn: vec![[0; 4]],
                first: true,
                slow: refresh_rate(mon).div_ceil(60).clamp(1, 4),
                lazy: false,
                fresh: false,
                hz: refresh_rate(mon).max(30) as f32,
                back: None,
                rivals: HashMap::new(),
            })
        }
    }

    pub fn dpi_changed(&self, dpi: WPARAM) -> bool {
        self.dpi != crate::scale_of((dpi.0 & 0xffff) as u32)
    }

    pub fn wide_now(&self) -> f32 {
        self.fill.x
    }

    pub fn reload_paper(&mut self) {
        self.paper = None;
        self.lens_key.clear();
        self.dirty = true;
    }

    pub fn rest(&mut self) {
        self.paper = None;
    }

    fn wide(&self, sh: &Shared) -> bool {
        sh.cfg.full_width || sh.cfg.fill && (self.tight || self.snug && !sh.cfg.autohide)
    }

    // the size slider moves a lot, other windows only hear about the end of it
    pub fn dock_soon(&mut self) {
        self.redock = Some(Instant::now());
        self.dirty = true;
    }

    // what it keeps free on its screen
    pub fn space(&self) -> (RECT, i32) {
        (self.mon, self.docked)
    }

    // keep maximized windows above the bar
    pub fn dock(&mut self, sh: &Shared, on: bool) {
        let m = if sh.cfg.full_width || sh.cfg.fill { 0.0 } else { sh.to.v(K::BarAway) };
        let h = if on && !sh.cfg.autohide { ((bar_h(&sh.to) + m * 2.0) * self.dpi * sh.cfg.size).round() as i32 } else { 0 };
        if h == self.docked {
            return;
        }
        self.docked = h;
        taskbar::reserve(self.mon, h);
    }

    pub fn close(&mut self) {
        crate::shelf::refuse(self.input);
        self.thumbs.clear(&self.surf);
        crate::web::hide(&self.surf, self.input);
        unsafe {
            let _ = RemovePropW(self.input, &build_tag());
            for h in [self.input, self.hwnd, self.blur.0.hwnd, self.blur.1.hwnd] {
                let _ = DestroyWindow(h);
            }
        }
    }

    #[cfg(debug_assertions)]
    pub fn force(&mut self, snug: bool) {
        self.snug = snug;
        self.dirty = true;
    }

    // from the top down, so the blur is never in front of the picture
    pub fn raise(&self) {
        if crate::unseen() {
            return;
        }
        let mut over = HWND_TOPMOST;
        for h in [self.input, self.hwnd, self.blur.1.hwnd, self.blur.0.hwnd] {
            unsafe {
                let _ = SetWindowPos(h, Some(over), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
            over = h;
        }
    }

    // other windows can end up in front of the bar, even normal ones
    pub fn stay_on_top(&mut self, front: HWND) {
        // a menu of another program belongs in front of the panel
        if !self.shown || crate::unseen() || self.menu.is_some() {
            return;
        }
        let k = self.ui.scale;
        // the bar with raised icons, the open panel, a tile on its way
        let mut a = R::new(self.body.x, self.body.y - 40.0, self.body.w, self.body.h + 40.0);
        if let Some(r) = self.pop.as_ref().map(|p| p.rect()) {
            let (x, y) = (a.x.min(r.x), a.y.min(r.y));
            a = R::new(x, y, a.r().max(r.r()) - x, a.b() - y);
        }
        if self.drag.is_some() {
            a = R::new(0.0, 0.0, self.surf.w as f32 / k, self.surf.h as f32 / k);
        }
        let a = RECT {
            left: self.mon.left + (a.x * k) as i32,
            right: self.mon.left + (a.r() * k) as i32,
            top: self.top + (a.y * k) as i32,
            bottom: self.mon.bottom,
        };
        let mut push = false;
        for h in self.in_front(a, front) {
            let r = self.rivals.entry(h).or_insert((0, Instant::now()));
            if r.1.elapsed().as_secs() >= 10 {
                *r = (0, Instant::now());
            }
            r.0 += 1;
            // some windows can't be passed, don't fight them forever
            push |= r.0 <= 12;
        }
        if push {
            self.raise();
        }
        self.rivals.retain(|_, r| r.1.elapsed().as_secs() < 10);
    }

    fn in_front(&self, a: RECT, front: HWND) -> Vec<isize> {
        let mut left = vec![self.input, self.hwnd];
        for b in [&self.blur.0, &self.blur.1] {
            if b.shown() {
                left.push(b.hwnd);
            }
        }
        let mut out = vec![];
        unsafe {
            let (me, mut busy) = (std::process::id(), 0);
            GetWindowThreadProcessId(front, Some(&mut busy));
            let mut next = GetTopWindow(None);
            for _ in 0..3000 {
                let Ok(h) = next else { break };
                next = GetWindow(h, GW_HWNDNEXT);
                if let Some(i) = left.iter().position(|w| *w == h) {
                    left.remove(i);
                    if left.is_empty() {
                        return out;
                    }
                    continue;
                }
                let mut r = RECT::default();
                if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
                    continue;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if r.left < a.right && r.right > a.left && r.top < a.bottom && r.bottom > a.top && pid != me && !self.may_cover(h, r, pid == busy) && !apps::cloaked(h) {
                    out.push(h.0 as isize);
                }
            }
        }
        // the order changed while looking at it
        vec![]
    }

    // menus, tips, things being dragged and full screen tools belong in front
    fn may_cover(&self, h: HWND, r: RECT, busy: bool) -> bool {
        let (ex, st) = unsafe { (WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32), WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32)) };
        if ex.contains(WS_EX_TRANSPARENT) || matches!(apps::class(h).as_str(), "#32768" | "SysShadow" | "SysDragImage" | "tooltips_class32") {
            return true;
        }
        let m = self.mon;
        let whole = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
        ex.contains(WS_EX_TOPMOST) && (whole || busy && !st.contains(WS_CAPTION))
    }

    pub fn tile_at(&self, p: (f32, f32)) -> Option<&Tile> {
        self.tiles.iter().rev().find(|t| t.r.has(p))
    }

    // the icon of an app on the desktop. A hidden bar means the edge of the screen
    pub fn icon_of(&self, key: &str, size: f32) -> R {
        let k = self.ui.scale;
        let key = format!("app:{key}");
        let t = self.tiles.iter().find(|t| t.key == key).or(self.tiles.iter().find(|t| t.key == "start"));
        let (x, y) = t.map_or((self.body.cx(), self.body.cy()), |t| (t.r.cx(), t.r.cy()));
        R::mid(self.mon.left as f32 + x * k, (self.top as f32 + y * k).min(self.mon.bottom as f32 - 4.0), size * k, size * k)
    }
    pub fn hop(&mut self, key: &str, v: f32) {
        let key = format!("app:{key}");
        if let Some(t) = self.tiles.iter_mut().find(|t| t.key == key) {
            t.hop.v = v;
            self.dirty = true;
        }
    }

    pub fn busy_pop(&self) -> bool {
        self.pop.as_ref().is_some_and(|p| p.wants_mouse())
    }

    // runs four times a second
    // trip = a window on its way into its icon (true) or out of it, and where it stands when it is open
    pub fn check(&mut self, sh: &Shared, front: HWND, trip: Option<(isize, bool, RECT)>) {
        if self.redock.is_some_and(|t| t.elapsed().as_millis() > 350) {
            self.redock = None;
            self.dock(sh, true);
        }
        let k = self.ui.scale;
        // where it rests, not where it is now: a hidden bar isn't covered by anything and would come right back
        let b = self.body.shift(0.0, -self.slide);
        let px = RECT {
            left: self.mon.left + (b.x * k) as i32,
            right: self.mon.left + (b.r() * k) as i32,
            top: self.top + (b.y * k) as i32,
            bottom: self.top + (b.b() * k) as i32,
        };
        let rest = self.rest.scale_at(k, 0.0, 0.0).shift(self.mon.left as f32, self.top as f32);
        let (mut hit, mut snug) = (false, false);
        let shelf = self.mon.bottom - self.docked;
        for w in &sh.wins {
            let h = HWND(w.hwnd as _);
            unsafe {
                // the bar goes along with it, not after it
                let trip = trip.filter(|t| t.0 == w.hwnd);
                if trip.map_or(IsIconic(h).as_bool(), |t| t.1) {
                    continue;
                }
                let mut r = trip.map(|t| t.2).unwrap_or_default();
                if trip.is_none() && DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, 16).is_err() {
                    continue;
                }
                // maximized, or snapped so that it stands on the bar
                let here = r.left < self.mon.right - 8 && r.right > self.mon.left + 8 && r.top < shelf && r.bottom > self.mon.top;
                if here && self.docked > 0 && (IsZoomed(h).as_bool() || (r.bottom - shelf).abs() < 2 && (r.bottom - r.top) * 3 > shelf - self.mon.top) {
                    snug = true;
                    continue;
                }
                // it goes on below the bar and would show in the gap there
                snug |= (r.left as f32) < rest.r() && r.right as f32 > rest.x && (r.top as f32) < rest.b() && r.bottom as f32 > rest.b() + 1.0;
                if r.left < px.right && r.right > px.left && r.top < px.bottom - 2 && r.bottom > px.top + 2 {
                    hit = true;
                }
            }
        }
        #[cfg(debug_assertions)]
        if std::env::var_os("EDGELUME_LOG").is_some() {
            thread_local!(static T: Instant = Instant::now());
            snug = T.with(|t| t.elapsed().as_millis() / 1500 % 2 == 1);
        }
        if (hit, snug) != (self.covered, self.snug) {
            (self.covered, self.snug) = (hit, snug);
            self.dirty = true;
        }
        // what fills this screen, no matter on which one somebody works
        let over = self.on_top(sh, front);
        let full = over.is_some();
        self.video = over.is_some_and(|h| video(sh, h));
        // a new window has to stay for a moment, or a short flash of something would make the bar blink
        let now = front.0 as isize;
        let known = over.is_some_and(|h| self.front.contains(&(h.0 as isize)));
        if self.front[0] != now && !full {
            self.front = [now, self.front[0]];
        }
        self.full_from = if full { self.full_from.or(Some(Instant::now())) } else { None };
        let full = self.full_from.is_some_and(|f| self.first || known || f.elapsed().as_millis() > 200);
        if full != self.full {
            // the frame lets it slide
            self.full = full;
            self.dirty = true;
            if let Some(h) = over.filter(|h| !self.front.contains(&(h.0 as isize))) {
                self.front = [h.0 as isize, self.front[0]];
            }
        }
    }

    // Games hold the mouse while somebody plays, and let it go in their menus.
    // Then the bar comes up on the screen the mouse is on
    pub fn mouse_free(&mut self, sh: &Shared, at: Option<POINT>) {
        let m = self.mon;
        let here = at.is_some_and(|p| p.x >= m.left && p.x < m.right && p.y >= m.top && p.y < m.bottom);
        let free = self.full && here && (sh.cfg.free == 2 || sh.cfg.free == 1 && !self.video);
        if free == self.free {
            self.free_from = None;
            return;
        }
        // some games blink with the mouse
        let since = *self.free_from.get_or_insert_with(Instant::now);
        if since.elapsed().as_millis() > 120 || !self.full {
            self.free = free;
            self.free_from = None;
            self.dirty = true;
        }
    }
    pub fn is_full(&self) -> bool {
        self.full
    }

    // the window that fills this screen and is not behind another one
    fn on_top(&self, sh: &Shared, front: HWND) -> Option<HWND> {
        if self.fills(front) {
            return Some(front);
        }
        let mut left: HashSet<isize> = sh.wins.iter().map(|w| w.hwnd).collect();
        unsafe {
            let mut next = GetTopWindow(None);
            for _ in 0..3000 {
                let Ok(h) = next else { break };
                if left.is_empty() {
                    break;
                }
                next = GetWindow(h, GW_HWNDNEXT);
                if !left.remove(&(h.0 as isize)) || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || apps::cloaked(h) {
                    continue;
                }
                let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
                if i.rcMonitor != self.mon {
                    continue;
                }
                if self.fills(h) {
                    return Some(h);
                }
                // a small video that always stays in front says nothing about the rest
                if h == front || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
                    break;
                }
            }
        }
        None
    }

    fn fills(&self, front: HWND) -> bool {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(front, &mut r);
            let c = apps::class(front);
            // overlays of games and screen tools cover the screen too, but nobody works in them
            let ex = WINDOW_EX_STYLE(GetWindowLongW(front, GWL_EXSTYLE) as u32);
            let real = IsWindowVisible(front).as_bool() && !apps::cloaked(front) && !ex.contains(WS_EX_TRANSPARENT) && !ex.contains(WS_EX_NOACTIVATE) && !ex.contains(WS_EX_TOOLWINDOW);
            // A maximized window that fills the whole screen with F11 still counts as maximized.
            // With our space kept free a normal one can't reach that far down, else its title bar tells
            let max = IsZoomed(front).as_bool() && self.docked == 0 && GetWindowLongW(front, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            real && r.left <= self.mon.left && r.top <= self.mon.top && r.right >= self.mon.right && r.bottom >= self.mon.bottom && !max && !matches!(c.as_str(), "WorkerW" | "Progman" | "EdgelumeBar" | "EdgelumePart" | "XamlExplorerHostIslandWindow" | "MultitaskingViewFrame" | "Windows.UI.Core.CoreWindow") && !(crate::testing() && c == "TkTopLevel")
        }
    }

    fn lens_ready(&mut self, sh: &Shared) {
        let to = &sh.to;
        if !to.glass {
            return;
        }
        let blur = to.blur * sh.cfg.blur * self.dpi;
        // room for a larger bar comes in big steps, making the picture anew takes a while
        let most = ((bar_h(to) + to.v(K::BarAway) - 66.0) / 28.0).ceil().max(0.0) * 28.0 + 66.0;
        let key = format!("{}|{blur}|{most}", to.id);
        if key == self.lens_key {
            return;
        }
        self.lens_key = key;
        let (mw, mh) = ((self.mon.right - self.mon.left) as f32, (self.mon.bottom - self.mon.top) as f32);
        // whole pixels: the glass repeats the last row, half a row there becomes a line
        let tall = (most * self.dpi * BIGGEST + 90.0).ceil().min(mh);
        let part = R::new(0.0, mh - tall, mw, tall);
        let m = self.mon;
        let paper = self.paper.get_or_insert_with(|| for_monitor((m.left + m.right) / 2, (m.top + m.bottom) / 2));
        self.bare = None;
        self.lens = paper.strip(&sh.g, mw, mh, part, blur, to.sat, most * self.dpi).and_then(|s| Lens::new(&sh.g, s, (0.0, self.surf.h as f32 - tall)));
    }

    pub fn wants(&self) -> bool {
        self.dirty || self.more || self.first
    }

    // the seconds went on. If the clock is all that changes, only its place gets painted
    pub fn second(&mut self) {
        // nobody sees it, it gets painted when it comes back
        if self.hide.x > 0.995 && self.calm {
            return;
        }
        match self.tiles.iter().find(|t| t.key == "clock").map(|t| t.r) {
            Some(r) if self.calm => {
                self.zone = Some(join(self.zone.filter(|_| self.more || self.ui.later), self.around(r)));
                self.more = true;
            }
            None if self.calm => {}
            _ => self.dirty = true,
        }
    }
    // a tile that moves all the time wants its next picture
    pub fn again(&mut self) {
        if self.calm && self.zone.is_some() { self.more = true } else { self.dirty = true }
    }
    fn around(&self, r: R) -> RECT {
        let (r, w, h) = (r.grow(10.0).scale_at(self.ui.scale, 0.0, 0.0), self.surf.w as i32, self.surf.h as i32);
        RECT { left: (r.x as i32).clamp(0, w), top: (r.y as i32).clamp(0, h), right: (r.r() as i32 + 1).clamp(0, w), bottom: (r.b() as i32 + 1).clamp(0, h) }
    }

    pub fn frame(&mut self, sh: &mut Shared) -> Vec<Act> {
        #[cfg(debug_assertions)]
        if std::env::var_os("EDGELUME_LOG").is_some_and(|v| v == "all" || self.fill.v.abs() > 0.01) {
            let now = Instant::now();
            let gap = (now - self.last).as_secs_f32() * 1000.0;
            let v = self.paint(sh);
            let took = now.elapsed().as_secs_f32() * 1000.0;
            self.surf.finish();
            log(format!("{gap:.2} {took:.2} {:.4} {:.2} {}\n", self.fill.x, now.elapsed().as_secs_f32() * 1000.0, self.drawn.map_or(0, |r| (r.right - r.left) * (r.bottom - r.top))));
            return v;
        }
        self.paint(sh)
    }

    fn paint(&mut self, sh: &mut Shared) -> Vec<Act> {
        let now = Instant::now();
        // whole steps of the screen. After a rest the first one is small, or the start looks like a jump
        let gone = (now - self.last).as_secs_f32();
        // The second one of a movement can come late, after a slow one. It must not jump either
        let dt = if gone > 0.05 || std::mem::take(&mut self.fresh) { 1.0 / self.hz } else { ((gone * self.hz).round().max(1.0) / self.hz).min(0.033) };
        self.last = now;
        // The picture we paint on is the one before the last, so what changed in between is missing there too
        // Windows takes no empty parts: that is a tile below the edge of the screen
        let part = if self.more && !self.dirty && !self.first { self.zone.filter(|z| z.right > z.left && z.bottom > z.top) } else { None };
        let only = part.and_then(|p| self.drawn.map(|d| join(Some(d), p)));
        self.drawn = part;
        (self.dirty, self.more, self.zone) = (false, false, None);
        let all = sh.th;
        let th = all.on(Area::Bar);
        sh.ink = (th.text, th.track);
        let (high, pad, gap, float, wide_app) = (th.v(K::BarH), th.v(K::BarPad), th.v(K::BarGap), th.v(K::BarAway), th.v(K::IconWide));
        let bar_h = bar_h(&th);

        // size: shrink a little when there is not enough room
        let widths: Vec<f32> = sh.order.iter().map(|i| if i.starts_with("app:") { wide_app } else { tile_w(&th, i, &sh.live, &sh.cfg) }).collect();
        let total: f32 = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32 + pad * 2.0;
        let total = (total / 2.0).ceil() * 2.0;
        let mw = (self.mon.right - self.mon.left) as f32;
        let room = mw / ((total + 24.0) * self.dpi * sh.cfg.size);
        // a widget that gets a bit smaller must not make it float again
        self.tight = room < if self.tight { 1.06 } else { 1.0 };
        let fit = room.clamp(0.55, 1.0) * 100.0;
        if self.first {
            self.fit = Spring::at(fit);
        }
        let mut busy = self.fit.step(fit, SOFT, dt) | self.size.step(sh.cfg.size * 100.0, SOFT, dt);
        let base = self.dpi * self.size.x / 100.0;
        self.ui.scale = base * self.fit.x / 100.0;
        self.ui.begin(dt);
        self.lens_ready(sh);
        let k = self.ui.scale;
        let (sw, sh_) = (self.surf.w as f32 / k, self.surf.h as f32 / k);
        let mouse = self.ui.mouse_at();

        // hide for fullscreen apps, or slide away with auto-hide
        let near = self.ui.inside || self.busy_pop() || self.drag.is_some();
        let away = self.full && !self.free && !self.busy_pop() || (sh.cfg.autohide && self.covered && !near);
        busy |= self.hide.step(away as u32 as f32, if away { SNAP } else { SLIDE }, dt);
        busy |= self.cover.step(self.covered as u32 as f32, SNAP, dt);
        let wide = self.wide(sh) as u32 as f32;
        if self.first {
            self.fill = Spring::at(wide);
        }
        busy |= self.fill.step(wide, SLIDE, dt);
        let fill = self.fill.x;
        let m = float * (1.0 - fill);
        let side = [-1.0, 0.0, 1.0][sh.cfg.side.min(2) as usize];
        if self.first {
            self.side = Spring::at(side);
        }
        busy |= self.side.step(side, SLIDE, dt);
        // the middle of all tiles
        let half = sw / 2.0;
        let edge = lerp(float + 2.0, 2.0, fill);
        let mid = half + self.side.x * (half - total / 2.0 - edge).max(0.0);
        let still = half + self.side.x * (half - total / 2.0 - float - 2.0).max(0.0);
        self.rest = R::new(still - total / 2.0, sh_ - float - bar_h, total, bar_h);
        let slide = self.hide.x * (bar_h + m + 14.0);
        let by = sh_ - m - bar_h + slide;

        // tiles follow the wanted order
        let mut order = sh.order.clone();
        self.tiles.retain(|t| order.contains(&t.key) || t.born.x > 0.02);
        for key in &order {
            if !self.tiles.iter().any(|t| &t.key == key) {
                self.tiles.push(Tile { key: key.clone(), id: id(key), x: Spring::at(f32::NAN), w: Spring::at(0.0), born: Spring::at(0.0), hop: Spring::at(0.0), r: R::default(), was: [0.0; 3], news: 0, hits: vec![] });
            }
        }
        if let Some(d) = &mut self.drag {
            if let Some(i) = order.iter().position(|o| *o == d.key) {
                let w = widths[i];
                let item = order.remove(i);
                let mut ws = widths.clone();
                ws.remove(i);
                let left = mouse.0 - d.grab - mid + total / 2.0;
                let (mut x, mut best, mut at) = (pad, f32::MAX, 0);
                for j in 0..=order.len() {
                    if (x - left).abs() < best {
                        best = (x - left).abs();
                        at = j;
                    }
                    if j < order.len() {
                        x += ws[j] + gap;
                    }
                }
                order.insert(at, item);
                let _ = w;
                if order != sh.order {
                    sh.order = order.clone();
                }
                let app = d.key.starts_with("app:");
                d.out = mouse.1 < by - 90.0 && !(app && !sh.wins_of(&d.key[4..]).is_empty());
            }
        }
        let widths: HashMap<&String, f32> = order.iter().map(|i| (i, if i.starts_with("app:") { wide_app } else { tile_w(&th, i, &sh.live, &sh.cfg) })).collect();
        let mut x = -total / 2.0 + pad;
        let mut seen = vec![];
        for key in &order {
            let w = widths[key];
            let i = self.tiles.iter().position(|t| &t.key == key).unwrap();
            let first = self.first;
            let t = &mut self.tiles[i];
            if t.x.x.is_nan() {
                t.x = Spring::at(if first { x * 0.86 } else { x });
                if first {
                    t.w = Spring::at(w);
                }
            }
            busy |= t.x.step(x, SLIDE, dt) | t.w.step(w, SLIDE, dt) | t.born.step(1.0, SLIDE, dt) | t.hop.step(0.0, BOUNCE, dt);
            x += w + gap;
            seen.push(i);
        }
        for i in 0..self.tiles.len() {
            if !seen.contains(&i) {
                let t = &mut self.tiles[i];
                busy |= t.born.step(0.0, SNAP, dt) | t.w.step(0.0, SLIDE, dt);
            }
        }
        let (lt, rt) = (-total / 2.0, total / 2.0);
        if self.first {
            self.l = Spring::at(lt * 0.86);
            self.r = Spring::at(rt * 0.86);
        }
        busy |= self.l.step(lt, SLIDE, dt) | self.r.step(rt, SLIDE, dt);

        // the bar itself changes its shape or place
        let moving = busy;

        // magnify: the point under the cursor stays put, neighbours are pushed aside
        let zoom = sh.cfg.zoom.max(1.0);
        let in_bar = self.ui.inside && mouse.1 > by - high * (zoom - 1.0) - 6.0 && self.drag.is_none();
        let on = in_bar && !self.busy_pop() && self.hold.as_ref().is_none_or(|h| h.1.elapsed().as_secs_f32() < 0.4);
        busy |= self.wave.step(on as u32 as f32, if on { SNAP } else { Feel(3.8, 1.0) }, dt);
        if on {
            self.wave_x = mouse.0 - mid - self.push;
        }
        let c = self.wave_x;
        seen.sort_by(|a, b| self.tiles[*a].x.x.total_cmp(&self.tiles[*b].x.x));
        let dragged = self.drag.as_ref().map(|d| d.key.clone());
        let grow: Vec<f32> = seen
            .iter()
            .map(|i| {
                let t = &self.tiles[*i];
                if !t.key.starts_with("app:") || self.wave.x < 0.002 || Some(&t.key) == dragged.as_ref() {
                    return 1.0;
                }
                let d = ((t.x.x + t.w.x / 2.0 - c) / (wide_app * 2.7)).abs();
                1.0 + (zoom - 1.0) * self.wave.x * if d < 1.0 { (d * std::f32::consts::FRAC_PI_2).cos().powi(2) } else { 0.0 }
            })
            .collect();
        let mut pos = vec![0.0; seen.len()];
        let split = seen.iter().position(|i| self.tiles[*i].x.x + self.tiles[*i].w.x > c).unwrap_or(seen.len());
        let (mut al, mut ar) = (0.0, 0.0);
        if split < seen.len() {
            let t = &self.tiles[seen[split]];
            let ex = t.w.x * (grow[split] - 1.0);
            let f = ((c - t.x.x) / t.w.x.max(1.0)).clamp(0.0, 1.0);
            pos[split] = t.x.x - f * ex;
            al = f * ex;
            ar = (1.0 - f) * ex;
        }
        for j in split + 1..seen.len() {
            let t = &self.tiles[seen[j]];
            pos[j] = t.x.x + ar;
            ar += t.w.x * (grow[j] - 1.0);
        }
        for j in (0..split).rev() {
            let t = &self.tiles[seen[j]];
            al += t.w.x * (grow[j] - 1.0);
            pos[j] = t.x.x - al;
        }

        // at the edge of the screen there is only one way to grow
        self.push = (edge - (mid + self.l.x - al)).max(0.0) - (mid + self.r.x + ar - sw + edge).max(0.0);
        if self.side.x.abs() < 0.01 {
            self.push = 0.0;
        }
        let mid = mid + self.push;

        // glass body
        self.surf.begin_in(only);
        let snap = |v: f32| (v * k).round() / k;
        let (mut x0, mut x1) = (lerp(mid + self.l.x - al, -OUT, fill), lerp(mid + self.r.x + ar, sw + OUT, fill));
        if self.wave.x < 0.002 && self.l.v.abs() + self.fill.v.abs() + self.side.v.abs() < 4.0 {
            (x0, x1) = (snap(x0), snap(x1));
        }
        // the lower edge leaves the screen when the bar fills it
        let body = R::new(x0, by, x1 - x0, bar_h + 3.0 * fill.clamp(0.0, 1.0));
        // only what is on this screen counts, a game on the next one is not behind the bar
        let (on0, on1) = (x0.max(0.0), x1.min(sw));
        (self.body, self.slide) = (R::new(on0, by, on1 - on0, body.h), slide);
        let rad = th.rad(K::BarR).times((1.0 - fill).clamp(0.0, 1.0));
        let px = body.scale_at(k, 0.0, 0.0);
        let shade = th.shadow * (1.0 - self.hide.x);
        let glassy = if sh.to.glass && sh.from.glass { 1.0 } else if sh.to.glass { sh.mix.x } else { 1.0 - sh.mix.x };
        let seen_through = if th.glass { (1.0 - self.cover.x) * glassy } else { 0.0 };
        let key: BackKey = (body, k, [shade, seen_through], th);
        let known = self.bare.as_ref().is_some_and(|b| b.0 == key);
        let pic = self.bare.as_ref().filter(|_| known).and_then(|b| b.1.clone());
        if let Some((b, at)) = &pic {
            self.ui.pen.paste(b, *at);
        } else {
            self.ui.pen.shadow(body, rad, 24.0, 7.0, shade);
            if let Some(l) = self.lens.as_ref().filter(|_| th.glass) {
                // Keep the curved rim below the screen in full width.
                let mut glass = px;
                if th.bend > 0.0 && fill >= 0.999 && px.b() >= self.surf.h as f32 {
                    glass.h += OUT;
                }
                l.draw(&self.ui.pen, glass, rad.times(k), th.bend, seen_through);
            }
        }
        let live = th.glass && sh.to.glass && self.cover.x > 0.01 && self.hide.x < 0.9;
        // clear glass shows the windows below as they are
        self.blur.0.thick = thick(sh.to.blur * sh.cfg.blur);
        self.blur.0.place(px.shift(self.mon.left as f32, self.top as f32), rad.times(k), live);
        if pic.is_none() {
            plate(&self.ui.pen, &th, body, rad, false);
            if only.is_none() {
                // the shadow reaches 31 further, and its line is a bit thick
                let r = px.grow(35.0 * k);
                let (w, h) = (self.surf.w as i32, self.surf.h as i32);
                let at = RECT { left: (r.x as i32).clamp(0, w), top: (r.y as i32).clamp(0, h), right: (r.r() as i32 + 1).clamp(0, w), bottom: (r.b() as i32 + 1).clamp(0, h) };
                let room = at.right > at.left && at.bottom > at.top;
                self.bare = Some((key, if known && room { self.ui.pen.copy(at).map(|b| (b, at)) } else { None }));
            }
        }
        self.ui.hit(id("bar"), body);

        // tiles
        let mut acts = vec![];
        // the line at the top takes some of the room, so the middle is a bit lower. A floating bar has it all around
        let line = if fill > 0.0 { ((th.edge_w * k).ceil() / 2.0).floor() / k * fill } else { 0.0 };
        let base_b = by + bar_h - pad + line;
        let fg = std::mem::take(&mut sh.lang);
        let mut cw = std::mem::take(&mut sh.cw);
        let mut list: Vec<(usize, R, f32)> = vec![];
        for (j, i) in seen.iter().enumerate() {
            let t = &self.tiles[*i];
            let s = grow[j];
            let mut r = R::new(mid + pos[j], base_b - high * s, t.w.x * s, high * s);
            if s < 1.001 && t.x.v.abs() + t.w.v.abs() < 4.0 {
                let end = snap(r.r());
                r.x = snap(r.x);
                r.w = end - r.x;
            }
            list.push((*i, r, s));
        }
        for i in 0..self.tiles.len() {
            if !seen.contains(&i) {
                let t = &self.tiles[i];
                list.push((i, R::new(mid + t.x.x, base_b - high, t.w.x, high), 1.0));
            }
        }
        // the lifted tile goes on top
        if let Some(d) = &dragged {
            if let Some(n) = list.iter().position(|l| self.tiles[l.0].key == *d) {
                let e = list.remove(n);
                list.push(e);
            }
        }
        let holding = self.hold.as_ref().map(|h| (h.0.clone(), h.1.elapsed().as_secs_f32()));
        let stir = self.ui.busy;
        let (mut tile_busy, mut tile_later) = (false, false);
        let mut zone: Option<RECT> = None;
        for (i, r, s) in list {
            (self.ui.busy, self.ui.later) = (false, false);
            let (key, tid, born, hop) = {
                let t = &self.tiles[i];
                (t.key.clone(), t.id, t.born.x, t.hop.x)
            };
            let lifted = Some(&key) == dragged.as_ref();
            let up = self.ui.go(sub(tid, 700), lifted as u32 as f32, POP);
            let mut r = r;
            if up > 0.001 {
                if let Some(d) = &self.drag {
                    if lifted {
                        let free = mouse.0 - d.grab;
                        r = r.shift((free - r.x) * up.min(1.0), 0.0);
                        let dy = (mouse.1 - (base_b - high / 2.0)).clamp(-ROOM, 20.0);
                        r.y += if d.out { dy } else { dy * 0.35 } * up.min(1.0);
                    }
                }
            }
            r.y += hop;
            self.tiles[i].r = r;
            // only the clock moves: the others are still in the picture
            if only.is_some_and(|o| apart(o, self.around(r))) {
                let hits = std::mem::take(&mut self.tiles[i].hits);
                self.ui.again(&hits);
                self.tiles[i].hits = hits;
                continue;
            }
            let start = self.ui.count();
            let app = key.starts_with("app:");
            let out = self.drag.as_ref().is_some_and(|d| lifted && d.out);
            let fade = self.ui.go(sub(tid, 701), if out { 0.45 } else { 1.0 }, SNAP);
            let hold = match &holding {
                Some((h, t)) if *h == key => ((t - 0.35) / (sh.cfg.hold - 0.35).max(0.1)).clamp(0.0, 1.0),
                _ => 0.0,
            };
            let press = self.ui.press(tid);
            let q = born.clamp(0.0, 1.2) * (1.0 + 0.07 * up) * (1.0 - 0.035 * hold) * (1.0 - if app { 0.05 * press } else { 0.012 * press });
            self.ui.pen.alpha = born.clamp(0.0, 1.0).powi(2) * fade;
            self.ui.pen.push(q.max(0.01), r.cx(), r.b() - r.h / 2.0, 0.0, 0.0);
            let tr = th.rad(K::TileR).times(s);
            if up > 0.01 {
                self.ui.pen.shadow(r, tr, 18.0, 8.0, 0.8 * up.min(1.0));
                self.ui.pen.fill(r, tr, C(th.pop.0, th.pop.1, th.pop.2, 0.85 * up.min(1.0)));
            }
            // a grown tile stands in front of the frame, which must not show through
            let high = ((s - 1.0) * 8.0).clamp(0.0, 1.0) * (1.0 - up.clamp(0.0, 1.0));
            if high > 0.01 && !th.bevel {
                self.ui.pen.shadow(r, tr, 12.0, 4.0, 0.5 * high);
                self.ui.pen.fill(r, tr, C(th.pop.0, th.pop.1, th.pop.2, high));
                self.ui.pen.stroke2(r, tr, 1.0, th.edge.0.a(0.5 * high), th.edge.0.a(0.12 * high));
            }
            self.ui.hit(tid, r);
            let hv = self.ui.hover(tid);
            let own = if app { th } else { th.worn(&key) };
            tile_box(&self.ui.pen, &own, r, tr, hv.max(up.min(1.0) * 0.8) * if app { 0.7 } else { 0.55 });
            if app {
                self.app_tile(sh, &th, &key[4..], tid, r, s, by + bar_h);
            } else {
                // another face fades in
                let face = sub(tid, 40_000 + id(own.face(&key)) % 10_000);
                let v = self.ui.go_from(face, if born < 0.99 { 1.0 } else { 0.0 }, 1.0, SOFT);
                let mut cx = Ctx { th: &own, l: &sh.live, cfg: &sh.cfg, cw: &mut cw, lang: &fg, acts: vec![] };
                self.ui.pen.alpha *= v.clamp(0.0, 1.0);
                draw_in(&mut self.ui, &mut cx, &key, tid, r);
                acts.extend(cx.acts.into_iter().map(|a| (a, key.clone())));
            }
            if hold > 0.0 {
                rim(&self.ui.pen, r.grow(0.5), tr.most(), hold, th.accent);
            }
            self.ui.pen.pop();
            self.ui.pen.alpha = 1.0;
            self.tiles[i].hits = self.ui.hits_from(start);
            if self.ui.busy || self.ui.later {
                zone = Some(join(zone, self.around(r)));
                tile_later |= self.ui.later;
                tile_busy |= self.ui.busy;
            }
        }
        // from here on only what moves outside of the tiles counts
        (self.ui.busy, self.ui.later) = (stir, false);
        sh.lang = fg;
        sh.cw = cw;

        // hold to move
        if let Some((key, from, at)) = self.hold.clone() {
            busy = true;
            if (mouse.0 - at.0).hypot(mouse.1 - at.1) > 9.0 {
                self.hold = None;
            } else if from.elapsed().as_secs_f32() >= sh.cfg.hold {
                self.hold = None;
                self.close_pop();
                self.ui.active = 0;
                if let Some(t) = self.tiles.iter().find(|t| t.key == key) {
                    self.drag = Some(Drag { grab: mouse.0 - t.r.x, key, out: false });
                }
            }
        }
        if self.ui.clicked(id("bar")) {
            self.close_pop();
        }

        let q = all.on(Area::Pop);
        sh.ink = (q.text, q.track);
        let mut out = self.pops(sh, &q, sw, by);
        match sh.page.take() {
            Some(w) => crate::web::put(&self.surf, self.input, w),
            None => crate::web::hide(&self.surf, self.input),
        }
        out.extend(acts);
        // nobody is touching the bar: 45-60 frames a second are enough for the clock and rings
        let calm = !self.ui.inside && self.pop.is_none() && self.old.is_none() && self.drag.is_none() && self.hide.v.abs() < 0.01 && sh.mix.x >= 1.0;
        let every = if calm && !moving { self.slow } else { 1 };
        self.fresh = moving && self.lazy;
        self.lazy = every > 1;
        match part.filter(|_| only.is_some()) {
            Some(p) => self.surf.end_in(every, p),
            None => self.surf.end(every),
        }
        self.thumbs.end(&self.surf);
        self.ui.end(only.is_none());
        #[cfg(debug_assertions)]
        crate::hits(self.tiles.iter().map(|t| (t.key.as_str(), t.r)), self.ui.all());
        // only something inside the open panel moves: the bar and its shadow stay as they are
        let rest = !busy && !stir && !self.pop_moves && self.old.is_none() && self.drag.is_none() && self.hide.v.abs() < 0.01 && sh.mix.x >= 1.0 && self.wave.x < 0.002;
        let panel = self.pop.as_ref().filter(|p| rest && p.wants_mouse()).map(|p| p.rect().scale_at(self.ui.scale, 0.0, 0.0).grow(2.0));
        #[cfg(debug_assertions)]
        let panel = panel.filter(|_| std::env::var_os("EDGELUME_WHOLE").is_none());
        let inner = self.ui.busy;
        busy |= inner;
        self.first = false;
        self.regions(sh, away);
        self.calm = calm && !busy && !self.ui.later && self.wave.x < 0.002;
        self.ui.later |= tile_later;
        self.zone = zone;
        // something new began to move somewhere else: paint all of it
        let past = |z: RECT| part.is_some_and(|p| z.left < p.left || z.right > p.right || z.top < p.top || z.bottom > p.bottom);
        if self.calm && !zone.is_some_and(past) {
            self.more = tile_busy;
        } else if let Some(r) = panel.filter(|_| inner) {
            let (w, h) = (self.surf.w as i32, self.surf.h as i32);
            let z = join(zone, RECT { left: (r.x as i32).clamp(0, w), top: (r.y as i32).clamp(0, h), right: (r.r() as i32 + 1).clamp(0, w), bottom: (r.b() as i32 + 1).clamp(0, h) });
            self.zone = Some(z);
            if past(z) { self.dirty = true } else { self.more = true }
        } else {
            self.dirty |= busy || tile_busy;
        }
        self.run(sh, out)
    }

    fn app_tile(&mut self, sh: &mut Shared, th: &Theme, key: &str, tid: u64, r: R, s: f32, floor: f32) {
        let n = th.v(K::IconSize) * s;
        let m = self.ui.pen.at();
        let now = [r.x * m.M11 + m.M31, r.y * m.M22 + m.M32, n * m.M11];
        let t = self.tiles.iter_mut().find(|t| t.id == tid);
        let was = t.map(|t| std::mem::replace(&mut t.was, now)).unwrap_or(now);
        let calm = now.iter().zip(was).all(|(a, b)| (a - b).abs() < 0.04);
        let still = self.ui.go(sub(tid, 3), calm as u32 as f32, SNAP).clamp(0.0, 1.0);
        sh.app_icon(&self.ui.pen, key, R::mid(r.cx(), r.cy(), n, n), 1.0, still);
        let wins = sh.wins_of(key);
        let run = self.ui.go(sub(tid, 1), !wins.is_empty() as u32 as f32, SNAP);
        let act = self.ui.go(sub(tid, 2), wins.iter().any(|w| w.hwnd == sh.active) as u32 as f32, SNAP);
        if run > 0.01 {
            let c = sh.flash.contains(key).then_some(C::hex(0xff9f43));
            mark(&self.ui.pen, th, r, floor, wins.len(), run, act, c);
        }
        let news = sh.badges.now.get(key).copied();
        let on = self.ui.go(sub(tid, 4), news.is_some() as u32 as f32, SNAP);
        if on > 0.01 {
            let t = self.tiles.iter_mut().find(|t| t.id == tid);
            let n0 = t.map_or(0, |t| {
                t.news = news.unwrap_or(t.news);
                t.news
            });
            badge(&self.ui.pen, (r.cx() + n / 2.0, r.cy() - n / 2.0), r.r(), n0, on, s * th.v(K::BadgeSize), sh.cfg.custom.badge());
        }
        if self.ui.clicked(tid) && sh.tap(key) {
            sh.flash.remove(key);
            let front = wins.iter().any(|w| w.hwnd == sh.active);
            match wins.len() {
                0 => {
                    apps::run(&sh.path_of(key));
                    if let Some(t) = self.tiles.iter_mut().find(|t| t.id == tid) {
                        t.hop.v = -260.0;
                    }
                }
                1 if apps::leaves(wins[0].hwnd, front) => apps::minimize(wins[0].hwnd),
                1 => apps::activate(wins[0].hwnd),
                n => {
                    // several windows: go to the next one
                    let i = wins.iter().position(|w| w.hwnd == sh.active).map(|i| (i + 1) % n).unwrap_or(0);
                    apps::activate(wins[i].hwnd);
                }
            }
        }
        if self.ui.mclick == tid {
            apps::run(&sh.path_of(key));
        }
    }

    fn regions(&mut self, sh: &Shared, away: bool) {
        let k = self.ui.scale;
        let mut v: Vec<[i32; 4]> = vec![];
        let mut add = |r: R| v.push([(r.x * k) as i32, (r.y * k) as i32, (r.r() * k).ceil() as i32, (r.b() * k).ceil() as i32]);
        if away {
            // the edge brings it back
            if !self.full {
                add(R::new(self.body.x, self.surf.h as f32 / k - 2.0, self.body.w, 2.0));
            }
        } else if self.drag.is_some() {
            add(R::new(0.0, 0.0, self.surf.w as f32 / k, self.surf.h as f32 / k));
        } else {
            let b = self.body;
            // on its way up it is still below the screen, so the edge has to keep the mouse
            let low = self.surf.h as f32 / k;
            let top = b.y.min(low - 2.0);
            add(R::new(b.x, top, b.w, low - top));
            if self.wave.x > 0.02 {
                let a: Vec<R> = self.tiles.iter().filter(|t| t.r.y < b.y).map(|t| t.r).collect();
                let gap = sh.th.v(K::BarGap);
                for r in a {
                    add(R::new(r.x - gap, r.y, r.w + gap * 2.0, b.y - r.y));
                }
            }
            if let Some(p) = &self.pop {
                if p.wants_mouse() || p.is_preview() {
                    let r = p.rect();
                    add(R::new(r.x, r.y, r.w, b.y - r.y));
                }
            }
        }
        if crate::unseen() {
            return;
        }
        if v != self.rgn {
            unsafe {
                let g = CreateRectRgn(0, 0, 0, 0);
                for r in &v {
                    let o = CreateRectRgn(r[0], r[1], r[2], r[3]);
                    CombineRgn(Some(g), Some(g), Some(o), RGN_OR);
                    let _ = DeleteObject(o.into());
                }
                SetWindowRgn(self.input, Some(g), false);
            }
            self.rgn = v;
        }
        let gone = self.full && !self.free && self.hide.x > 0.995;
        if gone == self.shown {
            self.shown = !gone;
            unsafe {
                for h in [self.hwnd, self.input] {
                    let _ = ShowWindow(h, if gone { SW_HIDE } else { SW_SHOWNOACTIVATE });
                }
            }
            if !gone {
                self.raise();
            }
        }
        let _ = sh;
    }

    pub fn blur_pop(&mut self, r: R, rad: Rad, show: bool) {
        let k = self.ui.scale;
        self.blur.1.place(r.scale_at(k, 0.0, 0.0).shift(self.mon.left as f32, self.top as f32), rad.times(k), show);
    }

    pub fn press(&mut self) {
        let p = self.ui.mouse_at();
        self.ui.pressed();
        if self.pop.as_ref().is_some_and(|q| q.wants_mouse() && q.rect().has(p)) {
            return;
        }
        if let Some(t) = self.tile_at(p) {
            let key = t.key.clone();
            self.hold = Some((key.clone(), Instant::now(), p));
            self.hushed = Some(key);
            if self.pop.as_ref().is_some_and(|p| p.is_hint()) {
                self.close_pop();
            }
        }
        unsafe { SetCapture(self.input) };
    }

    pub fn release(&mut self, sh: &mut Shared) {
        unsafe {
            let _ = ReleaseCapture();
        }
        self.hold = None;
        if let Some(d) = self.drag.take() {
            if d.out {
                sh.order.retain(|k| *k != d.key);
                if let Some(k) = d.key.strip_prefix("app:") {
                    sh.cfg.pins.retain(|p| p.key != k);
                }
            }
            sh.save();
            want(&sh.cfg);
            self.ui.active = 0;
            return;
        }
        self.ui.released();
    }
}

// browsers and players: there the mouse shows up with every little move
fn video(sh: &Shared, h: HWND) -> bool {
    let c = apps::class(h);
    let key = sh.wins.iter().find(|w| w.hwnd == h.0 as isize).map(|w| w.key.to_lowercase()).unwrap_or_default();
    c.starts_with("Chrome_WidgetWin") || matches!(c.as_str(), "MozillaWindowClass" | "ApplicationFrameWindow" | "WMPlayerApp") || ["vlc", "mpv", "mpc-", "potplayer", "kodi"].iter().any(|n| key.contains(n))
}

fn refresh_rate(m: RECT) -> u32 {
    unsafe {
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let _ = GetMonitorInfoW(MonitorFromRect(&m, MONITOR_DEFAULTTONEAREST), &mut i as *mut _ as _);
        let mut d = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        let _ = EnumDisplaySettingsW(PCWSTR(i.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut d);
        d.dmDisplayFrequency.max(60)
    }
}

// light running around the edge of a tile
fn rim(p: &Pen, r: R, rad: f32, f: f32, c: C) {
    let rad = rad.min(r.h / 2.0).max(0.01);
    let (sw, sh) = (r.w - 2.0 * rad, r.h - 2.0 * rad);
    let arc = rad * std::f32::consts::FRAC_PI_2;
    let all = 2.0 * (sw + sh) + 4.0 * arc;
    let at = |d: f32| -> (f32, f32) {
        let mut d = d;
        // start in the middle of the top edge
        let segs = [sw / 2.0, arc, sh, arc, sw, arc, sh, arc, sw / 2.0];
        for (i, s) in segs.iter().enumerate() {
            if d <= *s || i == 8 {
                let t = d / s.max(0.001);
                let turn = |cx: f32, cy: f32, a0: f32| {
                    let a = a0 + t * std::f32::consts::FRAC_PI_2;
                    (cx + rad * a.cos(), cy + rad * a.sin())
                };
                let h = std::f32::consts::FRAC_PI_2;
                return match i {
                    0 => (r.cx() + d, r.y),
                    1 => turn(r.r() - rad, r.y + rad, -h),
                    2 => (r.r(), r.y + rad + d),
                    3 => turn(r.r() - rad, r.b() - rad, 0.0),
                    4 => (r.r() - rad - d, r.b()),
                    5 => turn(r.x + rad, r.b() - rad, h),
                    6 => (r.x, r.b() - rad - d),
                    7 => turn(r.x + rad, r.y + rad, 2.0 * h),
                    _ => (r.x + rad + d, r.y),
                };
            }
            d -= s;
        }
        (r.cx(), r.y)
    };
    let end = all * f;
    let n = (end / 2.5).ceil().max(1.0) as usize;
    let mut a = at(0.0);
    for i in 1..=n {
        let b = at(end * i as f32 / n as f32);
        p.line(a.0, a.1, b.0, b.1, 2.0, c);
        a = b;
    }
}

pub fn foreground_lang() -> String {
    unsafe {
        let t = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let k = GetKeyboardLayout(t).0 as usize as u32 & 0xffff;
        let mut n = [0u16; 85];
        let l = windows::Win32::Globalization::LCIDToLocaleName(k, Some(&mut n), 0);
        let s = String::from_utf16_lossy(&n[..(l.max(1) - 1) as usize]);
        let s = s.split('-').next().unwrap_or("").to_uppercase();
        if s == "UK" { "UA".into() } else { s }
    }
}

// Windows lets only the program with the newest input take the keyboard, so make some that does nothing
pub fn fresh_input() {
    let i = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32) };
}

pub fn tap(keys: &[VIRTUAL_KEY]) {
    if crate::dry(&format!("keys {keys:?}")) {
        return;
    }
    let k = |v: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: v, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, dwExtraInfo: crate::keys::OURS, ..Default::default() } },
    };
    let v: Vec<INPUT> = keys.iter().map(|v| k(*v, false)).chain(keys.iter().rev().map(|v| k(*v, true))).collect();
    unsafe { SendInput(&v, std::mem::size_of::<INPUT>() as i32) };
}

#[cfg(debug_assertions)]
fn log(t: String) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(crate::config::dir().join("frames.txt")) {
        let _ = f.write_all(t.as_bytes());
    }
}

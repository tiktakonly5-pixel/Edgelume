// The Customize page: every corner, size and colour, below a picture of it that stays in view
use super::*;
use crate::{art::Skin, custom, float, panel::pill, pops};

#[path = "dress.rs"]
mod dress_tab;

pub const TABS: &[&str] = &["Styles", "Bar", "Icons", "Panels", "Notifications", "Alt + Tab", "Window", "Buttons", "Colours", "Text", "Motion", "Widgets"];
// Widgets came last but stands near the front
const ORDER: [usize; 12] = [0, 11, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
pub const WIDGET_TAB: usize = 11;

// what the colour picker works on: a colour of the theme, or the tile of one widget
#[derive(Clone, Copy, PartialEq)]
pub enum Spot {
    Hue(Hue),
    Coat(usize),
}
impl Spot {
    fn n(self) -> u64 {
        match self {
            Spot::Hue(h) => h as u64,
            Spot::Coat(i) => 100 + i as u64,
        }
    }
    fn paint(self, c: &mut Custom, to: C) {
        match self {
            Spot::Hue(h) => c.paint(h, Some(to)),
            Spot::Coat(i) => c.tint(i, to),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    // one value for all four corners, or one for each
    Corners(K),
    One(K),
    Shapes,
    Place,
    Paint(Hue),
    Show(u32, &'static str, &'static str),
    All,
    Keep,
    Share,
    Roll,
    Clear,
}
use Item::*;

fn groups(tab: usize) -> Vec<(&'static str, Vec<Item>)> {
    match tab {
        0 => vec![("For everything at once", vec![All, One(K::Style)]), ("Your look", vec![Roll, Keep, Share, Clear])],
        1 => vec![
            ("Bar", vec![Corners(K::BarR), One(K::BarH), One(K::BarPad), One(K::BarGap), One(K::BarAway)]),
            ("Tiles", vec![Corners(K::TileR), One(K::TileFill), One(K::TileLine), One(K::TileGlow), One(K::Inner)]),
            ("Surface", vec![One(K::BarFill), One(K::BarEdge), One(K::BarLine), One(K::BarShade), One(K::BarBend)]),
        ],
        2 => vec![("Shape", vec![Shapes, One(K::IconR), One(K::IconBack), One(K::IconFit)]), ("Size", vec![One(K::IconSize), One(K::IconWide)]), ("Open apps", vec![One(K::DotKind), One(K::DotSize), One(K::BadgeSize)])],
        3 => vec![
            ("Start, menus and panels", vec![Corners(K::PopR), One(K::PopIn), One(K::PopTip), One(K::PopAway)]),
            ("Window previews", vec![Corners(K::PeekR), One(K::PeekPic), One(K::PeekSize)]),
            ("Surface", vec![One(K::PopFill), One(K::PopEdge), One(K::PopLine), One(K::PopShade)]),
        ],
        4 => vec![
            ("Card", vec![Corners(K::NoteR), One(K::NoteIn), One(K::NoteWide), One(K::NoteFill)]),
            ("Place and time", vec![Place, One(K::NoteAway), One(K::NoteStay), Show(1, "See it for real", "Puts a sample on your screen")]),
        ],
        5 => vec![
            ("List", vec![Corners(K::TabR), One(K::TabPad), One(K::TabFill)]),
            ("Cards", vec![One(K::TabCard), One(K::TabPic), One(K::TabSize), One(K::TabGap), One(K::TabFrame), Show(2, "See it for real", "Opens the list with your windows for a moment")]),
        ],
        6 => vec![("This window", vec![Corners(K::WinR), One(K::WinIn), One(K::WinNav), One(K::CapR), One(K::WinRow), One(K::WinSide), One(K::WinFill)])],
        7 => vec![("Close buttons", vec![One(K::ShutR), One(K::ShutSize), One(K::ShutLine)]), ("Controls", vec![One(K::BtnR), One(K::FlipR), One(K::SlideR), One(K::SlideH)])],
        8 => vec![("Colours", HUES.iter().map(|h| Paint(h.0)).collect())],
        9 => vec![("Text", vec![One(K::TextSize), One(K::TextBold)])],
        WIDGET_TAB => vec![],
        _ => vec![("Animations", vec![One(K::MoveSpeed), One(K::MoveSwing)])],
    }
}

fn four(k: K) -> [K; 4] {
    [0, 1, 2, 3].map(|i| ALL[k as usize + i])
}

fn owns(c: &Custom, i: Item) -> bool {
    match i {
        Corners(k) => four(k).iter().any(|k| c.has(*k)),
        One(k) => c.has(k),
        Shapes => c.has(K::IconShape),
        Place => c.has(K::NotePlace),
        Paint(h) => c.hue(h).is_some(),
        _ => false,
    }
}
fn forget(c: &mut Custom, i: Item) {
    match i {
        Corners(k) => four(k).iter().for_each(|k| c.forget(*k)),
        One(k) => c.forget(k),
        Shapes => c.forget(K::IconShape),
        Place => c.forget(K::NotePlace),
        Paint(h) => c.paint(h, None),
        _ => {}
    }
}

const SWATCHES: [u32; 24] = [
    0xffffff, 0xd4d6da, 0x8b8f96, 0x4a4d53, 0x232427, 0x000000, 0xff6b6b, 0xff9f43, 0xffd166, 0xb8e06b, 0x4ecb8d, 0x3fc7c0, 0x4da3ff, 0x6c7bff, 0xa06bff, 0xe667c8, 0xff8fab, 0xc9a27a, 0x5c1f1f, 0x4d3310, 0x1f4030, 0x14384a, 0x1c2a5e, 0x3a1d52,
];

pub struct Tune {
    pub tab: usize,
    // the widget whose faces are shown, a place in faces::FACES
    pub at: usize,
    // where the page begins
    top: f32,
    hue: Option<Spot>,
    hsv: (f32, f32, f32),
    pub hex: Field,
    undo: Vec<Kept>,
    // what was changed last, so that dragging a slider is one step
    step: (u64, Option<Instant>),
    fonts: Option<Vec<String>>,
    say: String,
}

impl Default for Tune {
    fn default() -> Tune {
        Tune { tab: 0, at: 0, top: 0.0, hue: None, hsv: (0.0, 0.0, 1.0), hex: Field::default(), undo: vec![], step: (0, None), fonts: None, say: String::new() }
    }
}

impl Set {
    fn kept(&self) -> Kept {
        let c = &self.sh.cfg;
        Kept { name: String::new(), theme: c.theme.clone(), icons: c.icons.clone(), custom: c.custom.clone() }
    }
    fn wear(&mut self, l: Kept) {
        let c = &mut self.sh.cfg;
        (c.theme, c.icons, c.custom) = (l.theme, l.icons, l.custom);
        self.change();
    }
    // every change goes through here, so it can be taken back
    fn custom(&mut self, what: u64, f: impl FnOnce(&mut Custom)) {
        self.remember(what);
        f(&mut self.sh.cfg.custom);
        self.change();
    }
    pub fn remember(&mut self, what: u64) {
        let same = self.tune.step.0 == what && self.tune.step.1.is_some_and(|t| t.elapsed().as_millis() < 900);
        self.tune.step = (what, Some(Instant::now()));
        if !same {
            let k = self.kept();
            self.tune.undo.push(k);
            if self.tune.undo.len() > 80 {
                self.tune.undo.remove(0);
            }
        }
    }
    pub fn take_back(&mut self) {
        if let Some(l) = self.tune.undo.pop() {
            self.tune.step = (0, None);
            self.wear(l);
            if matches!(self.tune.hue, Some(Spot::Coat(i)) if self.sh.to.tints[i] == 0) {
                self.tune.hue = None;
            }
            self.show_hue();
        }
    }
    pub fn typed_hex(&mut self) {
        if let (Some(h), Some(c)) = (self.tune.hue, custom::hex(&self.tune.hex.s)) {
            let old = self.tune.hsv;
            self.tune.hsv = to_hsv(c);
            if self.tune.hsv.1 < 0.01 {
                self.tune.hsv.0 = old.0;
            }
            self.custom(sub(id("hue"), h.n()), |x| h.paint(x, c));
        }
    }
    // the picker shows the colour that is used now
    fn show_hue(&mut self) {
        if let Some(h) = self.tune.hue {
            let c = self.spot_now(h);
            self.tune.hsv = to_hsv(c);
            self.tune.hex.set(&hex_of(c));
        }
    }
    fn spot_now(&self, s: Spot) -> C {
        match s {
            Spot::Hue(h) => self.hue_now(h),
            Spot::Coat(i) => C::hex(self.sh.to.tints[i] & 0xffffff),
        }
    }
    fn hue_now(&self, h: Hue) -> C {
        let t = &self.sh.to;
        let c = match h {
            Hue::Accent => t.accent,
            Hue::Text => t.on(Area::Pop).text,
            Hue::Bar => t.bar.0,
            Hue::Bar2 => t.bar.1,
            Hue::Edge => t.edge.0,
            Hue::Tile => t.tile.0,
            Hue::Dot => t.dot.unwrap_or(t.on(Area::Bar).text),
            Hue::Plate => t.plate.unwrap_or(C::hex(0xf6f6f7)),
            Hue::Pop => t.pop,
            Hue::Note => t.backs[0],
            Hue::Tab => t.backs[1],
            Hue::Win => t.backs[2],
            Hue::Shut => t.shut,
            Hue::Badge => self.sh.cfg.custom.badge(),
        };
        C(c.0, c.1, c.2, 1.0)
    }

    // the upper part of the page, it does not scroll. Returns how tall it is
    pub fn tune_head(&mut self, th: &Theme, a: R) -> f32 {
        let y = a.y + 26.0;
        self.ui.pen.text("Customize", a.x + 2.0, y, 25.0, 600, th.text, Al::L);
        // what can be taken back
        let mut right = a.r();
        let own: Vec<Item> = groups(self.tune.tab).into_iter().flat_map(|g| g.1).filter(|i| owns(&self.sh.cfg.custom, *i)).collect();
        let font = self.tune.tab == 9 && !self.sh.cfg.custom.font.is_empty();
        let worn = self.tune.tab == WIDGET_TAB && (self.sh.cfg.custom.dressed() || self.sh.cfg.custom.n.keys().any(|k| k.starts_with("see.")));
        for (n, (s, on)) in [("Undo", !self.tune.undo.is_empty()), ("Reset this tab", !own.is_empty() || font || worn)].into_iter().enumerate() {
            let k = sub(id("tune-top"), n as u64);
            let v = self.ui.go(sub(k, 5), on as u32 as f32, SNAP);
            let w = self.ui.pen.tw(s, 12.0, 600) + 28.0;
            let r = R::new(right - w, y - 15.0, w, 30.0);
            let (was, ghost) = (self.ui.pen.alpha, self.ui.ghost);
            (self.ui.pen.alpha, self.ui.ghost) = (was * v, !on);
            if v > 0.01 && small_button(&mut self.ui, th, k, r, s) {
                if n == 0 {
                    self.take_back();
                } else {
                    self.custom(k, |c| {
                        own.iter().for_each(|i| forget(c, *i));
                        if font {
                            c.font.clear();
                        }
                        if worn {
                            c.undress();
                            c.n.retain(|k, _| !k.starts_with("see."));
                        }
                    });
                    if worn {
                        self.tune.hue = None;
                    }
                    self.show_hue();
                }
            }
            (self.ui.pen.alpha, self.ui.ghost) = (was, ghost);
            right -= w + 8.0;
        }

        let b = R::new(a.x, a.y + 50.0, a.w, (a.h * 0.3).clamp(120.0, 230.0).round());
        let rad = rad(th);
        self.ui.pen.clip_round(b, rad);
        self.stage(b);
        self.ui.pen.unclip_round();
        self.ui.pen.stroke(b, rad, 1.0, th.track.a(0.5));

        // the tabs, on two lines when the window is small
        let (mut x, mut y) = (a.x, b.b() + 12.0);
        let mut at = R::default();
        let mut boxes = vec![];
        for i in ORDER {
            let w = self.ui.pen.tw(TABS[i], 12.0, 600) + 18.0;
            if x + w > a.r() + 1.0 {
                (x, y) = (a.x, y + 34.0);
            }
            let r = R::new(x, y, w, 30.0);
            if i == self.tune.tab {
                at = r;
            }
            boxes.push(r);
            x += w + 3.0;
        }
        let ui = &mut self.ui;
        let v = [at.x - a.x, at.y - b.b(), at.w];
        let v: Vec<f32> = (0..3).map(|i| ui.go(sub(id("tune-at"), i as u64), v[i], SLIDE)).collect();
        ui.pen.fill(R::new(a.x + v[0], b.b() + v[1], v[2], 30.0), th.v(K::WinIn), th.accent);
        let mut to = None;
        for (i, r) in ORDER.into_iter().zip(&boxes) {
            let k = sub(id("tune-tab"), i as u64);
            ui.hit(k, *r);
            let h = ui.hover(k);
            let on = ui.go(sub(k, 1), (i == self.tune.tab) as u32 as f32, SNAP);
            ui.pen.fill(*r, th.v(K::WinIn), th.hover.a(1.2 * h * (1.0 - on)));
            ui.pen.text(TABS[i], r.cx(), r.cy(), 12.0, 600, th.dim.mix(th.text, h).mix(th.on_accent, on), Al::M);
            if ui.clicked(k) {
                to = Some(i);
            }
        }
        if let Some(i) = to {
            self.tune_to(i);
        }
        y + 30.0 + 8.0 - a.y
    }

    pub fn tune_to(&mut self, i: usize) {
        self.tune.tab = i.min(TABS.len() - 1);
        (self.tune.hue, self.focus) = (None, 0);
        self.tune.say.clear();
        self.scroll = Spring::at(0.0);
        self.to = 0.0;
        self.enter = Spring::at(0.35);
    }

    pub fn tune_page(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        if self.tune.tab == 0 {
            y = self.styles(th, x, y, w);
        }
        if self.tune.tab == WIDGET_TAB {
            return self.dress_page(th, x, y, w);
        }
        for (g, (name, items)) in groups(self.tune.tab).into_iter().enumerate() {
            y = head(&self.ui.pen, th, x, y, name);
            let tall: Vec<f32> = items.iter().map(|i| self.tall_of(th, *i, w)).collect();
            let r = R::new(x, y, w, tall.iter().sum());
            group(&self.ui.pen, th, r, 1);
            for (n, (i, h)) in items.iter().zip(&tall).enumerate() {
                if n > 0 {
                    self.ui.pen.fill(R::new(x + 18.0, y, w - 36.0, 1.0), 0.0, th.track.a(0.45));
                }
                // only what can be seen
                if y + h > TOP && y < self.surf.h as f32 / self.ui.scale {
                    self.item(th, *i, R::new(x, y, w, *h), sub(id("tune"), (self.tune.tab * 1000 + g * 100 + n) as u64));
                }
                y += h;
            }
            y += 22.0;
        }
        if self.tune.tab == 9 {
            y = self.fonts(th, x, y, w);
        }
        y - 8.0
    }

    fn tall_of(&mut self, th: &Theme, i: Item, w: f32) -> f32 {
        match i {
            Corners(k) => {
                let open = !self.sh.cfg.custom.even(k);
                row_h() + self.ui.go(sub(id("tune-open"), k as u64), open as u32 as f32 * 124.0, SLIDE)
            }
            Paint(h) => {
                let open = self.tune.hue == Some(Spot::Hue(h));
                row_h() + self.ui.go(sub(id("tune-pick"), h as u64), open as u32 as f32 * 216.0, SLIDE)
            }
            Shapes => 22.0 + shape_rows(w).1 as f32 * 88.0,
            Place => row_h().max(92.0),
            _ => {
                let _ = th;
                row_h()
            }
        }
    }

    fn idle(&self, k: K) -> bool {
        let t = &self.sh.to;
        match k {
            K::IconR => t.pick(K::IconShape) != 1,
            K::IconBack | K::IconFit => t.pick(K::IconShape) == 0,
            K::BarBend | K::WinFill => !t.glass,
            K::BarAway => self.sh.cfg.full_width,
            K::DotSize => t.pick(K::DotKind) == 4,
            _ => false,
        }
    }

    // name and note of a row, with an arrow that brings the old value back. left = where the control begins
    fn words(&mut self, th: &Theme, r: R, k: u64, left: f32, name: &str, note: &str, own: bool) -> bool {
        let p = &self.ui.pen;
        let (cy, w) = (r.y + row_h() / 2.0, left - r.x - 58.0);
        if note.is_empty() {
            p.text_max(name, r.x + 18.0, cy, 13.5, 500, th.text, Al::L, w);
        } else {
            p.text_max(name, r.x + 18.0, cy - 9.0, 13.5, 500, th.text, Al::L, w);
            p.text_max(note, r.x + 18.0, cy + 10.0, 11.5, 500, th.dim, Al::L, w);
        }
        let v = self.ui.go(sub(k, 40), own as u32 as f32, SNAP);
        if v < 0.01 {
            return false;
        }
        let (was, ghost) = (self.ui.pen.alpha, self.ui.ghost);
        (self.ui.pen.alpha, self.ui.ghost) = (was * v, ghost || !own);
        let hit = knob(&mut self.ui, th, sub(k, 41), RESET, left - 22.0, cy, 28.0, 15.0, th.text);
        (self.ui.pen.alpha, self.ui.ghost) = (was, ghost);
        hit
    }

    // something opens at the lower end of the window: the page moves up with it
    fn reveal(&mut self, b: f32) {
        let over = b + 14.0 - self.surf.h as f32 / self.ui.scale;
        if over > 0.0 {
            self.to = self.to.max(self.scroll.x + over);
        }
    }

    fn item(&mut self, th: &Theme, i: Item, r: R, k: u64) {
        let c = &self.sh.cfg.custom;
        let own = owns(c, i);
        let line = R::new(r.x, r.y, r.w, row_h());
        let (mut back, full) = (false, self.ui.pen.alpha);
        match i {
            One(n) => {
                let d = &KNOBS[n as usize];
                let v = self.sh.to.v(n);
                // it does nothing with this theme or shape
                let idle = self.ui.go(sub(k, 30), self.idle(n) as u32 as f32, SNAP);
                self.ui.pen.alpha *= 1.0 - 0.6 * idle;
                match d.unit {
                    Unit::Pick(names) => {
                        let wide: f32 = names.iter().map(|s| self.ui.pen.tw(s, 12.0, 600) + 28.0).sum::<f32>() + 24.0;
                        back = self.words(th, r, k, r.r() - wide, d.name, d.note, own);
                        if let Some(p) = segment(&mut self.ui, th, k, line, names, v as usize) {
                            self.custom(k, |c| c.set(n, p as f32));
                        }
                    }
                    _ => {
                        back = self.words(th, r, k, r.r() - 290.0, d.name, d.note, own);
                        let v = v.clamp(d.lo, d.hi);
                        if let Some(v) = slider(&mut self.ui, th, k, line, v, (d.lo, d.hi, d.step), &say(d, v)) {
                            self.custom(k, |c| c.set(n, v));
                        }
                    }
                }
                self.ui.pen.alpha = full;
            }
            Corners(n) => {
                let d = &KNOBS[n as usize];
                let split = !c.even(n);
                let v = four(n).map(|n| self.sh.to.v(n));
                back = self.words(th, r, k, r.r() - 330.0, d.name, d.note, own);
                let label = if split { "Mixed".into() } else { format!("{:.0}", v[0]) };
                let part = R::new(r.x, r.y, r.w - 40.0, row_h());
                if let Some(v) = slider(&mut self.ui, th, k, part, v[0].min(d.hi), (d.lo, d.hi, d.step), &label) {
                    self.custom(k, |c| four(n).iter().enumerate().filter(|(i, _)| split || *i == 0).for_each(|(_, n)| c.set(*n, v)));
                }
                // one by one
                let q = R::mid(r.r() - 33.0, line.cy(), 30.0, 30.0);
                let kk = sub(k, 50);
                self.ui.hit(kk, q);
                let (h, on) = (self.ui.hover(kk), self.ui.go(sub(kk, 1), split as u32 as f32, SNAP));
                self.ui.pen.fill(q, th.v(K::WinIn), th.track.a(0.45 + 0.6 * h).mix(th.accent, on));
                self.ui.pen.icon_w(CORNERS, q.cx(), q.cy(), 16.0, 2.1, th.text.mix(th.on_accent, on));
                if self.ui.clicked(kk) {
                    self.custom(kk, |c| {
                        if split {
                            four(n)[1..].iter().for_each(|n| c.forget(*n));
                        } else {
                            four(n).iter().for_each(|n| c.set(*n, v[0]));
                        }
                    });
                }
                if r.h > row_h() + 1.0 {
                    if split && r.h < row_h() + 123.0 {
                        self.reveal(r.b());
                    }
                    self.one_by_one(th, n, R::new(r.x, r.y + row_h(), r.w, r.h - row_h()), k);
                }
            }
            Shapes => self.shapes(th, r, k),
            Place => {
                back = self.words(th, R { y: r.y + (r.h - row_h()) / 2.0, ..r }, k, r.r() - 146.0, "Place", ["Lower right corner", "Below, in the middle", "Lower left corner", "Upper right corner", "Above, in the middle", "Upper left corner"][self.sh.to.pick(K::NotePlace).min(5)], own);
                // a little screen to click on
                let b = R::mid(r.r() - 18.0 - 54.0, r.cy(), 108.0, 64.0);
                well(&self.ui.pen, th, b, 0.0);
                self.ui.pen.stroke(b, th.v(K::WinIn), 1.5, th.faint);
                for n in 0..6u64 {
                    let (cx, cy) = (b.r() - 20.0 - 34.0 * (n % 3) as f32, if n > 2 { b.y + 16.0 } else { b.b() - 16.0 });
                    let kk = sub(k, 60 + n);
                    self.ui.hit(kk, R::mid(cx, cy, 34.0, 30.0));
                    let h = self.ui.hover(kk);
                    let on = self.ui.go(sub(kk, 1), (self.sh.to.pick(K::NotePlace) == n as usize) as u32 as f32, SNAP);
                    self.ui.pen.fill(R::mid(cx, cy, 26.0, 12.0), 3.0f32.min(th.v(K::WinIn)), th.track.a(1.0 + 0.8 * h).mix(th.accent, on));
                    if self.ui.clicked(kk) {
                        self.custom(k, |c| c.set(K::NotePlace, n as f32));
                    }
                }
            }
            Paint(h) => self.paint_row(th, h, r, k),
            Show(what, name, note) => {
                let on = self.sh.cfg.enabled;
                self.words(th, r, k, r.r() - 120.0, name, if on { note } else { "Only while Edgelume is the taskbar, see General" }, false);
                if on && button(&mut self.ui, th, sub(k, 1), line, "Show") && !crate::dry("show a sample") {
                    self.flush();
                    crate::tell_with(w!("EdgelumeBar"), w!("EdgelumeShow"), what as usize);
                }
            }
            All => {
                let v = (self.sh.to.v(K::TileR) / 0.95).clamp(0.0, 30.0);
                self.words(th, r, k, r.r() - 290.0, "All corners", "From sharp to round. Each part can still get its own", false);
                if let Some(v) = slider(&mut self.ui, th, k, line, v, (0.0, 30.0, 1.0), &format!("{v:.0}")) {
                    self.custom(k, |c| custom::corners(v).into_iter().for_each(|(k, v)| {
                        if KNOBS[k as usize].unit == Unit::Corner {
                            four(k)[1..].iter().for_each(|k| c.forget(*k));
                        }
                        c.set(k, v)
                    }));
                }
            }
            Roll => {
                self.words(th, r, k, r.r() - 130.0, "Surprise me", "Rolls corners, shapes, sizes and colours that fit together", false);
                if button(&mut self.ui, th, sub(k, 1), line, "Roll") {
                    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
                    self.custom(seed, |c| *c = keep_words(custom::surprise(seed), c));
                }
            }
            Keep => {
                self.words(th, r, k, r.r() - 130.0, "Keep this look", "It gets a card above, one click brings it back", false);
                if button(&mut self.ui, th, sub(k, 1), line, "Keep") {
                    let mut l = self.kept();
                    let base = find(&l.theme).name;
                    let all = &self.sh.cfg.looks;
                    l.name = (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|n| !all.iter().any(|l| l.name == *n)).unwrap();
                    self.sh.cfg.looks.push(l);
                    if self.sh.cfg.looks.len() > 30 {
                        self.sh.cfg.looks.remove(0);
                    }
                    self.change();
                }
            }
            Share => {
                let note = if self.tune.say.is_empty() { "Copies your look as text. Paste puts on one that you copied".to_string() } else { self.tune.say.clone() };
                self.words(th, r, k, r.r() - 200.0, "Share it", &note, false);
                if button(&mut self.ui, th, sub(k, 1), line, "Paste") {
                    self.tune.say = match Kept::read(&pops::paste()) {
                        Some(l) => {
                            self.remember(k);
                            self.wear(l);
                            "There it is. Undo brings the old one back".into()
                        }
                        None => "What you copied last is not a look from Edgelume".into(),
                    };
                }
                let w = self.ui.pen.tw("Paste", 12.5, 600) + 34.0;
                if button(&mut self.ui, th, sub(k, 2), R { w: line.w - w - 8.0, ..line }, "Copy") {
                    let l = self.kept();
                    pops::copy(&l.code());
                    self.tune.say = "Copied. Send it to somebody, they press Paste here".into();
                }
            }
            Clear => {
                self.words(th, r, k, r.r() - 130.0, "Start over", "Everything looks like the theme again", false);
                if button(&mut self.ui, th, sub(k, 1), line, "Reset all") {
                    self.custom(k, |c| *c = Custom::default());
                }
            }
        }
        if back {
            self.custom(k, |c| forget(c, i));
        }
    }

    // four corners, four sliders, and dots to pull at
    fn one_by_one(&mut self, th: &Theme, n: K, a: R, k: u64) {
        let d = &KNOBS[n as usize];
        self.ui.pen.clip(a);
        let was = self.ui.clip.replace(clipped(&self.ui, a));
        let cy = a.b() - 66.0;
        let b = R::mid(a.cx(), cy, 190.0, 88.0);
        let v = four(n).map(|n| self.sh.to.v(n));
        let rad = Rad(v);
        self.ui.pen.fill(b, rad, th.track.a(0.5));
        self.ui.pen.stroke(b, rad, 1.6, th.accent.a(0.9));
        let col = ((a.w - b.w) / 2.0 - 18.0 - 30.0).min(230.0);
        for (i, name) in ["Upper left", "Upper right", "Lower right", "Lower left"].iter().enumerate() {
            let (left, up) = (i == 0 || i == 3, i < 2);
            let y = cy + if up { -22.0 } else { 26.0 };
            let x = if left { b.x - 30.0 - col } else { b.r() + 30.0 };
            self.ui.pen.text(name, x, y - 14.0, 11.5, 500, th.dim, Al::L);
            self.ui.pen.text(&format!("{:.0}", v[i]), x + col, y - 14.0, 11.5, 600, th.text, Al::R);
            let mut new = slide(&mut self.ui, th, sub(k, 70 + i as u64), R::new(x, y + 2.0, col, 5.0), v[i].min(d.hi), (d.lo, d.hi, d.step));
            // pull the dot into the box to make the corner rounder
            let (sx, sy) = (if left { 1.0 } else { -1.0 }, if up { 1.0 } else { -1.0 });
            let (cx, cy) = (if left { b.x } else { b.r() }, if up { b.y } else { b.b() });
            let kk = sub(k, 80 + i as u64);
            let o = 6.0 + v[i].min(40.0) * 0.72;
            let (px, py) = (cx + sx * o, cy + sy * o);
            self.ui.hit(kk, R::mid(px, py, 26.0, 26.0));
            if self.ui.active == kk {
                let m = self.ui.mouse_at();
                let to = ((((m.0 - cx) * sx + (m.1 - cy) * sy) / 2.0 - 6.0) / 0.72 / d.step).round() * d.step;
                let to = to.clamp(d.lo, d.hi);
                new = (to != v[i]).then_some(to);
            }
            let h = self.ui.hover(kk).max((self.ui.active == kk) as u32 as f32);
            self.ui.pen.dot(px, py, 4.5 + 2.0 * h, th.accent);
            if let Some(v) = new {
                self.custom(kk, |c| c.set(four(n)[i], v));
            }
        }
        self.ui.clip = was;
        self.ui.pen.unclip();
    }

    fn shapes(&mut self, th: &Theme, r: R, k: u64) {
        let (n, _) = shape_rows(r.w);
        let cw = (r.w - 28.0) / n as f32;
        let pins: Vec<_> = self.sh.cfg.pins.iter().map(|p| (p.key.clone(), p.path.clone())).collect();
        let look = self.sh.look.1;
        for (i, name) in SHAPES.iter().enumerate() {
            let q = R::new(r.x + 14.0 + (i % n) as f32 * cw, r.y + 11.0 + (i / n) as f32 * 88.0, cw, 88.0).grow(-3.0);
            let kk = sub(k, 200 + i as u64);
            self.ui.hit(kk, q);
            let h = self.ui.hover(kk);
            let on = self.ui.go(sub(kk, 1), (self.sh.to.pick(K::IconShape) == i) as u32 as f32, SNAP);
            self.ui.pen.fill(q, th.v(K::WinIn), th.hover.a(h.max(on * 0.7) * 1.2));
            self.ui.pen.stroke(q, th.v(K::WinIn), 2.0, th.accent.a(on));
            let skin = Skin::of(&Theme { k: with_shape(self.sh.to.k, i), ..self.sh.to });
            if let Some((key, path)) = pins.get(i % pins.len().max(1)) {
                if let Some(b) = self.sh.bmp_in(key, path, look, skin) {
                    self.ui.pen.art(&b, R::mid(q.cx(), q.y + 33.0, 40.0, 40.0), 1.0, 1.0);
                }
            }
            self.ui.pen.text_max(name, q.cx(), q.b() - 13.0, 11.5, 600, th.dim.mix(th.text, on.max(h)), Al::M, q.w - 6.0);
            if self.ui.clicked(kk) {
                self.custom(k, |c| if i == 0 { c.forget(K::IconShape) } else { c.set(K::IconShape, i as f32) });
            }
        }
    }

    fn paint_row(&mut self, th: &Theme, h: Hue, r: R, k: u64) {
        let (_, _, name, note) = HUES[h as usize];
        let own = self.sh.cfg.custom.hue(h).is_some();
        let line = R::new(r.x, r.y, r.w, row_h());
        self.ui.hit(k, line);
        let v = self.ui.hover(k);
        let open = self.tune.hue == Some(Spot::Hue(h));
        if self.words(th, r, k, r.r() - 134.0, name, note, own) {
            self.custom(sub(k, 9), |c| c.paint(h, None));
            self.show_hue();
        }
        let now = self.hue_now(h);
        let q = R::mid(r.r() - 18.0 - 21.0, line.cy(), 42.0, 28.0);
        let round = th.v(K::WinIn).min(14.0);
        self.ui.pen.fill(q, round, now);
        self.ui.pen.stroke(q, round, 1.5, th.text.a(0.22 + 0.5 * v));
        let s = if own { format!("#{}", hex_of(now)) } else { "Theme".into() };
        self.ui.pen.text(&s, q.x - 12.0, line.cy(), 12.0, 600, if own { th.text } else { th.dim }, Al::R);
        if self.ui.clicked(k) {
            self.tune.hue = if open { None } else { Some(Spot::Hue(h)) };
            self.focus = 0;
            self.show_hue();
        }
        if r.h > row_h() + 1.0 {
            if open && r.h < row_h() + 215.0 {
                self.reveal(r.b());
            }
            let a = R::new(r.x, r.y + row_h(), r.w, r.h - row_h());
            self.ui.pen.clip(a);
            let was = self.ui.clip.replace(clipped(&self.ui, a));
            // while it closes it already belongs to another colour
            let ghost = std::mem::replace(&mut self.ui.ghost, !open);
            self.picker(th, Spot::Hue(h), R::new(a.x + 18.0, a.b() - 202.0, a.w - 36.0, 184.0), sub(id("picker"), h as u64), open);
            self.ui.ghost = ghost;
            self.ui.clip = was;
            self.ui.pen.unclip();
        }
    }

    fn picker(&mut self, th: &Theme, h: Spot, a: R, k: u64, open: bool) {
        let (mut hu, mut sa, mut va) = if open { self.tune.hsv } else { to_hsv(self.spot_now(h)) };
        let mut new = false;
        let round = th.v(K::WinIn).min(10.0);
        // how strong and how bright
        let sq = R::new(a.x, a.y, (a.w * 0.42).clamp(200.0, 330.0), 150.0);
        self.ui.pen.clip_round(sq, round);
        self.ui.pen.fill_side(sq, C::w(1.0), hsv(hu, 1.0, 1.0));
        self.ui.pen.fill2(sq, 0.0, C::k(0.0), C::k(1.0));
        self.ui.pen.unclip_round();
        self.ui.hit(sub(k, 1), sq);
        let m = self.ui.mouse_at();
        if self.ui.active == sub(k, 1) {
            let v = (((m.0 - sq.x) / sq.w).clamp(0.0, 1.0), 1.0 - ((m.1 - sq.y) / sq.h).clamp(0.0, 1.0));
            new |= v != (sa, va);
            (sa, va) = v;
        }
        let (px, py) = (sq.x + sq.w * sa, sq.y + sq.h * (1.0 - va));
        self.ui.pen.dot(px, py, 8.0, C::w(1.0));
        self.ui.pen.circle(px, py, 8.6, 1.2, C::k(0.35));
        self.ui.pen.dot(px, py, 5.6, hsv(hu, sa, va));
        // which colour
        let bar = R::new(sq.x, sq.b() + 14.0, sq.w, 16.0);
        self.ui.pen.clip_round(bar, round.min(8.0));
        let part = bar.w / 6.0;
        for i in 0..6 {
            self.ui.pen.fill_side(R::new(bar.x + part * i as f32 - 0.5, bar.y, part + 1.0, bar.h), hsv(i as f32 / 6.0, 1.0, 1.0), hsv((i + 1) as f32 / 6.0, 1.0, 1.0));
        }
        self.ui.pen.unclip_round();
        self.ui.hit(sub(k, 2), bar.grow(4.0));
        if self.ui.active == sub(k, 2) {
            let v = ((m.0 - bar.x) / bar.w).clamp(0.0, 0.9999);
            new |= v != hu;
            hu = v;
        }
        let px = bar.x + bar.w * hu;
        self.ui.pen.dot(px, bar.cy(), 10.0, C::w(1.0));
        self.ui.pen.circle(px, bar.cy(), 10.6, 1.2, C::k(0.35));
        self.ui.pen.dot(px, bar.cy(), 7.4, hsv(hu, 1.0, 1.0));

        // ready ones, and a field for the exact number
        let x = sq.r() + 26.0;
        let n = (((a.r() - x + 6.0) / 34.0).floor() as usize).clamp(4, 12);
        for (i, c) in SWATCHES.iter().enumerate().take(n * 4) {
            let q = R::new(x + (i % n) as f32 * 34.0, a.y + (i / n) as f32 * 34.0, 28.0, 28.0);
            let kk = sub(k, 10 + i as u64);
            self.ui.hit(kk, q);
            let v = self.ui.hover(kk);
            self.ui.pen.fill(q, round, C::hex(*c));
            self.ui.pen.stroke(q, round, 1.0 + v, th.text.a(0.18 + 0.7 * v));
            if self.ui.clicked(kk) {
                let c = to_hsv(C::hex(*c));
                (hu, sa, va) = (if c.1 < 0.01 { hu } else { c.0 }, c.1, c.2);
                new = true;
            }
        }
        let rows = SWATCHES.len().min(n * 4).div_ceil(n) as f32;
        let f = R::new(x, a.y + rows * 34.0 + 6.0, 132.0, 34.0);
        let kk = id("hue-hex");
        if open {
            self.fields.push(kk);
        }
        let on = open && self.focus == kk;
        let mut hex = std::mem::take(&mut self.tune.hex);
        input(&mut self.ui, th, kk, f, &mut hex, DROPPER, "ffffff", on);
        self.tune.hex = hex;
        if open && self.ui.active == kk {
            self.focus = kk;
        }
        if new && open {
            self.tune.hsv = (hu, sa, va);
            let c = hsv(hu, sa, va);
            self.focus = 0;
            self.tune.hex.set(&hex_of(c));
            self.custom(sub(id("hue"), h.n()), |x| h.paint(x, c));
        }
    }

    // ready-made styles, then the looks that were kept
    fn styles(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        let gap = 14.0;
        let n = ((w + gap) / (250.0 + gap)).floor().max(2.0);
        let cw = (w - gap * (n - 1.0)) / n;
        let ih = (cw * 0.40).round();
        let ch = ih + 52.0;
        let items = self.sample(3, &["weather", "clock"]);
        let theme = self.sh.cfg.theme.clone();
        let mine = self.sh.cfg.custom.clone();
        let mut all: Vec<(String, String, Kept, bool)> = vec![];
        for (name, note, c) in custom::styles() {
            let c = Custom { c: mine.c.clone(), ..keep_words(c, &mine) };
            all.push((name.into(), note.into(), Kept { name: String::new(), theme: theme.clone(), icons: self.sh.cfg.icons.clone(), custom: c }, false));
        }
        let ready = all.len();
        for l in &self.sh.cfg.looks {
            all.push((l.name.clone(), "Yours".into(), Kept { name: String::new(), ..l.clone() }, true));
        }
        let now = self.kept();
        let (mut pick, mut gone) = (None, None);
        for (i, (name, note, l, own)) in all.iter().enumerate() {
            let (c, row) = (i as f32 % n, (i as f32 / n).floor());
            let r = R::new(x + c * (cw + gap), y + row * (ch + gap), cw, ch);
            if r.b() < TOP || r.y > self.surf.h as f32 / self.ui.scale {
                continue;
            }
            let k = sub(id("style"), i as u64);
            let v = self.card(th, k, r, *l == now);
            let q = R::new(r.x + 5.0, r.y + 5.0, r.w - 10.0, ih - 5.0);
            self.ui.pen.clip_round(q, rad(th).more(-4.0));
            let src = self.scene(q, 1.0 + 0.04 * v);
            let t = &dress(find(&l.theme), &l.custom);
            let look = t.look(&l.icons);
            let s = ((q.w - 24.0) / self.mini_width(t, &items).max(482.0)).min((q.h - 10.0) / bar_h(t));
            // icons in the shape of that style, and not in the one of now
            let skin = std::mem::replace(&mut self.sh.skin, Skin::of(t));
            let style = CORNER.replace(t.pick(K::Style) as u8);
            self.mini(t, look, &items, (q.cx(), q.cy() + bar_h(t) * s / 2.0), s, q, src, k);
            CORNER.set(style);
            self.sh.skin = skin;
            self.ui.pen.unclip_round();
            self.ui.pen.text_max(name, r.x + 14.0, r.y + ih + 17.0, 13.0, 600, th.text, Al::L, r.w - 28.0);
            self.ui.pen.text_max(note, r.x + 14.0, r.y + ih + 34.0, 11.0, 500, th.dim, Al::L, r.w - 28.0);
            if *own {
                let kk = sub(k, 8);
                let near = v.max(self.ui.hover(kk));
                if near > 0.01 && float::cross(&mut self.ui, th, kk, r.r() - 24.0, r.y + ih + 25.0, near) {
                    gone = Some(i - ready);
                }
            }
            if self.ui.clicked(k) {
                pick = Some(l.clone());
            }
        }
        if let Some(i) = gone {
            self.sh.cfg.looks.remove(i);
            self.change();
        } else if let Some(l) = pick {
            self.remember(id("style"));
            self.tune.step.1 = None;
            self.wear(l);
        }
        y += (all.len() as f32 / n).ceil() * (ch + gap) + 8.0;
        y
    }

    fn fonts(&mut self, th: &Theme, x: f32, y: f32, w: f32) -> f32 {
        let y = head(&self.ui.pen, th, x, y, "Font");
        if self.tune.fonts.is_none() {
            let v = self.sh.g.fonts();
            self.tune.fonts = Some([String::new()].into_iter().chain(v).collect());
        }
        let all = self.tune.fonts.clone().unwrap_or_default();
        let n = ((w / 250.0).floor() as usize).max(2);
        let (cw, h) = ((w - 8.0) / n as f32, 44.0);
        let r = R::new(x, y, w, all.len().div_ceil(n) as f32 * h + 8.0);
        group(&self.ui.pen, th, r, 1);
        let mut pick = None;
        for (i, f) in all.iter().enumerate() {
            let q = R::new(x + 4.0 + (i % n) as f32 * cw, y + 4.0 + (i / n) as f32 * h, cw, h).grow(-2.0);
            if q.b() < TOP || q.y > self.surf.h as f32 / self.ui.scale {
                continue;
            }
            let k = sub(id("font"), i as u64);
            self.ui.hit(k, q);
            let v = self.ui.hover(k);
            let on = self.ui.go(sub(k, 1), (*f == self.sh.cfg.custom.font) as u32 as f32, SNAP);
            self.ui.pen.fill(q, th.v(K::WinIn), th.hover.a(1.2 * v).mix(th.accent, on));
            let name = if f.is_empty() { "Google Sans Flex" } else { f };
            self.ui.pen.text_in(f, name, q.x + 14.0, q.cy(), 14.0, th.text.mix(th.on_accent, on), q.w - 26.0);
            if self.ui.clicked(k) {
                pick = Some(f.clone());
            }
        }
        if let Some(f) = pick {
            self.custom(id("font"), |c| c.font = f);
        }
        r.b() + 22.0
    }

    // ---- the picture at the top ----

    fn stage(&mut self, b: R) {
        let t = self.sh.th;
        let src = self.scene(b, 1.0);
        let look = self.sh.look.1;
        let seed = id("stage");
        match self.tune.tab {
            1 | 2 => {
                let items = self.sample(if self.tune.tab == 2 { 7 } else { 4 }, if self.tune.tab == 2 { &[] } else { &["weather", "clock"] });
                let away = t.v(K::BarAway);
                let k = ((b.w - 70.0) / self.mini_width(&t, &items)).min((b.h - 34.0) / (bar_h(&t) + away)).min(1.5);
                self.mini(&t, look, &items, (b.cx(), b.b() - away * k), k, b, src, seed);
            }
            4 => {
                let (w, h) = (t.v(K::NoteWide), 142.0);
                let away = t.v(K::NoteAway);
                let k = ((b.h - 16.0) / (h + away)).min(1.1);
                let place = t.pick(K::NotePlace);
                let far = (b.w - w * k) / 2.0 - away * k;
                let x = b.cx() + (1.0 - (place % 3) as f32) * far.max(0.0);
                let y = if place > 2 { b.y + (away + h) * k } else { b.b() - away * k };
                self.note(&t, (x, y), k, b, src);
            }
            5 => self.tab_list(&t, b, src),
            6 => self.window(&t, b, src),
            7 => self.controls(&t, b, src),
            10 => self.motion(&t, b, src),
            WIDGET_TAB => self.dress_stage(&t, b, src, look, seed),
            _ => self.desk(&t, b, src, look, seed),
        }
    }

    // a panel drawn k times as large as it really is. at = the middle of its lower edge
    #[allow(clippy::too_many_arguments)]
    fn sheet(&mut self, q: &Theme, at: (f32, f32), size: (f32, f32), k: f32, rad: Rad, card: R, src: R, inside: impl FnOnce(&mut Set, &Theme, R)) {
        let r = R::new(at.0 - size.0 / 2.0, at.1 - size.1, size.0, size.1);
        self.ui.pen.push(k, at.0, at.1, 0.0, 0.0);
        self.ui.pen.shadow(r, rad, 22.0, 9.0, q.shadow);
        self.ui.pen.pop();
        self.shine(q, r.scale_at(k, at.0, at.1), rad.times(k), card, src);
        self.ui.pen.push(k, at.0, at.1, 0.0, 0.0);
        plate(&self.ui.pen, q, r, rad, true);
        inside(self, q, r);
        self.ui.pen.pop();
    }

    // bar, panel, preview and notification together
    fn desk(&mut self, t: &Theme, b: R, src: R, look: Icons, seed: u64) {
        let items = self.sample(4, &["weather", "clock"]);
        let (away, gap) = (t.v(K::BarAway), t.v(K::PopAway));
        // side by side, with the same space between them
        let wide = [250.0, peek_size(t).0, t.v(K::NoteWide)];
        let all = wide.iter().sum::<f32>() + 80.0;
        let k = ((b.h - 14.0) / (bar_h(t) + away + gap + 214.0)).min((b.w - 40.0) / self.mini_width(t, &items).max(all));
        let low = b.b() - away * k;
        self.mini(t, look, &items, (b.cx(), low), k, b, src, seed);
        let y = low - (bar_h(t) + gap) * k;
        let x = b.cx() - all * k / 2.0;
        self.ui.ghost = true;
        self.panel(t, (x + wide[0] / 2.0 * k, y), k, b, src);
        self.peek(t, (x + (wide[0] + 40.0 + wide[1] / 2.0) * k, y), k, b, src);
        self.ui.ghost = false;
        self.note(t, (x + (all - wide[2] / 2.0) * k, y), k, b, src);
    }

    fn panel(&mut self, t: &Theme, at: (f32, f32), k: f32, card: R, src: R) {
        let q = t.on(Area::Pop);
        let rad = pops::pop_radius(&q, 214.0);
        self.sheet(&q, at, (250.0, 214.0), k, rad, card, src, |s, q, r| {
            let ui = &mut s.ui;
            crate::panel::title(ui, q, r, "Panel");
            crate::panel::level(ui, q, id("st-level"), R::new(r.x + 20.0, r.y + 56.0, r.w - 40.0, 5.0), 0.6, true);
            for (i, (d, n)) in [(FOLDER, "A line under the mouse"), (PIN, "Another line")].iter().enumerate() {
                let l = R::new(r.x + 10.0, r.y + 76.0 + i as f32 * 38.0, r.w - 20.0, 36.0);
                if i == 0 {
                    ui.pen.fill(l, q.tr, q.hover.a(1.4));
                }
                ui.pen.icon_w(d, l.x + 19.0, l.cy(), 15.0, 2.0, q.text);
                ui.pen.text_max(n, l.x + 38.0, l.cy(), 12.5, 500, q.text, Al::L, l.w - 46.0);
            }
            pill(ui, q, id("st-p1"), R::new(r.x + 16.0, r.b() - 48.0, 104.0, 32.0), "Fine", 1.0);
            pill(ui, q, id("st-p2"), R::new(r.r() - 120.0, r.b() - 48.0, 104.0, 32.0), "Not now", 0.0);
        });
    }

    fn peek(&mut self, t: &Theme, at: (f32, f32), k: f32, card: R, src: R) {
        let q = t.on(Area::Pop);
        self.sheet(&q, at, peek_size(t), k, q.rad(K::PeekR), card, src, |s, q, r| s.fake(q, r, 0, "Window", q.v(K::PeekPic), 0.4));
    }

    // a window as previews and Alt + Tab show it
    fn fake(&mut self, q: &Theme, r: R, n: usize, name: &str, rad: f32, lit: f32) {
        let y = r.y + 21.0;
        if let Some(p) = self.sh.cfg.pins.get(n).cloned() {
            let i = R::mid(r.x + 19.0, y, 20.0, 20.0);
            self.sh.app_icon(&self.ui.pen, &p.key, i, 1.0, 1.0);
        }
        self.ui.pen.text_max(name, r.x + 37.0, y, 12.5, 600, q.dim.mix(q.text, lit), Al::L, r.w - 80.0);
        float::cross(&mut self.ui, q, sub(id("st-x"), n as u64), r.r() - 23.0, y, 0.7);
        let a = R::new(r.x + 8.0, r.y + 40.0, r.w - 16.0, r.h - 48.0);
        let c = [C::hex(0x3f5f8a), C::hex(0x7a5a86), C::hex(0x4b7a66), C::hex(0x8a6b45)][n % 4];
        self.ui.pen.fill2(a, rad, c.mix(C::w(1.0), 0.25), c.mix(C::k(1.0), 0.25));
        for (i, w) in [0.5, 0.72, 0.6].iter().enumerate() {
            let y = a.y + a.h * (0.24 + 0.2 * i as f32);
            self.ui.pen.fill(R::new(a.x + a.w * 0.1, y, a.w * w, (a.h * 0.07).max(2.0)), rad.min(3.0), C::w(0.4));
        }
    }

    fn note(&mut self, t: &Theme, at: (f32, f32), k: f32, card: R, src: R) {
        let q = t.on(Area::Note);
        self.sheet(&q, at, (q.v(K::NoteWide), 142.0), k, q.rad(K::NoteR), card, src, |s, q, r| {
            let ui = &mut s.ui;
            ui.pen.icon_w(BELL, r.x + 25.0, r.y + 24.0, 16.0, 2.0, q.text);
            let w = ui.pen.text("Calendar", r.x + 42.0, r.y + 24.0, 11.5, 600, q.dim, Al::L);
            ui.pen.text("now", r.x + 50.0 + w, r.y + 24.0, 11.5, 500, q.faint, Al::L);
            float::cross(ui, q, id("st-note"), r.r() - 24.0 - float::inset(q.rad(K::NoteR), 9.0), r.y + 24.0, 0.8);
            ui.pen.text("Movie night at Sam's", r.x + 16.0, r.y + 54.0, 14.0, 600, q.text, Al::L);
            ui.pen.text_max("Starts in 20 minutes, bring some snacks", r.x + 16.0, r.y + 75.0, 12.5, 500, q.dim, Al::L, r.w - 32.0);
            let bw = (r.w - 28.0 - 8.0) / 2.0;
            for (i, n) in ["On my way", "Later"].iter().enumerate() {
                let b = R::new(r.x + 14.0 + i as f32 * (bw + 8.0), r.b() - 46.0, bw, 32.0);
                ui.pen.fill(b, q.v(K::NoteIn), q.track.a(0.8));
                ui.pen.text(n, b.cx(), b.cy(), 12.0, 600, q.text, Al::M);
            }
        });
    }

    fn tab_list(&mut self, t: &Theme, b: R, src: R) {
        let q = t.on(Area::Tab);
        let (pad, gap) = (q.v(K::TabPad), q.v(K::TabGap));
        let pic = 150.0 * q.v(K::TabSize);
        let wide: Vec<f32> = [1.6, 1.25, 1.6, 1.0].iter().map(|s| s * pic + 16.0).collect();
        let (w, h) = (wide.iter().sum::<f32>() + gap * 3.0 + pad * 2.0, pic + 48.0 + pad * 2.0);
        let k = ((b.h - 22.0) / h).min((b.w - 40.0) / w).min(1.0);
        self.sheet(&q, (b.cx(), b.cy() + h * k / 2.0), (w, h), k, q.rad(K::TabR), b, src, |s, q, r| {
            let mut x = r.x + pad;
            for (i, w) in wide.iter().enumerate() {
                let c = R::new(x, r.y + pad, *w, r.h - pad * 2.0);
                if i == 1 {
                    s.ui.pen.fill(c, q.v(K::TabCard), q.hover.a(1.5));
                    s.ui.pen.stroke(c, q.v(K::TabCard), q.v(K::TabFrame), q.accent.a(0.9));
                }
                s.fake(q, c, i, ["Browser", "Music", "Photos", "Notes"][i], q.v(K::TabPic), (i == 1) as u32 as f32);
                x += w + gap;
            }
        });
    }

    fn window(&mut self, t: &Theme, b: R, src: R) {
        let q = t.on(Area::Win);
        let row = q.v(K::WinRow);
        let side = q.v(K::WinSide);
        let (w, h) = (side + 520.0, row * 2.0 + 62.0 + 58.0);
        let k = ((b.h - 22.0) / h).min((b.w - 40.0) / w).min(1.0);
        self.sheet(&q, (b.cx(), b.cy() + h * k / 2.0), (w, h), k, Rad::from(8.0), b, src, |s, q, r| {
            let ui = &mut s.ui;
            ui.pen.icon2(LOGO, r.x + 25.0, r.y + 23.0, 17.0, q.text, q.text);
            ui.pen.text("Edgelume", r.x + 41.0, r.y + 23.0, 13.0, 600, q.text, Al::L);
            for i in 0..3 {
                let l = R::new(r.x + 10.0, r.y + 52.0 + i as f32 * 40.0, side - 22.0, 36.0);
                if i == 1 {
                    ui.pen.fill(l, q.v(K::WinNav), q.hover.a(1.35));
                }
                ui.pen.icon(PAGES[i].1, l.x + 21.0, l.cy(), 17.0, if i == 1 { q.text } else { q.dim });
                ui.pen.text(PAGES[i].0, l.x + 41.0, l.cy(), 13.0, 500, if i == 1 { q.text } else { q.dim }, Al::L);
            }
            let c = R::mid(r.r() - 23.0, r.y + 23.0, 34.0, 34.0);
            ui.pen.fill(c, q.v(K::CapR), q.shut);
            ui.pen.line_flat(c.cx() - 5.6, c.cy() - 5.6, c.cx() + 5.6, c.cy() + 5.6, 1.5, C::w(1.0));
            ui.pen.line_flat(c.cx() - 5.6, c.cy() + 5.6, c.cx() + 5.6, c.cy() - 5.6, 1.5, C::w(1.0));
            let g = R::new(r.x + side + 10.0, r.y + 52.0, 486.0, row * 2.0);
            group(&ui.pen, q, g, 2);
            ui.pen.text("A switch", g.x + 18.0, g.y + row / 2.0, 13.5, 500, q.text, Al::L);
            switch(ui, q, id("st-w1"), g.r() - 18.0, g.y + row / 2.0, true, 1.0, 0);
            ui.pen.text("A slider", g.x + 18.0, g.y + row * 1.5, 13.5, 500, q.text, Al::L);
            ui.ghost = true;
            slider(ui, q, id("st-w2"), R::new(g.x, g.y + row, g.w, row), 0.6, (0.0, 1.0, 0.01), "60%");
            button(ui, q, id("st-w3"), R::new(g.x, g.b() + 8.0, g.w + 18.0, 34.0), "A button");
            ui.ghost = false;
            let f = R::new(g.x, g.b() + 8.0, 220.0, 34.0);
            well(&ui.pen, q, f, 0.0);
            ui.pen.text("Something typed", f.x + 14.0, f.cy(), 12.5, 500, q.dim, Al::L);
        });
    }

    fn controls(&mut self, t: &Theme, b: R, src: R) {
        let q = t.on(Area::Pop);
        let k = ((b.w - 40.0) / 620.0).min((b.h - 26.0) / 128.0).min(1.5);
        self.sheet(&q, (b.cx(), b.cy() + 128.0 * k / 2.0), (620.0, 128.0), k, q.rad(K::PopR), b, src, |s, q, r| {
            let ui = &mut s.ui;
            let (up, low) = (r.y + 38.0, r.b() - 38.0);
            // these answer to the mouse, so one can see how they light up
            for i in 0..3u64 {
                let c = R::mid(r.x + 42.0 + i as f32 * 44.0, up, float::CROSS, float::CROSS);
                if i == 1 {
                    ui.pen.fill(c, float::edge(q, float::CROSS), q.shut);
                    float::x_mark(&mut ui.pen, q, c, ink_on(q.shut));
                } else {
                    float::cross(ui, q, sub(id("st-c"), i), c.cx(), c.cy(), 0.9);
                }
            }
            for (i, n) in ["Push me", "Me too"].iter().enumerate() {
                pill(ui, q, sub(id("st-b"), i as u64), R::new(r.x + 24.0 + i as f32 * 98.0, low - 16.0, 90.0, 32.0), n, (i == 0) as u32 as f32);
            }
            let x = r.x + 280.0;
            switch(ui, q, id("st-s1"), x + 42.0, up, true, 1.0, 0);
            switch(ui, q, id("st-s2"), x + 42.0, low, false, 1.0, 0);
            crate::panel::level(ui, q, id("st-l1"), R::new(x + 86.0, up - 2.5, 210.0, 5.0), 0.7, true);
            crate::panel::level(ui, q, id("st-l2"), R::new(x + 86.0, low - 2.5, 210.0, 5.0), 0.3, true);
        });
    }

    fn motion(&mut self, t: &Theme, b: R, src: R) {
        let ms = now();
        let on = (ms.wSecond as u32 * 1000 + ms.wMilliseconds as u32) % 2400 < 1200;
        let q = t.on(Area::Pop);
        let k = ((b.h - 26.0) / 128.0).min((b.w - 40.0) / 620.0).min(1.5);
        self.sheet(&q, (b.cx(), b.cy() + 128.0 * k / 2.0), (620.0, 128.0), k, q.rad(K::PopR), b, src, |s, q, r| {
            let ui = &mut s.ui;
            let x = ui.go(id("st-m1"), on as u32 as f32, SLIDE);
            let run = r.w - 48.0 - 56.0;
            tile_box(&ui.pen, q, R::new(r.x + 24.0, r.y + 14.0, r.w - 48.0, 56.0), q.rad(K::TileR), 0.0);
            let a = R::new(r.x + 24.0 + run * x, r.y + 14.0, 56.0, 56.0);
            ui.pen.fill(a, q.rad(K::TileR), q.accent);
            ui.pen.icon2(LOGO, a.cx(), a.cy(), 24.0, q.on_accent, q.on_accent);
            switch(ui, q, id("st-m2"), r.x + 66.0, r.b() - 30.0, on, 1.0, 0);
            let f = ui.go(id("st-m3"), on as u32 as f32, SOFT);
            bar(&ui.pen, q, R::new(r.x + 90.0, r.b() - 32.5, r.w - 114.0, 5.0), 0.08 + 0.92 * f.clamp(0.0, 1.0));
        });
        self.ui.busy = true;
    }
}

// a clip area inside the one that is there, in real pixels
fn clipped(ui: &Ui, a: R) -> R {
    let q = a.scale_at(ui.scale, 0.0, 0.0);
    match ui.clip {
        Some(c) => {
            let (x, y) = (q.x.max(c.x), q.y.max(c.y));
            R::new(x, y, (q.r().min(c.r()) - x).max(0.0), (q.b().min(c.b()) - y).max(0.0))
        }
        None => q,
    }
}

fn peek_size(t: &Theme) -> (f32, f32) {
    let h = (t.v(K::PeekSize) * 0.9).min(150.0);
    (h * 1.5 + 16.0, h + 50.0)
}

fn shape_rows(w: f32) -> (usize, usize) {
    let n = if w > 780.0 { 10 } else { 5 };
    (n, SHAPES.len().div_ceil(n))
}

// font, text size and speed are a matter of taste, a style leaves them alone
fn keep_words(mut c: Custom, old: &Custom) -> Custom {
    c.n.extend(old.n.iter().filter(|(k, _)| ["text.", "move.", "face.", "coat."].iter().any(|p| k.starts_with(p))).map(|(k, v)| (k.clone(), *v)));
    c.font = old.font.clone();
    c
}

fn with_shape(mut k: [f32; custom::N], shape: usize) -> [f32; custom::N] {
    k[K::IconShape as usize] = shape as f32;
    k
}

fn say(d: &Knob, v: f32) -> String {
    match d.unit {
        Unit::Percent => format!("{:.0}%", v * 100.0),
        Unit::Times => format!("{v:.1}×"),
        Unit::Speed if v > 3.95 => "Off".into(),
        Unit::Speed => format!("{v:.1}×"),
        _ if d.lo < 0.0 => format!("{v:+.0}"),
        _ if d.step < 1.0 => format!("{v:.1}"),
        _ => format!("{v:.0}"),
    }
}

fn small_button(ui: &mut Ui, th: &Theme, k: u64, r: R, s: &str) -> bool {
    ui.hit(k, r);
    let (h, p) = (ui.hover(k), ui.press(k));
    let q = r.grow(-0.8 * p);
    ui.pen.fill(q, th.v(K::WinIn), th.track.a(0.55 + 0.6 * h));
    if th.bevel {
        bevel(&ui.pen, q, p > 0.5);
    }
    ui.pen.text(s, q.cx(), q.cy(), 12.0, 600, th.text, Al::M);
    ui.clicked(k)
}

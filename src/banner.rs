// Our own notification: a glass card in the lower right corner, it does all the one from Windows can do
use crate::{bar::*, custom::*, float::*, geom::*, gfx::*, icons::*, panel::*, pics::Wholes, theme::*, toast, toast::*, ui::*, wallpaper::Rgba, Ev};
use std::{sync::Arc, time::Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::SystemInformation::GetTickCount,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const P: f32 = 16.0;
// room around the card for its shadow
const AIR: f32 = 36.0;

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Body,
    Press(usize),
    Away,
    Menu(usize),
    Mute,
    Settings,
    More,
}

struct Card {
    s: Shown,
    fields: Vec<Field>,
    picks: Vec<String>,
    // number of the choice that is open, and of the field that is typed in
    open: Option<usize>,
    typing: Option<usize>,
    more: bool,
    left: f32,
    from: u32,
    // pushed to the right by the mouse
    x: Spring,
    grab: Option<(f32, bool)>,
    gone: bool,
    pics: Wholes,
}

pub struct Banner {
    pub f: Float,
    card: Option<Card>,
    born: Spring,
    // how much of the height has blur behind it
    soft: f32,
    room: (f32, f32),
    // who had the keyboard before
    before: HWND,
    // the one that was here last
    past: u64,
    // it hangs on the left, so it is pushed away to the left
    left: bool,
    // only there to show what one looks like
    sample: Option<Shown>,
    // how many of our own there were
    count: u64,
}

// numbers of samples begin here, no real one gets that far
const SAMPLE: u64 = 1 << 60;

// corners of what is on the card
pub fn inner(th: &Theme) -> f32 {
    th.v(K::NoteIn)
}

// as much of the text as fits on n lines, and how tall that is
pub fn lines(p: &Pen, s: &str, l: &Look, w: f32) -> (String, f32) {
    let size = p.fit(l.size);
    let tall = |s: &str| p.g.lay(s, size, l.weight, w, true).h;
    let most = tall("Ag") * (l.most.max(1) as f32 + 0.4);
    let all = tall(s);
    if all < most {
        return (s.into(), all);
    }
    let c: Vec<char> = s.chars().take(1500).collect();
    let cut = |n: usize| c[..n].iter().collect::<String>().trim_end().trim_end_matches([',', '.']).to_string() + "…";
    let (mut a, mut b) = (0, c.len());
    while b - a > 1 {
        let m = (a + b) / 2;
        if tall(&cut(m)) < most { a = m } else { b = m }
    }
    let s = cut(a);
    let h = tall(&s);
    (s, h)
}

pub fn text(p: &Pen, th: &Theme, s: &str, l: &Look, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let (s, h) = lines(p, s, l, w);
    if draw {
        let c = if l.dim { th.dim } else { th.text };
        if l.side == 0 || h > l.size * 2.0 {
            p.para(&s, x, y, w, l.size, l.weight, c);
        } else {
            let (x, al) = if l.side == 1 { (x + w / 2.0, Al::M) } else { (x + w, Al::R) };
            p.text(&s, x, y + h / 2.0, l.size, l.weight, c, al);
        }
    }
    h
}

// how tall a picture gets when it is this wide
fn tall(p: Option<&Arc<Rgba>>, w: f32, most: f32) -> f32 {
    p.map(|p| (w * p.h as f32 / p.w.max(1) as f32).min(most).round()).unwrap_or(most * 0.6)
}

fn idle() -> bool {
    let mut l = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut l).as_bool() && GetTickCount().wrapping_sub(l.dwTime) > 20_000 }
}

impl Card {
    fn new(s: Shown) -> Card {
        let field = |i: &Input| {
            let mut f = Field::default();
            f.set(if i.list.is_empty() { &i.value } else { "" });
            f
        };
        Card {
            fields: s.t.inputs.iter().map(field).collect(),
            picks: s.t.inputs.iter().map(|i| i.value.clone()).collect(),
            open: None,
            typing: None,
            more: false,
            left: if s.t.tag == "update" { crate::update::STAYS } else { life(s.t.long) },
            from: unsafe { GetTickCount() },
            x: Spring::at(0.0),
            grab: None,
            gone: false,
            pics: Wholes::default(),
            s,
        }
    }
    fn answers(&self) -> Vec<String> {
        self.s.t.inputs.iter().enumerate().map(|(i, n)| if n.list.is_empty() { self.fields[i].s.clone() } else { self.picks[i].clone() }).collect()
    }

    fn part(&mut self, ui: &Ui, th: &Theme, p: &Part, x: f32, y: f32, w: f32, draw: bool) -> f32 {
        match p {
            Part::Text(s, l) => text(&ui.pen, th, s, l, x, y, w, draw),
            Part::Pic(at, round, small) => {
                let img = picture(at);
                let (iw, h) = match &img {
                    Some(i) if *small || i.w < 64 => {
                        let k = (w / i.w as f32).min(1.0);
                        (i.w as f32 * k, i.h as f32 * k)
                    }
                    i => (w, tall(i.as_ref(), w, 170.0)),
                };
                if draw {
                    let r = R::new(x, y, iw, h);
                    let rad = if *round { iw.min(h) / 2.0 } else { inner(th) };
                    if let Some(i) = &img {
                        self.pics.draw(&ui.pen, i, r, rad);
                    }
                }
                h
            }
            Part::Cols(v) => {
                let all: f32 = v.iter().map(|c| c.0).sum();
                let room = w - 8.0 * (v.len().max(1) - 1) as f32;
                let (mut at, mut most) = (x, 0.0f32);
                for (k, parts) in v {
                    let cw = room * k / all;
                    let mut h = 0.0;
                    for p in parts {
                        h += self.part(ui, th, p, at, y + h, cw, draw) + 2.0;
                    }
                    at += cw + 8.0;
                    most = most.max(h);
                }
                most
            }
            Part::Progress { title, value, right, left } => {
                let mut h = 0.0;
                if !title.is_empty() {
                    h += text(&ui.pen, th, title, &Look { size: 12.5, weight: 600, most: 1, ..Default::default() }, x, y, w, draw) + 7.0;
                }
                if draw {
                    let r = R::new(x, y + h, w, 6.0);
                    let rad = if th.bevel { 0.0 } else { 3.0 };
                    ui.pen.fill(r, rad, th.track);
                    let (a, b) = match value {
                        Some(v) => (0.0, v.clamp(0.0, 1.0)),
                        // a piece that wanders
                        None => {
                            let t = (toast::beat() * 0.55).fract() * 1.35;
                            ((t - 0.35).clamp(0.0, 1.0), t.clamp(0.0, 1.0))
                        }
                    };
                    if b - a > 0.005 {
                        ui.pen.fill(R::new(x + w * a, r.y, (w * (b - a)).max(6.0), r.h), rad, th.accent);
                    }
                    ui.pen.text_max(left, x, y + h + 17.0, 11.5, 500, th.dim, Al::L, w * 0.66);
                    ui.pen.text_max(right, x + w, y + h + 17.0, 11.5, 500, th.dim, Al::R, w * 0.33);
                }
                h + 25.0
            }
        }
    }

    // Everything on the card from top to bottom. Without draw it only says how tall it is
    #[allow(clippy::too_many_arguments)]
    fn flow(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R, near: f32, draw: bool) -> (f32, Option<Hit>) {
        let t = self.s.t.clone();
        let mut hit = None;
        let mut y = r.y;
        if !t.hero.is_empty() {
            let img = picture(&t.hero);
            let h = tall(img.as_ref(), r.w - 12.0, 176.0);
            if draw {
                let q = R::new(r.x + 6.0, r.y + 6.0, r.w - 12.0, h);
                let rad = th.rad(K::NoteR).more(-4.0);
                ui.pen.fill(q, rad, th.track.a(0.6));
                if let Some(i) = &img {
                    self.pics.draw(&ui.pen, i, q, rad);
                }
            }
            y += h + 6.0;
        }

        // who it is from
        let cy = y + 24.0;
        if draw {
            let i = ui.pen.snap(R::mid(r.x + P + 9.0, cy, 18.0, 18.0));
            match picture(&t.icon) {
                Some(p) => self.pics.draw(&ui.pen, &p, i, 4.5),
                None if t.aumid.is_empty() => ui.pen.icon(BELL, i.cx(), i.cy(), 16.0, th.text),
                None => {
                    let path = format!("shell:AppsFolder\\{}", t.aumid);
                    sh.pic(&ui.pen, &format!("note:{}", t.aumid), &t.app, &path, i, 1.0, 1.0);
                }
            }
            let w = r.w - P * 2.0 - 26.0 - CROSS * 2.0 - 12.0;
            let nw = ui.pen.text_max(&t.app, i.r() + 8.0, cy, 11.5, 600, th.dim, Al::L, w - 50.0);
            let old = ago_of(t.at);
            ui.pen.text(&old, i.r() + 8.0 + nw + 8.0, cy, 11.5, 500, th.faint, Al::L);
            let far = inset(th.rad(K::NoteR), 9.0);
            let k = id("note-x");
            if cross(ui, th, k, r.r() - 9.0 - far - CROSS / 2.0, cy, 0.6 + 0.35 * near) {
                hit = Some(Hit::Away);
            }
            let (k, on) = (id("note-more"), self.more as u32 as f32);
            let b = ui.pen.snap(R::mid(r.r() - 9.0 - far - CROSS * 1.5 - 2.0, cy, CROSS, CROSS));
            // our own have nothing in there
            if t.tag.is_empty() {
                ui.hit(k, b);
                let h = ui.hover(k);
                ui.pen.fill(b, edge(th, CROSS), th.hover.a(1.4 * h.max(on)));
                for i in [-1.0, 0.0, 1.0] {
                    ui.pen.dot(b.cx() + i * 5.0, b.cy(), 1.7, th.text.a((0.6 + 0.35 * near).max(h).max(on)));
                }
                if ui.clicked(k) {
                    hit = Some(Hit::More);
                }
            }
        }
        y += 44.0;
        if draw {
            let on = ui.go(id("note-menu"), self.more as u32 as f32, SNAP);
            ui.pen.alpha *= if self.more { on } else { 1.0 - on };
        }

        if self.more {
            // what the menu of the one from Windows has
            let mut rows: Vec<(String, Hit)> = t.menu.iter().enumerate().map(|(i, m)| (m.label.clone(), Hit::Menu(i))).collect();
            rows.push((format!("Turn off notifications from {}", t.app), Hit::Mute));
            rows.push(("Notification settings".into(), Hit::Settings));
            for (i, (s, h)) in rows.into_iter().enumerate() {
                if draw {
                    let q = R::new(r.x + 8.0, y - 2.0, r.w - 16.0, 34.0);
                    let k = sub(id("note-row"), i as u64);
                    glow(ui, th, k, q, inner(th));
                    ui.pen.text_max(&s, r.x + P, q.cy(), 12.5, 500, th.text, Al::L, r.w - P * 2.0);
                    if ui.clicked(k) {
                        hit = Some(h);
                    }
                }
                y += 34.0;
            }
            return (y + 8.0 - r.y, hit);
        }

        // picture on the left, texts next to it
        let logo = if t.logo.is_empty() { 0.0 } else { 46.0 };
        let (x, w) = (r.x + P + if logo > 0.0 { logo + 13.0 } else { 0.0 }, r.w - P * 2.0 - if logo > 0.0 { logo + 13.0 } else { 0.0 });
        let top = y;
        let n = t.parts.iter().take_while(|p| matches!(p, Part::Text(..))).count();
        for p in &t.parts[..n] {
            y += self.part(ui, th, p, x, y, w, draw) + 3.0;
        }
        if !t.via.is_empty() {
            y += text(&ui.pen, th, &t.via, &Look { size: 11.0, weight: 500, dim: true, most: 1, ..Default::default() }, x, y + 1.0, w, draw) + 4.0;
        }
        if logo > 0.0 {
            if draw {
                let q = ui.pen.snap(R::new(r.x + P, top + 1.0, logo, logo));
                let rad = if t.round { logo / 2.0 } else { inner(th) };
                ui.pen.fill(q, rad, th.track.a(0.5));
                if let Some(p) = picture(&t.logo) {
                    self.pics.draw(&ui.pen, &p, q, rad);
                }
            }
            y = y.max(top + logo + 4.0);
        }
        for p in &t.parts[n..] {
            y += 7.0;
            y += self.part(ui, th, p, r.x + P, y, r.w - P * 2.0, draw);
        }

        let (bx, bw) = (r.x + P - 2.0, r.w - P * 2.0 + 4.0);
        let rad = inner(th);
        for (i, n) in t.inputs.iter().enumerate() {
            y += 9.0;
            if !n.title.is_empty() {
                y += text(&ui.pen, th, &n.title, &Look { size: 11.5, weight: 500, dim: true, most: 2, ..Default::default() }, r.x + P, y, bw, draw) + 5.0;
            }
            let q = R::new(bx, y, bw, 36.0);
            let k = sub(id("note-in"), i as u64);
            if n.list.is_empty() {
                let send = t.buttons.iter().position(|b| b.at == Some(i));
                if draw {
                    ui.hit(k, q);
                    let on = ui.go(sub(k, 1), (self.typing == Some(i)) as u32 as f32, SNAP);
                    ui.pen.fill(q, rad, th.track.a(0.55 + 0.2 * ui.pen.alpha * on));
                    ui.pen.stroke(q, rad, 1.0, th.accent.a(0.55 * on));
                    let hint = if n.hint.is_empty() { "Reply" } else { &n.hint };
                    let room = if send.is_some() { 46.0 } else { 12.0 };
                    self.fields[i].draw(ui, th, k, R::new(q.x + 12.0, q.y, q.w - 14.0 - room, q.h), 12.5, hint, self.typing == Some(i));
                    if let Some(b) = send {
                        let c = R::mid(q.r() - 18.0, q.cy(), 28.0, 28.0);
                        let kk = sub(k, 2);
                        ui.hit(kk, c);
                        let h = ui.hover(kk);
                        let full = ui.go(sub(k, 3), !self.fields[i].s.trim().is_empty() as u32 as f32, SNAP);
                        ui.pen.fill(c, rad * 0.8, th.hover.a(h * 1.4).mix(th.accent.a(1.0 - 0.13 * h), full));
                        let ink = th.dim.mix(th.on_accent, full);
                        match picture(&t.buttons[b].pic) {
                            Some(p) if full < 0.5 => self.pics.draw(&ui.pen, &p, R::mid(c.cx(), c.cy(), 16.0, 16.0), 0.0),
                            _ => ui.pen.icon_w(SEND, c.cx(), c.cy(), 15.0, 2.3, ink),
                        }
                        if ui.clicked(kk) {
                            hit = Some(Hit::Press(b));
                        }
                    }
                    if ui.active == k {
                        self.typing = Some(i);
                    }
                }
                y += 36.0;
            } else {
                let now = n.list.iter().find(|l| l.0 == self.picks[i]).map(|l| l.1.as_str()).unwrap_or("");
                if draw {
                    ui.hit(k, q);
                    let h = ui.hover(k);
                    ui.pen.fill(q, rad, th.track.a(0.55 + 0.3 * h));
                    ui.pen.text_max(now, q.x + 12.0, q.cy(), 12.5, 500, th.text, Al::L, q.w - 44.0);
                    let d = if self.open == Some(i) { UP } else { DOWN };
                    ui.pen.icon_w(d, q.r() - 18.0, q.cy(), 13.0, 2.2, th.dim);
                    if ui.clicked(k) {
                        self.open = if self.open == Some(i) { None } else { Some(i) };
                    }
                }
                y += 36.0;
                if self.open == Some(i) {
                    y += 4.0;
                    for (j, (key, name)) in n.list.iter().enumerate() {
                        if draw {
                            let q = R::new(bx, y, bw, 32.0);
                            let kk = sub(k, 20 + j as u64);
                            glow(ui, th, kk, q, rad);
                            ui.pen.text_max(name, q.x + 12.0, q.cy(), 12.5, 500, th.text, Al::L, q.w - 44.0);
                            if *key == self.picks[i] {
                                ui.pen.icon_w(CHECK, q.r() - 18.0, q.cy(), 13.0, 2.3, th.text);
                            }
                            if ui.clicked(kk) {
                                (self.picks[i], self.open) = (key.clone(), None);
                            }
                        }
                        y += 32.0;
                    }
                }
            }
        }

        // next to each other as long as the words fit, else below each other
        let b: Vec<usize> = (0..t.buttons.len()).filter(|i| t.buttons[*i].at.is_none()).collect();
        if !b.is_empty() {
            y += 10.0;
            let n = b.len() as f32;
            let cell = (bw - 6.0 * (n - 1.0)) / n;
            let need = |i: &usize| ui.pen.tw(&t.buttons[*i].label, 12.0, 600) + if t.buttons[*i].pic.is_empty() { 18.0 } else { 42.0 };
            let stack = b.len() > 1 && b.iter().any(|i| need(i) > cell);
            for (j, i) in b.iter().enumerate() {
                let q = if stack { R::new(bx, y + j as f32 * 40.0, bw, 34.0) } else { R::new(bx + j as f32 * (cell + 6.0), y, cell, 34.0) };
                if draw && self.button(ui, th, sub(id("note-b"), *i as u64), q, &t.buttons[*i]) {
                    hit = Some(Hit::Press(*i));
                }
            }
            y += if stack { n * 40.0 - 6.0 } else { 34.0 };
        }
        (y + 14.0 - r.y, hit)
    }

    fn button(&mut self, ui: &mut Ui, th: &Theme, k: u64, r: R, b: &Button) -> bool {
        ui.hit(k, r);
        let (h, p) = (ui.hover(k), ui.press(k));
        let q = r.grow(-0.8 * p);
        let rad = inner(th);
        let (c, ink) = match b.tone {
            1 => (C::hex(0x2f9e5b).mix(C::hex(0x3bb36a), h), C::w(1.0)),
            2 => (C::hex(0xd1454a).mix(C::hex(0xe5575c), h), C::w(1.0)),
            _ => (th.track.a(0.8 + 0.6 * h), th.text),
        };
        ui.pen.fill(q, rad, c);
        if th.bevel {
            bevel(&ui.pen, q, p > 0.5);
        }
        let img = picture(&b.pic);
        let iw = if b.pic.is_empty() { 0.0 } else { 16.0 };
        let gap = if iw > 0.0 && !b.label.is_empty() { 8.0 } else { 0.0 };
        let tw = ui.pen.tw(&b.label, 12.0, 600).min(q.w - 14.0 - iw - gap);
        let x = q.cx() - (iw + gap + tw) / 2.0;
        if let Some(i) = &img {
            let at = ui.pen.snap(R::new(x, q.cy() - 8.0, 16.0, 16.0));
            self.pics.draw(&ui.pen, i, at, 0.0);
        }
        ui.pen.text_max(&b.label, x + iw + gap, q.cy(), 12.0, 600, ink, Al::L, tw + 1.0);
        ui.clicked(k)
    }
}

pub fn ago_of(at: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    match now.saturating_sub(at) {
        0..=59 => "now".into(),
        s @ 60..=3599 => format!("{} min", s / 60),
        s @ 3600..=86399 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86400),
    }
}

impl Banner {
    pub fn new(sh: &Shared) -> Result<Banner> {
        Ok(Banner { f: Float::new(sh)?, card: None, soft: 0.0, born: Spring::at(0.0), room: (0.0, 0.0), before: HWND::default(), past: 0, left: false, sample: None, count: 0 })
    }

    // something is new on the banner of Windows
    pub fn news(&mut self) {
        self.f.dirty = true;
    }

    pub fn show_sample(&mut self) {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if let (Some(_), Some(c)) = (&self.sample, &mut self.card) {
            c.left = life(false);
            return;
        }
        let t = Toast {
            app: "Edgelume".into(),
            at,
            parts: vec![Part::Text("Movie night at Sam's".into(), Look { size: 14.0, weight: 600, most: 2, ..Default::default() }), Part::Text("Starts in 20 minutes, bring some snacks".into(), Look { size: 12.5, weight: 500, dim: true, most: 4, ..Default::default() })],
            buttons: ["On my way", "Later"].map(|l| Button { label: l.into(), ..Default::default() }).to_vec(),
            ..Default::default()
        };
        self.sample = Some(Shown { n: SAMPLE + self.past % SAMPLE + 1, rev: 0, t: Arc::new(t) });
        self.f.dirty = true;
    }

    // sends the card away and says so
    fn done(&mut self, d: Do) {
        // first the keyboard, then the order
        self.free_keys();
        if let Some(c) = &mut self.card {
            if c.s.n > SAMPLE {
                answered(&c.s.t.tag, &d);
                self.sample = None;
            } else {
                order(c.s.n, d);
            }
            c.gone = true;
        }
        self.f.dirty = true;
    }

    fn take_keys(&mut self) {
        if crate::unseen() || self.f.hwnd == unsafe { GetForegroundWindow() } {
            return;
        }
        unsafe {
            self.before = GetForegroundWindow();
            fresh_input();
            let _ = SetForegroundWindow(self.f.hwnd);
        }
    }
    fn free_keys(&mut self) {
        let to = std::mem::take(&mut self.before);
        unsafe {
            if !to.is_invalid() && GetForegroundWindow() == self.f.hwnd && IsWindow(Some(to)).as_bool() {
                fresh_input();
                let _ = SetForegroundWindow(to);
            }
        }
    }

    pub fn event(&mut self, e: &Ev) {
        self.f.mouse(e);
        let Some(c) = &mut self.card else { return };
        let x = self.f.ui.mouse_at().0 * if self.left { -1.0 } else { 1.0 };
        match e.msg {
            WM_LBUTTONDOWN if self.f.ui.active == id("note") => c.grab = Some((x, false)),
            WM_MOUSEMOVE => {
                if let Some((from, moved)) = &mut c.grab {
                    *moved |= (x - *from).abs() > 6.0;
                    if *moved {
                        c.x = Spring::at((x - *from).max(0.0));
                    }
                }
            }
            WM_LBUTTONUP => {
                if let Some((_, true)) = c.grab.take() {
                    self.f.ui.click = 0;
                    if c.x.x > 70.0 {
                        self.done(Do::Away);
                    }
                }
            }
            WM_KILLFOCUS => c.typing = None,
            _ => {}
        }
    }

    pub fn soon(&self) -> bool {
        self.f.on
    }
    pub fn wants(&self) -> bool {
        let old = self.f.on && self.f.last.elapsed().as_millis() > 100;
        self.f.dirty || old || self.sample.is_none() && has_own()
    }

    pub fn frame(&mut self, sh: &mut Shared) {
        let th = sh.th.on(Area::Note);
        sh.ink = (th.text, th.track);
        let (wide, away, place) = (th.v(K::NoteWide).round(), th.v(K::NoteAway), th.pick(K::NotePlace));
        // where it hangs: at the top or not, and -1 left, 0 middle, 1 right
        let (up, side) = (place > 2, 1.0 - (place % 3) as f32);
        if self.sample.is_none() && self.card.is_none() {
            if let Some(t) = next_own() {
                self.count += 1;
                self.sample = Some(Shown { n: SAMPLE + (1 << 40) + self.count, rev: 0, t: Arc::new(t) });
            }
        }
        // Windows keeps the old one for a moment after a click
        let now = current().filter(|s| s.n != self.past).or(self.sample.clone());
        // another one waits until this one is gone
        match (&mut self.card, now) {
            (Some(c), Some(s)) if s.n == c.s.n => {
                if s.rev != c.s.rev {
                    let same = s.t.inputs == c.s.t.inputs;
                    c.left = life(s.t.long);
                    c.s = s;
                    if !same {
                        let n = Card::new(c.s.clone());
                        (c.fields, c.picks, c.open, c.typing) = (n.fields, n.picks, None, None);
                    }
                }
            }
            (Some(c), _) => c.gone = true,
            (None, Some(s)) => {
                self.card = Some(Card::new(s));
                self.born = Spring::at(0.0);
                self.f.ui.left();
                self.room = self.f.choose(HMONITOR::default());
            }
            (None, None) => {
                self.f.dirty = false;
                self.f.show(false);
                return;
            }
        }
        let Some(mut c) = self.card.take() else { return };
        let old = Instant::now().duration_since(self.f.last).as_secs_f32();

        // typed keys
        if let Some(i) = c.typing.filter(|i| *i < c.fields.len()) {
            self.take_keys();
            c.fields[i].feed(&mut self.f.ui, 2000);
        }
        let mut key = None;
        for k in std::mem::take(&mut self.f.ui.keys) {
            match VIRTUAL_KEY(k & 255) {
                VK_RETURN => key = Some(VK_RETURN),
                VK_ESCAPE => key = Some(VK_ESCAPE),
                _ => {}
            }
        }

        // the menu takes the place of the text, so the card stays as tall as it was and the button under the mouse
        let more = std::mem::replace(&mut c.more, false);
        let none = R::new(0.0, 0.0, wide, 0.0);
        let mut tall = c.flow(&mut self.f.ui, sh, &th, none, 0.0, false).0;
        c.more = more;
        if more {
            tall = tall.max(c.flow(&mut self.f.ui, sh, &th, none, 0.0, false).0);
        }
        let feel = Feel(6.0, 1.0);
        let dt = old.clamp(0.001, 0.033);
        self.f.ui.dt = dt;
        let fresh = self.born.x < 0.02;
        let h = if fresh { self.f.ui.go_from(id("note-h"), tall, tall, feel) } else { self.f.ui.go(id("note-h"), tall, feel) };

        // the lower right corner of the main screen, above the bar
        let k = self.f.ui.scale;
        let mut work = RECT::default();
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut work as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        }
        let low = if crate::unseen() { self.room.1 - 70.0 } else { (work.bottom - self.f.mon.top) as f32 / k };
        let fw = wide + AIR * 2.0;
        // never smaller while it is there, so nothing jumps
        let most = if self.f.on { (self.f.surf.h as f32 / k).max(tall + AIR * 2.0) } else { tall + AIR * 2.0 };
        let fh = most.max(h + AIR * 2.0).min(self.room.1);
        let left = (self.room.0 - wide) / 2.0 + side * ((self.room.0 - wide) / 2.0 - away) - AIR;
        self.f.place(left, if up { away - AIR } else { low - away + AIR - fh }, fw, fh);

        self.f.begin();
        self.f.ui.busy |= self.born.step(!c.gone as u32 as f32, if c.gone { Feel(9.0, 1.0) } else { Feel(5.5, 1.0) }, dt);
        if c.grab.is_none() {
            let to = if c.gone && c.x.x > 70.0 { wide } else { 0.0 };
            self.f.ui.busy |= c.x.step(to, Feel(5.0, 1.0), dt);
        }
        let a = (self.born.x * (1.0 - c.x.x / wide)).clamp(0.0, 1.0);
        // it leaves to the side where it hangs
        self.left = side < 0.0;
        let push = if self.left { -c.x.x } else { c.x.x };
        let r = R::new(AIR + push, if up { AIR } else { fh - AIR - h }, wide, h);
        let rad = th.rad(K::NoteR);
        // resizing the blur is slow, so it changes once and not with every picture
        self.soft = if fresh || (h - tall).abs() < 0.6 { h } else { self.soft.min(tall) };
        self.f.glass(&th, sh.to.glass, r, R::new(r.x, if up { r.y } else { r.b() - self.soft }, r.w, self.soft), rad, a);
        self.f.ui.pen.alpha = a;
        self.f.ui.ghost = c.gone;
        let main = id("note");
        self.f.ui.hit(main, r);
        let inside = !c.gone && r.has(self.f.ui.mouse_at());
        let near = self.f.ui.go(id("note-near"), inside as u32 as f32, SNAP);
        self.f.ui.pen.clip_round(r, rad);
        let typed = c.typing;
        let mut hit = c.flow(&mut self.f.ui, sh, &th, r, near, true).1;
        self.f.ui.pen.alpha = a;
        self.f.ui.pen.unclip_round();
        if c.typing.is_some() && typed != c.typing {
            self.f.ui.busy = true;
        }
        if self.f.ui.clicked(main) {
            if c.open.is_some() || c.more {
                (c.open, c.more) = (None, false);
            } else if c.typing.is_some() {
                c.typing = None;
                self.free_keys();
            } else {
                hit = Some(Hit::Body);
            }
        }
        match key {
            Some(VK_RETURN) if c.typing.is_some() => {
                let i = c.typing;
                let v = &c.s.t.buttons;
                hit = v.iter().position(|b| b.at == i).or(v.iter().position(|b| b.at.is_none())).map(Hit::Press);
            }
            Some(VK_ESCAPE) => {
                (c.typing, c.open, c.more) = (None, None, false);
                self.free_keys();
            }
            _ => {}
        }

        // it leaves by itself, but not while somebody is busy with it or away from the PC
        let waits = c.s.t.stays() || inside || c.grab.is_some() || c.typing.is_some() || c.open.is_some() || c.more || (c.s.n < SAMPLE || !c.s.t.tag.is_empty()) && idle();
        if !waits && !c.gone && !crate::unseen() {
            c.left -= old.min(0.5) / if c.s.t.tag == "update" { 1.0 } else { th.v(K::NoteStay) };
            if c.left <= 0.0 && c.from != unsafe { GetTickCount() } {
                hit = Some(Hit::Away);
            }
        }
        let moves = c.s.t.parts.iter().any(|p| matches!(p, Part::Progress { value: None, .. }));
        self.f.ui.busy |= moves;
        self.f.ui.ghost = false;
        self.f.end();
        #[cfg(debug_assertions)]
        crate::hits([].into_iter(), self.f.ui.all());
        let out = c.gone && a < 0.03;
        let new = !self.f.on;
        self.f.show(!out);
        if new && !out {
            self.f.raise();
        }
        let answers = c.answers();
        let n = c.s.n;
        self.card = (!out).then_some(c);
        if out {
            // the next one may be waiting already
            self.past = n;
            self.f.dirty = true;
        }
        match hit {
            Some(Hit::Body) => self.done(Do::Body),
            Some(Hit::Press(i)) => self.done(Do::Press(i, answers)),
            Some(Hit::Away) => self.done(Do::Away),
            Some(Hit::Menu(i)) => self.done(Do::Menu(i)),
            Some(Hit::Mute) => self.done(Do::Mute),
            Some(Hit::Settings) => {
                crate::apps::run("ms-settings:notifications");
                self.done(Do::Away);
            }
            Some(Hit::More) => {
                if let Some(c) = &mut self.card {
                    c.more ^= true;
                }
                self.f.dirty = true;
            }
            None => {}
        }
    }
}

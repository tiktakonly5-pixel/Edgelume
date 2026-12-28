// What all the bigger panels above the bar are made of
use crate::{bar::*, custom::*, geom::*, gfx::*, icons::*, pops::*, theme::*, ui::*, widgets::*};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Instant,
};
use windows::Win32::System::Com::*;

pub trait Panel {
    fn kind(&self) -> PopKind;
    // takes the keyboard while it is open
    fn typing(&self) -> bool {
        false
    }
    // tall = the most there is room for
    fn size(&mut self, ui: &Ui, sh: &Shared, tall: f32) -> (f32, f32);
    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act>;
}

// A worker that only lives while its panel is open
pub struct Watch(Mutex<Option<Instant>>, AtomicBool);

impl Watch {
    pub const fn new() -> Watch {
        Watch(Mutex::new(None), AtomicBool::new(false))
    }
    // the panel calls this with every frame
    pub fn keep(&'static self, f: fn()) {
        *self.0.lock().unwrap() = Some(Instant::now());
        if self.1.swap(true, Ordering::Relaxed) {
            return;
        }
        struct Done(&'static AtomicBool);
        impl Drop for Done {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Relaxed);
            }
        }
        std::thread::spawn(move || {
            let _done = Done(&self.1);
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            f()
        });
    }
    pub fn touch(&self) {
        *self.0.lock().unwrap() = Some(Instant::now());
    }
    pub fn open(&self) -> bool {
        self.0.lock().unwrap().is_some_and(|t| t.elapsed().as_secs_f32() < 1.5)
    }
}

// name of a panel at its top
pub fn title(ui: &mut Ui, th: &Theme, r: R, s: &str) {
    ui.pen.text(s, r.x + 20.0, r.y + 28.0, 15.0, 600, th.text, Al::L);
}
// small heading over a part of a panel
pub fn part(ui: &mut Ui, th: &Theme, x: f32, y: f32, s: &str) {
    ui.pen.text(s, x, y, 11.5, 600, th.dim, Al::L);
}

// something clickable with a soft plate under the mouse
pub fn glow(ui: &mut Ui, th: &Theme, k: u64, r: R, rad: f32) -> f32 {
    ui.hit(k, r);
    let h = ui.hover(k);
    ui.pen.fill(r, rad, th.hover.a(h * 1.3));
    h
}

pub fn soft(th: &Theme, k: f32) -> f32 {
    th.tr * k
}
// for words about something that went wrong
pub fn red(th: &Theme) -> C {
    C::hex(if th.light || th.bevel { 0xc4303a } else { 0xff7a70 })
}

pub fn pill(ui: &mut Ui, th: &Theme, k: u64, r: R, s: &str, strong: f32) -> bool {
    ui.hit(k, r);
    let (h, p) = (ui.hover(k), ui.press(k));
    let q = r.grow(-0.8 * p);
    let rad = th.v(K::BtnR).min(r.h / 2.0);
    ui.pen.fill(q, rad, th.track.a(0.8 + 0.6 * h).mix(th.accent.a(1.0 - 0.13 * h), strong));
    if th.bevel {
        bevel(&ui.pen, q, p > 0.5);
    }
    ui.pen.text_max(s, q.cx(), q.cy(), 12.0, 600, th.text.mix(th.on_accent, strong), Al::M, q.w - 12.0);
    ui.clicked(k)
}
pub fn pill_w(ui: &Ui, s: &str) -> f32 {
    (ui.pen.tw(s, 12.0, 600) + 28.0).round()
}

// a slider without a label. Returns the new value while it is dragged
pub fn level(ui: &mut Ui, th: &Theme, k: u64, b: R, v: f32, on: bool) -> Option<f32> {
    ui.hit(k, R::new(b.x - 9.0, b.cy() - 14.0, b.w + 18.0, 28.0));
    let h = ui.hover(k).max((ui.active == k) as u32 as f32);
    let mut v = v.clamp(0.0, 1.0);
    let mut out = None;
    if ui.active == k {
        let n = ((ui.mouse_at().0 - b.x) / b.w).clamp(0.0, 1.0);
        if (n - v).abs() > 0.004 {
            out = Some(n);
        }
        v = n;
    }
    let f = ui.go(sub(k, 1), v, Feel(9.0, 1.0)).clamp(0.0, 1.0);
    let a = ui.go(sub(k, 2), if on { 1.0 } else { 0.45 }, SNAP);
    let was = ui.pen.alpha;
    ui.pen.alpha *= a;
    bar(&ui.pen, th, b, f);
    if th.bevel {
        let q = R::mid(b.x + b.w * f, b.cy(), 10.0, 18.0);
        ui.pen.fill(q, 0.0, C::hex(0xc0c0c0));
        bevel(&ui.pen, q, false);
    } else {
        ui.pen.alpha = was;
        let s = 14.0 + 2.5 * h;
        let c = th.track.a(1.0).mix(th.accent, a);
        ui.pen.fill(R::mid(b.x + b.w * f, b.cy(), s, s), s / 2.0 * th.v(K::SlideR), C(c.0, c.1, c.2, 1.0));
    }
    ui.pen.alpha = was;
    out
}

// draw part of a panel with less opacity, and without taking clicks when it is on its way out
pub fn faded(ui: &mut Ui, a: f32, live: bool, f: impl FnOnce(&mut Ui)) {
    if a < 0.01 {
        return;
    }
    let (was, ghost) = (ui.pen.alpha, ui.ghost);
    ui.pen.alpha *= a.min(1.0);
    ui.ghost |= !live;
    f(ui);
    (ui.pen.alpha, ui.ghost) = (was, ghost);
}

// icon button with a name that shows up when the mouse rests on it
#[derive(Default)]
pub struct Tips(Option<(u64, R, String)>);

impl Tips {
    pub fn add(&mut self, ui: &mut Ui, k: u64, at: R, s: &str) {
        if ui.over(k) && ui.active == 0 && !s.is_empty() {
            if ui.rest() > 0.4 {
                self.0 = Some((k, at, s.into()));
            } else {
                ui.later = true;
            }
        }
    }
    pub fn draw(self, ui: &mut Ui, th: &Theme, b: R) {
        let Some((k, at, s)) = self.0 else { return };
        let w = ui.pen.tw(&s, 11.5, 500).min(b.w - 40.0) + 20.0;
        let x = at.cx().clamp(b.x + w / 2.0 + 6.0, (b.r() - w / 2.0 - 6.0).max(b.x + w / 2.0 + 6.0));
        let up = at.y - 34.0 > b.y;
        let a = ui.go_from(sub(k, 88), 0.0, 1.0, SNAP);
        let y = if up { at.y - 19.0 + 4.0 * (1.0 - a) } else { at.b() + 19.0 - 4.0 * (1.0 - a) };
        let was = ui.pen.alpha;
        ui.pen.alpha *= a;
        let r = R::mid(x, y, w, 26.0);
        float(ui, th, r, soft(th, 0.62));
        ui.pen.text_max(&s, r.cx(), r.cy(), 11.5, 500, th.text, Al::M, w - 16.0);
        ui.pen.alpha = was;
    }
}

// a small solid plate that lies on top of a panel
pub fn float(ui: &mut Ui, th: &Theme, r: R, rad: f32) {
    let a = ui.pen.alpha;
    ui.pen.shadow(r, rad, 16.0, 6.0, 0.5 * if th.bevel { 0.0 } else { a });
    let base = if th.light { th.pop } else { th.pop.mix(C::w(1.0), 0.09) };
    ui.pen.fill(r, rad, C(base.0, base.1, base.2, 1.0));
    if th.bevel {
        bevel(&ui.pen, r, false);
    } else {
        ui.pen.stroke(r, rad, 1.0, th.track);
    }
}

// a menu inside a panel
pub struct Sheet {
    x: f32,
    y: f32,
    pub rows: Vec<Entry>,
    born: Spring,
    armed: usize,
    gone: bool,
}

impl Sheet {
    pub fn new(at: (f32, f32), rows: Vec<Entry>) -> Sheet {
        Sheet { x: at.0, y: at.1, rows, born: Spring::at(0.0), armed: usize::MAX, gone: false }
    }
    // false = it is gone and can be dropped
    pub fn draw(&mut self, ui: &mut Ui, th: &Theme, b: R) -> (bool, Option<MenuAct>) {
        let dt = ui.dt;
        ui.busy |= self.born.step(if self.gone { 0.0 } else { 1.0 }, if self.gone { Feel(6.5, 1.0) } else { Feel(5.0, 0.85) }, dt);
        let t = self.born.x;
        if self.gone && t < 0.02 {
            return (false, None);
        }
        let k0 = id("sheet");
        if !self.gone {
            // everything around the menu only closes it
            ui.hit(k0, b);
            if ui.clicked(k0) || ui.rclick != 0 {
                self.gone = true;
            }
            if let Some(i) = ui.keys.iter().position(|k| *k == 27) {
                ui.keys.remove(i);
                self.gone = true;
            }
        }
        let wide = self.rows.iter().map(|r| ui.pen.tw(&r.label, 12.5, 500)).fold(0.0, f32::max).max(110.0) + 62.0;
        let w = wide.min(b.w - 24.0).round();
        let h = self.rows.iter().map(|r| if r.label.is_empty() { 9.0 } else { 32.0 }).sum::<f32>() + 10.0;
        let x = self.x.clamp(b.x + 8.0, (b.r() - w - 8.0).max(b.x + 8.0));
        let down = self.y + h < b.b() - 8.0;
        let y = if down { self.y } else { (self.y - h).max(b.y + 8.0) };
        let r = R::new(x, y, w, h);
        let was = (ui.pen.alpha, ui.ghost);
        ui.pen.alpha *= t.clamp(0.0, 1.0);
        ui.ghost |= self.gone;
        ui.pen.push(0.94 + 0.06 * t, self.x.clamp(r.x, r.r()), if down { r.y } else { r.b() }, 0.0, 0.0);
        ui.hit(sub(k0, 999), r);
        float(ui, th, r, soft(th, 0.95));
        let mut out = None;
        let mut y = r.y + 5.0;
        for i in 0..self.rows.len() {
            let m = self.rows[i].clone();
            if m.label.is_empty() {
                ui.pen.fill(R::new(r.x + 12.0, y + 4.0, r.w - 24.0, 1.0), 0.0, th.track.a(0.7));
                y += 9.0;
                continue;
            }
            let q = R::new(r.x + 5.0, y, r.w - 10.0, 32.0);
            if let Some(a) = menu_row(ui, th, sub(k0, i as u64), q, &m, soft(th, 0.62), self.armed == i) {
                if a {
                    out = Some(m.act.clone());
                    self.gone = true;
                } else {
                    self.armed = i;
                }
            }
            y += 32.0;
        }
        ui.pen.pop();
        (ui.pen.alpha, ui.ghost) = was;
        (true, out)
    }
}

// one line of a menu. Some(true) = do it, Some(false) = risky, ask first
pub fn menu_row(ui: &mut Ui, th: &Theme, k: u64, q: R, m: &Entry, rad: f32, armed: bool) -> Option<bool> {
    ui.hit(k, q);
    let h = ui.hover(k);
    let (fill, ink) = if th.bevel { (th.accent.a(h), th.text.mix(th.on_accent, h)) } else { (th.hover.a(h * 1.4), th.text) };
    ui.pen.fill(q, rad, fill);
    ui.pen.icon_w(m.icon, q.x + 18.0, q.cy(), 15.0, 2.0, ink.a(0.9));
    let s = if armed { format!("Click again: {}", m.label.to_lowercase()) } else { m.label.clone() };
    ui.pen.text_max(&s, q.x + 36.0, q.cy(), 12.5, 500, ink, Al::L, q.w - 46.0);
    ui.clicked(k).then(|| armed || !m.act.risky())
}

// a line with an icon that leads somewhere, at the bottom of a panel
pub fn link(ui: &mut Ui, th: &Theme, k: u64, r: R, icon: &'static str, s: &str) -> bool {
    let h = glow(ui, th, k, r, soft(th, 0.72));
    let c = th.dim.mix(th.text, h);
    ui.pen.icon_w(icon, r.x + 18.0, r.cy(), 15.0, 1.9, c);
    ui.pen.text(s, r.x + 36.0, r.cy(), 12.5, 500, c, Al::L);
    ui.pen.icon_w(RIGHT, r.r() - 16.0 + h * 1.5, r.cy(), 11.0, 2.4, c);
    ui.clicked(k)
}

pub fn flip(ui: &mut Ui, th: &Theme, k: u64, right: f32, cy: f32, on: bool, live: bool) -> bool {
    let over = sub(k, 3);
    if live {
        ui.hit(over, R::new(right - 46.0, cy - 15.0, 50.0, 30.0));
    }
    let a = ui.go(sub(k, 7), if live { 1.0 } else { 0.4 }, SNAP);
    crate::settings::switch(ui, th, k, right, cy, on, a, over);
    ui.clicked(over)
}

// three dots that breathe while something is going on
pub fn waiting(ui: &mut Ui, x: f32, y: f32, c: C, since: std::time::Instant) {
    let t = since.elapsed().as_secs_f32();
    for i in 0..3 {
        let a = ((t * 5.0 - i as f32 * 0.7).sin() * 0.5 + 0.5) * 0.75 + 0.25;
        ui.pen.dot(x + (i as f32 - 1.0) * 7.0, y, 2.1, c.a(a));
    }
    ui.busy = true;
}

pub fn ago(secs: u64) -> String {
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86399 => format!("{} h ago", secs / 3600),
        86400..=172799 => "yesterday".into(),
        _ => format!("{} days ago", secs / 86400),
    }
}

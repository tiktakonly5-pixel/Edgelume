use crate::{geom::*, gfx::*, theme::*};
use std::{collections::HashMap, time::Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub fn id(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}
pub fn sub(a: u64, n: u64) -> u64 {
    (a ^ (n + 1).wrapping_mul(0x9e3779b97f4a7c15)).wrapping_mul(0x100000001b3)
}

pub struct Ui {
    pub pen: Pen,
    pub mouse: (f32, f32),
    pub inside: bool,
    pub hot: u64,
    pub active: u64,
    pub click: u64,
    pub rclick: u64,
    pub mclick: u64,
    pub wheel: f32,
    pub text: String,
    pub keys: Vec<u16>,
    pub dt: f32,
    pub busy: bool,
    // draw again soon, but not at full speed
    pub later: bool,
    pub scale: f32,
    pub clip: Option<R>,
    pub ghost: bool,
    since: (u64, Instant),
    hits: Vec<(R, u64)>,
    old: Vec<(R, u64)>,
    anim: HashMap<u64, (Spring, bool)>,
    digits: HashMap<u64, (char, char)>,
    words: HashMap<u64, (String, String)>,
}

impl Ui {
    pub fn new(pen: Pen, scale: f32) -> Ui {
        Ui {
            pen,
            mouse: (-1.0e4, -1.0e4),
            inside: false,
            hot: 0,
            active: 0,
            click: 0,
            rclick: 0,
            mclick: 0,
            wheel: 0.0,
            text: String::new(),
            keys: vec![],
            dt: 0.0,
            busy: false,
            later: false,
            scale,
            clip: None,
            ghost: false,
            since: (0, Instant::now()),
            hits: vec![],
            old: vec![],
            anim: HashMap::new(),
            digits: HashMap::new(),
            words: HashMap::new(),
        }
    }

    #[cfg(debug_assertions)]
    pub fn all(&self) -> &[(R, u64)] {
        &self.old
    }

    pub fn begin(&mut self, dt: f32) {
        self.dt = dt;
        self.busy = false;
        self.later = false;
        self.hits.clear();
        self.clip = None;
        self.pen.reset(self.scale);
    }
    // whole = everything was drawn. Else what wasn't is still there
    pub fn end(&mut self, whole: bool) {
        std::mem::swap(&mut self.hits, &mut self.old);
        if whole {
            self.anim.retain(|_, a| std::mem::take(&mut a.1));
        }
        self.click = 0;
        self.rclick = 0;
        self.mclick = 0;
        self.wheel = 0.0;
        self.text.clear();
        self.keys.clear();
        let h = self.pick(self.mouse);
        if h != self.hot {
            self.hot = h;
            self.busy = true;
        }
        if self.hot != self.since.0 {
            self.since = (self.hot, Instant::now());
        }
    }
    // seconds the mouse has been on the same thing
    pub fn rest(&self) -> f32 {
        if self.since.0 == self.hot { self.since.1.elapsed().as_secs_f32() } else { 0.0 }
    }

    fn pick(&self, p: (f32, f32)) -> u64 {
        if !self.inside {
            return 0;
        }
        self.old.iter().rev().find(|h| h.0.has(p)).map(|h| h.1).unwrap_or(0)
    }

    // mouse input comes in real pixels
    pub fn moved(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        self.inside = true;
        self.hot = self.pick(self.mouse);
    }
    pub fn left(&mut self) {
        self.inside = false;
        self.hot = 0;
        self.mouse = (-1.0e4, -1.0e4);
    }
    pub fn pressed(&mut self) {
        self.active = self.hot;
    }
    pub fn released(&mut self) {
        if self.active != 0 && self.active == self.hot {
            self.click = self.active;
        }
        self.active = 0;
    }
    pub fn mouse_at(&self) -> (f32, f32) {
        (self.mouse.0 / self.scale, self.mouse.1 / self.scale)
    }

    pub fn hit(&mut self, id: u64, r: R) {
        if self.ghost {
            return;
        }
        let m = self.pen.at();
        let mut q = R::new(r.x * m.M11 + m.M31, r.y * m.M22 + m.M32, r.w * m.M11, r.h * m.M22);
        if let Some(c) = self.clip {
            let (x0, y0, x1, y1) = (q.x.max(c.x), q.y.max(c.y), q.r().min(c.r()), q.b().min(c.b()));
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            q = R::new(x0, y0, x1 - x0, y1 - y0);
        }
        self.hits.push((q, id));
    }
    // what can be clicked in something that isn't drawn this time
    pub fn hits_from(&self, n: usize) -> Vec<(R, u64)> {
        self.hits[n..].to_vec()
    }
    pub fn count(&self) -> usize {
        self.hits.len()
    }
    pub fn again(&mut self, hits: &[(R, u64)]) {
        self.hits.extend_from_slice(hits);
    }
    pub fn over(&self, id: u64) -> bool {
        self.hot == id && (self.active == 0 || self.active == id)
    }
    pub fn go(&mut self, id: u64, target: f32, feel: Feel) -> f32 {
        let dt = self.dt;
        let e = self.anim.entry(id).or_insert((Spring::at(target), true));
        e.1 = true;
        if e.0.step(target, feel, dt) {
            self.busy = true;
        }
        e.0.x
    }
    // like go, but starts from `from` the first time
    pub fn go_from(&mut self, id: u64, from: f32, target: f32, feel: Feel) -> f32 {
        self.anim.entry(id).or_insert((Spring::at(from), true));
        self.go(id, target, feel)
    }
    pub fn hover(&mut self, id: u64) -> f32 {
        let t = self.over(id) as u32 as f32;
        self.go(sub(id, 901), t, SNAP)
    }
    pub fn press(&mut self, id: u64) -> f32 {
        let t = (self.active == id && self.hot == id) as u32 as f32;
        self.go(sub(id, 902), t, SNAP)
    }
    pub fn clicked(&mut self, id: u64) -> bool {
        if self.click == id {
            self.click = 0;
            return true;
        }
        false
    }

    // the wheel goes through a list, round and round
    pub fn wheel_to(&mut self, at: &mut usize, n: usize) {
        if self.wheel != 0.0 && n > 0 {
            *at = (*at + if self.wheel < 0.0 { 1 } else { n - 1 }) % n;
            self.wheel = 0.0;
            self.busy = true;
        }
    }

    // what stood there before s, and how far the change has come, 0 to 1
    pub fn since(&mut self, id: u64, s: &str, feel: Feel) -> (String, f32) {
        let e = self.words.entry(id).or_insert_with(|| (s.into(), s.into()));
        if e.1 != s {
            *e = (std::mem::take(&mut e.1), s.into());
            self.anim.insert(id, (Spring::at(0.0), true));
        }
        let old = e.0.clone();
        (old, self.go(id, 1.0, feel))
    }

    // digits roll when they change, everything else stays put
    pub fn roll(&mut self, id: u64, s: &str, x: f32, cy: f32, size: f32, weight: u16, c: C) -> f32 {
        let cell = self.pen.tw("0", size, weight);
        let mut at = x;
        for (i, ch) in s.chars().enumerate() {
            if !ch.is_ascii_digit() {
                at += self.pen.text(&ch.to_string(), at, cy - if ch == ':' { size * 0.07 } else { 0.0 }, size, weight, c, Al::L);
                continue;
            }
            let k = sub(id, i as u64);
            let e = self.digits.entry(k).or_insert((ch, ch));
            if e.1 != ch {
                *e = (e.1, ch);
                self.anim.insert(k, (Spring { x: 0.0, v: 0.0 }, true));
            }
            let (old, new) = *e;
            // nobody sees the last hundredths of a pixel
            if let Some(a) = self.anim.get_mut(&k).filter(|a| a.0.x > 0.995) {
                a.0 = Spring::at(1.0);
            }
            let t = self.go(k, 1.0, SNAP);
            let mid = at + cell / 2.0;
            if t >= 0.995 || old == new {
                self.pen.text(&new.to_string(), mid, cy, size, weight, c, Al::M);
            } else {
                let d = size * 0.55;
                self.pen.text(&old.to_string(), mid, cy - d * t, size, weight, c.a((1.0 - t * 1.6).max(0.0)), Al::M);
                self.pen.text(&new.to_string(), mid, cy + d * (1.0 - t), size, weight, c.a((t * 1.6 - 0.6).max(0.0)), Al::M);
            }
            at += cell;
        }
        at - x
    }
}

// held keys come along with the key code
pub const CTRL: u16 = 256;
pub const SHIFT: u16 = 512;

pub fn key_with_mods(k: u16) -> u16 {
    let down = |v: VIRTUAL_KEY| unsafe { GetKeyState(v.0 as i32) } < 0;
    k | if down(VK_CONTROL) && !down(VK_MENU) { CTRL } else { 0 } | if down(VK_SHIFT) { SHIFT } else { 0 }
}

// one line of typed text
#[derive(Clone, Default)]
pub struct Field {
    pub s: String,
    pub secret: bool,
    at: usize,
    all: bool,
    off: f32,
    typed: Option<Instant>,
}

impl Field {
    pub fn secret() -> Field {
        Field { secret: true, ..Default::default() }
    }
    pub fn set(&mut self, s: &str) {
        self.s = s.into();
        self.at = s.chars().count();
        self.all = false;
        self.off = 0.0;
    }

    pub fn select(&mut self) {
        self.all = !self.s.is_empty();
    }

    // Takes what was typed. Keys it has no use for stay in ui.keys. True = the text is a new one
    pub fn feed(&mut self, ui: &mut Ui, max: usize) -> bool {
        let mut add: String = std::mem::take(&mut ui.text).chars().filter(|c| !c.is_control()).collect();
        let mut c: Vec<char> = self.s.chars().collect();
        self.at = self.at.min(c.len());
        for k in std::mem::take(&mut ui.keys) {
            let ctrl = k & CTRL != 0;
            let word = |at: usize| {
                let mut i = at;
                while i > 0 && c[i - 1] == ' ' {
                    i -= 1;
                }
                while i > 0 && c[i - 1] != ' ' {
                    i -= 1;
                }
                i
            };
            match VIRTUAL_KEY(k & 255) {
                VK_BACK | VK_DELETE if self.all => {
                    c.clear();
                    self.at = 0;
                }
                VK_BACK if self.at > 0 => {
                    let from = if ctrl { word(self.at) } else { self.at - 1 };
                    c.drain(from..self.at);
                    self.at = from;
                }
                VK_DELETE if self.at < c.len() => drop(c.remove(self.at)),
                VK_LEFT if !c.is_empty() => self.at = if self.all { 0 } else if ctrl { word(self.at) } else { self.at.saturating_sub(1) },
                VK_RIGHT if !c.is_empty() => self.at = if self.all { c.len() } else { (self.at + 1).min(c.len()) },
                VK_HOME if !c.is_empty() => self.at = 0,
                VK_END if !c.is_empty() => self.at = c.len(),
                VK_A if ctrl => {
                    self.all = !c.is_empty();
                    continue;
                }
                VK_V if ctrl => add += crate::pops::paste().trim_matches(['\r', '\n', ' ']),
                VK_C | VK_X if ctrl && self.all && !self.secret => {
                    crate::pops::copy(&self.s);
                    if k & 255 == VK_X.0 {
                        c.clear();
                    }
                }
                VK_BACK | VK_DELETE => {}
                _ => {
                    ui.keys.push(k);
                    continue;
                }
            }
            self.all = false;
            self.typed = Some(Instant::now());
        }
        if !add.is_empty() {
            if std::mem::take(&mut self.all) {
                c.clear();
                self.at = 0;
            }
            for ch in add.chars() {
                if c.len() < max {
                    c.insert(self.at, ch);
                    self.at += 1;
                }
            }
            self.typed = Some(Instant::now());
        }
        let new: String = c.into_iter().collect();
        self.at = self.at.min(new.chars().count());
        std::mem::replace(&mut self.s, new) != self.s
    }

    // the text itself with its caret, b = the space it may use
    pub fn draw(&mut self, ui: &mut Ui, th: &Theme, k: u64, b: R, size: f32, hint: &str, focus: bool) {
        let shown: String = if self.secret { "\u{2022}".repeat(self.s.chars().count()) } else { self.s.clone() };
        let upto = |n: usize| shown.chars().take(n).collect::<String>();
        if ui.active == k {
            // the caret goes where the mouse points
            let x = ui.mouse_at().0 - b.x + self.off;
            let n = shown.chars().count();
            self.at = (0..=n).min_by(|a, c| (ui.pen.tw(&upto(*a), size, 500) - x).abs().total_cmp(&(ui.pen.tw(&upto(*c), size, 500) - x).abs())).unwrap_or(n);
            self.all = false;
        }
        let at = if self.at == 0 { 0.0 } else { ui.pen.tw(&upto(self.at), size, 500) };
        let all = ui.pen.tw(&shown, size, 500);
        self.off = self.off.clamp((at - b.w + 2.0).max(0.0), at.max(0.0)).min((all - b.w + 2.0).max(0.0));
        ui.pen.clip(R::new(b.x - 1.0, b.y, b.w + 2.0, b.h));
        if self.all && focus {
            ui.pen.fill(R::new(b.x - self.off - 1.0, b.cy() - size * 0.72, all + 2.0, size * 1.44), 3.0, th.accent.a(0.3));
        }
        if shown.is_empty() {
            ui.pen.text_max(hint, b.x + if focus { 5.0 } else { 0.0 }, b.cy(), size, 500, th.faint, Al::L, b.w);
        } else {
            ui.pen.text(&shown, b.x - self.off, b.cy(), size, 500, th.text, Al::L);
        }
        if focus {
            let t = self.typed.get_or_insert_with(Instant::now).elapsed().as_millis();
            let a = ui.go(sub(k, 77), ((t / 530) % 2 == 0) as u32 as f32, SNAP);
            let x = ui.go(sub(k, 78), at - self.off, Feel(9.0, 1.0));
            ui.pen.fill(R::mid(b.x + x + 0.6, b.cy(), 1.6, size * 1.3), 0.8, th.accent.a(a));
            ui.later = true;
        } else {
            self.typed = None;
        }
        ui.pen.unclip();
    }
}

// a list that is taller than the space it has
#[derive(Clone)]
pub struct Scroll {
    pub x: Spring,
    pub to: f32,
    grab: Option<f32>,
}

impl Default for Scroll {
    fn default() -> Self {
        Scroll { x: Spring::at(0.0), to: 0.0, grab: None }
    }
}

impl Scroll {
    // returns where the list begins. v = the visible part, tall = all of it
    pub fn begin(&mut self, ui: &mut Ui, v: R, tall: f32) -> f32 {
        let max = (tall - v.h).max(0.0);
        if ui.wheel != 0.0 && v.has(ui.mouse_at()) {
            self.to -= std::mem::take(&mut ui.wheel) * 96.0;
        }
        self.to = self.to.clamp(0.0, max);
        let dt = ui.dt;
        ui.busy |= self.x.step(self.to, Feel(4.2, 1.0), dt);
        let y = self.x.x;
        ui.pen.clip_soft(v, (y / 14.0).clamp(0.0, 1.0), ((max - y) / 14.0).clamp(0.0, 1.0), 14.0);
        let m = ui.pen.at();
        ui.clip = Some(R::new(v.x * m.M11 + m.M31, v.y * m.M22 + m.M32, v.w * m.M11, v.h * m.M22));
        v.y - y
    }
    pub fn end(&mut self, ui: &mut Ui, th: &Theme, k: u64, v: R, tall: f32) {
        ui.pen.unclip_round();
        ui.clip = None;
        let max = tall - v.h;
        if max < 1.0 {
            self.grab = None;
            return;
        }
        let len = (v.h * v.h / tall).max(34.0);
        let y = v.y + (v.h - len) * (self.x.x / max).clamp(0.0, 1.0);
        ui.hit(k, R::new(v.r() - 4.0, y, 12.0, len));
        let h = ui.hover(k).max((ui.active == k) as u32 as f32);
        let near = v.grow(10.0).has(ui.mouse_at()) as u32 as f32;
        let a = ui.go(sub(k, 5), near.max(h), SNAP);
        let w = 3.0 + 2.0 * h;
        ui.pen.fill(R::new(v.r() + 6.0 - w, y, w, len), if th.tr < 1.0 { 0.0 } else { w / 2.0 }, th.faint.a(0.25 + 0.4 * a + 0.35 * h));
        if ui.active == k {
            let m = ui.mouse_at().1;
            let g = *self.grab.get_or_insert(m - y);
            self.to = ((m - g - v.y) / (v.h - len).max(1.0) * max).clamp(0.0, max);
            self.x = Spring::at(self.to);
        } else {
            self.grab = None;
        }
    }
    // scroll just enough to see a..b
    pub fn show(&mut self, a: f32, b: f32, h: f32) {
        self.to = self.to.min(a).max(b - h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // needs no window, only somewhere to draw
    fn ui() -> Ui {
        let g = Gfx::new().unwrap();
        let pen = Pen::new(&g, &g.res);
        Ui::new(pen, 1.0)
    }
    #[test]
    fn typing() {
        let (mut ui, mut f) = (ui(), Field::default());
        let mut go = |t: &str, k: &[u16]| {
            ui.text = t.into();
            ui.keys = k.to_vec();
            let new = f.feed(&mut ui, 10);
            (f.s.clone(), new, ui.keys.len())
        };
        assert_eq!(go("hello", &[]), ("hello".into(), true, 0));
        assert_eq!(go("", &[VK_LEFT.0, VK_LEFT.0, VK_BACK.0]), ("helo".into(), true, 0));
        assert_eq!(go("l", &[]), ("hello".into(), true, 0));
        // it has no use for the down key
        assert_eq!(go("", &[VK_DOWN.0]), ("hello".into(), false, 1));
        assert_eq!(go(" to all", &[VK_END.0]), ("hello to a".into(), true, 0));
        assert_eq!(go("", &[VK_BACK.0 | CTRL]), ("hello to ".into(), true, 0));
        assert_eq!(go("x", &[VK_A.0 | CTRL]), ("x".into(), true, 0));
        assert_eq!(go("", &[VK_A.0 | CTRL, VK_DELETE.0, VK_LEFT.0]), ("".into(), true, 1));
    }
}

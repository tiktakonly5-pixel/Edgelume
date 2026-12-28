// Our own Alt + Tab: live pictures of all windows, the last used one first
use crate::{apps, bar::*, custom::*, float::*, geom::*, keys, pops::*, theme::*, thumbs, ui::*, Ev};
use std::{sync::atomic::Ordering::Relaxed, time::Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const EDGE: f32 = 8.0;
const HEAD: f32 = 40.0;
// room around the panel for its shadow
const AIR: f32 = 34.0;

pub struct Switch {
    pub f: Float,
    list: Vec<(apps::Win, f32)>,
    at: usize,
    open: bool,
    from: Instant,
    room: (f32, f32),
    born: Spring,
    mouse: POINT,
    // closes by itself, for a look at it from the settings
    until: Option<Instant>,
}

// where the cards go: as big as possible, in as many rows as needed. Gives their boxes and the size of all of it
fn lay(shapes: &[f32], room: (f32, f32), most: f32, gap: f32) -> (Vec<R>, f32, f32) {
    let mut h = most;
    loop {
        let wide: Vec<f32> = shapes.iter().map(|s| ((s.clamp(0.7, 2.2) * h).round() + EDGE * 2.0).max(134.0).min(room.0)).collect();
        let tall = HEAD + h + EDGE;
        let split = |most: f32| {
            let mut rows: Vec<Vec<f32>> = vec![vec![]];
            for w in &wide {
                if rows.last().unwrap().iter().map(|w| w + gap).sum::<f32>() + w > most {
                    rows.push(vec![]);
                }
                rows.last_mut().unwrap().push(*w);
            }
            rows
        };
        let mut rows = split(room.0);
        let long = |r: &[f32]| r.iter().sum::<f32>() + gap * r.len().saturating_sub(1) as f32;
        let high = rows.len() as f32 * (tall + gap) - gap;
        if high <= room.1 || h <= 60.0 {
            // even rows look better than one lonely window at the end
            let mut most = (long(&wide) / rows.len() as f32).max(wide.iter().copied().fold(0.0, f32::max));
            while most < room.0 {
                let v = split(most);
                if v.len() == rows.len() {
                    rows = v;
                    break;
                }
                most += 20.0;
            }
            let all = rows.iter().map(|r| long(r)).fold(0.0, f32::max);
            let mut out = vec![];
            for (n, r) in rows.iter().enumerate() {
                let mut x = ((all - long(r)) / 2.0).round();
                for w in r {
                    out.push(R::new(x, n as f32 * (tall + gap), *w, tall));
                    x += w + gap;
                }
            }
            return (out, all, high);
        }
        h -= 4.0;
    }
}

// the card above or below: the one whose middle is closest
fn beside(cards: &[R], at: usize, down: bool) -> usize {
    let c = cards[at];
    let far = |r: &R| (r.y - c.y).abs() * 100.0 + (r.cx() - c.cx()).abs();
    let near = cards.iter().enumerate().filter(|(_, r)| if down { r.y > c.y + 1.0 } else { r.y < c.y - 1.0 }).min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
    near.map(|n| n.0).unwrap_or(at)
}

impl Switch {
    pub fn new(sh: &Shared) -> Result<Switch> {
        Ok(Switch { f: Float::new(sh)?, list: vec![], at: 0, open: false, from: Instant::now(), room: (0.0, 0.0), born: Spring::at(0.0), mouse: POINT::default(), until: None })
    }

    pub fn tab(&mut self, sh: &mut Shared, back: bool) {
        if self.open {
            let n = self.list.len();
            self.at = (self.at + if back { n - 1 } else { 1 }) % n;
            self.f.dirty = true;
            return;
        }
        let front = unsafe { GetForegroundWindow() };
        let list = apps::by_use(&sh.mru, front.0 as isize);
        self.start(sh, list, front, back);
    }

    pub fn show_sample(&mut self, sh: &mut Shared) {
        if !self.open {
            let front = unsafe { GetForegroundWindow() };
            self.start(sh, apps::by_use(&sh.mru, front.0 as isize), front, false);
        }
        self.until = Some(Instant::now() + std::time::Duration::from_secs(4));
    }

    pub fn start(&mut self, sh: &mut Shared, list: Vec<apps::Win>, front: HWND, back: bool) {
        if list.is_empty() {
            keys::SWITCH.store(false, Relaxed);
            return;
        }
        // from the desktop the first window is already another one
        let first = (list[0].hwnd == front.0 as isize) as usize;
        self.at = if back { list.len() - 1 } else { first.min(list.len() - 1) };
        self.list = list.into_iter().map(|w| (thumbs::shape(w.hwnd), w)).map(|(s, w)| (w, s.0 / s.1)).collect();
        for w in &self.list {
            if !sh.names.contains_key(&w.0.key) {
                sh.refresh();
                break;
            }
        }
        let (w, h) = self.f.choose(unsafe { MonitorFromWindow(front, MONITOR_DEFAULTTOPRIMARY) });
        self.room = (w, h);
        (self.open, self.from, self.f.dirty) = (true, Instant::now(), true);
        self.f.ui.left();
        unsafe {
            let _ = GetCursorPos(&mut self.mouse);
        }
        if !self.f.on {
            self.born = Spring::at(0.0);
        }
    }

    fn cards(&self, th: &Theme) -> (Vec<R>, f32, f32) {
        let s: Vec<f32> = self.list.iter().map(|w| w.1).collect();
        let pad = th.v(K::TabPad) * 2.0;
        let most = ((self.room.1 * 0.17).clamp(120.0, 260.0) * th.v(K::TabSize)).round();
        lay(&s, (self.room.0 * 0.86 - pad, self.room.1 * 0.8 - pad), most, th.v(K::TabGap))
    }

    pub fn nav(&mut self, sh: &mut Shared, k: VIRTUAL_KEY) {
        if !self.open {
            return;
        }
        let n = self.list.len();
        match k {
            VK_LEFT => self.at = (self.at + n - 1) % n,
            VK_RIGHT => self.at = (self.at + 1) % n,
            VK_UP | VK_DOWN => self.at = beside(&self.cards(&sh.th).0, self.at, k == VK_DOWN),
            VK_HOME => self.at = 0,
            VK_END => self.at = n - 1,
            VK_RETURN | VK_SPACE => return self.pick(sh),
            VK_DELETE => apps::close(self.list[self.at].0.hwnd),
            VK_ESCAPE => return self.cancel(),
            _ => {}
        }
        self.f.dirty = true;
    }

    pub fn pick(&mut self, sh: &mut Shared) {
        if !self.open {
            return;
        }
        let h = self.list[self.at].0.hwnd;
        self.cancel();
        sh.used(h);
        apps::bring(h);
    }

    pub fn cancel(&mut self) {
        keys::SWITCH.store(false, Relaxed);
        self.open = false;
        self.until = None;
        self.f.dirty = true;
    }
    pub fn is_open(&self) -> bool {
        self.open
    }

    // a quick tap changes the window without showing anything
    pub fn wants(&self) -> bool {
        let old = self.f.on && self.f.last.elapsed().as_millis() > 100;
        (self.f.dirty || old) && (self.f.on || self.open && self.from.elapsed().as_millis() > 90)
    }
    // the loop has to come back soon
    pub fn soon(&self) -> bool {
        self.open || self.f.on
    }

    pub fn event(&mut self, e: &Ev) {
        // a click next to the panel closes it
        if self.f.mouse(e) && e.msg == WM_LBUTTONUP && self.f.ui.click == 0 && self.f.ui.hot == 0 {
            self.cancel();
        }
    }

    pub fn frame(&mut self, sh: &mut Shared) {
        let th = sh.th.on(Area::Tab);
        sh.ink = (th.text, th.track);
        if self.until.is_some_and(|t| Instant::now() > t) {
            self.cancel();
        }
        // windows can close while the list is there
        if self.open {
            let was = self.list.len();
            self.list.retain(|w| crate::testing() || unsafe { IsWindow(Some(HWND(w.0.hwnd as _))).as_bool() && IsWindowVisible(HWND(w.0.hwnd as _)).as_bool() });
            if self.list.is_empty() {
                self.cancel();
            } else if self.list.len() < was {
                self.at = self.at.min(self.list.len() - 1);
            }
        }
        let (cards, w, h) = self.cards(&th);
        let pad = th.v(K::TabPad) * 2.0;
        let (pw, ph) = (w + pad, h + pad);
        let (fw, fh) = (pw + AIR * 2.0, ph + AIR * 2.0);
        let k = self.f.ui.scale;
        // it never gets smaller while it is open, so nothing jumps
        let (ow, oh) = if self.f.on { (self.f.surf.w as f32 / k, self.f.surf.h as f32 / k) } else { (0.0, 0.0) };
        let (fw, fh) = (fw.max(ow), fh.max(oh));
        self.f.place((self.room.0 - fw) / 2.0, (self.room.1 - fh) / 2.0, fw, fh);
        self.f.begin();
        let dt = self.f.ui.dt;
        self.f.ui.busy |= self.born.step(self.open as u32 as f32, if self.open { Feel(8.0, 1.0) } else { Feel(10.0, 1.0) }, dt);
        let a = self.born.x.clamp(0.0, 1.0);
        let grow = 0.985 + 0.015 * a;
        let gone = !self.open && a < 0.03;
        let (cx, cy) = (fw / 2.0, fh / 2.0);
        self.f.ui.pen.push(grow, cx, cy, 0.0, 0.0);
        let feel = Feel(5.0, 1.0);
        let mut size = |n: u64, v: f32| if self.f.on { self.f.ui.go(sub(id("switch"), n), v, feel) } else { self.f.ui.go_from(sub(id("switch"), n), v, v, feel) };
        let (gw, gh) = (size(1, pw), size(2, ph));
        let panel = R::mid(cx, cy, gw, gh);
        let rad = th.rad(K::TabR);
        self.f.glass(&th, sh.to.glass, panel, panel, rad, a);
        self.f.ui.pen.alpha = a;
        self.f.ui.hit(id("switch-panel"), panel);
        self.f.ui.pen.clip_round(panel, rad);

        let place = |r: &R| r.shift(cx - w / 2.0, cy - h / 2.0);
        let soft = if th.bevel { 0.0 } else { th.v(K::TabCard) };
        // the frame glides to the next window
        if let Some(c) = cards.get(self.at).map(&place) {
            let v = [c.x, c.y, c.w, c.h];
            let v: Vec<f32> = (0..4).map(|i| self.f.ui.go(sub(id("switch-at"), i as u64), v[i], Feel(6.5, 1.0))).collect();
            let c = R::new(v[0], v[1], v[2], v[3]);
            self.f.ui.pen.fill(c, soft, th.hover.a(1.5));
            self.f.ui.pen.stroke(c, soft, th.v(K::TabFrame), th.accent.a(0.9));
        }
        let mut picked = None;
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        let moved = p != self.mouse || crate::testing();
        for (i, r) in cards.iter().enumerate() {
            let win = self.list[i].0.clone();
            let k = sub(id("card"), win.hwnd as u64);
            let r = place(r);
            let r = R::new(self.f.ui.go(sub(k, 11), r.x, feel), self.f.ui.go(sub(k, 12), r.y, feel), r.w, r.h);
            if self.open {
                self.f.ui.hit(k, r);
            }
            let h = if moved { self.f.ui.hover(k).max(self.f.ui.hover(sub(k, 1))) } else { 0.0 };
            let lit = self.f.ui.go(sub(k, 13), (i == self.at) as u32 as f32, SNAP);
            self.f.ui.pen.fill(r.grow(-2.0), (soft - 2.0).max(0.0), th.hover.a(h * (1.0 - lit)));
            let shut = win_head(&mut self.f.ui, sh, &th, &win, r, lit.max(h), !self.open);
            let area = self.f.ui.pen.snap(R::new(r.x + EDGE, r.y + HEAD, r.w - EDGE * 2.0, r.h - HEAD - EDGE));
            let round = th.v(K::TabPic);
            self.f.ui.pen.fill(area.grow(1.0), round + 1.0, th.track.a(0.7));
            self.f.picture(win.hwnd, area, panel, round);
            if shut || self.open && self.f.ui.mclick == k {
                apps::close(win.hwnd);
            } else if self.open && self.f.ui.clicked(k) {
                picked = Some(i);
            }
        }
        self.f.ui.wheel_to(&mut self.at, self.list.len());
        self.f.ui.pen.unclip_round();
        self.f.ui.pen.pop();
        self.f.end();
        #[cfg(debug_assertions)]
        crate::hits([].into_iter(), self.f.ui.all());
        self.f.show(!gone);
        if gone {
            self.f.dirty = false;
            self.list.clear();
        }
        if let Some(i) = picked {
            self.at = i;
            self.pick(sh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rows() {
        let room = (2180.0, 1130.0);
        // a few windows stay in one row with big pictures
        let (v, w, h) = lay(&[1.78, 1.78, 0.6], room, 240.0, 0.0);
        assert!(v.iter().all(|r| r.y == 0.0) && h == 288.0 && w <= room.0);
        // many still fit, none of them over another
        for n in 1..70 {
            let s: Vec<f32> = (0..n).map(|i| [1.78, 1.2, 0.5, 2.6][i % 4]).collect();
            let (v, w, h) = lay(&s, room, 240.0, 0.0);
            assert!(v.len() == n && w <= room.0 && h <= room.1, "{n}: {w} {h}");
            for (i, a) in v.iter().enumerate() {
                assert!(a.x >= 0.0 && a.r() <= w + 1.0);
                assert!(v[..i].iter().all(|b| a.x >= b.r() - 0.6 || b.x >= a.r() - 0.6 || a.y >= b.b() - 0.1 || b.y >= a.b() - 0.1));
            }
        }
        let (v, ..) = lay(&[1.78; 14], room, 240.0, 0.0);
        let down = beside(&v, 0, true);
        assert!(v[down].y > v[0].y && beside(&v, down, false) == 0 && beside(&v, 0, false) == 0);
    }
}

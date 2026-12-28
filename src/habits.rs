// Things to do every day. Each one has its last week and how long it goes on
use crate::{ai::days_since, bar::*, config, geom::*, gfx::*, icons::*, live::{self, DAYS}, panel::*, theme::*, ui::*, widgets::*};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Habit {
    pub id: u64,
    pub name: String,
    // the days it was done, counted since 1970
    pub days: Vec<i64>,
}

static HABITS: Mutex<Option<Vec<Habit>>> = Mutex::new(None);
const FILE: &str = "habits.json";

fn with<T>(f: impl FnOnce(&mut Vec<Habit>) -> T) -> T {
    f(HABITS.lock().unwrap().get_or_insert_with(|| if crate::unseen() { vec![] } else { config::read(FILE) }))
}
fn today() -> i64 {
    let t = now();
    days_since(t.wYear as i64, t.wMonth as i64, t.wDay as i64)
}

impl Habit {
    // a day that isn't over can't break it
    fn streak(&self, today: i64) -> usize {
        let from = if self.days.contains(&today) { today } else { today - 1 };
        (0..).take_while(|i| self.days.contains(&(from - i))).count()
    }
    fn flip(&mut self, d: i64) {
        match self.days.iter().position(|x| *x == d) {
            Some(i) => drop(self.days.remove(i)),
            None => self.days.push(d),
        }
        self.days.sort();
        let n = self.days.len().saturating_sub(1000);
        self.days.drain(..n);
    }
}

pub fn load() {
    let t = today();
    let n = with(|v| (v.iter().filter(|h| h.days.contains(&t)).count(), v.len()));
    live::put(|l| l.habits = n);
}
// a new day begins with nothing done
pub fn tick() {
    static LAST: Mutex<i64> = Mutex::new(0);
    let t = today();
    if std::mem::replace(&mut *LAST.lock().unwrap(), t) != t {
        load();
    }
}
fn changed() {
    load();
    if !crate::unseen() {
        with(|v| config::write(FILE, v));
    }
}

pub fn tile(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let th = cx.th;
    let (n, all) = cx.l.habits;
    let f = ui.go(sub(id, 1), if all > 0 { n as f32 / all as f32 } else { 0.0 }, SOFT);
    let x = if face == "Ring" { r.cx() } else { r.x + 27.0 };
    ui.pen.circle(x, r.cy(), 16.0, 3.0, th.track);
    ui.pen.arc(x, r.cy(), 16.0, 3.0, f, th.accent);
    let full = all > 0 && n == all;
    if full || all == 0 {
        ui.pen.icon_w(if full { CHECK } else { HABIT }, x, r.cy(), 14.0, if full { 3.0 } else { 2.2 }, th.text);
    } else {
        ui.pen.text(&n.to_string(), x, r.cy(), 13.0, 700, th.text, Al::M);
    }
    if face != "Ring" {
        let s = if all == 0 { "Click to add one".into() } else if full { "All done".into() } else { format!("{n} of {all} today") };
        ui.pen.text("Habits", r.x + 54.0, r.cy() - 8.5, 12.0, 600, th.text, Al::L);
        ui.pen.text_max(&s, r.x + 54.0, r.cy() + 9.0, 11.0, 500, th.dim, Al::L, r.w - 64.0);
    }
    if ui.clicked(id) {
        cx.acts.push(Act::Pop(PopKind::Habits));
    }
}

#[derive(Default)]
pub struct Habits {
    q: Field,
    list: Scroll,
    // asked once more before it goes
    sure: u64,
}
const WIDE: f32 = 400.0;
const ROW: f32 = 48.0;
const STEP: f32 = 25.0;

impl Panel for Habits {
    fn kind(&self) -> PopKind {
        PopKind::Habits
    }
    fn typing(&self) -> bool {
        true
    }
    fn size(&mut self, _: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        let n = with(|v| v.len()) as f32;
        (WIDE, (118.0 + if n > 0.0 { n * ROW } else { 66.0 } + 10.0).min(tall).min(520.0))
    }
    fn draw(&mut self, ui: &mut Ui, _: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let v = with(|v| v.clone());
        let t = today();
        title(ui, th, r, "Habits");
        let b = R::new(r.x + 14.0, r.y + 50.0, r.w - 28.0, 38.0);
        self.q.feed(ui, 60);
        let mut add = false;
        ui.keys.retain(|k| {
            match VIRTUAL_KEY(k & 255) {
                VK_RETURN => add = true,
                VK_ESCAPE if !self.q.s.is_empty() => self.q.set(""),
                _ => return true,
            }
            false
        });
        ui.pen.fill(b, soft(th, 0.85), th.track.a(0.55));
        let k = id("hab-q");
        let some = !self.q.s.trim().is_empty();
        let a = ui.go(id("hab-some"), some as u32 as f32, SNAP);
        ui.hit(k, R::new(b.x, b.y, b.w - 34.0 * a, b.h));
        self.q.draw(ui, th, k, R::new(b.x + 13.0, b.y + 4.0, b.w - 26.0 - 30.0 * a, 30.0), 13.0, "Something for every day, like \"Read\"", true);
        faded(ui, a, some, |ui| {
            let c = R::mid(b.r() - 20.0, b.cy(), 26.0, 26.0);
            let k = id("hab-add");
            ui.hit(k, c);
            let h = ui.hover(k) - ui.press(k);
            ui.pen.fill(c.grow(h - 0.5), soft(th, 0.6), th.accent);
            ui.pen.icon_w(PLUS, c.cx(), c.cy(), 14.0, 2.4, th.on_accent);
            add |= ui.clicked(k);
        });
        if add && some {
            let name = self.q.s.trim().to_string();
            with(|v| {
                let id = v.iter().map(|h| h.id).max().unwrap_or(0) + 1;
                v.push(Habit { id, name, days: vec![] });
            });
            changed();
            self.q.set("");
        }
        // the boxes of the last seven days end here
        let end = r.r() - 44.0;
        let col = |i: usize| end - STEP * (6 - i) as f32 - STEP / 2.0;
        let area = R::new(r.x + 8.0, r.y + 110.0, r.w - 16.0, r.h - 118.0);
        if v.is_empty() {
            ui.pen.text("Small things, done every day", r.cx(), area.cy() - 14.0, 13.0, 600, th.text, Al::M);
            ui.pen.text("Water, a walk, ten pages, no sugar", r.cx(), area.cy() + 6.0, 12.0, 500, th.dim, Al::M);
            return vec![];
        }
        for i in 0..7 {
            let d = t - 6 + i as i64;
            ui.pen.text(&DAYS[(d + 4).rem_euclid(7) as usize][..2], col(i), r.y + 101.0, 10.0, if i == 6 { 700 } else { 500 }, if i == 6 { th.text } else { th.faint }, Al::M);
        }
        let tall = v.len() as f32 * ROW;
        let top = self.list.begin(ui, area, tall);
        let (mut flip, mut gone) = (None, 0);
        for (n, h) in v.iter().enumerate() {
            let k = sub(id("habit"), h.id);
            let q = R::new(area.x, top + n as f32 * ROW, area.w, ROW - 2.0);
            let mut hv = glow(ui, th, k, q, soft(th, 0.8));
            let w = col(0) - STEP / 2.0 - q.x - 20.0;
            ui.pen.text_max(&h.name, q.x + 12.0, q.cy() - 8.0, 12.5, 600, th.text, Al::L, w);
            let s = match h.streak(t) {
                0 => "Not going yet".into(),
                1 => "1 day".into(),
                n => format!("{n} days in a row"),
            };
            ui.pen.text_max(&s, q.x + 12.0, q.cy() + 9.0, 11.0, 500, th.dim, Al::L, w);
            for i in 0..7 {
                let d = t - 6 + i as i64;
                let kd = sub(k, 10 + i as u64);
                let on = ui.go(sub(kd, 1), h.days.contains(&d) as u32 as f32, SNAP);
                let c = R::mid(col(i), q.cy(), STEP, 30.0);
                ui.hit(kd, c);
                let hd = ui.hover(kd);
                hv = hv.max(hd);
                let s = R::mid(c.cx(), c.cy(), 19.0 + hd, 19.0 + hd);
                let rad = if th.bevel { 0.0 } else { (th.tr * 0.45).min(6.0) };
                ui.pen.fill(s, rad, th.track.a((0.5 + 0.7 * hd) * (1.0 - on)));
                if i == 6 {
                    ui.pen.stroke(s, rad, 1.3, th.text.a(0.45 * (1.0 - on)));
                }
                ui.pen.fill(s, rad, th.accent.a(on));
                ui.pen.icon_w(CHECK, s.cx(), s.cy(), 11.0, 3.2, th.on_accent.a(on));
                if ui.clicked(kd) {
                    flip = Some((h.id, d));
                }
            }
            let kx = sub(k, 1);
            let c = R::mid(q.r() - 18.0, q.cy(), 28.0, 28.0);
            hv = hv.max(ui.hover(kx));
            let sure = self.sure == h.id;
            if hv > 0.01 {
                ui.hit(kx, c);
                let hx = ui.hover(kx);
                ui.pen.fill(c, crate::float::edge(th, c.h), th.hover.a(hx * 1.5));
                if sure { ui.pen.icon_w(TRASH, c.cx(), c.cy(), 14.0, 2.2, red(th).a(hv)) } else { crate::float::x_mark(&mut ui.pen, th, c, th.dim.mix(th.text, hx).a(hv)) }
            } else if sure {
                self.sure = 0;
            }
            if ui.clicked(kx) {
                // one that goes on for long is not gone with a single click
                if sure || h.days.len() < 3 { gone = h.id } else { self.sure = h.id }
            }
        }
        self.list.end(ui, th, id("hab-l"), area, tall);
        if let Some((i, d)) = flip {
            with(|v| v.iter_mut().filter(|h| h.id == i).for_each(|h| h.flip(d)));
            changed();
        }
        if gone > 0 {
            with(|v| v.retain(|h| h.id != gone));
            changed();
        }
        vec![]
    }
}

#[cfg(debug_assertions)]
pub fn demo() {
    let t = today();
    let h = |id, n: &str, d: &[i64]| Habit { id, name: n.into(), days: d.iter().rev().map(|x| t - x).collect() };
    *HABITS.lock().unwrap() = Some(vec![h(1, "Read ten pages", &[0, 1, 2, 3, 4, 6]), h(2, "Go for a walk", &[1, 2, 5]), h(3, "Drink enough water every single day", &[0])]);
    load();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streaks() {
        let h = |d: &[i64]| Habit { days: d.to_vec(), ..Default::default() }.streak(100);
        assert_eq!((h(&[]), h(&[100]), h(&[99]), h(&[98]), h(&[97, 98, 99]), h(&[96, 98, 99, 100])), (0, 1, 1, 0, 3, 3));
        let mut a = Habit::default();
        a.flip(5);
        a.flip(3);
        assert_eq!(a.days, [3, 5]);
        a.flip(5);
        assert_eq!(a.days, [3]);
    }
}

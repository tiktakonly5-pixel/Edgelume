// The calendar: a month, and what you write on its days. When the day comes you hear about it
use crate::{ai::days_since, bar::*, config, geom::*, gfx::*, icons::*, live::{self, DAYS, MONTHS}, notes, panel::*, theme::*, toast::Do, ui::*, widgets::*, work::date_of};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Day {
    pub id: u64,
    pub text: String,
    // days since 1970
    pub on: i64,
    // minute of the day, -1 = the whole day
    pub min: i32,
    pub yearly: bool,
    // says it the day before too
    pub early: bool,
    pub made: i64,
    // the last days it was said for
    pub told: i64,
    pub told_early: i64,
    // say it again, unix time
    pub again: i64,
}
impl Default for Day {
    fn default() -> Self {
        Day { id: 0, text: String::new(), on: 0, min: -1, yearly: false, early: false, made: 0, told: i64::MIN, told_early: i64::MIN, again: 0 }
    }
}

static DAYS_: Mutex<Option<Vec<Day>>> = Mutex::new(None);
const FILE: &str = "calendar.json";
// days without a time are said at nine
const NINE: i32 = 540;

fn with<T>(f: impl FnOnce(&mut Vec<Day>) -> T) -> T {
    f(DAYS_.lock().unwrap().get_or_insert_with(|| if crate::unseen() { vec![] } else { config::read(FILE) }))
}

// today, and the minute of the day
fn clock() -> (i64, i32) {
    let t = now();
    (days_since(t.wYear as i64, t.wMonth as i64, t.wDay as i64), t.wHour as i32 * 60 + t.wMinute as i32)
}

impl Day {
    fn is_on(&self, d: i64) -> bool {
        if !self.yearly || d <= self.on {
            return d == self.on;
        }
        let ((_, m, n), (y, dm, dn)) = (date_of(self.on), date_of(d));
        // the 29th of February is the 28th in most years
        (m, n.min(month_len(y, m))) == (dm, dn)
    }
    fn next(&self, from: i64) -> Option<i64> {
        if !self.yearly { (self.on >= from).then_some(self.on) } else { (from.max(self.on)..from.max(self.on) + 367).find(|d| self.is_on(*d)) }
    }
}

// what comes next, the nearest first
fn coming(v: &[Day], today: i64) -> Vec<(Day, i64)> {
    let mut c: Vec<(Day, i64)> = v.iter().filter_map(|d| Some((d.clone(), d.next(today)?))).collect();
    c.sort_by_key(|c| (c.1, c.0.min, c.0.id));
    c
}

pub fn load() {
    let today = clock().0;
    let next = with(|v| coming(v, today));
    live::put(|l| l.days = next.iter().take(8).map(|c| (c.0.text.clone(), c.1 - today)).collect());
}
fn changed() {
    load();
    if !crate::unseen() {
        with(|v| config::write(FILE, v));
    }
}

pub fn time(min: i32) -> String {
    let (h, m) = (min / 60, min % 60);
    if live::cfg().h24 { format!("{h:02}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) }
}
const WEEK: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
fn weekday_of(d: i64) -> usize {
    (d + 4).rem_euclid(7) as usize
}
fn in_days(n: i64) -> String {
    match n {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        n if n < 0 => format!("{} days ago", -n),
        n => format!("In {n} days"),
    }
}

// number, title and the line below it
fn due_of(v: &mut [Day], (today, min): (i64, i32), unix: i64) -> Option<(u64, String, String)> {
    for d in v.iter_mut() {
        if d.again != 0 && d.again <= unix {
            d.again = 0;
            return Some((d.id, d.text.clone(), "Once more, as you asked".into()));
        }
        let at = if d.min >= 0 { d.min } else { NINE };
        // also the ones that were missed while the PC was off
        if let Some(o) = (today - 3..=today).rev().find(|o| d.is_on(*o)) {
            if d.told < o && o >= d.made && (o < today || min >= at) {
                d.told = o;
                let s = match today - o {
                    0 if d.min >= 0 => format!("Today at {}", time(d.min)),
                    0 => "Today".into(),
                    1 => "That was yesterday".into(),
                    _ => format!("That was on {}", WEEK[weekday_of(o)]),
                };
                return Some((d.id, d.text.clone(), s));
            }
        }
        let o = today + 1;
        if d.early && d.is_on(o) && d.told_early < o && min >= at && o > d.made {
            d.told_early = o;
            return Some((d.id, d.text.clone(), if d.min >= 0 { format!("Tomorrow at {}", time(d.min)) } else { "Tomorrow".into() }));
        }
    }
    None
}

// called every now and then by the bar
pub fn tick() {
    static LAST: Mutex<(i64, i32)> = Mutex::new((0, 0));
    let t = clock();
    let mut l = LAST.lock().unwrap();
    let day = l.0 != t.0;
    if *l != t {
        *l = t;
        if day {
            load();
        }
        while let Some((id, a, b)) = with(|v| due_of(v, t, crate::ai::unix())) {
            crate::toast::say(&a, &b, &["OK", "In an hour"], &format!("day:{id}"), true);
            changed();
        }
    }
}
pub fn answered(id: u64, d: &Do) {
    if let Do::Press(1, _) = d {
        with(|v| v.iter_mut().filter(|d| d.id == id).for_each(|d| d.again = crate::ai::unix() + 3600));
        changed();
    }
}

// "Dinner with Sam at 7pm" -> the text and the minute
fn read_text(s: &str) -> (String, i32) {
    let s = s.trim();
    let low = s.to_lowercase();
    match notes::when(s, 0) {
        Some((t, w)) if w < 86400 && (low.contains(" at ") || low.contains(" @ ")) && !low.contains("tomorrow") => (t, (w / 60) as i32),
        _ => (s.into(), -1),
    }
}
fn is_birthday(s: &str) -> bool {
    let s = s.to_lowercase();
    ["birthday", "bday", "b-day", "anniversary"].iter().any(|w| s.contains(w))
}

fn save(id: u64, text: &str, on: i64, yearly: bool, early: bool) {
    let (text, min) = read_text(text);
    let (today, now) = clock();
    with(|v| {
        let old = v.iter().position(|d| d.id == id).map(|i| v.remove(i));
        let n = v.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        // what is written down on the day itself after its time needs no reminder
        let past = on == today && now >= if min >= 0 { min } else { NINE };
        let made = old.as_ref().map(|o| o.made).unwrap_or(today);
        v.push(Day { id: if old.is_some() { id } else { n }, text, on, min, yearly, early, made, told: if past { today } else { i64::MIN }, ..Default::default() });
    });
    changed();
}

// ---- the tile ----

pub fn tile(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let (th, l) = (cx.th, cx.l);
    let t = now();
    let next = l.days.first();
    let hot = next.is_some_and(|n| n.1 == 0);
    let leaf = |ui: &mut Ui, q: R| {
        let rad = if th.bevel { 0.0 } else { (th.tr * 0.6).min(8.0) };
        ui.pen.clip_round(q, rad);
        ui.pen.fill(q, 0.0, th.text.a(0.10));
        ui.pen.fill(R { h: q.h * 0.36, ..q }, 0.0, th.accent.a(0.92));
        ui.pen.unclip_round();
        ui.pen.stroke(q, rad, 1.0, th.text.a(0.22));
        ui.pen.text(&MONTHS[t.wMonth as usize - 1][..3], q.cx(), q.y + q.h * 0.185, 8.5, 700, th.on_accent, Al::M);
        ui.pen.text(&t.wDay.to_string(), q.cx(), q.y + q.h * 0.68, 15.0, 700, th.text, Al::M);
        let a = ui.go(sub(id, 1), hot as u32 as f32, SNAP);
        if a > 0.01 {
            ui.pen.dot(q.r() - 1.0, q.y + 1.0, 4.0 * a, red(th));
        }
    };
    match face {
        "Page" => leaf(ui, R::mid(r.cx(), r.cy(), 34.0, 36.0)),
        "Countdown" => {
            let (a, b) = match next {
                Some((s, 0)) => ("Today".into(), s.clone()),
                Some((s, 1)) => ("1 day".into(), s.clone()),
                Some((s, n)) => (format!("{n} days"), s.clone()),
                None => ("No plans".into(), "Click to add a day".into()),
            };
            ui.pen.text_max(&a, r.x + 14.0, r.cy() - 7.5, 16.5, 600, th.text, Al::L, r.w - 26.0);
            ui.pen.text_max(&b, r.x + 14.0, r.cy() + 11.0, 11.0, 500, th.dim, Al::L, r.w - 26.0);
        }
        _ => {
            leaf(ui, R::mid(r.x + 27.0, r.cy(), 34.0, 36.0));
            let (x, w) = (r.x + 54.0, r.w - 66.0);
            let (a, b) = match next {
                Some((s, n)) => (s.clone(), in_days(*n)),
                None => (WEEK[t.wDayOfWeek as usize].to_string(), "Nothing planned".into()),
            };
            ui.pen.text_max(&a, x, r.cy() - 8.5, 12.0, 600, th.text, Al::L, w);
            ui.pen.text_max(&b, x, r.cy() + 9.0, 11.0, 500, th.dim, Al::L, w);
        }
    }
    if ui.clicked(id) {
        cx.acts.push(Act::Pop(PopKind::Calendar));
    }
}

pub fn tip(l: &live::Live) -> String {
    match l.days.first() {
        Some((s, n)) => format!("{} · {s}", in_days(*n)),
        None => "Calendar".into(),
    }
}

// ---- the panel ----

pub struct Calendar {
    // months away from this one
    month: i32,
    day: i64,
    q: Field,
    edit: u64,
    yearly: bool,
    early: bool,
    // the user has chosen by hand
    chosen: bool,
    list: Scroll,
}
impl Default for Calendar {
    fn default() -> Self {
        Calendar { month: 0, day: clock().0, q: Field::default(), edit: 0, yearly: false, early: false, chosen: false, list: Scroll::default() }
    }
}

const WIDE: f32 = 316.0;
const GRID: f32 = 278.0;
const ROW: f32 = 38.0;

impl Calendar {
    // of the chosen day, and when it has none the next ones
    fn shown(&self) -> (Vec<(Day, i64)>, bool) {
        let all = with(|v| v.clone());
        let mut own: Vec<(Day, i64)> = all.iter().filter(|d| d.is_on(self.day)).map(|d| (d.clone(), self.day)).collect();
        own.sort_by_key(|d| (d.0.min, d.0.id));
        if own.is_empty() {
            return (coming(&all, clock().0).into_iter().take(3).collect(), true);
        }
        (own, false)
    }
    fn clear(&mut self) {
        self.q.set("");
        (self.edit, self.yearly, self.early, self.chosen) = (0, false, false, false);
    }
    fn go_to(&mut self, d: i64) {
        let (y, m, _) = date_of(d);
        let t = now();
        self.month = (y - t.wYear as i32) * 12 + m as i32 - t.wMonth as i32;
        self.day = d;
    }
}

impl Panel for Calendar {
    fn kind(&self) -> PopKind {
        PopKind::Calendar
    }
    fn typing(&self) -> bool {
        true
    }
    fn size(&mut self, _: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        let (v, next) = self.shown();
        let list = if v.is_empty() { 0.0 } else { (v.len() as f32).min(3.5) * ROW + if next { 24.0 } else { 0.0 } };
        (WIDE, (GRID + 46.0 + list + 96.0).min(tall))
    }

    fn draw(&mut self, ui: &mut Ui, _: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let (today, _) = clock();
        let t = now();
        let m = t.wMonth as i32 - 1 + self.month;
        let (y, m) = (t.wYear as i32 + m.div_euclid(12), m.rem_euclid(12) as u32 + 1);
        let top = r.y + 26.0;
        ui.pen.text(&format!("{} {y}", MONTHS[m as usize - 1]), r.x + 20.0, top, 14.5, 600, th.text, Al::L);
        for (i, (d, s)) in [(LEFT, -1), (RIGHT, 1)].iter().enumerate() {
            if knob(ui, th, sub(id("cal-go"), i as u64), d, r.r() - 58.0 + 32.0 * i as f32, top, 28.0, 15.0, th.text) {
                self.month += s;
            }
        }
        let back = ui.go(id("cal-back"), (self.month != 0 || self.day != today) as u32 as f32, SNAP);
        faded(ui, back, back > 0.5, |ui| {
            let w = pill_w(ui, "Today");
            if pill(ui, th, id("cal-today"), R::new(r.r() - 82.0 - w, top - 13.0, w, 26.0), "Today", 0.0) {
                (self.month, self.day) = (0, today);
            }
        });
        let grid = R::new(r.x + 14.0, r.y + 46.0, r.w - 28.0, GRID - 46.0);
        if ui.wheel != 0.0 && grid.has(ui.mouse_at()) {
            self.month -= std::mem::take(&mut ui.wheel).signum() as i32;
        }
        let first = config::locale(windows::Win32::Globalization::LOCALE_IFIRSTDAYOFWEEK).parse::<usize>().unwrap_or(0);
        let start = (first + 1) % 7; // 0 = Sunday
        let cw = grid.w / 7.0;
        for c in 0..7 {
            ui.pen.text(&DAYS[(start + c) % 7][..2], grid.x + cw * (c as f32 + 0.5), r.y + 58.0, 10.5, 600, th.faint, Al::M);
        }
        let one = days_since(y as i64, m as i64, 1);
        let from = one - ((weekday_of(one) + 7 - start) % 7) as i64;
        let all = with(|v| v.clone());
        let round = if th.tr < 5.0 { th.tr } else { 9.0 };
        for i in 0..42i64 {
            let d = from + i;
            let (cx, cy) = (grid.x + cw * ((i % 7) as f32 + 0.5), r.y + 85.0 + (i / 7) as f32 * 34.0);
            let (_, dm, n) = date_of(d);
            let k = sub(id("cal-day"), i as u64);
            let q = R::mid(cx, cy, 32.0, 32.0);
            ui.hit(k, R::mid(cx, cy, cw, 34.0));
            let h = ui.hover(k);
            let (mine, now) = (dm == m, d == today);
            let on = ui.go(sub(k, 1), (d == self.day) as u32 as f32, SNAP);
            ui.pen.fill(q, round, if now { th.accent } else { th.hover.a(1.2 * h + 0.8 * on) });
            if on > 0.01 {
                ui.pen.stroke(q.grow(if now { 2.0 } else { 0.0 }), round + if now { 2.0 } else { 0.0 }, 1.4, th.accent.a(on * if now { 0.6 } else { 1.0 }));
            }
            let some = all.iter().filter(|e| e.is_on(d)).count().min(3);
            let ink = if now { th.on_accent } else if mine { th.text } else { th.faint.a(0.6) };
            ui.pen.text(&n.to_string(), cx, cy - if some > 0 { 2.5 } else { 0.0 }, 12.5, if now { 700 } else { 500 }, ink, Al::M);
            for j in 0..some {
                ui.pen.dot(cx + (j as f32 - (some - 1) as f32 / 2.0) * 5.5, cy + 9.5, 1.8, if now { th.on_accent } else { th.accent.a(if mine { 1.0 } else { 0.5 }) });
            }
            if ui.clicked(k) {
                if self.day != d {
                    self.list.to = 0.0;
                }
                self.go_to(d);
            }
        }

        // the chosen day
        ui.pen.fill(R::new(r.x + 18.0, r.y + GRID, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
        let (_, dm, dn) = date_of(self.day);
        let y = r.y + GRID + 23.0;
        ui.pen.text(&format!("{}, {} {dn}", WEEK[weekday_of(self.day)], MONTHS[dm as usize - 1]), r.x + 20.0, y, 13.0, 600, th.text, Al::L);
        ui.pen.text(&in_days(self.day - today), r.r() - 20.0, y, 11.5, 500, th.dim, Al::R);
        let (rows, next) = self.shown();
        let mut gone = 0;
        let low = r.b() - 96.0;
        let mut ly = r.y + GRID + 42.0;
        if !rows.is_empty() && next {
            part(ui, th, r.x + 20.0, ly + 9.0, "Coming up");
            ly += 24.0;
        }
        let v = R::new(r.x + 8.0, ly, r.w - 16.0, (low - ly).max(0.0));
        let tall = rows.len() as f32 * ROW;
        let ltop = self.list.begin(ui, v, tall);
        for (i, (d, on)) in rows.iter().enumerate() {
            let k = sub(id("cal-row"), d.id);
            let q = R::new(v.x, ltop + i as f32 * ROW, v.w, ROW - 2.0);
            let kx = sub(k, 1);
            let hv = glow(ui, th, k, q, soft(th, 0.8)).max(ui.hover(kx));
            ui.pen.fill(R::new(q.x + 12.0, q.cy() - 8.0, 3.0, 16.0), if th.bevel { 0.0 } else { 1.5 }, th.accent);
            let mut s = if next { in_days(on - today) } else if d.min >= 0 { time(d.min) } else { "All day".into() };
            if d.yearly && !next {
                s = if d.min >= 0 { format!("Yearly, {s}") } else { "Every year".into() };
            }
            // the cross takes the place of the note
            let a = 1.0 - if next { 0.0 } else { hv };
            let nw = ui.pen.tw(&s, 11.0, 500);
            ui.pen.text(&s, q.r() - 14.0, q.cy(), 11.0, 500, th.dim.a(a), Al::R);
            ui.pen.text_max(&d.text, q.x + 25.0, q.cy(), 12.5, 500, th.text, Al::L, q.w - 25.0 - 26.0 - nw.max(28.0));
            if !next && hv > 0.01 {
                let c = R::mid(q.r() - 20.0, q.cy(), 28.0, 28.0);
                ui.hit(kx, c);
                let hx = ui.hover(kx);
                ui.pen.fill(c, crate::float::edge(th, c.h), th.hover.a(hx * 1.5));
                crate::float::x_mark(&mut ui.pen, th, c, th.dim.mix(th.text, hx).a(hv));
            }
            if ui.clicked(kx) {
                gone = d.id;
            } else if ui.clicked(k) {
                if next {
                    self.go_to(*on);
                } else {
                    self.q.set(&if d.min >= 0 { format!("{} at {}", d.text, time(d.min)) } else { d.text.clone() });
                    (self.edit, self.yearly, self.early, self.chosen) = (d.id, d.yearly, d.early, true);
                }
            }
        }
        self.list.end(ui, th, id("cal-l"), v, tall);

        // writing something down
        let b = R::new(r.x + 14.0, r.b() - 90.0, r.w - 28.0, 38.0);
        self.q.feed(ui, 200);
        if !self.chosen {
            self.yearly = is_birthday(&self.q.s);
        }
        let mut add = false;
        ui.keys.retain(|k| {
            match VIRTUAL_KEY(k & 255) {
                VK_RETURN => add = true,
                VK_ESCAPE if !self.q.s.is_empty() => self.clear(),
                _ => return true,
            }
            false
        });
        ui.pen.fill(b, soft(th, 0.85), th.track.a(0.55));
        let k = id("cal-q");
        let some = !self.q.s.trim().is_empty();
        let a = ui.go(id("cal-some"), some as u32 as f32, SNAP);
        ui.hit(k, R::new(b.x, b.y, b.w - 34.0 * a, b.h));
        self.q.draw(ui, th, k, R::new(b.x + 13.0, b.y + 4.0, b.w - 26.0 - 30.0 * a, 30.0), 13.0, "Add something, or \"dinner at 7pm\"", true);
        faded(ui, a, some, |ui| {
            let c = R::mid(b.r() - 20.0, b.cy(), 26.0, 26.0);
            let k = id("cal-add");
            ui.hit(k, c);
            let h = ui.hover(k) - ui.press(k);
            ui.pen.fill(c.grow(h - 0.5), soft(th, 0.6), th.accent);
            ui.pen.icon_w(if self.edit > 0 { CHECK } else { PLUS }, c.cx(), c.cy(), 14.0, 2.4, th.on_accent);
            add |= ui.clicked(k);
        });
        let half = (b.w - 8.0) / 2.0;
        for (i, (s, on)) in [("Every year", &mut self.yearly), ("Day before too", &mut self.early)].into_iter().enumerate() {
            let k = sub(id("cal-how"), i as u64);
            let a = ui.go(sub(k, 9), *on as u32 as f32, SNAP);
            if pill(ui, th, k, R::new(b.x + (half + 8.0) * i as f32, b.b() + 8.0, half, 30.0), s, a) {
                *on ^= true;
                self.chosen = true;
            }
        }
        if add && some {
            save(self.edit, &self.q.s, self.day, self.yearly, self.early);
            self.clear();
        }
        if gone > 0 {
            with(|v| v.retain(|d| d.id != gone));
            changed();
            if self.edit == gone {
                self.clear();
            }
        }
        vec![]
    }
}

#[cfg(debug_assertions)]
pub fn demo() {
    let t = clock().0;
    let d = |id, text: &str, on, min, yearly| Day { id, text: text.into(), on, min, yearly, made: t, told: t, ..Default::default() };
    *DAYS_.lock().unwrap() = Some(vec![d(1, "Sam's birthday", t + 3, -1, true), d(2, "Dentist", t + 9, 870, false), d(3, "Pay the rent", t, -1, false), d(4, "Dinner with the whole family at grandma's place", t, 1140, false)]);
    load();
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(on: i64) -> Day {
        Day { id: 1, text: "a".into(), on, made: on - 100, ..Default::default() }
    }
    #[test]
    fn years() {
        let leap = Day { yearly: true, ..d(days_since(2024, 2, 29)) };
        assert!(leap.is_on(days_since(2025, 2, 28)) && !leap.is_on(days_since(2025, 3, 1)));
        assert!(leap.is_on(days_since(2028, 2, 29)) && !leap.is_on(days_since(2028, 2, 28)));
        // it doesn't happen before it was
        assert!(!leap.is_on(days_since(2023, 2, 28)));
        assert_eq!(leap.next(days_since(2026, 3, 1)), Some(days_since(2027, 2, 28)));
        assert_eq!((d(50).next(51), d(50).next(50), d(50).next(10)), (None, Some(50), Some(50)));
    }
    #[test]
    fn telling() {
        let mut v = vec![d(100)];
        assert_eq!(due_of(&mut v, (99, 1400), 0), None);
        assert_eq!(due_of(&mut v, (100, 539), 0), None);
        assert_eq!(due_of(&mut v, (100, 540), 0).unwrap().2, "Today");
        // only once
        assert_eq!(due_of(&mut v, (100, 541), 0), None);
        assert_eq!(due_of(&mut v, (101, 600), 0), None);
        // the PC was off
        assert_eq!(due_of(&mut vec![d(100)], (101, 0), 0).unwrap().2, "That was yesterday");
        assert_eq!(due_of(&mut vec![d(100)], (104, 0), 0), None);
        // written down later than the day
        assert_eq!(due_of(&mut vec![Day { made: 101, ..d(100) }], (101, 600), 0), None);
        let mut v = vec![Day { early: true, min: 60, ..d(100) }];
        assert_eq!(due_of(&mut v, (99, 60), 0).unwrap().2.split(' ').next(), Some("Tomorrow"));
        assert_eq!(due_of(&mut v, (99, 70), 0), None);
        assert!(due_of(&mut v, (100, 60), 0).unwrap().2.starts_with("Today at"));
        let y = days_since(2020, 5, 5);
        let mut v = vec![Day { yearly: true, told: days_since(2026, 5, 5), ..d(y) }];
        assert_eq!(due_of(&mut v, (days_since(2026, 5, 5), 900), 0), None);
        assert!(due_of(&mut v, (days_since(2027, 5, 5), 900), 0).is_some());
        let mut v = vec![Day { again: 50, told: 100, ..d(100) }];
        assert!(due_of(&mut v, (100, 0), 49).is_none() && due_of(&mut v, (100, 0), 50).is_some() && due_of(&mut v, (100, 0), 51).is_none());
    }
    #[test]
    fn texts() {
        assert_eq!(read_text("Dinner at 7pm"), ("Dinner".into(), 1140));
        assert_eq!(read_text("Call at 18:30 "), ("Call".into(), 1110));
        assert_eq!(read_text("Exam in 2 hours"), ("Exam in 2 hours".into(), -1));
        assert_eq!(read_text("Meet at home"), ("Meet at home".into(), -1));
        assert!(is_birthday("Mom's Birthday") && !is_birthday("Dentist"));
    }
}

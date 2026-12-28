// How long the screen was used today, and with what. It is only counted while one of the two
// tiles is on the bar, and stays on this PC. The same clock knows when it is time for a break
use crate::{ai::days_since, apps, bar::*, config, geom::*, gfx::*, icons::*, live::{self, DAYS}, panel::*, theme::*, toast::Do, ui::*, widgets::*};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    System::{Power::*, SystemInformation::GetTickCount},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
struct Book {
    // day since 1970 -> app -> seconds
    days: BTreeMap<i64, BTreeMap<String, u32>>,
    // app -> its name and where it is
    names: BTreeMap<String, (String, String)>,
}

// for the tile, in whole minutes, so it only changes once a minute
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Screen {
    pub today: u32,
    // the last seven days, today is the last one
    pub week: Vec<u32>,
    // minutes without a break
    pub work: u32,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);
// seconds without a break, and when to say it again
static WORK: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));
const FILE: &str = "screen.json";
const KEEP: i64 = 60;
// nobody is there after this many seconds without mouse and keyboard
const AWAY: u32 = 180;
// this long away from the PC counts as a break
const REST: f32 = 300.0;

fn with<T>(f: impl FnOnce(&mut Book) -> T) -> T {
    f(BOOK.lock().unwrap().get_or_insert_with(|| if crate::unseen() { Book::default() } else { config::read(FILE) }))
}
fn today() -> i64 {
    let t = now();
    days_since(t.wYear as i64, t.wMonth as i64, t.wDay as i64)
}

fn idle() -> u32 {
    let mut l = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut l);
        GetTickCount().wrapping_sub(l.dwTime) / 1000
    }
}
// a film keeps the screen on, and somebody watches it
fn watching() -> bool {
    let mut v = 0u32;
    let ok = unsafe { CallNtPowerInformation(SystemExecutionState, None, 0, Some(&mut v as *mut u32 as _), 4) }.is_ok();
    ok && v & 2 != 0 && !live::LIVE.lock().unwrap().as_ref().is_some_and(|l| l.awake)
}

// the app in front, nothing when the PC is locked
fn front() -> Option<(String, String)> {
    let h: HWND = unsafe { GetForegroundWindow() };
    if h.is_invalid() {
        return None;
    }
    apps::who(h).filter(|a| !["lockapp.exe", "logonui.exe"].iter().any(|n| a.0.ends_with(n)) && !a.0.contains("lockapp"))
}

pub fn work() {
    if crate::testing() {
        return;
    }
    let (mut last, mut saved, mut away, mut old) = (Instant::now(), Instant::now(), 0.0f32, Screen::default());
    loop {
        std::thread::sleep(Duration::from_secs(3));
        // sleep and long pauses of the PC don't count
        let real = std::mem::replace(&mut last, Instant::now()).elapsed().as_secs_f32();
        let dt = real.min(6.0);
        let (count, rest) = (live::wanted("screen"), live::wanted("breaks"));
        if !count && !rest {
            continue;
        }
        let i = idle();
        let app = if i < AWAY || i < 3 * 3600 && watching() { front() } else { None };
        let there = app.is_some();
        if let Some((k, path)) = app.filter(|_| count) {
            let new = with(|b| !b.names.contains_key(&k)).then(|| apps::app_name(&path));
            with(|b| {
                if let Some(n) = new {
                    b.names.insert(k.clone(), (n, path));
                }
                add(b, today(), &k, dt);
            });
        }
        let limit = live::cfg().break_min.max(5) as f32 * 60.0;
        let say = {
            let mut w = WORK.lock().unwrap();
            away = if there { 0.0 } else { away + real };
            // the time until it was clear that nobody is there belongs to the break
            if away + if there { 0.0 } else { AWAY as f32 } >= REST || real > REST {
                *w = (0.0, 0.0);
            } else if there {
                w.0 += dt;
            }
            let now = rest && w.0 >= limit.max(w.1);
            if now {
                w.1 = w.0 + 600.0;
            }
            now
        };
        if say {
            let m = (WORK.lock().unwrap().0 / 60.0).round();
            crate::toast::say("Time for a break", &format!("You have been at the PC for {m:.0} minutes. Look out of the window, walk a little."), &["I'm on it", "In 10 minutes"], "break", false);
        }
        let new = shown();
        if new != old {
            old = new.clone();
            live::put(|l| l.screen = new);
        }
        if count && saved.elapsed().as_secs() >= 60 {
            saved = Instant::now();
            with(|b| config::write(FILE, b));
        }
    }
}
fn add(b: &mut Book, day: i64, k: &str, dt: f32) {
    // parts of a second wait here for the next time
    static LEFT: Mutex<f32> = Mutex::new(0.0);
    let mut l = LEFT.lock().unwrap();
    *l += dt;
    let s = l.floor();
    *l -= s;
    *b.days.entry(day).or_default().entry(k.into()).or_default() += s as u32;
    if b.days.keys().next().is_some_and(|d| *d < day - KEEP) {
        b.days.retain(|d, _| *d >= day - KEEP);
        let days = &b.days;
        b.names.retain(|n, _| days.values().any(|d| d.contains_key(n)));
    }
}
fn total(b: &Book, d: i64) -> u32 {
    b.days.get(&d).map(|d| d.values().sum()).unwrap_or(0)
}
fn shown() -> Screen {
    let t = today();
    let w = (WORK.lock().unwrap().0 / 60.0) as u32;
    with(|b| Screen { today: total(b, t) / 60, week: (0..7).map(|i| total(b, t - 6 + i) / 60).collect(), work: w })
}
#[cfg(test)]
pub fn counted() -> (u32, f32) {
    (with(|b| total(b, today())), WORK.lock().unwrap().0)
}
pub fn answered(d: &Do) {
    match d {
        Do::Press(0, _) => *WORK.lock().unwrap() = (0.0, 0.0),
        Do::Press(..) => {
            let mut w = WORK.lock().unwrap();
            w.1 = w.0 + 600.0;
        }
        _ => {}
    }
}

// minutes as "3h 24m"
pub fn long(m: u32) -> String {
    if m < 60 { format!("{m}m") } else { format!("{}h {:02}m", m / 60, m % 60) }
}

pub fn tile(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let th = cx.th;
    let s = &cx.l.screen;
    let t = long(s.today);
    let week = |ui: &mut Ui, q: R| {
        let most = s.week.iter().copied().max().unwrap_or(0).max(60) as f32;
        let step = q.w / 7.0;
        for i in 0..7 {
            let v = s.week.get(i).copied().unwrap_or(0) as f32 / most;
            let h = ui.go(sub(id, 10 + i as u64), v, SOFT) * q.h;
            let b = R::new(q.x + step * i as f32 + 1.0, q.b() - h.max(2.0), step - 2.0, h.max(2.0));
            ui.pen.fill(b, if th.bevel { 0.0 } else { 1.5f32.min(b.h / 2.0) }, if i == 6 { th.accent } else { th.text.a(0.32) });
        }
    };
    match face {
        "Week" => {
            ui.pen.text(&t, r.x + 14.0, r.cy() - 7.0, 15.0, 600, th.text, Al::L);
            ui.pen.text("today", r.x + 14.0, r.cy() + 10.5, 11.0, 500, th.dim, Al::L);
            week(ui, R::new(r.r() - 72.0, r.cy() - 14.0, 58.0, 28.0));
        }
        "Number" => {
            ui.pen.text(&t, r.cx(), r.cy() - 7.0, 15.0, 600, th.text, Al::M);
            ui.pen.text("on screen", r.cx(), r.cy() + 10.5, 10.5, 500, th.dim, Al::M);
        }
        _ => {
            let q = R::mid(r.x + 26.0, r.cy(), 32.0, 32.0);
            ui.pen.fill(q, th.tr * 0.68, th.hover);
            ui.pen.icon(MONITOR, q.cx(), q.cy(), 18.0, th.text);
            ui.pen.text("Screen time", q.r() + 10.0, r.cy() - 8.5, 11.5, 500, th.dim, Al::L);
            ui.roll(sub(id, 2), &t, q.r() + 10.0, r.cy() + 8.5, 14.0, 600, th.text);
        }
    }
    if ui.clicked(id) {
        cx.acts.push(Act::Pop(PopKind::Screen));
    }
}

pub fn breaks(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let th = cx.th;
    let (w, all) = (cx.l.screen.work, cx.cfg.break_min.max(5));
    let left = all.saturating_sub(w);
    let f = ui.go(sub(id, 1), (w as f32 / all as f32).min(1.0), SOFT);
    let x = if face == "Ring" { r.cx() } else { r.x + 27.0 };
    ui.pen.circle(x, r.cy(), 16.0, 2.6, th.track);
    ui.pen.arc(x, r.cy(), 16.0, 2.6, f, th.accent);
    ui.pen.icon_w(EYE, x, r.cy(), 15.0, 2.2, th.text);
    if face != "Ring" {
        ui.pen.text("Next break", r.x + 54.0, r.cy() - 8.5, 11.5, 500, th.dim, Al::L);
        ui.pen.text(&if left == 0 { "Now".into() } else { format!("{left} min") }, r.x + 54.0, r.cy() + 8.5, 14.0, 600, th.text, Al::L);
    }
    if ui.over(id) && ui.wheel != 0.0 {
        cx.acts.push(Act::Break(ui.wheel.signum() as i32 * 5));
    }
    if ui.clicked(id) {
        *WORK.lock().unwrap() = (0.0, 0.0);
        live::put(|l| l.screen.work = 0);
        cx.acts.push(Act::Say("Starting over. Enjoy your break".into()));
    }
}

pub struct Usage {
    // days back
    day: usize,
    list: Scroll,
    sure: bool,
}
impl Default for Usage {
    fn default() -> Self {
        Usage { day: 0, list: Scroll::default(), sure: false }
    }
}
const WIDE: f32 = 340.0;
const TOP: f32 = 218.0;
const ROW: f32 = 40.0;

impl Usage {
    fn apps(&self) -> Vec<(String, String, String, u32)> {
        let d = today() - self.day as i64;
        let mut v: Vec<_> = with(|b| b.days.get(&d).into_iter().flatten().map(|(k, s)| { let n = b.names.get(k).cloned().unwrap_or_default(); (k.clone(), n.0, n.1, *s) }).collect());
        // what was open for a moment doesn't matter
        v.retain(|a| a.3 >= 30);
        v.sort_by_key(|a| std::cmp::Reverse(a.3));
        v
    }
}
impl Panel for Usage {
    fn kind(&self) -> PopKind {
        PopKind::Screen
    }
    fn size(&mut self, _: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        let n = self.apps().len().max(1) as f32;
        (WIDE, (TOP + n * ROW + 54.0).min(TOP + 6.5 * ROW + 54.0).min(tall))
    }
    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let t = today();
        let day = t - self.day as i64;
        let (all, before) = with(|b| (total(b, day) / 60, total(b, day - 1) / 60));
        title(ui, th, r, "Screen time");
        let w = ui.pen.text(&long(all), r.x + 20.0, r.y + 66.0, 27.0, 600, th.text, Al::L);
        let name = match self.day {
            0 => "today".to_string(),
            1 => "yesterday".into(),
            _ => crate::work::day_name(day),
        };
        ui.pen.text(&name, r.x + 28.0 + w, r.y + 70.5, 13.0, 500, th.dim, Al::L);
        if before > 0 && self.day > 0 {
            let s = if all >= before { format!("{} more than the day before", long(all - before)) } else { format!("{} less than the day before", long(before - all)) };
            ui.pen.text(&s, r.x + 20.0, r.y + 92.0, 12.0, 500, th.dim, Al::L);
        } else {
            let v: Vec<u32> = with(|b| (1..7).map(|i| total(b, t - i) / 60).filter(|m| *m > 0).collect());
            let s = if v.is_empty() { "Counted from now on, only on this PC".into() } else { format!("{} a day on average this week", long(v.iter().sum::<u32>() / v.len() as u32)) };
            ui.pen.text(&s, r.x + 20.0, r.y + 92.0, 12.0, 500, th.dim, Al::L);
        }
        // the week, a click shows that day
        let c = R::new(r.x + 16.0, r.y + 110.0, r.w - 32.0, 74.0);
        let v: Vec<u32> = with(|b| (0..7).map(|i| total(b, t - 6 + i) / 60).collect());
        let most = v.iter().copied().max().unwrap_or(0).max(60) as f32;
        let step = c.w / 7.0;
        for (i, m) in v.iter().enumerate() {
            let k = sub(id("scr-day"), i as u64);
            let q = R::new(c.x + step * i as f32, c.y, step, c.h + 20.0);
            ui.hit(k, q);
            let h = ui.hover(k);
            let on = ui.go(sub(k, 1), (6 - i == self.day) as u32 as f32, SNAP);
            let tall = (ui.go_from(sub(k, 2), 0.0, *m as f32 / most, SOFT) * (c.h - 16.0)).max(3.0);
            let b = R::new(q.cx() - 13.0, c.b() - tall, 26.0, tall);
            ui.pen.fill(b, if th.bevel { 0.0 } else { 5.0f32.min(tall / 2.0) }, th.track.a(1.0 + 0.5 * h).mix(th.accent, on));
            let show = h.max(on);
            if show > 0.01 && *m > 0 {
                ui.pen.text(&long(*m), q.cx(), b.y - 8.0, 10.0, 600, th.text.a(show), Al::M);
            }
            let wd = (t - 6 + i as i64 + 4).rem_euclid(7) as usize;
            ui.pen.text(DAYS[wd], q.cx(), c.b() + 11.0, 10.5, if 6 - i == self.day { 700 } else { 500 }, th.dim.mix(th.text, on), Al::M);
            if ui.clicked(k) {
                self.day = 6 - i;
                self.list.to = 0.0;
            }
        }
        let a = self.apps();
        let area = R::new(r.x + 8.0, r.y + TOP, r.w - 16.0, r.h - TOP - 54.0);
        if a.is_empty() {
            ui.pen.text("Nothing counted on this day", r.cx(), area.cy(), 12.5, 500, th.faint, Al::M);
        }
        let tall = a.len() as f32 * ROW;
        let top = self.list.begin(ui, area, tall);
        let big = a.first().map(|a| a.3).unwrap_or(1).max(1) as f32;
        for (i, (k, n, path, s)) in a.iter().enumerate() {
            let q = R::new(area.x, top + i as f32 * ROW, area.w, ROW);
            if q.b() < area.y || q.y > area.b() {
                continue;
            }
            let p = ui.pen.snap(R::mid(q.x + 26.0, q.cy(), 26.0, 26.0));
            sh.pic(&ui.pen, &format!("find:{path}"), n, path, p, 1.0, 1.0);
            let x = q.x + 48.0;
            ui.pen.text_max(n, x, q.cy() - 6.5, 12.5, 500, th.text, Al::L, q.r() - 80.0 - x);
            ui.pen.text(&if *s < 60 { "<1m".into() } else { long(s / 60) }, q.r() - 12.0, q.cy() - 6.5, 12.0, 600, th.text, Al::R);
            let f = ui.go(sub(id("scr-app"), crate::ui::id(k)), *s as f32 / big, SOFT);
            bar(&ui.pen, th, R::new(x, q.cy() + 8.0, q.r() - 12.0 - x, 3.0), f);
        }
        self.list.end(ui, th, id("scr-l"), area, tall);
        ui.pen.fill(R::new(r.x + 18.0, r.b() - 47.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
        let k = id("scr-clear");
        if link(ui, th, k, R::new(r.x + 8.0, r.b() - 43.0, r.w - 16.0, 36.0), TRASH, if self.sure { "Click again to delete all days" } else { "Delete this history" }) {
            if std::mem::replace(&mut self.sure, true) && !crate::dry("delete screen time") {
                with(|b| *b = Book::default());
                if !crate::unseen() {
                    with(|b| config::write(FILE, b));
                }
                let s = shown();
                live::put(|l| l.screen = s);
                self.sure = false;
            }
        } else if self.sure && !ui.over(k) {
            self.sure = false;
        }
        vec![]
    }
}

pub fn demo() -> Screen {
    Screen { today: 204, week: vec![310, 265, 190, 342, 280, 120, 204], work: 32 }
}
#[cfg(debug_assertions)]
pub fn demo_book() {
    let t = today();
    let p = |n: &str, f: &str| (f.to_lowercase(), (n.to_string(), f.to_string()));
    let names: BTreeMap<_, _> = [p("Notepad", "C:\\Windows\\notepad.exe"), p("Paint", "C:\\Windows\\System32\\mspaint.exe"), p("Windows Explorer", "C:\\Windows\\explorer.exe"), p("Registry Editor", "C:\\Windows\\regedit.exe")].into();
    let days = demo().week.iter().enumerate().map(|(i, m)| (t - 6 + i as i64, names.keys().enumerate().map(|(j, k)| (k.clone(), m * 60 * [50, 25, 15, 10][j] / 100)).collect())).collect();
    *BOOK.lock().unwrap() = Some(Book { days, names });
}

#[cfg(test)]
mod tests {
    use super::*;
    // the real thing: cargo test looks -- --ignored --nocapture
    #[test]
    #[ignore]
    fn looks() {
        println!("app in front: {}, idle {} s, film {}", front().is_some(), idle(), watching());
    }
    #[test]
    fn counting() {
        let mut b = Book::default();
        b.names.insert("old".into(), Default::default());
        b.names.insert("a".into(), Default::default());
        add(&mut b, 10, "old", 3.0);
        for _ in 0..100 {
            add(&mut b, 100, "a", 3.25);
        }
        // nothing gets lost, and very old days go away together with their names
        assert!((324..=326).contains(&total(&b, 100)), "{}", total(&b, 100));
        assert_eq!((b.days.len(), b.names.len()), (1, 1));
        assert_eq!((long(0), long(59), long(60), long(204)), ("0m".into(), "59m".into(), "1h 00m".into(), "3h 24m".into()));
    }
}

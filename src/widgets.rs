use crate::{ai, beat, config::Config, counts, custom::*, faces, geom::*, gfx::*, grab::Tool, icons::*, live::*, steam, theme::*, ui::*};
use std::time::Instant;
use windows::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime, System::SystemInformation::GetSystemTime, System::Time::*};

pub const H: f32 = 48.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PopKind {
    Start,
    Search,
    Calendar,
    Weather,
    Media,
    Sound,
    Tray,
    Wifi,
    Blue,
    // number of the provider in ai::MAKERS
    Ai(u8),
    Tools,
    Clip,
    Shelf,
    Bell,
    Notes,
    Habits,
    Screen,
    Steam,
    // made from the key of the tile, see counts.rs
    Num(u64),
}

pub enum Act {
    Start,
    Pop(PopKind),
    Do(Cmd),
    Open(&'static str),
    Menu(crate::pops::MenuAct),
    TaskView,
    NextLang,
    // waits until the panel is gone, then works on the whole screen
    Tool(Tool),
    // number of the clip, true = only its letters
    Paste(u64, bool),
    // the menu of another program comes, the panel stays
    TrayMenu,
    Awake,
    // so many minutes more until a break
    Break(i32),
    Say(String),
}

#[derive(Default)]
pub struct Clockwork {
    pub timer_set: f32,
    pub timer_left: f32,
    pub timer_from: Option<Instant>,
    pub focus_left: f32,
    pub focus_from: Option<Instant>,
    pub focus_round: u32,
    pub focus_rest: bool,
    pub watch: f32,
    pub watch_from: Option<Instant>,
}

fn left(l: f32, from: Option<Instant>) -> f32 {
    (l - from.map(|f| f.elapsed().as_secs_f32()).unwrap_or(0.0)).max(0.0)
}

impl Clockwork {
    pub fn new(c: &Config) -> Clockwork {
        Clockwork { timer_set: c.timer_min as f32 * 60.0, timer_left: c.timer_min as f32 * 60.0, focus_left: c.focus_min as f32 * 60.0, ..Default::default() }
    }
    pub fn timer(&self) -> f32 {
        left(self.timer_left, self.timer_from)
    }
    pub fn focus(&self) -> f32 {
        left(self.focus_left, self.focus_from)
    }
    pub fn sw(&self) -> f32 {
        self.watch + self.watch_from.map(|f| f.elapsed().as_secs_f32()).unwrap_or(0.0)
    }
    pub fn timer_go(&mut self) {
        if self.timer_from.is_some() {
            self.timer_left = self.timer();
            self.timer_from = None;
        } else {
            if self.timer_left <= 0.0 {
                self.timer_left = self.timer_set;
            }
            self.timer_from = Some(Instant::now());
        }
    }
    pub fn timer_to(&mut self, secs: f32) {
        self.timer_set = secs.clamp(60.0, 99.0 * 60.0);
        self.timer_left = self.timer_set;
    }
    pub fn focus_go(&mut self) {
        if self.focus_from.is_some() {
            self.focus_left = self.focus();
            self.focus_from = None;
        } else {
            self.focus_from = Some(Instant::now());
        }
    }
    pub fn focus_skip(&mut self, c: &Config) {
        if self.focus_rest {
            self.focus_round = (self.focus_round + 1) % 4;
        }
        self.focus_rest = !self.focus_rest;
        let m = if !self.focus_rest { c.focus_min } else if self.focus_round == 3 { 15 } else { 5 };
        self.focus_left = m as f32 * 60.0;
        if self.focus_from.is_some() {
            self.focus_from = Some(Instant::now());
        }
    }
    pub fn watch_go(&mut self) {
        if self.watch_from.is_some() {
            self.watch = self.sw();
            self.watch_from = None;
        } else {
            self.watch_from = Some(Instant::now());
        }
    }
    // text to show when something has just run out
    pub fn tick(&mut self, c: &Config) -> Option<&'static str> {
        if self.timer_from.is_some() && self.timer() <= 0.0 {
            self.timer_from = None;
            self.timer_left = self.timer_set;
            return Some("Timer is done");
        }
        if self.focus_from.is_some() && self.focus() <= 0.0 {
            let rest = self.focus_rest;
            self.focus_skip(c);
            return Some(if rest { "Break is over, back to work" } else { "Focus round done, take a break" });
        }
        None
    }
    pub fn running(&self) -> bool {
        self.timer_from.is_some() || self.focus_from.is_some() || self.watch_from.is_some()
    }
}

pub struct Ctx<'a> {
    pub th: &'a Theme,
    pub l: &'a Live,
    pub cfg: &'a Config,
    pub cw: &'a mut Clockwork,
    pub lang: &'a str,
    pub acts: Vec<Act>,
}

pub fn now() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}

// how much larger than usual widgets are drawn. They have to fit into the bar
pub fn inner(th: &Theme) -> f32 {
    th.v(K::Inner).min(th.v(K::BarH) / 46.0)
}
// as wide as the tile of this widget
pub fn tile_w(th: &Theme, w: &str, l: &Live, cfg: &Config) -> f32 {
    width(th, w, l, cfg) * inner(th)
}
// draws it into its tile
pub fn draw_in(ui: &mut Ui, c: &mut Ctx, w: &str, k: u64, r: R) {
    let s = inner(c.th);
    ui.pen.push(s, r.cx(), r.cy(), 0.0, 0.0);
    draw(ui, c, w, k, R::mid(r.cx(), r.cy(), r.w / s, H));
    ui.pen.pop();
}
// the tile around it, seen from inside
pub fn around(th: &Theme, r: R) -> (R, Rad) {
    let s = inner(th);
    (R::mid(r.cx(), r.cy(), r.w, th.v(K::BarH) / s), th.rad(K::TileR).times(1.0 / s))
}

pub fn width(th: &Theme, w: &str, l: &Live, cfg: &Config) -> f32 {
    if let Some(v) = faces::width(w, th.face(w), l, cfg) {
        return v;
    }
    match w {
        "search" => 148.0,
        "media" => 176.0,
        "weather" => 124.0,
        "clock" => 78.0 + if cfg.seconds { 21.0 } else { 0.0 } + if cfg.h24 { 0.0 } else { 23.0 },
        "quick" => 180.0,
        "rings" => 174.0,
        "tray" => 38.0,
        "notes" | "calendar" => 158.0,
        "screen" => 138.0,
        "breaks" | "habits" => 138.0,
        "forecast" => 262.0,
        "week" => 274.0,
        "system" => 232.0,
        "net" => 172.0,
        "storage" => 148.0,
        "devices" => (l.devices.len().max(1) as f32 * 40.0 + 14.0).max(if l.devices.is_empty() { 118.0 } else { 0.0 }),
        "worldclock" => 162.0,
        "timer" | "stopwatch" => 158.0,
        "focus" => 190.0,
        "steam" => 164.0,
        w if w.starts_with("num:") => counts::wide(w),
        w => match w.strip_prefix("ai:").and_then(ai::maker) {
            Some((_, m)) => ai::wide(m, l.ai.get(m.id)),
            None => H,
        },
    }
}

fn mmss(s: f32) -> String {
    let s = s.ceil() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

// no "-0"
pub fn deg(t: f32) -> String {
    format!("{:.0}°", t.round() + 0.0)
}

pub fn speed(b: f32) -> String {
    if b >= 1.0e6 {
        format!("{:.1} MB/s", b / 1.0e6)
    } else {
        format!("{:.0} KB/s", b / 1.0e3)
    }
}

pub fn sky(p: &mut Pen, th: &Theme, code: u32, day: bool, cx: f32, cy: f32, s: f32) {
    let top = th.text;
    let bot = th.text.mix(if th.light { C::w(1.0) } else { C::k(1.0) }, 0.32);
    let bot = C(bot.0, bot.1, bot.2, 1.0);
    let sun = |p: &mut Pen, x: f32, y: f32, s: f32| {
        if day {
            p.icon2(SUN, x, y, s, top, bot);
            p.icon_w(SUN_RAYS, x, y, s, 2.0, top);
        } else {
            p.icon2(MOON_F, x, y, s * 0.86, top, bot);
        }
    };
    if code == 0 {
        return sun(p, cx, cy, s);
    }
    if code <= 2 {
        sun(p, cx + s * 0.17, cy - s * 0.17, s * 0.72);
        p.icon2(CLOUD, cx - s * 0.07, cy + s * 0.09, s * 0.84, top, bot);
        return;
    }
    let wet = matches!(code, 45..=48 | 51..=99);
    let up = if wet { -s * 0.12 } else { 0.0 };
    p.icon2(CLOUD, cx, cy + up, s * if wet { 0.9 } else { 1.0 }, top, bot);
    let under = match code {
        45 | 48 => FOG,
        71..=77 | 85 | 86 => SNOW,
        95..=99 => {
            p.icon(FLASH, cx, cy + up * 0.2, s * 0.95, th.text);
            return;
        }
        51..=99 => RAIN,
        _ => return,
    };
    p.icon_w(under, cx, cy + up, s * 0.9, 2.0, th.text);
}

pub fn bar(p: &Pen, th: &Theme, r: R, f: f32) {
    let f = f.clamp(0.0, 1.0);
    let r = R::mid(r.cx(), r.cy(), r.w, r.h * th.v(K::SlideH));
    let rad = r.h / 2.0 * th.v(K::SlideR);
    if th.bevel {
        p.fill(r, 0.0, C::hex(0x808080));
        p.fill(R::new(r.x, r.y, r.w * f, r.h), 0.0, th.accent);
        return;
    }
    p.fill(r, rad, th.track);
    if f > 0.005 {
        p.fill(R::new(r.x, r.y, (r.w * f).max(r.h), r.h), rad, th.accent);
    }
}

// round button with a hover plate
pub fn knob(ui: &mut Ui, th: &Theme, id: u64, d: &'static str, cx: f32, cy: f32, plate: f32, size: f32, c: C) -> bool {
    let r = R::mid(cx, cy, plate, plate);
    ui.hit(id, r);
    let (h, k) = (ui.hover(id), ui.press(id));
    ui.pen.fill(r, if th.bevel { 0.0 } else { plate * 0.32 }, th.hover.a(h * 1.5));
    ui.pen.icon(d, cx, cy, size * (1.0 - 0.12 * k), c);
    ui.clicked(id)
}

fn solid_knob(ui: &mut Ui, th: &Theme, id: u64, d: &'static str, cx: f32, cy: f32, rad: f32) -> bool {
    ui.hit(id, R::mid(cx, cy, rad * 2.0 + 4.0, rad * 2.0 + 4.0));
    let (h, k) = (ui.hover(id), ui.press(id));
    let q = rad * (1.0 + 0.06 * h - 0.08 * k);
    if th.bevel {
        ui.pen.fill(R::mid(cx, cy, q * 2.0, q * 2.0), 0.0, th.accent);
    } else {
        ui.pen.dot(cx, cy, q, th.accent);
    }
    ui.pen.icon(d, cx, cy, rad * 0.95, th.on_accent);
    ui.clicked(id)
}

pub fn draw(ui: &mut Ui, cx: &mut Ctx, w: &str, id: u64, r: R) {
    if faces::draw(ui, cx, w, id, r) || faces::own(ui, cx, w, id, r) {
        return;
    }
    let th = cx.th;
    let l = cx.l;
    let (a, b) = (r.cy() - 9.0, r.cy() + 9.0);
    match w {
        "start" => {
            let k = ui.hover(id);
            let s = 1.0 + 0.09 * k - 0.1 * ui.press(id);
            ui.pen.icon_grow(LOGO, r.cx(), r.cy(), 24.0, 0.0, s, th.text, th.text.mix(if th.light { C::w(1.0) } else { C::k(1.0) }, 0.14).a(1.0));
            if ui.clicked(id) {
                cx.acts.push(Act::Start);
            }
        }
        "search" => {
            faces::looking(ui, r, "Search or type", 12.0, 500, th.text, th.dim);
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Search));
            }
        }
        "media" => {
            let m = l.media.as_ref();
            if cx.cfg.beat && m.is_some_and(|m| m.playing) {
                beat::draw(ui, th, r, l.demo);
            }
            let s = m.map(|m| if m.artist.is_empty() { m.title.clone() } else { format!("{} · {}", m.title, m.artist) }).unwrap_or("Nothing playing".into());
            ui.pen.text_max(&s, r.cx(), a - 1.0, 11.5, 600, if m.is_some() { th.text } else { th.dim }, Al::M, r.w - 24.0);
            let on = if m.is_some() { th.text } else { th.faint };
            let play = m.is_some_and(|m| m.playing);
            let y = b + 0.5;
            if knob(ui, th, sub(id, 1), PREV, r.cx() - 28.0, y, 24.0, 13.0, on) {
                cx.acts.push(Act::Do(Cmd::Prev));
            }
            if knob(ui, th, sub(id, 2), if play { PAUSE } else { PLAY }, r.cx(), y, 24.0, 14.0, on) {
                cx.acts.push(Act::Do(Cmd::Toggle));
            }
            if knob(ui, th, sub(id, 3), NEXT, r.cx() + 28.0, y, 24.0, 13.0, on) {
                cx.acts.push(Act::Do(Cmd::Next));
            }
            if ui.clicked(id) && m.is_some() {
                cx.acts.push(Act::Pop(PopKind::Media));
            }
        }
        "weather" => {
            if let Some(v) = &l.weather {
                // picture and words are one group in the middle of the tile
                let (t, word) = (deg(v.temp), weather_word(v.code));
                let w = ui.pen.tw(&t, 17.0, 500).max(ui.pen.tw(word, 10.5, 500)).min(r.w - 54.0);
                let x = r.cx() - (35.0 + w) / 2.0;
                sky(&mut ui.pen, th, v.code, v.day, x + 13.0, r.cy(), 27.0);
                ui.pen.text(&t, x + 35.0, a + 1.0, 17.0, 500, th.text, Al::L);
                ui.pen.text_max(word, x + 35.0, b + 2.0, 10.5, 500, th.dim, Al::L, r.w - 54.0);
            } else {
                ui.pen.icon(CLOUD, r.x + 25.0, r.cy(), 24.0, th.track);
                ui.pen.text("Weather", r.x + 45.0, a, 11.5, 600, th.dim, Al::L);
                ui.pen.text(if l.weather_err { "No network" } else { "Loading" }, r.x + 45.0, b, 10.5, 500, th.faint, Al::L);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Weather));
            }
        }
        "clock" => {
            let t = now();
            let h = if cx.cfg.h24 { t.wHour } else { (t.wHour + 11) % 12 + 1 };
            let s = if cx.cfg.h24 { format!("{:02}:{:02}", h, t.wMinute) } else { format!("{}:{:02}", h, t.wMinute) };
            let y = r.cy() - 6.0;
            let full = ui.pen.tw("0", 22.0, 500) * (s.len() - 1) as f32 + ui.pen.tw(":", 22.0, 500);
            let mut rest = 0.0;
            if cx.cfg.seconds {
                rest += 2.0 + ui.pen.tw("0", 12.5, 500) * 2.0 + ui.pen.tw(":", 12.5, 500);
            }
            if !cx.cfg.h24 {
                rest += 5.0 + ui.pen.tw("AM", 10.5, 700);
            }
            let mut x = r.cx() - (full + rest) / 2.0;
            let x0 = x;
            x += ui.roll(sub(id, 50), &s, x, y, 22.0, 500, th.text);
            // the small parts share the baseline of the big time
            let low = |size: f32| y + (22.0 - size) * 0.727 / 2.0;
            if cx.cfg.seconds {
                x += 2.0;
                x += ui.roll(sub(id, 60), &format!(":{:02}", t.wSecond), x, low(12.5), 12.5, 500, th.dim);
            }
            if !cx.cfg.h24 {
                ui.pen.text(if t.wHour < 12 { "AM" } else { "PM" }, x + 5.0, low(10.5), 10.5, 700, th.text, Al::L);
            }
            ui.pen.text(&format!("{} {} {}", DAYS[t.wDayOfWeek as usize], t.wDay, &MONTHS[t.wMonth as usize - 1][..3]), x0 + 1.0, r.cy() + 13.0, 11.0, 500, th.dim, Al::L);
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Calendar));
            }
        }
        "quick" => {
            let pill = |ui: &mut Ui, n: u64, x: f32, w: f32, on: bool| -> R {
                let q = R::new(x, r.cy() - 16.0, w, 32.0);
                let rad = if th.bevel { 0.0 } else { (th.tr * 1.24).min(16.0) };
                let h = ui.hover(sub(id, n)).max(if w > 40.0 { ui.hover(sub(id, n + 1)) } else { 0.0 });
                ui.pen.fill(q, rad, th.hover.a(0.45 + h * 0.8));
                ui.pen.stroke(q, rad, 1.0, th.track.a(if on { 1.35 } else { 0.8 }));
                q
            };
            let mut x = r.x + 8.0;
            let wired = l.link == Link::Lan;
            let wifi_on = wired || l.wifi.unwrap_or(false);
            for (n, d, on) in [(1u64, if wired { LAN } else if wifi_on { WIFI } else { WIFI_OFF }, wifi_on), (3, BT, l.bt.unwrap_or(false))] {
                let q = pill(ui, n, x, 60.0, on);
                let (p, c) = (R::new(q.x, q.y, 34.0, q.h), R::new(q.x + 34.0, q.y, 26.0, q.h));
                ui.hit(sub(id, n), p);
                ui.hit(sub(id, n + 1), c);
                let on = ui.go(sub(id, n + 20), on as u32 as f32, SNAP);
                ui.pen.icon(d, p.cx() + 1.0, q.cy(), 15.0, th.faint.mix(th.text, on));
                ui.pen.line_flat(q.x + 34.0, q.cy() - 6.0, q.x + 34.0, q.cy() + 6.0, 1.0, th.track);
                let hv = ui.hover(sub(id, n + 1));
                ui.pen.icon_w(RIGHT, c.cx() - 1.0 + hv * 1.5, q.cy(), 12.0, 2.4, th.dim.mix(th.text, hv));
                x += 65.0;
            }
            let q = pill(ui, 5, x, 32.0, true);
            ui.hit(sub(id, 5), q);
            ui.pen.icon(PANES, q.cx(), q.cy(), 15.0, th.text);
            if ui.clicked(sub(id, 1)) {
                match (wired, l.wifi) {
                    (false, Some(on)) => cx.acts.push(Act::Do(Cmd::Wifi(!on))),
                    _ => cx.acts.push(Act::Pop(PopKind::Wifi)),
                }
            }
            if ui.clicked(sub(id, 2)) {
                cx.acts.push(Act::Pop(PopKind::Wifi));
            }
            if ui.clicked(sub(id, 3)) {
                match l.bt {
                    Some(on) => cx.acts.push(Act::Do(Cmd::Bt(!on))),
                    None => cx.acts.push(Act::Pop(PopKind::Blue)),
                }
            }
            if ui.clicked(sub(id, 4)) {
                cx.acts.push(Act::Pop(PopKind::Blue));
            }
            if ui.clicked(sub(id, 5)) {
                cx.acts.push(Act::TaskView);
            }
        }
        "system" => {
            let q = R::mid(r.x + 26.0, r.cy(), 32.0, 32.0);
            ui.pen.fill(q, th.tr * 0.68, th.hover);
            ui.pen.icon(CPU, q.cx(), q.cy(), 19.0, th.text);
            let rows = [("CPU", String::new(), l.cpu), ("Memory", format!("{:.1} GB", l.ram_used), l.ram)];
            let x = q.r() + 10.0;
            let end = r.r() - 13.0;
            let (bx, mid) = (x + 53.0, end - 43.0);
            for (i, (n, t, f)) in rows.iter().enumerate() {
                let y = if i == 0 { a } else { b };
                ui.pen.text(n, x, y, 11.5, 600, th.text, Al::L);
                ui.pen.text(&format!("{:.0}%", f * 100.0), end, y, 11.5, 600, th.text, Al::R);
                ui.pen.text(t, mid, y, 10.5, 500, th.dim, Al::R);
                let f = ui.go(sub(id, 40 + i as u64), *f, SOFT);
                bar(&ui.pen, th, R::new(bx, y - 1.75, mid - bx - if t.is_empty() { 0.0 } else { 52.0 }, 3.5), f);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Open("taskmgr.exe"));
            }
        }
        "rings" => {
            let v = [(CPU_S, l.cpu), (GPU_S, l.gpu), (RAM_S, l.ram), (DISK_S, if l.disk_all > 0.0 { 1.0 - l.disk_free / l.disk_all } else { 0.0 })];
            for (i, (d, f)) in v.iter().enumerate() {
                ring(ui, th, sub(id, 30 + i as u64), d, *f, r.x + 27.0 + i as f32 * 40.0, r);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Open("taskmgr.exe"));
            }
        }
        "devices" => {
            if l.devices.is_empty() {
                ui.pen.icon(BATTERY, r.x + 22.0, r.cy(), 18.0, th.dim);
                ui.pen.text("No batteries", r.x + 38.0, r.cy(), 11.5, 500, th.dim, Al::L);
            }
            for (i, d) in l.devices.iter().enumerate() {
                let ic = [LAPTOP, HEADPHONES, MOUSE, KEYBOARD, GAMEPAD, PHONE, BT][d.kind.min(6) as usize];
                ring(ui, th, sub(id, 30 + i as u64), ic, d.pct as f32 / 100.0, r.x + 27.0 + i as f32 * 40.0, r);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Blue));
            }
        }
        "lang" => {
            ui.pen.text(cx.lang, r.cx(), r.cy(), 13.0, 700, th.text, Al::M);
            if ui.clicked(id) {
                cx.acts.push(Act::NextLang);
            }
        }
        "tray" => {
            let h = ui.hover(id);
            let (s, c) = (1.0 + 0.14 * h - 0.12 * ui.press(id), th.dim.mix(th.text, h));
            ui.pen.icon_grow(UP, r.cx(), r.cy() + 0.6, 18.0, 2.2, s, c, c);
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Tray));
            }
        }
        "volume" => {
            let v = if l.muted { 0.0 } else { l.vol };
            let f = ui.go(sub(id, 1), v, SNAP);
            ui.pen.circle(r.cx(), r.cy(), 16.5, 2.4, th.track);
            ui.pen.arc(r.cx(), r.cy(), 16.5, 2.4, f, th.accent);
            ui.pen.icon(if l.muted || v < 0.005 { VOL0 } else if v < 0.5 { VOL1 } else { VOL2 }, r.cx(), r.cy(), 16.0, th.text);
            if ui.over(id) && ui.wheel != 0.0 {
                cx.acts.push(Act::Do(Cmd::Vol((l.vol + ui.wheel * 0.02).clamp(0.0, 1.0))));
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Sound));
            }
        }
        "forecast" => {
            let Some(v) = &l.weather else {
                ui.pen.text(if l.weather_err { "No network" } else { "Loading weather" }, r.cx(), r.cy(), 11.5, 500, th.dim, Al::M);
                return;
            };
            sky(&mut ui.pen, th, v.code, v.day, r.x + 26.0, r.cy(), 27.0);
            ui.pen.text(&deg(v.temp), r.x + 48.0, a + 1.0, 17.0, 500, th.text, Al::L);
            ui.pen.text("Today", r.x + 48.0, b + 2.0, 10.5, 500, th.dim, Al::L);
            ui.pen.line_flat(r.x + 92.0, r.cy() - 15.0, r.x + 92.0, r.cy() + 15.0, 1.0, th.track);
            for (i, d) in v.days.iter().skip(1).take(3).enumerate() {
                let x = r.x + 120.0 + i as f32 * 53.0;
                ui.pen.text(&d.label, x, r.y + 9.5, 10.0, 500, th.dim, Al::M);
                sky(&mut ui.pen, th, d.code, true, x, r.cy() + 0.5, 15.0);
                let (h, lo) = (format!("{:.0}°", d.hi), format!("{:.0}°", d.lo));
                let w = ui.pen.tw(&h, 10.5, 600) + 4.0 + ui.pen.tw(&lo, 10.5, 500);
                let n = ui.pen.text(&h, x - w / 2.0, r.b() - 9.0, 10.5, 600, th.text, Al::L);
                ui.pen.text(&lo, x - w / 2.0 + n + 4.0, r.b() - 9.0, 10.5, 500, th.dim, Al::L);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Weather));
            }
        }
        "week" => {
            let t = now();
            ui.pen.text(MONTHS[t.wMonth as usize - 1], r.x + 13.0, r.y + 9.5, 10.5, 600, th.text, Al::L);
            if let Some(v) = &l.weather {
                ui.pen.text(&deg(v.temp), r.r() - 13.0, r.y + 9.5, 10.5, 600, th.text, Al::R);
            }
            for i in 0..7 {
                let (_, m, d, wd) = add_days(&t, i);
                let _ = m;
                let x = r.x + 26.0 + i as f32 * (r.w - 52.0) / 6.0;
                let q = R::mid(x, r.y + 31.5, 30.0, 28.0);
                if i == 0 {
                    ui.pen.fill(q, th.tr * 0.5, th.accent.a(0.9));
                }
                ui.pen.text(DAYS[wd], x, q.y + 8.5, 9.5, 500, if i == 0 { th.on_accent } else { th.dim }, Al::M);
                ui.pen.text(&d.to_string(), x, q.y + 20.0, 11.0, 600, if i == 0 { th.on_accent } else { th.text }, Al::M);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Calendar));
            }
        }
        "net" => {
            let (q, rad) = around(th, r);
            ui.pen.clip_round(q, rad);
            ui.pen.spark(R::new(r.x, r.cy() + 4.0, r.w, r.h / 2.0 - 8.0), &l.down_hist, 1.5, th.text.a(0.85), th.text.a(0.16));
            ui.pen.unclip_round();
            ui.pen.text("Network", r.x + 13.0, a - 3.0, 11.0, 600, th.text, Al::L);
            ui.pen.text(&speed(l.down), r.r() - 13.0, a - 3.0, 11.0, 600, th.text, Al::R);
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Wifi));
            }
        }
        "storage" => {
            let n = ui.pen.text(&format!("{:.0} GB", l.disk_free), r.x + 13.0, a + 1.0, 15.5, 500, th.text, Al::L);
            ui.pen.text("free", r.x + 13.0 + n + 6.0, a + 2.0, 11.0, 500, th.dim, Al::L);
            let f = if l.disk_all > 0.0 { 1.0 - l.disk_free / l.disk_all } else { 0.0 };
            let f = ui.go(sub(id, 1), f, SOFT);
            bar(&ui.pen, th, R::new(r.x + 13.0, b + 0.5, r.w - 26.0, 4.0), f);
            if ui.clicked(id) {
                cx.acts.push(Act::Open("ms-settings:storagesense"));
            }
        }
        "worldclock" => {
            for (i, (n, z)) in cx.cfg.clocks.iter().take(3).enumerate() {
                let x = r.x + 30.0 + i as f32 * 51.0;
                let (h, m) = in_zone(z);
                let day = (7..19).contains(&h);
                let (face, hand) = if day { (th.text, if th.light { C::hex(0xffffff) } else { C::hex(0x161617) }) } else { (th.track, th.text) };
                let y = r.y + 18.0;
                ui.pen.dot(x, y, 12.5, face);
                let hh = (h % 12) as f32 / 12.0 + m as f32 / 720.0;
                for (t, len, w) in [(hh, 6.0, 1.9), (m as f32 / 60.0, 9.0, 1.3)] {
                    let a = t * std::f32::consts::TAU;
                    ui.pen.line(x, y, x + a.sin() * len, y - a.cos() * len, w, hand);
                }
                ui.pen.text(n, x, r.b() - 9.0, 9.5, 600, th.dim, Al::M);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Calendar));
            }
        }
        "timer" => {
            let on = cx.cw.timer_from.is_some();
            let k = ui.go(sub(id, 1), on as u32 as f32, SNAP);
            let (q, rad) = around(th, r);
            ui.pen.stroke(q, rad, 1.6, th.accent.a(k * 0.75));
            ui.pen.text("Timer", r.x + 14.0, a - 2.5, 11.0, 500, th.dim, Al::L);
            ui.roll(sub(id, 2), &mmss(cx.cw.timer()), r.x + 14.0, b - 1.5, 20.0, 500, th.text);
            if solid_knob(ui, th, sub(id, 3), if on { PAUSE } else { PLAY }, r.r() - 27.0, r.cy(), 14.0) || ui.clicked(id) {
                cx.cw.timer_go();
            }
            if (ui.over(id) || ui.over(sub(id, 3))) && ui.wheel != 0.0 && !on {
                let v = cx.cw.timer_set + ui.wheel.signum() * 60.0;
                cx.cw.timer_to(v);
            }
        }
        "focus" => {
            let on = cx.cw.focus_from.is_some();
            let k = ui.go(sub(id, 1), on as u32 as f32, SNAP);
            let (q, rad) = around(th, r);
            ui.pen.stroke(q, rad, 1.6, th.accent.a(k * 0.75));
            let n = if cx.cw.focus_rest { "Break".to_string() } else { format!("Focus {}/4", cx.cw.focus_round + 1) };
            ui.pen.text(&n, r.x + 14.0, a - 2.5, 11.0, 500, th.dim, Al::L);
            ui.roll(sub(id, 2), &mmss(cx.cw.focus()), r.x + 14.0, b - 1.5, 20.0, 500, th.text);
            if knob(ui, th, sub(id, 4), SKIP, r.r() - 58.0, r.cy(), 28.0, 13.0, th.text) {
                cx.cw.focus_skip(cx.cfg);
            }
            if solid_knob(ui, th, sub(id, 3), if on { PAUSE } else { PLAY }, r.r() - 27.0, r.cy(), 14.0) || ui.clicked(id) {
                cx.cw.focus_go();
            }
        }
        "stopwatch" => {
            let on = cx.cw.watch_from.is_some();
            ui.pen.text("Stopwatch", r.x + 14.0, a - 2.5, 11.0, 500, th.dim, Al::L);
            let s = cx.cw.sw() as u32;
            let t = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) };
            ui.roll(sub(id, 2), &t, r.x + 14.0, b - 1.5, 20.0, 500, th.text);
            if !on && cx.cw.watch > 0.0 && knob(ui, th, sub(id, 4), RESET, r.r() - 56.0, r.cy(), 26.0, 14.0, th.dim) {
                cx.cw.watch = 0.0;
            }
            if solid_knob(ui, th, sub(id, 3), if on { PAUSE } else { PLAY }, r.r() - 27.0, r.cy(), 14.0) || ui.clicked(id) {
                cx.cw.watch_go();
            }
        }
        "tools" | "clip" => {
            let s = 20.0 * (1.0 + 0.08 * ui.hover(id) - 0.1 * ui.press(id));
            let (d, k) = match w {
                "clip" => (CLIP, PopKind::Clip),
                _ => (if l.awake { CUP } else { TOOLS }, PopKind::Tools),
            };
            ui.pen.icon_mid(d, r.cx(), r.cy(), s, th.text);
            // like on a phone: somebody listens or watches
            let on = w == "tools" && !(l.mic.is_empty() && l.cam.is_empty());
            let a = ui.go(sub(id, 1), on as u32 as f32, SNAP);
            if a > 0.01 {
                ui.pen.dot(r.r() - 10.5, r.y + 10.5, 3.6 * a, lamp(l));
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(k));
            }
        }
        "shelf" | "bell" => {
            let (icon, n, to) = if w == "bell" { (BELL, l.bell, PopKind::Bell) } else { (SHELF, l.shelf, PopKind::Shelf) };
            let s = 20.0 * (1.0 + 0.08 * ui.hover(id) - 0.1 * ui.press(id));
            ui.pen.icon_mid(icon, r.cx(), r.cy(), s, th.text);
            let a = ui.go(sub(id, 1), (n > 0) as u32 as f32, SNAP);
            if a > 0.01 {
                let t = n.clamp(1, 99).to_string();
                let q = R::mid(r.r() - 11.5, r.y + 11.5, (ui.pen.tw(&t, 9.5, 700) + 8.0).max(15.0) * a, 15.0 * a);
                ui.pen.fill(q, if th.bevel { 0.0 } else { q.h / 2.0 }, th.accent);
                ui.pen.text(&t, q.cx(), q.cy(), 9.5, 700, th.on_accent.a(a), Al::M);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(to));
            }
        }
        "trash" => {
            let h = ui.hover(id);
            ui.pen.icon(TRASH, r.cx(), r.cy() - 1.0, 22.0 * (1.0 + 0.08 * h), th.text);
            if l.trash_n > 0 {
                ui.pen.dot(r.cx() + 10.0, r.cy() - 11.0, 3.5, th.accent);
            }
            if ui.clicked(id) {
                cx.acts.push(Act::Open("shell:RecycleBinFolder"));
            }
        }
        "steam" => {
            steam::tile(ui, th, &l.steam, r);
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Steam));
            }
        }
        w if w.starts_with("num:") => {
            counts::tile(ui, th, w, l.counts.get(w), id, r);
            if ui.clicked(id) {
                cx.acts.push(Act::Pop(PopKind::Num(crate::ui::id(w))));
            }
        }
        w => {
            if let Some((n, m)) = w.strip_prefix("ai:").and_then(ai::maker) {
                ai::tile(ui, th, m, l.ai.get(m.id), cx.cfg.h24, id, r);
                if ui.clicked(id) {
                    cx.acts.push(Act::Pop(PopKind::Ai(n as u8)));
                }
            }
        }
    }
}

// green = camera, orange = microphone
pub fn lamp(l: &Live) -> C {
    C::hex(if !l.cam.is_empty() { 0x34c759 } else { 0xff9f0a })
}

fn ring(ui: &mut Ui, th: &Theme, k: u64, d: &'static str, f: f32, x: f32, r: R) {
    let y = r.y + 18.5;
    let f = ui.go(k, f, Feel(4.6, 1.0));
    ui.pen.circle(x, y, 12.0, 2.4, th.track);
    ui.pen.arc(x, y, 12.0, 2.4, f, th.accent);
    ui.pen.icon_w(d, x, y, 12.0, 2.2, th.text);
    ui.pen.text(&format!("{:.0}%", f * 100.0), x, r.b() - 8.5, 9.5, 600, th.dim, Al::M);
}

// date + n days: year, month, day, weekday
pub fn add_days(t: &SYSTEMTIME, n: i64) -> (i32, u32, u32, usize) {
    let (mut y, mut m, mut d) = (t.wYear as i32, t.wMonth as u32, t.wDay as i64 + n);
    while d > month_len(y, m) as i64 {
        d -= month_len(y, m) as i64;
        m += 1;
        if m > 12 {
            (m, y) = (1, y + 1);
        }
    }
    while d < 1 {
        m = if m == 1 { 12 } else { m - 1 };
        if m == 12 {
            y -= 1;
        }
        d += month_len(y, m) as i64;
    }
    (y, m, d as u32, weekday(y, m, d as u32))
}

pub fn month_len(y: i32, m: u32) -> u32 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub fn in_zone(z: &str) -> (u32, u32) {
    thread_local!(static ZONES: std::cell::RefCell<Vec<DYNAMIC_TIME_ZONE_INFORMATION>> = const { std::cell::RefCell::new(vec![]) });
    ZONES.with_borrow_mut(|v| unsafe {
        if v.is_empty() {
            let mut t = DYNAMIC_TIME_ZONE_INFORMATION::default();
            while EnumDynamicTimeZoneInformation(v.len() as u32, &mut t) == 0 {
                v.push(t);
            }
        }
        let mut o = SYSTEMTIME { wHour: 99, wMinute: 99, ..Default::default() };
        if let Some(t) = v.iter().find(|t| t.TimeZoneKeyName.iter().take_while(|c| **c != 0).copied().eq(z.encode_utf16())) {
            let _ = SystemTimeToTzSpecificLocalTimeEx(Some(t), &GetSystemTime(), &mut o);
        }
        (o.wHour as u32, o.wMinute as u32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zones() {
        let u = unsafe { GetSystemTime() };
        assert_eq!(in_zone("Tokyo Standard Time").0, (u.wHour as u32 + 9) % 24);
        assert_eq!(in_zone("India Standard Time").1, (u.wMinute as u32 + 30) % 60);
        for c in crate::settings::CITIES {
            assert_ne!(in_zone(c.2), (99, 99), "{}", c.1);
        }
    }
    #[test]
    fn degrees() {
        assert_eq!(deg(-0.3), "0°");
        assert_eq!(deg(-8.6), "-9°");
    }
}

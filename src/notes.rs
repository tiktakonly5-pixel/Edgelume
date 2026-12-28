// The list of things to do. "call Sam at 6pm" reminds at six
use crate::{bar::*, config, geom::*, gfx::*, icons::*, live, panel::*, theme::*, ui::*, widgets::*};
use serde::{Deserialize, Serialize};
use std::{sync::Mutex, time::SystemTime};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Note {
    pub id: u64,
    pub text: String,
    pub done: bool,
    // when to remind, in seconds since 1970. 0 = never
    pub at: u64,
    // important ones stay on top
    pub star: bool,
}

static NOTES: Mutex<Option<Vec<Note>>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Vec<Note>) -> T) -> T {
    f(NOTES.lock().unwrap().get_or_insert_with(|| config::read("notes.json")))
}
fn secs() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// tells the tile what is left to do
pub fn load() {
    let (open, all) = with(|v| {
        v.sort_by_key(|n| (n.done, !n.star));
        (v.iter().filter(|n| !n.done).cloned().collect::<Vec<_>>(), v.len())
    });
    live::put(|l| {
        l.todo = (open.first().map(|n| n.id).unwrap_or(0), all - open.len(), all);
        l.notes = open.into_iter().map(|n| n.text).collect();
    });
}
fn changed() {
    load();
    if !crate::unseen() {
        with(|v| config::write("notes.json", v));
    }
}

// what would be written down for this, and when it would remind
pub fn plan(s: &str) -> (String, String) {
    let t = clock();
    when(s, t).map(|(s, w)| (s, say(w, t, live::cfg().h24))).unwrap_or((s.into(), String::new()))
}

// returns what to tell the user. "!" at the end makes it important
pub fn add(s: &str) -> String {
    put(s, s.trim().ends_with('!'))
}
fn put(s: &str, star: bool) -> String {
    let s = s.trim();
    let s = Some(s.trim_end_matches('!').trim_end()).filter(|t| !t.is_empty()).unwrap_or(s);
    let (_, at) = plan(s);
    let (text, wait) = when(s, clock()).unwrap_or((s.into(), 0));
    with(|v| {
        let id = v.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        v.insert(0, Note { id, text, done: false, at: if wait > 0 { secs() + wait } else { 0 }, star });
    });
    changed();
    if at.is_empty() { "To-do added".into() } else { format!("Reminder set: {at}") }
}

// a reminder whose time has come
pub fn due() -> Option<(u64, String)> {
    let now = secs();
    let t = with(|v| v.iter_mut().find(|n| n.at != 0 && n.at <= now).map(|n| {
        n.at = 0;
        (!n.done).then(|| (n.id, n.text.clone()))
    }))?;
    changed();
    t
}

// the answer to a reminder: done, or in ten minutes again
pub fn answered(id: u64, d: &crate::toast::Do) {
    let crate::toast::Do::Press(i, _) = d else { return };
    with(|v| v.iter_mut().filter(|n| n.id == id).for_each(|n| if *i == 0 { n.done = true } else { n.at = secs() + 600 }));
    changed();
}
fn flip(id: u64) {
    with(|v| v.iter_mut().filter(|n| n.id == id).for_each(|n| (n.done, n.at) = (!n.done, 0)));
    changed();
}

// the box in front of the first one finishes it right on the bar
pub fn tile(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let (th, l) = (cx.th, cx.l);
    let (first, done, all) = l.todo;
    let f = ui.go(sub(id, 1), if all > 0 { done as f32 / all as f32 } else { 0.0 }, SOFT);
    if face == "Ring" {
        ui.pen.circle(r.cx(), r.cy(), 16.0, 3.0, th.track);
        ui.pen.arc(r.cx(), r.cy(), 16.0, 3.0, f, th.accent);
        if l.notes.is_empty() {
            ui.pen.icon_w(CHECK, r.cx(), r.cy(), 14.0, 3.0, th.text);
        } else {
            ui.pen.text(&l.notes.len().to_string(), r.cx(), r.cy(), 13.0, 700, th.text, Al::M);
        }
    } else {
        let c = R::mid(r.x + 23.0, r.cy(), 32.0, 36.0);
        let kc = sub(id, 2);
        if l.notes.is_empty() {
            ui.pen.icon(NOTE, c.cx(), c.cy(), 18.0, th.text);
        } else {
            ui.hit(kc, c);
            let h = ui.hover(kc);
            let s = R::mid(c.cx(), c.cy(), 20.0 + 2.0 * h, 20.0 + 2.0 * h);
            let rad = if th.tr < 1.0 { 0.0 } else { s.h / 2.0 };
            ui.pen.fill(s, rad, th.accent.a(0.25 * h));
            ui.pen.stroke(s, rad, 1.8, th.dim.mix(th.text, h));
            ui.pen.icon_w(CHECK, c.cx(), c.cy(), 12.0, 3.0, th.text.a(h));
        }
        let (one, two) = match l.notes.as_slice() {
            [] => ("To-dos".to_string(), if all > 0 { "All done".to_string() } else { "Nothing to do".into() }),
            [a] => (a.clone(), "The last one".into()),
            [a, ..] => (a.clone(), format!("{} more to do", l.notes.len() - 1)),
        };
        let x = r.x + 44.0;
        ui.pen.text_max(&one, x, r.cy() - 8.5, 12.0, 600, th.text, Al::L, r.r() - 12.0 - x);
        ui.pen.text(&two, x, r.cy() + 9.0, 11.0, 500, th.dim, Al::L);
        if ui.clicked(kc) && first > 0 {
            flip(first);
        }
    }
    if ui.clicked(id) {
        cx.acts.push(Act::Pop(PopKind::Notes));
    }
}

// seconds since midnight
fn clock() -> u32 {
    let t = now();
    t.wHour as u32 * 3600 + t.wMinute as u32 * 60 + t.wSecond as u32
}

// "tea in 5 min", "gym tomorrow at 7:30", "call Sam at 6pm" -> what, and how many seconds from now
pub fn when(s: &str, now: u32) -> Option<(String, u64)> {
    let mut w: Vec<&str> = s.split_whitespace().collect();
    if w.len() > 3 && w[0].eq_ignore_ascii_case("remind") && w[1].eq_ignore_ascii_case("me") {
        w.drain(..if w[2].eq_ignore_ascii_case("to") { 3 } else { 2 });
    }
    let low: Vec<String> = w.iter().map(|x| x.to_lowercase()).collect();
    let n = low.len();
    let i = low.iter().rposition(|x| x == "in" || x == "at" || x == "@")?;
    if i == 0 || i + 1 >= n || n - i > 3 {
        return None;
    }
    let rest = low[i + 1..].concat();
    let cut = rest.find(|c: char| !(c.is_ascii_digit() || c == ':' || c == '.')).unwrap_or(rest.len());
    let (num, unit) = rest.split_at(cut);
    let mut keep = i;
    let wait = if low[i] == "in" {
        let v: f32 = num.parse().ok()?;
        let k = match unit {
            "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
            "h" | "hr" | "hour" | "hours" => 3600.0,
            "d" | "day" | "days" => 86400.0,
            _ => return None,
        };
        (v * k) as u64
    } else {
        let (h, m) = num.split_once([':', '.']).unwrap_or((num, "0"));
        let (mut h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        if h > 23 || m > 59 || !matches!(unit, "" | "am" | "pm") || !unit.is_empty() && !(1..=12).contains(&h) {
            return None;
        }
        match unit {
            "am" => h %= 12,
            "pm" => h = h % 12 + 12,
            _ => {}
        }
        let mut t = h * 3600 + m * 60;
        let next = low[i - 1] == "tomorrow";
        if next {
            keep = i - 1;
        } else if t <= now && unit.is_empty() && h < 12 && t + 43200 > now {
            // "at 6" in the afternoon means six in the evening
            t += 43200;
        }
        (t as u64 + if next || t <= now { 86400 } else { 0 }) - now as u64
    };
    (keep > 0 && wait > 0).then(|| (w[..keep].join(" "), wait))
}

// "18:30", "tomorrow 9:00", "in 3 days"
fn say(wait: u64, now: u32, h24: bool) -> String {
    let t = now as u64 + wait;
    let (day, h, m) = (t / 86400, t / 3600 % 24, t / 60 % 60);
    let c = if h24 { format!("{h:02}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) };
    match day {
        0 => c,
        1 => format!("Tomorrow {c}"),
        d => format!("In {d} days, {c}"),
    }
}

#[derive(Default)]
pub struct Notes {
    q: Field,
    list: Scroll,
    edit: u64,
    // the one in the text field is important
    star: bool,
}

const WIDE: f32 = 344.0;

impl Notes {
    fn rows(ui: &Ui) -> Vec<(Note, f32)> {
        with(|v| v.clone())
            .into_iter()
            .map(|n| {
                let h = ui.pen.g.lay(&n.text, ui.pen.fit(12.5), 500, WIDE - 16.0 - 40.0 - 66.0, true).h;
                let h = (h + 20.0).max(38.0) + if n.at > 0 { 16.0 } else { 0.0 };
                (n, h.round())
            })
            .collect()
    }
}

impl Panel for Notes {
    fn kind(&self) -> PopKind {
        PopKind::Notes
    }
    fn typing(&self) -> bool {
        true
    }
    fn size(&mut self, ui: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        let v = Notes::rows(ui);
        let all: f32 = v.iter().map(|r| r.1).sum();
        let done = v.iter().any(|n| n.0.done);
        (WIDE, (106.0 + 12.0 + all.max(54.0) + 10.0 + if done { 40.0 } else { 0.0 }).min(tall).min(520.0))
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let rows = Notes::rows(ui);
        let open = rows.iter().filter(|n| !n.0.done).count();
        title(ui, th, r, "To-dos");
        if !rows.is_empty() {
            let n = rows.len() - open;
            ui.pen.text(&if open == 0 { "All done".into() } else { format!("{n} of {} done", rows.len()) }, r.r() - 20.0, r.y + 28.0, 12.0, 500, th.dim, Al::R);
            let f = ui.go(id("note-all"), n as f32 / rows.len() as f32, SOFT);
            bar(&ui.pen, th, R::new(r.x + 20.0, r.y + 97.0, r.w - 40.0, 3.0), f);
        }
        let b = R::new(r.x + 14.0, r.y + 50.0, r.w - 28.0, 38.0);
        self.q.feed(ui, 300);
        let mut save = false;
        ui.keys.retain(|k| {
            match VIRTUAL_KEY(k & 255) {
                VK_RETURN => save = true,
                VK_ESCAPE if !self.q.s.is_empty() => {
                    self.q.set("");
                    (self.edit, self.star) = (0, false);
                }
                _ => return true,
            }
            false
        });
        ui.pen.fill(b, soft(th, 0.85), th.track.a(0.55));
        let k = id("note-q");
        let some = !self.q.s.trim().is_empty();
        let a = ui.go(id("note-go"), some as u32 as f32, SNAP);
        let f = R::new(b.x + 13.0, b.y + 4.0, b.w - 26.0 - 30.0 * a, 30.0);
        ui.hit(k, R::new(b.x, b.y, b.w - 34.0 * a, b.h));
        self.q.draw(ui, th, k, f, 13.0, "Add a to-do, or \"tea in 5 min\"", true);
        if a > 0.01 {
            let c = R::mid(b.r() - 20.0, b.cy(), 26.0, 26.0);
            faded(ui, a, some, |ui| {
                let k = id("note-add");
                ui.hit(k, c);
                let h = ui.hover(k) - ui.press(k);
                ui.pen.fill(c.grow(h - 0.5), soft(th, 0.6), th.accent);
                ui.pen.icon_w(if self.edit > 0 { CHECK } else { PLUS }, c.cx(), c.cy(), 14.0, 2.4, th.on_accent);
                save |= ui.clicked(k);
            });
        }
        if save && some {
            let e = std::mem::take(&mut self.edit);
            if e > 0 {
                with(|v| v.retain(|n| n.id != e));
            }
            let star = std::mem::take(&mut self.star) || self.q.s.trim().ends_with('!');
            put(&self.q.s, star);
            self.q.set("");
            self.list.to = 0.0;
        }

        let done = rows.len() > open;
        let v = R::new(r.x + 8.0, r.y + 110.0, r.w - 16.0, r.h - 110.0 - if done { 48.0 } else { 8.0 });
        if rows.is_empty() {
            ui.pen.text("Nothing to do", r.cx(), v.cy() - 2.0, 12.5, 500, th.faint, Al::M);
            return vec![];
        }
        let tall: f32 = rows.iter().map(|r| r.1).sum();
        let top = self.list.begin(ui, v, tall);
        let mut at = 0.0;
        let (now, t) = (secs(), clock());
        let (mut done_now, mut gone, mut star) = (0, 0, 0);
        for (n, h) in &rows {
            let k = sub(id("note"), n.id);
            // finished ones glide to the end
            let y = top + ui.go(sub(k, 1), at, SLIDE);
            at += h;
            let q = R::new(v.x, y, v.w, h - 2.0);
            let hv = glow(ui, th, k, q, soft(th, 0.8));
            let (kc, kx) = (sub(k, 2), sub(k, 3));
            let c = R::mid(q.x + 22.0, q.y + 18.0, 32.0, 32.0);
            ui.hit(kc, c);
            let hc = ui.hover(kc);
            let on = ui.go(sub(k, 4), n.done as u32 as f32, SNAP);
            let round = if th.tr < 1.0 { 0.0 } else { 9.0 };
            let s = R::mid(c.cx(), c.cy(), 18.0 + 2.0 * hc, 18.0 + 2.0 * hc);
            ui.pen.stroke(s, round, 1.6, th.faint.mix(th.text, hc).a(1.0 - on));
            ui.pen.fill(s, round, th.accent.a(on));
            ui.pen.icon_w(CHECK, c.cx(), c.cy(), 11.0 + 1.5 * hc, 3.2, th.on_accent.mix(th.text, 1.0 - on).a(on.max(hc * 0.5)));
            let ink = th.text.mix(th.faint, on);
            let w = v.w - 106.0;
            let l = ui.pen.g.lay(&n.text, ui.pen.fit(12.5), 500, w, true);
            let ty = q.y + (h - if n.at > 0 { 16.0 } else { 0.0 } - 2.0 - l.h) / 2.0;
            ui.pen.para(&n.text, q.x + 40.0, ty, w, 12.5, 500, ink);
            if on > 0.01 && l.h < 22.0 {
                ui.pen.fill(R::new(q.x + 40.0, ty + l.h * 0.55, l.w * on, 1.2), 0.0, th.faint);
            }
            if n.at > 0 {
                let y = q.b() - 12.0;
                ui.pen.icon_w(BELL, q.x + 45.0, y, 11.0, 2.2, th.dim);
                ui.pen.text(&say(n.at.saturating_sub(now), t, sh.cfg.h24), q.x + 55.0, y, 10.5, 500, th.dim, Al::L);
            }
            let d = R::mid(q.r() - 20.0, q.y + 18.0, 28.0, 28.0);
            let ks = sub(k, 5);
            let (hx, hs) = (ui.hover(kx), ui.hover(ks));
            let near = hv.max(hx).max(hc).max(hs);
            // the star stays there when it is on
            let lit = ui.go(sub(k, 6), (n.star && !n.done) as u32 as f32, SNAP);
            if near.max(lit) > 0.01 && !n.done {
                let s = d.shift(-29.0, 0.0);
                ui.hit(ks, s);
                ui.pen.fill(s, crate::float::edge(th, s.h), th.hover.a(hs * 1.5));
                ui.pen.icon_w(STAR, s.cx(), s.cy(), 15.0, 2.0, th.dim.mix(th.text, hs).a(near * (1.0 - lit)));
                ui.pen.icon(STAR_F, s.cx(), s.cy(), 16.0, C::hex(if th.light { 0xd98a00 } else { 0xffc53d }).a(lit));
            }
            if near > 0.01 {
                ui.hit(kx, d);
                ui.pen.fill(d, crate::float::edge(th, d.h), th.hover.a(hx * 1.5));
                crate::float::x_mark(&mut ui.pen, th, d, th.dim.mix(th.text, hx).a(near));
            }
            if ui.clicked(kc) {
                done_now = n.id;
            } else if ui.clicked(ks) {
                star = n.id;
            } else if ui.clicked(kx) {
                gone = n.id;
            } else if ui.clicked(k) {
                self.q.set(&n.text);
                (self.edit, self.star) = (n.id, n.star);
            }
        }
        self.list.end(ui, th, id("note-l"), v, tall);
        if done_now > 0 {
            flip(done_now);
        }
        if star > 0 {
            with(|v| v.iter_mut().filter(|n| n.id == star).for_each(|n| n.star ^= true));
            changed();
        }
        if gone > 0 {
            with(|v| v.retain(|n| n.id != gone));
            changed();
        }
        if done {
            ui.pen.fill(R::new(r.x + 18.0, r.b() - 45.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
            if link(ui, th, id("note-clear"), R::new(r.x + 8.0, r.b() - 42.0, r.w - 16.0, 34.0), TRASH, "Clear finished ones") {
                with(|v| v.retain(|n| !n.done));
                changed();
            }
        }
        vec![]
    }
}

#[cfg(debug_assertions)]
pub fn demo() {
    let n = |id, t: &str, done, at| Note { id, text: t.into(), done, at, star: id == 2 };
    *NOTES.lock().unwrap() = Some(vec![
        n(1, "Buy milk", false, 0),
        n(2, "Call Sam", false, secs() + 5400),
        n(3, "Finish the slides for Monday and send them to everybody on the list", false, 0),
        n(4, "Water the plants", true, 0),
    ]);
    changed();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times() {
        let h = |h: u32, m: u32| h * 3600 + m * 60;
        let w = |s: &str, now| when(s, now).map(|(t, s)| (t, s as u32));
        assert_eq!(w("tea in 5 min", 0), Some(("tea".into(), 300)));
        assert_eq!(w("tea in 2h", 0), Some(("tea".into(), 7200)));
        assert_eq!(w("tea in 1.5 hours", 0), Some(("tea".into(), 5400)));
        assert_eq!(w("call Sam at 6pm", h(12, 0)), Some(("call Sam".into(), h(6, 0))));
        assert_eq!(w("remind me to call Sam at 18:30", h(18, 0)), Some(("call Sam".into(), h(0, 30))));
        // six in the evening is meant, and past times mean tomorrow
        assert_eq!(w("gym at 6", h(14, 0)), Some(("gym".into(), h(4, 0))));
        assert_eq!(w("gym at 6", h(19, 0)), Some(("gym".into(), h(11, 0))));
        assert_eq!(w("gym at 6 am", h(14, 0)), Some(("gym".into(), h(16, 0))));
        assert_eq!(w("gym tomorrow at 7:30", h(6, 30)), Some(("gym".into(), h(25, 0))));
        // no time in these
        for s in ["milk", "meet at home", "in 5 min", "look at 3 houses today please", "buy 2 in 1", "at 5", "x at 25:00", "x at 13pm"] {
            assert_eq!(w(s, 0), None, "{s}");
        }
        assert_eq!(say(5400, h(17, 0), true), "18:30");
        assert_eq!(say(86400, h(9, 5), false), "Tomorrow 9:05 AM");
    }
}

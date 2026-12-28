// What widgets look like. A face is how one is laid out, a coat is the colours of its tile.
// Both are kept with the rest of the custom look, as "face.clock" and "coat.clock".
// "see.clock" is how see-through its background is, in percent
use crate::{config::Config, counts, custom::*, geom::*, gfx::*, icons::*, live::*, theme::*, ui::*, widgets::*, *};
use std::{cell::Cell, time::Instant};

// Saved by number, so new ones go to the end. The first is the usual one
pub const FACES: &[(&str, &[&str])] = &[
    ("clock", &["Classic", "Big", "Stacked", "Analog", "Watch", "Flip", "Digital", "Dots", "Words", "Rings", "Day", "Thin", "Calendar"]),
    ("weather", &["Classic", "Colour", "Sky", "Big", "Hours", "Details", "Range", "City", "Icon"]),
    ("media", &["Classic", "Cover", "Record", "Line", "Poster", "Buttons", "Picture"]),
    ("rings", &["Rings", "Bars", "Blocks", "Numbers", "Gauges", "Tanks", "Nested"]),
    ("system", &["Classic", "Graph", "Numbers", "Small"]),
    ("net", &["Graph", "Bars", "Numbers", "Small"]),
    ("volume", &["Ring", "Dial", "Steps", "Line", "Number"]),
    ("storage", &["Classic", "Ring", "Blocks", "Cake"]),
    ("forecast", &["Classic", "Colour", "Range", "Curve"]),
    ("week", &["Classic", "Strip", "Month", "Date", "Year"]),
    ("worldclock", &["Analog", "Digital", "Day and night"]),
    ("timer", &["Classic", "Ring", "Fill", "Digital"]),
    ("focus", &["Classic", "Ring", "Fill", "Digital"]),
    ("stopwatch", &["Classic", "Ring", "Fill", "Digital"]),
    ("start", &["Classic", "Dots", "Ring", "Lines", "Diamond", "With name"]),
    ("search", &["Classic", "Short", "Icon", "Line"]),
    ("quick", &["Classic", "Icons"]),
    ("devices", &["Rings", "Batteries", "Numbers"]),
    ("lang", &["Plain", "Key", "Filled"]),
    // the followers and numbers of all apps
    ("num", &["Classic", "Big"]),
    ("ai", &["Classic"]),
    ("steam", &["Classic"]),
    ("notes", &["Classic", "Ring"]),
    ("tools", &["Classic"]),
    ("clip", &["Classic"]),
    ("bell", &["Classic"]),
    ("shelf", &["Classic"]),
    ("tray", &["Classic"]),
    ("trash", &["Classic"]),
    ("calendar", &["Classic", "Countdown", "Page"]),
    ("screen", &["Classic", "Week", "Number"]),
    ("breaks", &["Classic", "Ring"]),
    ("habits", &["Classic", "Ring"]),
];
pub const SLOTS: usize = FACES.len();

pub struct Coat {
    pub name: &'static str,
    top: u32,
    low: u32,
    ink: u32,
    accent: u32,
}
const fn coat(name: &'static str, top: u32, low: u32, ink: u32, accent: u32) -> Coat {
    Coat { name, top, low, ink, accent }
}
// also saved by number. The first three are made from the theme
pub const COATS: &[Coat] = &[
    coat("As the theme", 0, 0, 0, 0),
    coat("Clear", 0, 0, 0, 0),
    coat("Accent", 0, 0, 0, 0),
    coat("Paper", 0xfbfaf7, 0xefece4, 0x1d1d1f, 0x3a3a3d),
    coat("Graphite", 0x3a3c41, 0x26272b, 0xf4f4f5, 0xffffff),
    coat("Black", 0x0f0f10, 0x050506, 0xf4f4f5, 0xffffff),
    coat("Sky", 0x2a74c4, 0x2f77c6, 0xffffff, 0xd6ebff),
    coat("Ocean", 0x17657f, 0x0c3a52, 0xeefaff, 0x7fe3e6),
    coat("Forest", 0x2f6a48, 0x173a26, 0xf1fbf2, 0xb9e68a),
    coat("Night", 0x26325e, 0x0f1430, 0xeef1ff, 0xffd27a),
    coat("Berry", 0x7b3f92, 0x431f5a, 0xfbf3ff, 0xf0b6ff),
    coat("Cherry", 0xc23a50, 0x861f37, 0xffffff, 0xffc9d0),
    coat("Sunset", 0xbb4b35, 0x862a49, 0xfff4ee, 0xffd58a),
    coat("Gold", 0xecc768, 0xd3a23c, 0x2a1d05, 0x5a3c08),
    coat("Peach", 0xffd9b8, 0xf7b88a, 0x3a1d08, 0x9a4510),
    coat("Rose", 0xf7ccd3, 0xeaa8b6, 0x3b1019, 0x982541),
    coat("Lilac", 0xddd0f5, 0xbfaae6, 0x24153f, 0x5b35a5),
    coat("Ice", 0xd9edf9, 0xb2d7ee, 0x0d2a3b, 0x0d5f8b),
    coat("Mint", 0xc4ebd6, 0x9ad6ba, 0x0f2d20, 0x11613f),
    coat("Sand", 0xebdfc8, 0xd5c4a1, 0x2c2314, 0x70511d),
    coat("Pocket calculator", 0xb9c6a7, 0xa6b495, 0x1b2217, 0x1b2217),
    coat("Green screen", 0x07140b, 0x030804, 0x5dff8f, 0x5dff8f),
    coat("Amber screen", 0x1a1004, 0x0b0601, 0xffb03b, 0xffb03b),
    coat("Red lights", 0x190606, 0x0a0202, 0xff6256, 0xff6256),
];

pub fn slot(w: &str) -> Option<usize> {
    let w = if w.starts_with("num:") { "num" } else if w.starts_with("ai:") { "ai" } else { w };
    FACES.iter().position(|f| f.0 == w)
}
// something that can stand in the settings, and that this version has
pub fn knows(key: &str, v: f32) -> bool {
    if let Some(w) = key.strip_prefix("see.") {
        return slot(w).is_some();
    }
    let n = |w: &str, face: bool| slot(w).map(|i| if face { FACES[i].1.len() } else { COATS.len() });
    let n = key.strip_prefix("face.").and_then(|w| n(w, true)).or_else(|| key.strip_prefix("coat.").and_then(|w| n(w, false)));
    n.is_some_and(|n| v >= 0.0 && v.fract() == 0.0 && (v as usize) < n)
}

pub fn pick(t: &mut Theme, c: &Custom) {
    for (i, (w, _)) in FACES.iter().enumerate() {
        let get = |k: &str| c.n.get(&format!("{k}.{w}")).copied().filter(|v| knows(&format!("{k}.{w}"), *v)).unwrap_or(0.0) as u8;
        (t.faces[i], t.coats[i]) = (get("face"), get("coat"));
        t.sees[i] = c.see(i);
        t.tints[i] = c.c.get(&format!("coat.{w}")).and_then(|h| hex(h)).map(|c| {
            let v = |v: f32| (v * 255.0).round() as u32;
            1 << 24 | v(c.0) << 16 | v(c.1) << 8 | v(c.2)
        }).unwrap_or(0);
    }
}

impl Custom {
    pub fn set_face(&mut self, i: usize, f: usize) {
        let k = format!("face.{}", FACES[i].0);
        if f == 0 { self.n.remove(&k) } else { self.n.insert(k, f as f32) };
    }
    pub fn set_coat(&mut self, i: usize, n: usize) {
        let k = format!("coat.{}", FACES[i].0);
        self.c.remove(&k);
        if n == 0 { self.n.remove(&k) } else { self.n.insert(k, n as f32) };
    }
    pub fn see(&self, i: usize) -> u8 {
        self.n.get(&format!("see.{}", FACES[i].0)).map(|v| v.clamp(0.0, 100.0).round() as u8).unwrap_or(0)
    }
    pub fn set_see(&mut self, i: usize, v: u8) {
        let k = format!("see.{}", FACES[i].0);
        if v == 0 { self.n.remove(&k) } else { self.n.insert(k, v.min(100) as f32) };
    }
    // a colour of their own
    pub fn tint(&mut self, i: usize, c: C) {
        self.c.insert(format!("coat.{}", FACES[i].0), hex_of(c));
    }
    pub fn dressed(&self) -> bool {
        self.n.keys().chain(self.c.keys()).any(|k| k.starts_with("face.") || k.starts_with("coat."))
    }
    // only what faces and coats are about
    pub fn only_dress(&self) -> Custom {
        let mut c = Custom { font: String::new(), ..self.clone() };
        c.n.retain(|k, _| k.starts_with("face.") || k.starts_with("coat."));
        c.c.retain(|k, _| k.starts_with("coat."));
        c
    }
    pub fn undress(&mut self) {
        let ours = |k: &String| k.starts_with("face.") || k.starts_with("coat.");
        self.n.retain(|k, _| !ours(k));
        self.c.retain(|k, _| !ours(k));
    }
}

impl Theme {
    pub fn face(&self, w: &str) -> &'static str {
        slot(w).map(|i| FACES[i].1[self.faces[i] as usize]).unwrap_or("Classic")
    }
    // the theme inside the tile of this widget
    pub fn worn(&self, w: &str) -> Theme {
        let Some(i) = slot(w) else { return *self };
        let mut t = self.dressed(i);
        if self.sees[i] > 0 {
            t.solid = 1.0 - self.sees[i] as f32 / 100.0;
            // dark letters of a light tile are lost once the dark bar shows through
            let bar = C::hex(if self.light { 0xe4e4e6 } else { 0x1c1c1e });
            let tile = t.tile.0.mix(t.tile.1, 0.5);
            let seen = bar.mix(C(tile.0, tile.1, tile.2, 1.0), t.solid * tile.3);
            if contrast(seen, t.text) < 3.0 && contrast(seen, self.text) > contrast(seen, t.text) {
                (t.text, t.dim, t.faint, t.track, t.hover, t.light) = (self.text, self.dim, self.faint, self.track, self.hover, self.light);
                (t.accent, t.on_accent) = (self.accent, self.on_accent);
            }
            for c in [&mut t.tile.0, &mut t.tile.1, &mut t.tile_edge] {
                c.3 *= t.solid;
            }
        }
        t
    }
    fn dressed(&self, i: usize) -> Theme {
        let (n, tint) = (self.coats[i] as usize, self.tints[i]);
        let mut t = *self;
        if tint != 0 {
            let c = C::hex(tint & 0xffffff);
            let (up, low) = (c.mix(C::w(1.0), 0.07), c.mix(C::k(1.0), 0.10));
            t.coat(up, low, ink_on(c), ink_on(c));
            return t;
        }
        match n {
            0 => {}
            1 => {
                t.tile = (t.tile.0.a(0.0), t.tile.1.a(0.0));
                t.tile_edge = t.tile_edge.a(0.0);
            }
            2 => t.coat(self.accent.mix(C::w(1.0), 0.06), self.accent.mix(C::k(1.0), 0.08), self.on_accent, self.on_accent),
            n => {
                let c = &COATS[n];
                t.coat(C::hex(c.top), C::hex(c.low), C::hex(c.ink), C::hex(c.accent));
            }
        }
        t
    }
    fn coat(&mut self, top: C, low: C, ink: C, accent: C) {
        self.tile = (C(top.0, top.1, top.2, 1.0), C(low.0, low.1, low.2, 1.0));
        self.ink(ink);
        (self.accent, self.on_accent) = (accent, ink_on(accent));
        self.tile_edge = if self.light { C::k(0.10) } else { C::w(0.10) };
    }
}

// ---- ready-made sets for all widgets at once ----

pub struct Kit {
    pub name: &'static str,
    pub note: &'static str,
    // coat of every widget that has none in the list
    all: &'static str,
    faces: &'static [(&'static str, &'static str)],
    coats: &'static [(&'static str, &'static str)],
}
pub const KITS: &[Kit] = &[
    Kit { name: "Classic", note: "As they come", all: "", faces: &[], coats: &[] },
    Kit {
        name: "Colour",
        note: "The sky as it is outside, covers and rings",
        all: "",
        faces: &[("clock", "Calendar"), ("weather", "Sky"), ("media", "Poster"), ("rings", "Nested"), ("forecast", "Colour"), ("worldclock", "Day and night"), ("week", "Month"), ("storage", "Ring"), ("devices", "Batteries"), ("volume", "Dial"), ("timer", "Ring"), ("focus", "Ring"), ("stopwatch", "Ring")],
        coats: &[],
    },
    Kit {
        name: "Flip",
        note: "Cards that turn over",
        all: "Black",
        faces: &[("clock", "Flip"), ("weather", "Big"), ("media", "Cover"), ("rings", "Bars"), ("volume", "Number"), ("worldclock", "Digital"), ("week", "Strip"), ("storage", "Blocks"), ("system", "Numbers"), ("net", "Bars"), ("num", "Big"), ("devices", "Batteries")],
        coats: &[],
    },
    Kit {
        name: "Watch",
        note: "Hands, dials and a record",
        all: "",
        faces: &[("clock", "Analog"), ("weather", "Range"), ("media", "Record"), ("rings", "Gauges"), ("volume", "Dial"), ("storage", "Cake"), ("timer", "Ring"), ("focus", "Ring"), ("stopwatch", "Ring"), ("week", "Date"), ("forecast", "Range")],
        coats: &[],
    },
    Kit {
        name: "Dots",
        note: "Everything out of small dots",
        all: "Black",
        faces: &[("clock", "Dots"), ("weather", "Big"), ("media", "Buttons"), ("start", "Dots"), ("rings", "Numbers"), ("volume", "Steps"), ("week", "Month"), ("net", "Small"), ("search", "Icon"), ("quick", "Icons"), ("storage", "Blocks"), ("system", "Numbers"), ("num", "Big")],
        coats: &[],
    },
    Kit { name: "Green screen", note: "An old computer", all: "Green screen", faces: SCREEN, coats: &[] },
    Kit { name: "Amber screen", note: "An even older one", all: "Amber screen", faces: SCREEN, coats: &[] },
    Kit { name: "Alarm clock", note: "Red lights on black", all: "Red lights", faces: SCREEN, coats: &[] },
    Kit { name: "Pocket calculator", note: "Grey digits without any light", all: "Pocket calculator", faces: SCREEN, coats: &[] },
    Kit {
        name: "Pastel",
        note: "Soft colours, a different one for each",
        all: "Ice",
        faces: &[("clock", "Thin"), ("weather", "Colour"), ("media", "Cover"), ("rings", "Tanks"), ("volume", "Dial"), ("week", "Strip"), ("forecast", "Colour"), ("storage", "Ring"), ("devices", "Batteries"), ("timer", "Fill"), ("focus", "Fill"), ("stopwatch", "Fill")],
        coats: &[("start", "Lilac"), ("search", "Paper"), ("clock", "Peach"), ("media", "Rose"), ("rings", "Mint"), ("system", "Mint"), ("quick", "Lilac"), ("tools", "Sand"), ("volume", "Sand"), ("tray", "Sand"), ("net", "Mint"), ("storage", "Lilac"), ("week", "Peach"), ("steam", "Ice"), ("num", "Rose"), ("ai", "Peach"), ("timer", "Rose"), ("focus", "Mint"), ("stopwatch", "Lilac"), ("notes", "Sand"), ("calendar", "Peach"), ("screen", "Ice"), ("breaks", "Mint"), ("habits", "Lilac"), ("lang", "Mint"), ("worldclock", "Lilac"), ("devices", "Sand"), ("bell", "Rose"), ("clip", "Mint")],
    },
    Kit {
        name: "Bright",
        note: "Strong colours, a different one for each",
        all: "Graphite",
        faces: &[("clock", "Big"), ("weather", "Sky"), ("media", "Poster"), ("rings", "Bars"), ("volume", "Line"), ("week", "Date"), ("forecast", "Curve"), ("system", "Graph"), ("storage", "Blocks"), ("timer", "Fill"), ("focus", "Fill"), ("stopwatch", "Fill"), ("num", "Big")],
        coats: &[("start", "Sky"), ("clock", "Sunset"), ("rings", "Forest"), ("system", "Forest"), ("quick", "Berry"), ("tools", "Gold"), ("volume", "Ocean"), ("tray", "Graphite"), ("net", "Ocean"), ("storage", "Berry"), ("week", "Cherry"), ("forecast", "Ocean"), ("num", "Cherry"), ("ai", "Berry"), ("timer", "Cherry"), ("focus", "Forest"), ("stopwatch", "Ocean"), ("notes", "Gold"), ("calendar", "Cherry"), ("screen", "Ocean"), ("breaks", "Forest"), ("habits", "Berry"), ("lang", "Ocean"), ("worldclock", "Night"), ("devices", "Forest"), ("bell", "Cherry"), ("clip", "Berry"), ("shelf", "Ocean")],
    },
    Kit {
        name: "Paper",
        note: "White cards with dark letters",
        all: "Paper",
        faces: &[("clock", "Calendar"), ("weather", "Colour"), ("media", "Cover"), ("rings", "Rings"), ("week", "Month"), ("forecast", "Colour"), ("storage", "Cake"), ("devices", "Batteries"), ("lang", "Key"), ("volume", "Dial")],
        coats: &[],
    },
    Kit {
        name: "Words",
        note: "Tells the time like a person",
        all: "",
        faces: &[("clock", "Words"), ("weather", "City"), ("media", "Cover"), ("start", "With name"), ("search", "Line"), ("rings", "Numbers"), ("system", "Numbers"), ("net", "Numbers"), ("week", "Date"), ("volume", "Number"), ("devices", "Numbers"), ("worldclock", "Digital")],
        coats: &[],
    },
    Kit {
        name: "Quiet",
        note: "No boxes, thin digits",
        all: "Clear",
        faces: &[("clock", "Thin"), ("weather", "Big"), ("media", "Buttons"), ("search", "Icon"), ("quick", "Icons"), ("rings", "Bars"), ("volume", "Steps"), ("week", "Strip"), ("net", "Small"), ("system", "Small"), ("num", "Big")],
        coats: &[],
    },
    Kit {
        name: "Small",
        note: "Leaves the most room for your apps",
        all: "",
        faces: &[("clock", "Stacked"), ("weather", "Icon"), ("media", "Picture"), ("rings", "Nested"), ("search", "Icon"), ("quick", "Icons"), ("volume", "Number"), ("system", "Small"), ("net", "Small"), ("storage", "Ring"), ("week", "Month"), ("timer", "Ring"), ("focus", "Ring"), ("stopwatch", "Ring"), ("num", "Big"), ("devices", "Numbers"), ("notes", "Ring"), ("calendar", "Page"), ("screen", "Number"), ("breaks", "Ring"), ("habits", "Ring")],
        coats: &[],
    },
];
const SCREEN: &[(&str, &str)] = &[
    ("clock", "Digital"), ("weather", "Big"), ("media", "Line"), ("rings", "Blocks"), ("system", "Graph"), ("net", "Bars"), ("volume", "Steps"), ("storage", "Blocks"),
    ("worldclock", "Digital"), ("timer", "Digital"), ("focus", "Digital"), ("stopwatch", "Digital"), ("week", "Strip"), ("start", "Dots"), ("search", "Line"), ("lang", "Key"),
    ("num", "Big"), ("devices", "Batteries"), ("forecast", "Curve"),
];

impl Kit {
    // everything else of the look stays
    pub fn put_on(&self, c: &mut Custom) {
        c.undress();
        for (i, (w, faces)) in FACES.iter().enumerate() {
            if let Some(f) = self.faces.iter().find(|f| f.0 == *w).and_then(|f| faces.iter().position(|n| *n == f.1)) {
                c.set_face(i, f);
            }
            let name = self.coats.iter().find(|f| f.0 == *w).map(|f| f.1).unwrap_or(self.all);
            c.set_coat(i, COATS.iter().position(|c| c.name == name).unwrap_or(0));
        }
    }
}

// ---- how wide they are ----

// nothing for the usual face, widgets.rs has that one
pub fn width(w: &str, face: &str, l: &Live, cfg: &Config) -> Option<f32> {
    if slot(w).is_none_or(|i| FACES[i].1[0] == face) {
        return None;
    }
    let (sec, half) = (cfg.seconds as u32 as f32, !cfg.h24 as u32 as f32);
    Some(match (w, face) {
        ("clock", "Big") => 106.0 + 22.0 * sec.max(half),
        ("clock", "Stacked" | "Watch") => H,
        ("clock", "Analog") => 124.0,
        ("clock", "Flip") => 94.0 + 31.0 * sec,
        ("clock", "Digital") => 106.0 + 31.0 * sec + 17.0 * half * (1.0 - sec),
        ("clock", "Dots") => 126.0,
        ("clock", "Words") => 142.0,
        ("clock", "Rings") => 116.0 + 20.0 * half,
        ("clock", "Day") => 142.0,
        ("clock", "Thin") => 142.0,
        ("clock", "Calendar") => 116.0 + 20.0 * half,
        ("weather", "Colour") => 134.0,
        ("weather", "Sky") => 142.0,
        ("weather", "Big") => 102.0,
        ("weather", "Hours") => 246.0,
        ("weather", "Details") => 184.0,
        ("weather", "Range") => 168.0,
        ("weather", "City") => 142.0,
        ("weather", "Icon") => H,
        ("media", "Cover") => 206.0,
        ("media", "Record") => 200.0,
        ("media", "Line") => 206.0,
        ("media", "Poster") => 196.0,
        ("media", "Buttons") => 102.0,
        ("media", "Picture") => H,
        ("rings", "Bars") => 130.0,
        ("rings", "Blocks") => 138.0,
        ("rings", "Numbers") => 194.0,
        ("rings", "Gauges") => 186.0,
        ("rings", "Tanks") => 158.0,
        ("rings", "Nested") => H,
        ("system", "Graph") => 172.0,
        ("system", "Numbers") => 146.0,
        ("system", "Small") => 104.0,
        ("net", "Bars") => 172.0,
        ("net", "Numbers") => 112.0,
        ("net", "Small") => 98.0,
        ("volume", "Dial" | "Number") => H,
        ("volume", "Steps") => 66.0,
        ("volume", "Line") => 148.0,
        ("storage", "Ring" | "Cake") => 112.0,
        ("storage", "Blocks") => 148.0,
        ("forecast", "Colour") => 262.0,
        ("forecast", "Range") => 206.0,
        ("forecast", "Curve") => 232.0,
        ("week", "Strip") => 208.0,
        ("week", "Month") => 122.0,
        ("week", "Date") => 142.0,
        ("week", "Year") => 142.0,
        ("worldclock", _) => cfg.clocks.len().clamp(1, 3) as f32 * 56.0 + if face == "Digital" { 12.0 } else { 8.0 },
        ("timer", "Ring") => 118.0,
        ("focus" | "stopwatch", "Ring") => 146.0,
        ("timer" | "stopwatch", "Fill") => 146.0,
        ("focus", "Fill") => 178.0,
        ("timer" | "stopwatch", "Digital") => 152.0,
        ("focus", "Digital") => 182.0,
        ("start", "With name") => 92.0,
        ("start", _) => H,
        ("search", "Short") => 96.0,
        ("search", "Icon") => H,
        ("search", "Line") => 158.0,
        ("quick", "Icons") => 122.0,
        ("devices", "Batteries") => (l.devices.len() as f32 * 58.0 + 12.0).max(118.0),
        ("devices", "Numbers") => (l.devices.len() as f32 * 40.0 + 12.0).max(118.0),
        ("lang", _) => H,
        ("notes" | "breaks" | "habits", "Ring") | ("calendar", "Page") => H,
        ("calendar", "Countdown") => 124.0,
        ("screen", "Week") => 162.0,
        ("screen", "Number") => 84.0,
        (n, "Big") if n.starts_with("num:") => 108.0,
        _ => return None,
    })
}

// ---- small helpers ----

// a colour that stands out: the accent, or red when that is only black or white
fn hot(th: &Theme) -> C {
    let (_, s, _) = to_hsv(th.accent);
    if s > 0.18 { th.accent } else { C::hex(if th.light { 0xd63a3a } else { 0xff5e52 }) }
}
fn round(th: &Theme, r: f32) -> f32 {
    if th.bevel { 0.0 } else { r.min(th.tr * 0.62) }
}
// paints something that belongs to the background
fn behind(ui: &mut Ui, th: &Theme, f: impl FnOnce(&mut Ui)) {
    let was = ui.pen.alpha;
    ui.pen.alpha *= th.solid;
    f(ui);
    ui.pen.alpha = was;
}
// white letters on a picture, until a light bar shows through it
fn on_picture(th: &Theme) -> C {
    if th.light && th.solid < 0.6 { th.text } else { C::w(1.0) }
}
// another background for the whole tile, with the light of the mouse on top
fn back(ui: &mut Ui, th: &Theme, id: u64, r: R, top: C, low: C) {
    let (q, rad) = around(th, r);
    let q = if th.bevel { q.grow(-1.5) } else { q };
    let h = ui.hover(id);
    ui.pen.fill2(q, rad, top, low);
    ui.pen.fill(q, rad, C::w(0.07 * h));
}
fn frame(ui: &Ui, th: &Theme, r: R, c: C) {
    let (q, rad) = around(th, r);
    if !th.bevel {
        ui.pen.stroke(q, rad, 1.0, c);
    }
}
// round where the theme is round
fn blob(p: &Pen, th: &Theme, x: f32, y: f32, r: f32, c: C) {
    if th.bevel { p.fill(R::mid(x, y, r * 2.0, r * 2.0), 0.0, c) } else { p.dot(x, y, r, c) }
}

const SEGS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
// digits like on an alarm clock, h tall. Returns how wide they are
fn led(p: &Pen, s: &str, x: f32, cy: f32, h: f32, c: C) -> f32 {
    let (w, t) = (h * 0.52, (h * 0.125).max(1.8));
    let (y0, y1) = (cy - h / 2.0 + t / 2.0, cy + h / 2.0 - t / 2.0);
    // everything leans a little to the right
    let at = |x: f32, y: f32| (x + (cy - y) * 0.08, y);
    let mut x0 = x;
    for (i, ch) in s.chars().enumerate() {
        if i > 0 {
            x0 += h * 0.17;
        }
        if ch == ':' {
            for y in [cy - h * 0.2, cy + h * 0.2] {
                let q = at(x0 + t * 0.5, y);
                p.fill(R::mid(q.0, q.1, t, t), 0.0, c);
            }
            x0 += t;
            continue;
        }
        let on = ch.to_digit(10).map(|d| SEGS[d as usize]).unwrap_or(0);
        let (l, r, e) = (x0 + t / 2.0, x0 + w - t / 2.0, t * 0.66);
        for (n, (a, b)) in [((l + e, y0), (r - e, y0)), ((r, y0 + e), (r, cy - e)), ((r, cy + e), (r, y1 - e)), ((l + e, y1), (r - e, y1)), ((l, cy + e), (l, y1 - e)), ((l, y0 + e), (l, cy - e)), ((l + e, cy), (r - e, cy))].into_iter().enumerate() {
            let (a, b) = (at(a.0, a.1), at(b.0, b.1));
            // the ones without light can still be seen a little
            p.line_sharp(a.0, a.1, b.0, b.1, t, if on >> n & 1 == 1 { c } else { c.a(0.09) });
        }
        x0 += w;
    }
    x0 - x
}
fn led_w(s: &str, h: f32) -> f32 {
    let t = (h * 0.125).max(1.8);
    s.chars().map(|c| if c == ':' { t } else { h * 0.52 }).sum::<f32>() + h * 0.17 * (s.chars().count() as f32 - 1.0)
}

// five dots wide, seven tall
const DOTS: [[u8; 7]; 10] = [
    [14, 17, 17, 17, 17, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 6, 8, 16, 31],
    [14, 17, 1, 6, 1, 17, 14],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14],
    [6, 8, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 2, 12],
];
fn dots(ui: &mut Ui, id: u64, s: &str, mut x: f32, cy: f32, step: f32, c: C) {
    for (i, ch) in s.chars().enumerate() {
        if ch == ':' {
            for y in [-1.0, 1.0] {
                ui.pen.dot(x + step / 2.0, cy + y * step, step * 0.38, c);
            }
            x += step * 2.0;
            continue;
        }
        let d = ch.to_digit(10).map(|d| DOTS[d as usize]).unwrap_or_default();
        for (row, bits) in d.iter().enumerate() {
            for col in 0..5 {
                let on = bits >> (4 - col) & 1 == 1;
                let v = ui.go(sub(id, (i * 64 + row * 5 + col) as u64), on as u32 as f32, SOFT);
                ui.pen.dot(x + (col as f32 + 0.5) * step, cy + (row as f32 - 3.0) * step, step * (0.24 + 0.14 * v), c.a(0.13 + 0.87 * v));
            }
        }
        x += step * 6.0;
    }
}

// a card that turns over when its text changes
fn flip(ui: &mut Ui, id: u64, q: R, s: &str, size: f32) {
    let (old, t) = ui.since(id, s, Feel(3.2, 1.0));
    let (up, low) = (R { h: q.h / 2.0, ..q }, R { y: q.cy(), h: q.h / 2.0, ..q });
    let half = |ui: &Ui, part: R, top: bool, s: &str, shade: f32| {
        ui.pen.clip(part);
        let (a, b) = if top { (0x44444a, 0x37373c) } else { (0x2e2e33, 0x28282c) };
        ui.pen.fill2(R { h: q.h / 2.0 + 8.0, y: if top { part.y } else { part.y - 8.0 }, ..part }, 5.5, C::hex(a), C::hex(b));
        ui.pen.text(s, q.cx(), q.cy(), size, 700, C::hex(0xf6f6f7), Al::M);
        ui.pen.fill(part, 0.0, C::k(shade));
        ui.pen.unclip();
    };
    half(ui, up, true, s, 0.0);
    half(ui, low, false, if t < 0.995 { &old } else { s }, 0.0);
    if t < 0.5 {
        ui.pen.squash(1.0 - 2.0 * t, q.cy());
        half(ui, up, true, &old, 0.5 * t);
        ui.pen.pop();
    } else if t < 0.995 {
        ui.pen.squash(2.0 * t - 1.0, q.cy());
        half(ui, low, false, s, 0.5 * (1.0 - t));
        ui.pen.pop();
    }
    let gap = q.h * 0.032;
    ui.pen.fill(R::new(q.x, q.cy() - gap / 2.0, q.w, gap), 0.0, C::k(0.75));
}

// all parts of a turn: 0 is up, 0.25 to the right
fn dial(p: &Pen, th: &Theme, x: f32, y: f32, rad: f32, h: f32, m: f32, s: Option<f32>) {
    p.dot(x, y, rad, th.text.a(0.10));
    p.circle(x, y, rad - 0.7, 1.4, th.text.a(0.42));
    let hand = |t: f32, from: f32, to: f32, w: f32, c: C| {
        let (s, k) = (t * std::f32::consts::TAU).sin_cos();
        p.line(x + s * from, y - k * from, x + s * to, y - k * to, w, c);
    };
    for i in 0..12 {
        let big = i % 3 == 0;
        hand(i as f32 / 12.0, rad - if big { 5.6 } else { 4.4 }, rad - 3.2, if big { 1.5 } else { 1.0 }, th.text.a(if big { 0.85 } else { 0.45 }));
    }
    hand(h, 0.0, rad * 0.46, 2.6, th.text);
    hand(m, 0.0, rad * 0.70, 1.8, th.text);
    if let Some(s) = s {
        hand(s, -rad * 0.2, rad * 0.74, 1.1, hot(th));
    }
    p.dot(x, y, 1.9, if s.is_some() { hot(th) } else { th.text });
}

// a weather sign in its real colours
pub fn sky_colour(p: &mut Pen, light: bool, code: u32, day: bool, cx: f32, cy: f32, s: f32) {
    let c = |dark: u32, bright: u32| C::hex(if light { bright } else { dark });
    let cloud = (c(0xffffff, 0xc3cfde), c(0xc0ccda, 0x8c9fb7));
    let sun = |p: &mut Pen, x: f32, y: f32, s: f32| {
        if day {
            p.icon2(SUN, x, y, s, C::hex(0xffd84d), C::hex(0xff9d1e));
            p.icon_w(SUN_RAYS, x, y, s, 2.0, c(0xffbe3b, 0xf59a12));
        } else {
            p.icon2(MOON_F, x, y, s * 0.86, c(0xfdf2c6, 0xd9b64a), c(0xdcc57c, 0xb08a26));
        }
    };
    if code == 0 {
        return sun(p, cx, cy, s);
    }
    if code <= 2 {
        sun(p, cx + s * 0.17, cy - s * 0.17, s * 0.72);
        return p.icon2(CLOUD, cx - s * 0.07, cy + s * 0.09, s * 0.84, cloud.0, cloud.1);
    }
    let wet = matches!(code, 45..=48 | 51..=99);
    let up = if wet { -s * 0.12 } else { 0.0 };
    p.icon2(CLOUD, cx, cy + up, s * if wet { 0.9 } else { 1.0 }, cloud.0, cloud.1);
    let (under, ink) = match code {
        45 | 48 => (FOG, cloud.1),
        71..=77 | 85 | 86 => (SNOW, c(0xdcefff, 0x4f9be0)),
        95..=99 => return p.icon(FLASH, cx, cy + up * 0.2, s * 0.95, c(0xffd23d, 0xeaa200)),
        51..=99 => (RAIN, c(0x63b6ff, 0x2f86e0)),
        _ => return,
    };
    p.icon_w(under, cx, cy + up, s * 0.9, 2.0, ink);
}

// how the sky looks now: upper and lower colour
fn heaven(code: u32, day: bool) -> (u32, u32) {
    match (code, day) {
        (0..=1, true) => (0x2669b4, 0x3f86cc),
        (0..=1, false) => (0x10173a, 0x2a3668),
        (2, true) => (0x33709f, 0x4f83a8),
        (2, false) => (0x171d3a, 0x343d5c),
        (45 | 48, true) => (0x5a646e, 0x6d777f),
        (71..=77 | 85 | 86, true) => (0x4a637c, 0x637b94),
        (95..=99, _) => (0x23263c, 0x3d4260),
        (51..=99, true) => (0x34465a, 0x496078),
        (51..=99, false) => (0x18202c, 0x2b3747),
        (_, true) => (0x515f70, 0x66737f),
        _ => (0x232b36, 0x38414d),
    }
}
fn paint_sky(ui: &mut Ui, th: &Theme, id: u64, r: R, v: &Weather) {
    behind(ui, th, |ui| sky_behind(ui, th, id, r, v));
}
fn sky_behind(ui: &mut Ui, th: &Theme, id: u64, r: R, v: &Weather) {
    let (up, low) = heaven(v.code, v.day);
    let (q, rad) = around(th, r);
    // two layers would let less through than one
    if th.solid > 0.99 {
        back(ui, th, id, r, C::hex(up), C::hex(low));
    }
    let k = ui.pen.at().M11;
    // whole pixels, so nothing gets blurry
    let q = ui.pen.snap(q);
    let (w, h) = ((q.w * k).round(), (q.h * k).round());
    if let Some(a) = scenery::picture(scenery::scene(v), w as usize, h as usize, k) {
        ui.pen.clip_round(q, rad);
        ui.pen.cover(&a, R { w: w / k, h: h / k, ..q });
        let h = ui.hover(id);
        ui.pen.fill(q, 0.0, C::w(0.07 * h));
        ui.pen.unclip_round();
    }
    frame(ui, th, r, C::w(0.13));
}

// blue for cold, orange for hot, in degrees Celsius
fn heat(t: f32) -> C {
    let v = [(-15.0, 0x5a9dff), (0.0, 0x79c7ff), (10.0, 0x7fd6a0), (20.0, 0xffd166), (30.0, 0xff8a4c), (40.0, 0xf2503f)];
    let i = v.iter().rposition(|p| p.0 <= t).unwrap_or(0).min(v.len() - 2);
    C::hex(v[i].1).mix(C::hex(v[i + 1].1), ((t - v[i].0) / (v[i + 1].0 - v[i].0)).clamp(0.0, 1.0))
}

// the values of the system rings
fn loads(l: &Live) -> [(&'static str, &'static str, f32); 4] {
    let disk = if l.disk_all > 0.0 { 1.0 - l.disk_free / l.disk_all } else { 0.0 };
    [(CPU_S, "CPU", l.cpu), (GPU_S, "GPU", l.gpu), (RAM_S, "RAM", l.ram), (DISK_S, "DISK", disk)]
}

// ---- drawing ----

// widgets that draw all of their faces themselves
pub fn own(ui: &mut Ui, cx: &mut Ctx, w: &str, id: u64, r: R) -> bool {
    let face = cx.th.face(w);
    match w {
        "notes" => notes::tile(ui, cx, face, id, r),
        "calendar" => cal::tile(ui, cx, face, id, r),
        "screen" => screen::tile(ui, cx, face, id, r),
        "breaks" => screen::breaks(ui, cx, face, id, r),
        "habits" => habits::tile(ui, cx, face, id, r),
        _ => return false,
    }
    true
}

// false = this widget looks as usual, draw that instead
pub fn draw(ui: &mut Ui, cx: &mut Ctx, w: &str, id: u64, r: R) -> bool {
    let face = cx.th.face(w);
    if width(w, face, cx.l, cx.cfg).is_none() {
        return false;
    }
    if own(ui, cx, w, id, r) {
        return true;
    }
    match w {
        "clock" => clock(ui, cx, face, id, r),
        "weather" => weather(ui, cx, face, id, r),
        "media" => media(ui, cx, face, id, r),
        "rings" => rings(ui, cx, face, id, r),
        "system" => system(ui, cx, face, id, r),
        "net" => net(ui, cx, face, r),
        "volume" => volume(ui, cx, face, id, r),
        "storage" => storage(ui, cx, face, id, r),
        "forecast" => forecast(ui, cx, face, r),
        "week" => week(ui, cx, face, r),
        "worldclock" => world(ui, cx, face, r),
        "timer" | "focus" | "stopwatch" => run(ui, cx, w, face, id, r),
        "start" => start(ui, cx, face, id, r),
        "search" => search(ui, cx, face, id, r),
        "quick" => quick(ui, cx, id, r),
        "devices" => devices(ui, cx, face, id, r),
        "lang" => lang(ui, cx, face, r),
        _ => number(ui, cx, w, id, r),
    }
    if ui.clicked(id) {
        cx.acts.push(match w {
            "clock" | "week" | "worldclock" => Act::Pop(PopKind::Calendar),
            "weather" | "forecast" => Act::Pop(PopKind::Weather),
            "media" if cx.l.media.is_none() => return true,
            "media" => Act::Pop(PopKind::Media),
            "rings" | "system" => Act::Open("taskmgr.exe"),
            "net" => Act::Pop(PopKind::Wifi),
            "volume" => Act::Pop(PopKind::Sound),
            "storage" => Act::Open("ms-settings:storagesense"),
            "devices" => Act::Pop(PopKind::Blue),
            "start" => Act::Start,
            "search" => Act::Pop(PopKind::Search),
            "lang" => Act::NextLang,
            w if w.starts_with("num:") => Act::Pop(PopKind::Num(crate::ui::id(w))),
            _ => return true,
        });
    }
    true
}

const ONES: [&str; 12] = ["twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven"];
// "Ten past", "three" for 3:12, the two minutes that are left are shown as dots
fn spoken(h: u32, m: u32) -> (&'static str, String) {
    let part = ["", "Five past", "Ten past", "Quarter past", "Twenty past", "Twenty-five past", "Half past", "Twenty-five to", "Twenty to", "Quarter to", "Ten to", "Five to"][m as usize / 5];
    let hour = ONES[(h + (m >= 35) as u32) as usize % 12];
    if part.is_empty() { ("It is", format!("{hour} o'clock")) } else { (part, hour.into()) }
}

fn clock(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let (th, cfg) = (cx.th, cx.cfg);
    let t = now();
    let (h, m, s) = (t.wHour as u32, t.wMinute as u32, t.wSecond as u32);
    let shown = if cfg.h24 { h } else { (h + 11) % 12 + 1 };
    let hh = if cfg.h24 { format!("{shown:02}") } else { shown.to_string() };
    let time = format!("{hh}:{m:02}");
    let half = if h < 12 { "AM" } else { "PM" };
    let (day, month) = (DAYS[t.wDayOfWeek as usize], &MONTHS[t.wMonth as usize - 1][..3]);
    let date = format!("{} {month}", t.wDay);
    let turn = |v: f32, of: f32| v / of;
    let hour = turn((h % 12) as f32 + m as f32 / 60.0, 12.0);
    let min = turn(m as f32, 60.0);
    let sec = cfg.seconds.then_some(s as f32 / 60.0);
    // the time with AM or PM behind it, both on one line
    let line = |ui: &mut Ui, x: f32, y: f32, size: f32, weight: u16| {
        let n = ui.roll(sub(id, 50), &time, x, y, size, weight, th.text);
        if !cfg.h24 {
            ui.pen.text(half, x + n + 4.0, y + (size - 10.0) * 0.36, 10.0, 700, th.dim, Al::L);
        }
    };
    let (a, b) = (r.cy() - 9.0, r.cy() + 9.5);
    match face {
        "Big" => {
            let cell = ui.pen.tw("0", 30.0, 600);
            let n = cell * (time.len() - 1) as f32 + ui.pen.tw(":", 30.0, 600);
            // seconds and AM or PM share one middle line
            let small = ui.pen.tw("00", 11.5, 600) * cfg.seconds as u32 as f32;
            let small = small.max(if cfg.h24 { 0.0 } else { ui.pen.tw("PM", 10.5, 700) });
            // a 1 or a 7 is slim, without this the time looks pushed to the right
            let first = &time[..1];
            let front = (cell - ui.pen.tw(first, 30.0, 600)) / 2.0 + ui.pen.blank(first, 30.0, 600).0;
            let back = ui.pen.blank("0", 30.0, 600).1;
            let all = n - front - back + if small > 0.0 { small + 5.0 } else { 0.0 };
            let x = r.cx() - all / 2.0 - front;
            ui.roll(sub(id, 50), &time, x, r.cy(), 30.0, 600, th.text);
            let x = x + n - back + 5.0 + small / 2.0;
            // both sit beside the digits, one alone stays at the lower end
            if cfg.seconds {
                let y = if cfg.h24 { r.cy() + 7.0 } else { r.cy() - 7.0 };
                let w = ui.pen.tw("0", 11.5, 600) * 2.0;
                ui.roll(sub(id, 60), &format!("{s:02}"), x - w / 2.0, y, 11.5, 600, th.dim);
            }
            if !cfg.h24 {
                ui.pen.text(half, x, r.cy() + 7.2, 10.5, 700, th.text, Al::M);
            }
        }
        "Stacked" => {
            for (i, (s, y, c)) in [(&hh, r.cy() - 9.8, th.text), (&format!("{m:02}"), r.cy() + 9.8, th.dim)].into_iter().enumerate() {
                let n = ui.pen.tw("0", 19.0, 700) * s.len() as f32;
                ui.roll(sub(id, 50 + i as u64), s, r.cx() - n / 2.0, y, 19.0, 700, c);
            }
        }
        "Analog" => {
            dial(&ui.pen, th, r.x + 27.0, r.cy(), 18.5, hour, min, sec);
            ui.pen.text(day, r.x + 57.0, a + 0.5, 14.0, 600, th.text, Al::L);
            ui.pen.text(&date, r.x + 57.0, b, 11.0, 500, th.dim, Al::L);
        }
        "Watch" => dial(&ui.pen, th, r.cx(), r.cy(), 19.5, hour, min, sec),
        "Flip" => {
            let (w, h2) = (36.0, 36.0);
            let mut x = r.x + (r.w - w * 2.0 - 5.0 - if cfg.seconds { 31.0 } else { 0.0 }) / 2.0;
            let q = R::new(x, r.cy() - h2 / 2.0, w, h2);
            flip(ui, sub(id, 70), q, &hh, 24.0);
            if !cfg.h24 {
                ui.pen.text(half, q.x + 4.0, q.b() - 5.5, 6.5, 700, C::w(0.6), Al::L);
            }
            x += w + 5.0;
            flip(ui, sub(id, 71), R::new(x, r.cy() - h2 / 2.0, w, h2), &format!("{m:02}"), 24.0);
            if cfg.seconds {
                flip(ui, sub(id, 72), R::new(x + w + 5.0, r.cy() - 1.0, 26.0, h2 / 2.0 + 1.0), &format!("{s:02}"), 12.0);
            }
        }
        "Digital" => {
            let big = if cfg.h24 { time.clone() } else { format!("{shown:>2}:{m:02}") };
            let n = led_w(&big, 27.0);
            let more = if cfg.seconds { 5.0 + led_w("00", 15.0) } else if !cfg.h24 { 17.0 } else { 0.0 };
            let x = r.cx() - (n + more) / 2.0;
            // the colon blinks with the seconds
            led(&ui.pen, &big, x, r.cy(), 27.0, th.accent);
            if cfg.seconds {
                led(&ui.pen, &format!("{s:02}"), x + n + 5.0, r.cy() + 6.0, 15.0, th.accent);
            }
            if !cfg.h24 {
                ui.pen.text(half, x + n + 6.0, r.cy() - 9.0, 8.5, 700, th.accent, Al::L);
            }
        }
        "Dots" => {
            let s = if cfg.h24 { time.clone() } else { format!("{shown:>2}:{m:02}") };
            let k = 4.0;
            dots(ui, sub(id, 80), &s, r.cx() - k * 25.0 / 2.0, r.cy(), k, th.text);
        }
        "Words" => {
            let (one, two) = spoken(h, m);
            ui.pen.text(one, r.x + 14.0, a, 11.5, 500, th.dim, Al::L);
            ui.pen.text(&two, r.x + 14.0, b - 0.5, 15.5, 600, th.text, Al::L);
            for i in 0..4 {
                let v = ui.go(sub(id, 90 + i), (m as u64 % 5 > i) as u32 as f32, SOFT);
                ui.pen.dot(r.r() - 12.0, r.cy() + 12.0 - i as f32 * 8.0, 1.9, th.track.mix(th.accent, v));
            }
        }
        "Rings" => {
            let x = r.x + 27.0;
            let all = [(18.5, hour, 1.0), (13.7, min, 0.72), (8.9, sec.unwrap_or(-1.0), 0.46)];
            for (i, (rad, f, a)) in all.into_iter().enumerate() {
                if f >= 0.0 {
                    let c = if i == 2 { hot(th) } else { th.accent.a(a) };
                    ui.pen.circle(x, r.cy(), rad, 3.2, th.track.a(0.8));
                    ui.pen.arc(x, r.cy(), rad, 3.2, f, c);
                }
            }
            line(ui, r.x + 56.0, a + 0.5, 17.0, 600);
            ui.pen.text(&format!("{day} {}", t.wDay), r.x + 56.0, b, 11.0, 500, th.dim, Al::L);
        }
        "Day" => {
            line(ui, r.x + 13.0, a, 16.0, 600);
            ui.pen.text(&format!("{day} {}", t.wDay), r.r() - 13.0, a + 1.0, 11.0, 500, th.dim, Al::R);
            let q = R::new(r.x + 13.0, b + 1.0, r.w - 26.0, 5.0);
            let f = (h as f32 + m as f32 / 60.0) / 24.0;
            // the light part of the day in the middle
            ui.pen.fill(q, round(th, 2.5), th.track);
            ui.pen.fill(R::new(q.x + q.w * 0.25, q.y, q.w * 0.54, q.h), round(th, 2.5), th.text.a(0.26));
            let x = q.x + q.w * f;
            blob(&ui.pen, th, x, q.cy(), 5.6, th.pop.a(1.0 / th.pop.3.max(0.2)));
            blob(&ui.pen, th, x, q.cy(), 4.4, hot(th));
        }
        "Thin" => {
            let n = ui.pen.tw("0", 29.0, 200) * (time.len() - 1) as f32 + ui.pen.tw(":", 29.0, 200);
            let x = r.cx() - (n + 12.0 + 38.0) / 2.0;
            ui.roll(sub(id, 50), &time, x, r.cy(), 29.0, 200, th.text);
            let x = x + n + 12.0;
            ui.pen.text(&if cfg.h24 { day.to_uppercase() } else { format!("{} {half}", day.to_uppercase()) }, x, r.cy() - 6.6, 10.0, 700, th.text, Al::L);
            ui.pen.text(&date, x, r.cy() + 7.2, 11.0, 500, th.dim, Al::L);
        }
        _ => {
            let q = R::new(r.x + 9.0, r.cy() - 18.0, 34.0, 36.0);
            ui.pen.clip_round(q, round(th, 7.0));
            ui.pen.fill2(q, 0.0, C::hex(0xffffff), C::hex(0xeceae6));
            ui.pen.fill(R { h: 12.0, ..q }, 0.0, C::hex(0xe0453f));
            ui.pen.unclip_round();
            ui.pen.text(&month.to_uppercase(), q.cx(), q.y + 6.2, 8.5, 700, C::w(1.0), Al::M);
            ui.pen.text(&t.wDay.to_string(), q.cx(), q.y + 23.6, 17.0, 600, C::hex(0x1b1b1d), Al::M);
            line(ui, r.x + 53.0, a + 0.5, 17.0, 600);
            ui.pen.text(if cfg.h24 || day.len() > 3 { day } else { LONG[t.wDayOfWeek as usize] }, r.x + 53.0, b, 11.0, 500, th.dim, Al::L);
        }
    }
}
const LONG: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

fn no_weather(ui: &mut Ui, cx: &Ctx, r: R) {
    let th = cx.th;
    if r.w < 70.0 {
        return ui.pen.icon(CLOUD, r.cx(), r.cy(), 24.0, th.track);
    }
    ui.pen.text(if cx.l.weather_err { "No network" } else { "Loading" }, r.cx(), r.cy(), 11.5, 500, th.dim, Al::M);
}

fn weather(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let (th, cfg) = (cx.th, cx.cfg);
    let Some(v) = &cx.l.weather else { return no_weather(ui, cx, r) };
    let (a, b) = (r.cy() - 9.0, r.cy() + 9.0);
    let word = weather_word(v.code);
    let warm = |t: f32| heat(if cfg.fahrenheit { (t - 32.0) / 1.8 } else { t });
    match face {
        "Colour" => {
            sky_colour(&mut ui.pen, th.light, v.code, v.day, r.x + 25.0, r.cy(), 28.0);
            ui.pen.text(&deg(v.temp), r.x + 47.0, a + 1.0, 17.0, 600, th.text, Al::L);
            ui.pen.text_max(word, r.x + 47.0, b + 2.0, 10.5, 500, th.dim, Al::L, r.w - 53.0);
        }
        "Sky" => {
            paint_sky(ui, th, id, r, v);
            // with a soft shadow, so clouds never get in their way
            let ink = on_picture(th);
            let deep = if ink == C::w(1.0) { 1.0 } else { 0.0 };
            for (d, c) in [(1.5, C::k(0.16 * deep)), (0.75, C::k(0.34 * deep)), (0.0, ink)] {
                ui.pen.text(&deg(v.temp), r.x + 13.0, a + 1.5 + d, 20.0, 600, c, Al::L);
                ui.pen.text_max(word, r.x + 13.0, b + 3.0 + d, 10.5, 600, c, Al::L, r.w - 56.0);
            }
        }
        "Big" => {
            let s = deg(v.temp);
            let n = ui.pen.tw(&s, 27.0, 600);
            let x = r.cx() - (n + 6.0 + 24.0) / 2.0;
            sky(&mut ui.pen, th, v.code, v.day, x + 12.0, r.cy(), 24.0);
            ui.pen.text(&s, x + 31.0, r.cy(), 27.0, 600, th.text, Al::L);
        }
        "Hours" => {
            sky(&mut ui.pen, th, v.code, v.day, r.x + 23.0, r.cy(), 25.0);
            ui.pen.text(&deg(v.temp), r.x + 42.0, r.cy(), 17.0, 600, th.text, Al::L);
            let h: Vec<_> = v.hours.iter().take(6).collect();
            let (lo, hi) = h.iter().fold((f32::MAX, f32::MIN), |m, h| (m.0.min(h.temp), m.1.max(h.temp)));
            let q = R::new(r.x + 98.0, r.y + 17.5, r.w - 98.0 - 20.0, 11.0);
            let f: Vec<f32> = h.iter().map(|h| if hi - lo > 0.5 { (h.temp - lo) / (hi - lo) } else { 0.5 }).collect();
            ui.pen.spark(q, &f, 1.6, th.accent, th.accent.a(0.16));
            for (i, h) in h.iter().enumerate() {
                let x = q.x + q.w * i as f32 / (f.len().max(2) - 1) as f32;
                let y = q.b() - q.h * f[i];
                ui.pen.dot(x, y, 2.3, th.accent);
                ui.pen.text(&deg(h.temp), x + 1.0, y - 9.5, 9.0, 600, th.text, Al::M);
                ui.pen.text(&h.label.replace("AM", "a").replace("PM", "p"), x, r.b() - 7.5, 9.0, 500, th.dim, Al::M);
            }
        }
        "Details" => {
            sky(&mut ui.pen, th, v.code, v.day, r.x + 24.0, r.cy(), 26.0);
            ui.pen.text(&deg(v.temp), r.x + 45.0, r.cy(), 19.0, 600, th.text, Al::L);
            let x = r.x + 90.0;
            ui.pen.line_flat(x - 5.0, r.cy() - 14.0, x - 5.0, r.cy() + 14.0, 1.0, th.track);
            for (n, s, y) in [("Wind", format!("{:.0} {}", v.wind, if cfg.fahrenheit { "mph" } else { "km/h" }), r.cy() - 13.0), ("Humidity", format!("{:.0}%", v.hum), r.cy()), ("Rain", format!("{:.0}%", v.rain), r.cy() + 13.0)] {
                ui.pen.text(n, x + 4.0, y, 10.0, 500, th.dim, Al::L);
                ui.pen.text(&s, r.r() - 12.0, y, 10.0, 600, th.text, Al::R);
            }
        }
        "Range" => {
            sky(&mut ui.pen, th, v.code, v.day, r.x + 24.0, r.cy(), 26.0);
            let x = r.x + 46.0;
            let n = ui.pen.text(&deg(v.temp), x, a + 0.5, 16.0, 600, th.text, Al::L);
            ui.pen.text_max(word, x + n + 7.0, a + 1.5, 10.5, 500, th.dim, Al::L, r.r() - 12.0 - x - n - 7.0);
            if let Some(d) = v.days.first() {
                let (lo, hi) = (d.lo.min(v.temp), d.hi.max(v.temp));
                let p = &ui.pen;
                let n = p.text(&deg(lo), x, b + 2.0, 10.0, 600, th.dim, Al::L);
                let e = p.text(&deg(hi), r.r() - 12.0, b + 2.0, 10.0, 600, th.text, Al::R);
                let q = R::new(x + n + 7.0, b - 0.2, r.r() - 12.0 - e - 7.0 - x - n - 7.0, 4.4);
                p.clip_round(q, round(th, 2.2));
                p.fill_side(q, warm(lo), warm(hi));
                p.unclip_round();
                let at = q.x + q.w * ((v.temp - lo) / (hi - lo).max(1.0)).clamp(0.05, 0.95);
                blob(p, th, at, q.cy(), 4.8, C::k(0.45));
                blob(p, th, at, q.cy(), 3.6, C::w(1.0));
            }
        }
        "City" => {
            sky(&mut ui.pen, th, v.code, v.day, r.x + 24.0, r.cy(), 26.0);
            ui.pen.text_max(&v.city, r.x + 46.0, a + 0.5, 13.0, 600, th.text, Al::L, r.w - 58.0);
            ui.pen.text_max(&format!("{} {word}", deg(v.temp)), r.x + 46.0, b, 11.0, 500, th.dim, Al::L, r.w - 58.0);
        }
        _ => {
            sky(&mut ui.pen, th, v.code, v.day, r.cx(), r.cy() - 7.0, 23.0);
            ui.pen.text(&deg(v.temp), r.cx() + 1.5, r.b() - 9.5, 11.5, 600, th.text, Al::M);
        }
    }
}

thread_local!(static SPIN: Cell<(f32, Option<Instant>)> = const { Cell::new((0.08, None)) });

fn media(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let th = cx.th;
    let l = cx.l;
    let m = l.media.as_ref();
    let playing = m.is_some_and(|m| m.playing);
    let (title, artist) = m.map(|m| (m.title.as_str(), m.artist.as_str())).unwrap_or(("Nothing playing", ""));
    let art = m.and_then(|m| m.art.as_ref());
    let sign = if playing { PAUSE } else { PLAY };
    let (a, b) = (r.cy() - 8.0, r.cy() + 9.0);
    let two = |ui: &Ui, th: &Theme, x: f32, w: f32| {
        if artist.is_empty() {
            ui.pen.text_max(title, x, r.cy(), 12.0, 600, if m.is_some() { th.text } else { th.dim }, Al::L, w);
        } else {
            ui.pen.text_max(title, x, a, 12.0, 600, th.text, Al::L, w);
            ui.pen.text_max(artist, x, b, 10.5, 500, th.dim, Al::L, w);
        }
    };
    let on = if m.is_some() { th.text } else { th.faint };
    match face {
        "Cover" => {
            if cx.cfg.beat && playing {
                // softer, the names stand in front of it
                let was = ui.pen.alpha;
                ui.pen.alpha *= 0.55;
                beat::draw(ui, th, r, l.demo);
                ui.pen.alpha = was;
            }
            let q = R::mid(r.x + 27.0, r.cy(), 36.0, 36.0);
            picture(ui, th, q, art, round(th, 8.0));
            two(ui, th, q.r() + 10.0, r.w - 54.0 - 46.0);
            if knob(ui, th, sub(id, 2), sign, r.r() - 24.0, r.cy(), 30.0, 16.0, on) {
                cx.acts.push(Act::Do(Cmd::Toggle));
            }
        }
        "Record" => {
            let (x, y) = (r.x + 27.0, r.cy());
            let (mut at, last) = SPIN.get();
            if playing && !l.demo {
                at = (at + last.map(|t| t.elapsed().as_secs_f32().min(0.1)).unwrap_or(0.0) / 5.0).fract();
                ui.later = true;
            }
            if !l.demo {
                SPIN.set((at, playing.then(Instant::now)));
            }
            ui.pen.turn(at, x, y);
            ui.pen.dot(x, y, 19.5, C::hex(0x141416));
            for k in [17.0, 14.8, 12.6] {
                ui.pen.circle(x, y, k, 0.8, C::w(0.10));
            }
            // light on the grooves, it turns with the record so one can see it move
            for t in [0.06, 0.56] {
                ui.pen.arc_part(x, y, 14.8, 7.0, t, t + 0.09, true, C::w(0.10));
            }
            let q = R::mid(x, y, 19.0, 19.0);
            if art.is_some() { picture(ui, th, q, art, 9.5) } else { ui.pen.dot(x, y, 9.5, hot(th)) }
            ui.pen.dot(x, y, 1.7, C::hex(0x141416));
            ui.pen.pop();
            ui.pen.circle(x, y, 19.5, 1.0, C::w(0.16));
            two(ui, th, r.x + 57.0, r.w - 57.0 - 42.0);
            if knob(ui, th, sub(id, 2), sign, r.r() - 23.0, r.cy(), 28.0, 15.0, on) {
                cx.acts.push(Act::Do(Cmd::Toggle));
            }
        }
        "Line" => {
            let s = if artist.is_empty() { title.to_string() } else { format!("{title} · {artist}") };
            ui.pen.text_max(&s, r.x + 14.0, a - 1.0, 12.0, 600, if m.is_some() { th.text } else { th.dim }, Al::L, r.w - 58.0);
            let (pos, len) = m.map(|m| (m.at_now(), m.len)).unwrap_or_default();
            let clock = |s: f32| format!("{}:{:02}", s as u32 / 60, s as u32 % 60);
            let y = b + 0.5;
            let n = ui.pen.text(&clock(pos), r.x + 14.0, y, 9.5, 600, th.dim, Al::L).max(18.0);
            let end = r.r() - 44.0;
            let e = ui.pen.text(&clock(len), end, y, 9.5, 600, th.dim, Al::R).max(18.0);
            let x = r.x + 14.0 + n + 6.0;
            bar(&ui.pen, th, R::new(x, y - 1.75, end - e - 6.0 - x, 3.5), if len > 0.0 { pos / len } else { 0.0 });
            if knob(ui, th, sub(id, 2), sign, r.r() - 23.0, r.cy(), 30.0, 16.0, on) {
                cx.acts.push(Act::Do(Cmd::Toggle));
            }
        }
        "Poster" => {
            let (q, rad) = around(th, r);
            behind(ui, th, |ui| {
                if th.solid > 0.99 || art.is_none() {
                    back(ui, th, id, r, C::hex(0x474d5c), C::hex(0x23262e));
                }
                if let Some(art) = art {
                    ui.pen.clip_round(q, rad);
                    ui.pen.cover(art, q);
                    ui.pen.unclip_round();
                }
                // dark enough to read white letters on any cover
                ui.pen.fill2(q, rad, C::k(0.42), C::k(0.66));
                let h = ui.hover(id);
                ui.pen.fill(q, rad, C::w(0.06 * h));
                frame(ui, th, r, C::w(0.14));
            });
            let mut t = *th;
            let ink = on_picture(th);
            t.ink(ink);
            t.dim = ink.a(0.82);
            two(ui, &t, r.x + 14.0, r.w - 14.0 - 46.0);
            if knob(ui, &t, sub(id, 2), sign, r.r() - 24.0, r.cy(), 30.0, 16.0, ink.a(if m.is_some() { 1.0 } else { 0.4 })) {
                cx.acts.push(Act::Do(Cmd::Toggle));
            }
        }
        "Buttons" => {
            if cx.cfg.beat && playing {
                beat::draw(ui, th, r, l.demo);
            }
            for (i, (d, act, s)) in [(PREV, Cmd::Prev, 14.0), (sign, Cmd::Toggle, 17.0), (NEXT, Cmd::Next, 14.0)].into_iter().enumerate() {
                if knob(ui, th, sub(id, 1 + i as u64), d, r.cx() + (i as f32 - 1.0) * 31.0, r.cy(), 30.0, s, on) {
                    cx.acts.push(Act::Do(act));
                }
            }
        }
        _ => {
            let (q, rad) = around(th, r);
            let q = if th.bevel { q.grow(-1.5) } else { q };
            picture(ui, th, q, art, 0.0f32.max(rad.most()));
            let v = ui.go(sub(id, 5), (m.is_some() && !playing) as u32 as f32, SNAP);
            let h = ui.hover(id);
            ui.pen.fill(q, rad, C::k(0.5 * v).mix(C::w(0.08), h * (1.0 - v)));
            ui.pen.icon(PAUSE, r.cx(), r.cy(), 18.0, C::w(v));
            frame(ui, th, r, C::w(0.14));
        }
    }
}
// the cover, or a note on a plate when there is none
fn picture(ui: &mut Ui, th: &Theme, q: R, art: Option<&std::sync::Arc<wallpaper::Rgba>>, rad: f32) {
    match art {
        Some(a) => {
            ui.pen.clip_round(q, rad);
            ui.pen.cover(a, q);
            ui.pen.unclip_round();
        }
        None => {
            ui.pen.fill(q, rad, th.track.a(0.8));
            ui.pen.icon_w(SONG, q.cx(), q.cy(), q.w * 0.5, 2.0, th.dim);
        }
    }
}

fn rings(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let th = cx.th;
    let v = loads(cx.l);
    let f: Vec<f32> = v.iter().enumerate().map(|(i, v)| ui.go(sub(id, 30 + i as u64), v.2, SOFT).clamp(0.0, 1.0)).collect();
    match face {
        "Bars" => {
            for (i, (d, ..)) in v.iter().enumerate() {
                let x = r.x + 20.0 + i as f32 * 30.0;
                let q = R::new(x - 4.0, r.y + 6.0, 8.0, 21.0);
                ui.pen.clip_round(q, round(th, 4.0));
                ui.pen.fill(q, 0.0, th.track);
                ui.pen.fill(R::new(q.x, q.b() - q.h * f[i], q.w, q.h * f[i] + 1.0), 0.0, th.accent);
                ui.pen.unclip_round();
                ui.pen.icon_w(d, x, r.b() - 10.5, 12.0, 2.2, th.dim);
            }
        }
        "Blocks" => {
            for (i, (d, ..)) in v.iter().enumerate() {
                let x = r.x + 21.0 + i as f32 * 32.0;
                for n in 0..7 {
                    let on = f[i] * 7.0 > n as f32 + 0.15;
                    let c = if !on { th.track.a(0.7) } else if n == 6 { C::hex(0xff5a4d) } else if n == 5 { C::hex(0xffb03b) } else { th.accent };
                    ui.pen.fill(R::new(x - 9.0, r.y + 25.0 - n as f32 * 3.3, 18.0, 2.2), 0.0, c);
                }
                ui.pen.icon_w(d, x, r.b() - 10.5, 12.0, 2.2, th.dim);
            }
        }
        "Numbers" => {
            for (i, (_, n, _)) in v.iter().enumerate() {
                let x = r.x + 28.0 + i as f32 * 46.0;
                ui.pen.text(n, x, r.cy() - 10.0, 9.5, 600, th.dim, Al::M);
                ui.pen.text(&format!("{:.0}%", f[i] * 100.0), x, r.cy() + 6.5, 15.0, 600, th.text, Al::M);
            }
        }
        "Gauges" => {
            for (i, (_, n, _)) in v.iter().enumerate() {
                let (x, y) = (r.x + 27.0 + i as f32 * 44.0, r.y + 24.0);
                let at = |f: f32| 0.695 + f * 0.61;
                ui.pen.arc_part(x, y, 14.5, 2.8, at(0.0), at(1.0), false, th.track);
                // the red end of the scale
                ui.pen.arc_part(x, y, 14.5, 2.8, at(0.85), at(1.0), false, hot(th).a(0.8));
                let (s, c) = (at(f[i]) * std::f32::consts::TAU).sin_cos();
                ui.pen.line(x - s * 2.5, y + c * 2.5, x + s * 11.0, y - c * 11.0, 1.8, th.text);
                ui.pen.dot(x, y, 2.6, th.text);
                ui.pen.text(n, x, r.b() - 8.0, 8.5, 600, th.dim, Al::M);
            }
        }
        "Tanks" => {
            for (i, (d, ..)) in v.iter().enumerate() {
                let q = R::new(r.x + 8.0 + i as f32 * 36.0, r.cy() - 17.0, 34.0, 34.0);
                ui.pen.clip_round(q, round(th, 9.0));
                ui.pen.fill(q, 0.0, th.track.a(0.65));
                let h = q.h * f[i];
                ui.pen.fill(R::new(q.x, q.b() - h, q.w, h + 1.0), 0.0, th.accent.a(0.36));
                ui.pen.unclip_round();
                ui.pen.icon_w(d, q.cx(), q.y + 12.0, 14.0, 2.1, th.text);
                ui.pen.text(&format!("{:.0}%", f[i] * 100.0), q.cx(), q.b() - 7.5, 9.0, 700, th.text, Al::M);
            }
        }
        _ => {
            for (i, c) in [0xff5a62, 0xffb224, 0x3ecb78, 0x4aa3ff].iter().enumerate() {
                let k = 19.5 - i as f32 * 4.5;
                ui.pen.circle(r.cx(), r.cy(), k, 3.2, C::hex(*c).a(0.22));
                ui.pen.arc(r.cx(), r.cy(), k, 3.2, f[i], C::hex(*c));
            }
        }
    }
}

fn system(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let (th, l) = (cx.th, cx.l);
    let (a, b) = (r.cy() - 9.0, r.cy() + 9.0);
    match face {
        "Graph" => {
            let (q, rad) = around(th, r);
            ui.pen.clip_round(q, rad);
            ui.pen.spark(R::new(r.x, r.cy() - 2.0, r.w, r.h / 2.0 - 2.0), &l.cpu_hist, 1.5, th.accent.a(0.9), th.accent.a(0.20));
            ui.pen.unclip_round();
            ui.pen.text("CPU", r.x + 13.0, a - 3.0, 11.0, 600, th.dim, Al::L);
            ui.pen.text(&format!("{:.0}%", l.cpu * 100.0), r.x + 40.0, a - 3.0, 11.0, 600, th.text, Al::L);
            ui.pen.text(&format!("{:.1} GB", l.ram_used), r.r() - 13.0, a - 3.0, 11.0, 600, th.text, Al::R);
        }
        "Numbers" => {
            for (i, (n, s)) in [("CPU", format!("{:.0}%", l.cpu * 100.0)), ("Memory", format!("{:.1} GB", l.ram_used))].iter().enumerate() {
                let x = r.x + 14.0 + i as f32 * 58.0;
                ui.pen.text(n, x, a - 1.0, 10.5, 500, th.dim, Al::L);
                ui.pen.text(s, x, b - 1.5, 16.0, 600, th.text, Al::L);
            }
        }
        _ => {
            for (i, (n, f)) in [("CPU", l.cpu), ("RAM", l.ram)].iter().enumerate() {
                let y = if i == 0 { a + 1.0 } else { b - 1.0 };
                ui.pen.text(n, r.x + 13.0, y, 10.0, 600, th.dim, Al::L);
                let f = ui.go(sub(id, 40 + i as u64), *f, SOFT);
                bar(&ui.pen, th, R::new(r.x + 40.0, y - 2.0, r.w - 53.0, 4.0), f);
            }
        }
    }
}

// a small arrow, up or down
fn arrow(p: &Pen, x: f32, y: f32, down: bool, c: C) {
    let k = if down { 1.0 } else { -1.0 };
    p.line(x, y - 4.0 * k, x, y + 4.0 * k, 1.7, c);
    p.line(x - 3.2, y + 0.9 * k, x, y + 4.2 * k, 1.7, c);
    p.line(x + 3.2, y + 0.9 * k, x, y + 4.2 * k, 1.7, c);
}

fn net(ui: &mut Ui, cx: &mut Ctx, face: &str, r: R) {
    let (th, l) = (cx.th, cx.l);
    let (a, b) = (r.cy() - 9.0, r.cy() + 9.0);
    match face {
        "Bars" => {
            let n = 24;
            let step = (r.w - 26.0) / n as f32;
            for i in 0..n {
                let v = l.down_hist.len().checked_sub(n - i).and_then(|k| l.down_hist.get(k)).copied().unwrap_or(0.0);
                let h = 2.0 + 17.0 * v.clamp(0.0, 1.0);
                ui.pen.fill(R::new(r.x + 13.0 + i as f32 * step, r.b() - 7.0 - h, step - 1.6, h), round(th, 1.4), th.accent.a(0.35 + 0.65 * i as f32 / n as f32));
            }
            ui.pen.text("Network", r.x + 13.0, a - 4.0, 11.0, 600, th.dim, Al::L);
            ui.pen.text(&speed(l.down), r.r() - 13.0, a - 4.0, 11.0, 600, th.text, Al::R);
        }
        "Numbers" => {
            for (y, down, v) in [(a + 0.5, true, l.down), (b - 0.5, false, l.up)] {
                arrow(&ui.pen, r.x + 19.0, y, down, if down { th.accent } else { th.dim });
                ui.pen.text(&speed(v), r.x + 31.0, y, 12.0, 600, if down { th.text } else { th.dim }, Al::L);
            }
        }
        _ => {
            arrow(&ui.pen, r.x + 18.0, r.cy(), true, th.accent);
            ui.pen.text(&speed(l.down), r.x + 29.0, r.cy(), 12.0, 600, th.text, Al::L);
        }
    }
}

fn volume(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let (th, l) = (cx.th, cx.l);
    let v = if l.muted { 0.0 } else { l.vol };
    let f = ui.go(sub(id, 1), v, SNAP).clamp(0.0, 1.0);
    let sign = if l.muted || v < 0.005 { VOL0 } else if v < 0.5 { VOL1 } else { VOL2 };
    let n = format!("{:.0}", v * 100.0);
    match face {
        "Dial" => {
            let at = |f: f32| 0.625 + f * 0.75;
            ui.pen.arc_part(r.cx(), r.cy() + 1.0, 18.0, 2.6, at(0.0), at(1.0), false, th.track);
            ui.pen.arc_part(r.cx(), r.cy() + 1.0, 18.0, 2.6, at(0.0), at(f), false, th.accent);
            ui.pen.dot(r.cx(), r.cy() + 1.0, 12.5, th.text.a(0.16));
            ui.pen.circle(r.cx(), r.cy() + 1.0, 12.0, 1.0, th.text.a(0.22));
            let (s, c) = (at(f) * std::f32::consts::TAU).sin_cos();
            ui.pen.line(r.cx() + s * 5.5, r.cy() + 1.0 - c * 5.5, r.cx() + s * 9.5, r.cy() + 1.0 - c * 9.5, 2.2, th.text);
        }
        "Steps" => {
            for i in 0..6 {
                let h = 8.0 + i as f32 * 4.2;
                let on = ui.go(sub(id, 10 + i), (v * 6.0 > i as f32 + 0.05) as u32 as f32, SNAP);
                ui.pen.fill(R::new(r.cx() - 20.4 + i as f32 * 7.0, r.cy() + 14.5 - h, 4.8, h), round(th, 1.8), th.track.mix(th.accent, on));
            }
        }
        "Line" => {
            ui.pen.icon(sign, r.x + 22.0, r.cy(), 17.0, th.text);
            bar(&ui.pen, th, R::new(r.x + 40.0, r.cy() - 2.0, r.w - 84.0, 4.0), f);
            ui.pen.text(&n, r.r() - 14.0, r.cy(), 12.5, 600, th.text, Al::R);
        }
        _ => {
            ui.pen.icon(sign, r.cx(), r.cy() - 9.0, 15.0, th.dim);
            ui.pen.text(&n, r.cx(), r.cy() + 8.5, 15.0, 600, th.text, Al::M);
        }
    }
    if ui.over(id) && ui.wheel != 0.0 {
        cx.acts.push(Act::Do(Cmd::Vol((l.vol + ui.wheel * 0.02).clamp(0.0, 1.0))));
    }
}

fn storage(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let (th, l) = (cx.th, cx.l);
    let f = ui.go(sub(id, 1), if l.disk_all > 0.0 { 1.0 - l.disk_free / l.disk_all } else { 0.0 }, SOFT).clamp(0.0, 1.0);
    let free = format!("{:.0} GB", l.disk_free);
    let (a, b) = (r.cy() - 8.5, r.cy() + 9.0);
    if face == "Blocks" {
        let n = ui.pen.text(&free, r.x + 13.0, a - 0.5, 14.0, 600, th.text, Al::L);
        ui.pen.text("free", r.x + 13.0 + n + 6.0, a + 0.5, 11.0, 500, th.dim, Al::L);
        let step = (r.w - 26.0) / 18.0;
        for i in 0..18 {
            ui.pen.fill(R::new(r.x + 13.0 + i as f32 * step, b - 3.0, step - 1.8, 8.0), round(th, 1.5), if f * 18.0 > i as f32 + 0.3 { th.accent } else { th.track });
        }
        return;
    }
    let x = r.x + 26.0;
    if face == "Cake" {
        ui.pen.dot(x, r.cy(), 16.0, th.track);
        ui.pen.arc_part(x, r.cy(), 8.0, 16.0, 0.0, f, true, th.accent);
    } else {
        ui.pen.circle(x, r.cy(), 14.0, 4.6, th.track);
        ui.pen.arc(x, r.cy(), 14.0, 4.6, f, th.accent);
    }
    ui.pen.text(&free, r.x + 50.0, a + 0.5, 13.0, 600, th.text, Al::L);
    ui.pen.text("free", r.x + 50.0, b - 0.5, 10.5, 500, th.dim, Al::L);
}

fn forecast(ui: &mut Ui, cx: &mut Ctx, face: &str, r: R) {
    let (th, cfg) = (cx.th, cx.cfg);
    let Some(v) = &cx.l.weather else { return no_weather(ui, cx, r) };
    let warm = |t: f32| heat(if cfg.fahrenheit { (t - 32.0) / 1.8 } else { t });
    let days: Vec<_> = v.days.iter().take(5).collect();
    let (lo, hi) = days.iter().fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.lo), m.1.max(d.hi)));
    let span = (hi - lo).max(1.0);
    match face {
        "Colour" => {
            sky_colour(&mut ui.pen, th.light, v.code, v.day, r.x + 26.0, r.cy(), 28.0);
            ui.pen.text(&deg(v.temp), r.x + 48.0, r.cy() - 8.0, 17.0, 600, th.text, Al::L);
            ui.pen.text("Today", r.x + 48.0, r.cy() + 11.0, 10.5, 500, th.dim, Al::L);
            ui.pen.line_flat(r.x + 92.0, r.cy() - 15.0, r.x + 92.0, r.cy() + 15.0, 1.0, th.track);
            for (i, d) in v.days.iter().skip(1).take(3).enumerate() {
                let x = r.x + 120.0 + i as f32 * 53.0;
                ui.pen.text(&d.label, x, r.y + 9.5, 10.0, 500, th.dim, Al::M);
                sky_colour(&mut ui.pen, th.light, d.code, true, x, r.cy() + 0.5, 16.0);
                let (h, l) = (deg(d.hi), deg(d.lo));
                let w = ui.pen.tw(&h, 10.5, 600) + 4.0 + ui.pen.tw(&l, 10.5, 500);
                let n = ui.pen.text(&h, x - w / 2.0, r.b() - 9.0, 10.5, 600, th.text, Al::L);
                ui.pen.text(&l, x - w / 2.0 + n + 4.0, r.b() - 9.0, 10.5, 500, th.dim, Al::L);
            }
        }
        "Range" => {
            for (i, d) in days.iter().enumerate() {
                let x = r.x + 23.0 + i as f32 * 40.0;
                let q = R::new(x - 14.0, r.y + 6.0, 6.0, 25.0);
                ui.pen.fill(q, round(th, 3.0), th.track.a(0.8));
                let (y0, y1) = (q.b() - q.h * (d.hi - lo) / span, q.b() - q.h * (d.lo - lo) / span);
                ui.pen.fill2(R::new(q.x, y0, q.w, (y1 - y0).max(6.0)), round(th, 3.0), warm(d.hi), warm(d.lo));
                ui.pen.text(&deg(d.hi), x - 4.0, r.y + 11.0, 10.0, 600, th.text, Al::L);
                ui.pen.text(&deg(d.lo), x - 4.0, r.y + 25.0, 10.0, 500, th.dim, Al::L);
                ui.pen.text(&d.label, x - 14.0, r.b() - 8.5, 9.5, 600, th.dim, Al::L);
            }
        }
        _ => {
            let step = (r.w - 44.0) / (days.len().max(2) - 1) as f32;
            let q = R::new(r.x + 22.0, r.y + 17.0, r.w - 44.0, 12.0);
            let f: Vec<f32> = days.iter().map(|d| (d.hi - lo) / span).collect();
            let (min, max) = f.iter().fold((f32::MAX, f32::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
            let f: Vec<f32> = f.iter().map(|v| if max - min > 0.02 { (v - min) / (max - min) } else { 0.5 }).collect();
            ui.pen.spark(q, &f, 1.7, th.accent, th.accent.a(0.18));
            for (i, d) in days.iter().enumerate() {
                let (x, y) = (q.x + step * i as f32, q.b() - q.h * f[i]);
                ui.pen.dot(x, y, 2.5, th.accent);
                ui.pen.text(&deg(d.hi), x + 1.5, y - 9.5, 10.0, 600, th.text, Al::M);
                ui.pen.text(&d.label, x, r.b() - 7.5, 9.5, 500, th.dim, Al::M);
            }
        }
    }
}

fn week(ui: &mut Ui, cx: &mut Ctx, face: &str, r: R) {
    let th = cx.th;
    let t = now();
    let (y, m, d) = (t.wYear as i32, t.wMonth as u32, t.wDay as u32);
    let month = MONTHS[m as usize - 1];
    match face {
        "Strip" => {
            for i in 0..7 {
                let (_, _, d, wd) = add_days(&t, i - t.wDayOfWeek as i64 + if first_day() == 1 { 1 - if t.wDayOfWeek == 0 { 7 } else { 0 } } else { 0 });
                let x = r.x + 26.0 + i as f32 * (r.w - 52.0) / 6.0;
                let on = d == t.wDay as u32;
                if on {
                    ui.pen.fill(R::mid(x, r.cy() + 7.0, 23.0, 23.0), round(th, 11.5), th.accent);
                }
                ui.pen.text(&DAYS[wd][..1], x, r.cy() - 13.5, 9.0, 600, if on { th.text } else { th.dim }, Al::M);
                ui.pen.text(&d.to_string(), x, r.cy() + 7.0, 12.5, 600, if on { th.on_accent } else { th.text }, Al::M);
            }
        }
        "Month" => {
            ui.pen.text(&d.to_string(), r.x + 28.0, r.cy() - 5.5, 21.0, 600, th.text, Al::M);
            ui.pen.text(&month[..3], r.x + 28.0, r.cy() + 12.5, 11.0, 500, th.dim, Al::M);
            let lead = (weekday(y, m, 1) + 7 - if first_day() == 1 { 1 } else { 0 }) % 7;
            let n = month_len(y, m) as usize;
            let rows = (lead + n).div_ceil(7);
            let step = 7.4f32.min(38.0 / rows as f32);
            for i in 0..n {
                let (c, l) = ((lead + i) % 7, (lead + i) / 7);
                let (px, py) = (r.x + 57.0 + c as f32 * 8.4, r.cy() + (l as f32 - (rows - 1) as f32 / 2.0) * step);
                let today = i as u32 + 1 == d;
                blob(&ui.pen, th, px, py, if today { 3.4 } else { 2.0 }, if today { hot(th) } else if (i as u32) < d { th.text.a(0.85) } else { th.text.a(0.26) });
            }
        }
        "Date" => {
            ui.pen.text(LONG[t.wDayOfWeek as usize], r.x + 14.0, r.cy() - 8.0, 14.5, 600, th.text, Al::L);
            ui.pen.text(&format!("{d} {month}"), r.x + 14.0, r.cy() + 9.5, 11.5, 500, th.dim, Al::L);
        }
        _ => {
            let past = (1..m).map(|m| month_len(y, m)).sum::<u32>() + d;
            let f = past as f32 / (337 + month_len(y, 2)) as f32;
            ui.pen.text(&y.to_string(), r.x + 14.0, r.cy() - 8.0, 13.5, 600, th.text, Al::L);
            ui.pen.text(&format!("{:.0}% over", f * 100.0), r.r() - 14.0, r.cy() - 7.5, 11.0, 500, th.dim, Al::R);
            bar(&ui.pen, th, R::new(r.x + 14.0, r.cy() + 7.5, r.w - 28.0, 5.0), f);
        }
    }
}
// 0 = Sunday, 1 = Monday
fn first_day() -> u8 {
    thread_local!(static D: Cell<Option<u8>> = const { Cell::new(None) });
    if D.get().is_none() {
        D.set(Some(if config::locale(windows::Win32::Globalization::LOCALE_IFIRSTDAYOFWEEK) == "6" { 0 } else { 1 }));
    }
    D.get().unwrap_or(1)
}

fn world(ui: &mut Ui, cx: &mut Ctx, face: &str, r: R) {
    let (th, cfg) = (cx.th, cx.cfg);
    for (i, (n, z)) in cfg.clocks.iter().take(3).enumerate() {
        let (h, m) = in_zone(z);
        let s = if cfg.h24 { format!("{h:02}:{m:02}") } else { format!("{}:{m:02}{}", (h + 11) % 12 + 1, if h < 12 { "a" } else { "p" }) };
        if face == "Digital" {
            let x = r.x + 34.0 + i as f32 * 56.0;
            ui.pen.text(n, x, r.cy() - 10.0, 9.5, 600, th.dim, Al::M);
            ui.pen.text(&s, x, r.cy() + 6.5, 14.0, 600, th.text, Al::M);
            continue;
        }
        let q = R::new(r.x + 5.0 + i as f32 * 56.0, r.cy() - 18.0, 54.0, 36.0);
        let (up, low) = match h {
            6..=7 | 18..=19 => (0x5b4a80, 0xb3584f),
            8..=17 => (0x2669b4, 0x3a80c6),
            _ => (0x10173a, 0x2a3668),
        };
        ui.pen.fill2(q, round(th, 9.0), C::hex(up), C::hex(low));
        ui.pen.text(n, q.x + 8.0, q.y + 10.5, 8.5, 700, C::w(0.82), Al::L);
        if (8..18).contains(&h) { ui.pen.dot(q.r() - 10.5, q.y + 10.5, 3.6, C::hex(0xffd95a)) } else { ui.pen.icon2(MOON_F, q.r() - 10.5, q.y + 10.5, 9.0, C::hex(0xfdf4d2), C::hex(0xe3d093)) }
        ui.pen.text(&s, q.x + 8.0, q.b() - 10.5, 12.5, 600, C::w(1.0), Al::L);
    }
}

fn run(ui: &mut Ui, cx: &mut Ctx, w: &str, face: &str, id: u64, r: R) {
    let th = cx.th;
    let c = &cx.cw;
    let (name, secs, part, on) = match w {
        "timer" => ("Timer".to_string(), c.timer(), c.timer() / c.timer_set.max(1.0), c.timer_from.is_some()),
        "focus" => {
            let all = if !c.focus_rest { cx.cfg.focus_min } else if c.focus_round == 3 { 15 } else { 5 } as f32 * 60.0;
            (if c.focus_rest { "Break".into() } else { format!("Focus {}/4", c.focus_round + 1) }, c.focus(), c.focus() / all.max(1.0), c.focus_from.is_some())
        }
        _ => ("Stopwatch".into(), c.sw().floor(), (c.sw() % 60.0) / 60.0, c.watch_from.is_some()),
    };
    let s = secs.ceil() as u32;
    let time = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) };
    // it moves on once a second, this makes that smooth
    let f = ui.go(sub(id, 1), part.clamp(0.0, 1.0), SOFT).clamp(0.0, 1.0);
    let sign = if on { PAUSE } else { PLAY };
    let extra = match w {
        "focus" => Some(SKIP),
        "stopwatch" if !on && cx.cw.watch > 0.0 => Some(RESET),
        _ => None,
    };
    let mut go;
    let mut side = false;
    let (a, b) = (r.cy() - 9.0, r.cy() + 8.5);
    match face {
        "Ring" => {
            let x = r.x + 26.0;
            ui.pen.circle(x, r.cy(), 17.0, 3.0, th.track);
            ui.pen.arc(x, r.cy(), 17.0, 3.0, f, th.accent);
            go = knob(ui, th, sub(id, 3), sign, x, r.cy(), 26.0, 13.0, th.text);
            ui.pen.text(&name, r.x + 53.0, a - 1.0, 10.5, 500, th.dim, Al::L);
            ui.roll(sub(id, 2), &time, r.x + 53.0, b - 0.5, 17.0, 600, th.text);
            if let Some(d) = extra {
                side = knob(ui, th, sub(id, 4), d, r.r() - 20.0, r.cy(), 26.0, 13.0, th.dim);
            }
        }
        "Fill" => {
            let (q, rad) = around(th, r);
            ui.pen.clip_round(q, rad);
            ui.pen.fill(R { w: q.w * f, ..q }, 0.0, th.accent.a(0.24));
            ui.pen.fill(R::new(q.x + q.w * f - 1.0, q.y, 2.0, q.h), 0.0, th.accent.a(0.75 * (f.min(1.0 - f) * 20.0).min(1.0)));
            ui.pen.unclip_round();
            ui.pen.text(&name, r.x + 14.0, a - 1.5, 11.0, 500, th.dim, Al::L);
            ui.roll(sub(id, 2), &time, r.x + 14.0, b, 19.0, 600, th.text);
            go = knob(ui, th, sub(id, 3), sign, r.r() - 24.0, r.cy(), 30.0, 16.0, th.text);
            if let Some(d) = extra {
                side = knob(ui, th, sub(id, 4), d, r.r() - 54.0, r.cy(), 28.0, 13.0, th.dim);
            }
        }
        _ => {
            let room = r.w - 14.0 - if w == "focus" { 76.0 } else { 46.0 };
            let h = (25.0 * room / led_w(&time, 25.0)).min(25.0);
            led(&ui.pen, &time, r.x + 14.0, r.cy(), h, th.accent);
            go = knob(ui, th, sub(id, 3), sign, r.r() - 24.0, r.cy(), 30.0, 16.0, th.text);
            if let Some(d) = extra {
                side = knob(ui, th, sub(id, 4), d, r.r() - 53.0, r.cy(), 28.0, 13.0, th.dim);
            }
        }
    }
    go |= ui.clicked(id);
    let turn = (ui.over(id) || ui.over(sub(id, 3))) && ui.wheel != 0.0 && !on;
    match w {
        "timer" => {
            if go {
                cx.cw.timer_go();
            }
            if turn {
                let v = cx.cw.timer_set + ui.wheel.signum() * 60.0;
                cx.cw.timer_to(v);
            }
        }
        "focus" => {
            if side {
                cx.cw.focus_skip(cx.cfg);
            }
            if go {
                cx.cw.focus_go();
            }
        }
        _ => {
            if side {
                cx.cw.watch = 0.0;
            }
            if go {
                cx.cw.watch_go();
            }
        }
    }
}

fn start(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let th = cx.th;
    let k = 1.0 + 0.09 * ui.hover(id) - 0.1 * ui.press(id);
    let (x, y) = (if face == "With name" { r.x + 24.0 } else { r.cx() }, r.cy());
    ui.pen.push(k, x, y, 0.0, 0.0);
    match face {
        "Dots" => {
            for i in 0..9 {
                blob(&ui.pen, th, x + (i % 3 - 1) as f32 * 8.4, y + (i / 3 - 1) as f32 * 8.4, 2.7, th.text);
            }
        }
        "Ring" => {
            ui.pen.circle(x, y, 9.6, 3.4, th.text);
            ui.pen.dot(x, y, 3.0, th.accent);
        }
        "Lines" => {
            for i in 0..3 {
                ui.pen.line(x - 9.5, y + (i - 1) as f32 * 7.0, x + if i == 2 { 2.5 } else { 9.5 }, y + (i - 1) as f32 * 7.0, 2.6, th.text);
            }
        }
        "Diamond" => {
            ui.pen.turn(0.125, x, y);
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                ui.pen.fill(R::mid(x + dx * 5.0, y + dy * 5.0, 8.4, 8.4), round(th, 2.0), th.text);
            }
            ui.pen.pop();
        }
        _ => ui.pen.icon2(LOGO, x, y, 20.0, th.text, th.text),
    }
    ui.pen.pop();
    if face == "With name" {
        ui.pen.text("Start", r.x + 42.0, y, 13.5, 600, th.text, Al::L);
    }
}

// glass and word together stand in the middle
pub fn looking(ui: &mut Ui, r: R, s: &str, size: f32, weight: u16, glass: C, ink: C) {
    let (icon, gap) = (12.0, 8.0);
    let (a, b) = ui.pen.blank(s, size, weight);
    let word = ui.pen.tw(s, size, weight);
    let x = r.cx() - (icon + gap + word - a - b) / 2.0;
    ui.pen.icon_w(SEARCH, x + icon / 2.0, r.cy(), 15.0, 2.4, glass);
    ui.pen.text(s, x + icon + gap - a, r.cy(), size, weight, ink, Al::L);
}

fn search(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let th = cx.th;
    match face {
        "Icon" => {
            let k = 20.0 * (1.0 + 0.08 * ui.hover(id) - 0.1 * ui.press(id));
            ui.pen.icon_w(SEARCH, r.cx(), r.cy(), k, 2.3, th.text);
        }
        "Line" => {
            let h = ui.hover(id);
            ui.pen.icon_w(SEARCH, r.x + 20.0, r.cy() - 1.0, 15.0, 2.4, th.text);
            ui.pen.text("Search or type", r.x + 36.0, r.cy() - 1.0, 12.0, 500, th.dim.mix(th.text, h), Al::L);
            ui.pen.fill(R::new(r.x + 13.0, r.cy() + 13.0, r.w - 26.0, 1.6), 0.0, th.track.mix(th.accent, 0.25 + 0.75 * h));
        }
        _ => {
            looking(ui, r, "Search", 12.5, 600, th.text, th.text);
        }
    }
}

fn quick(ui: &mut Ui, cx: &mut Ctx, id: u64, r: R) {
    let (th, l) = (cx.th, cx.l);
    let wired = l.link == Link::Lan;
    let wifi = wired || l.wifi.unwrap_or(false);
    let all = [(if wired { LAN } else if wifi { WIFI } else { WIFI_OFF }, wifi), (BT, l.bt.unwrap_or(false)), (PANES, true)];
    for (i, (d, on)) in all.into_iter().enumerate() {
        let c = th.faint.mix(th.text, ui.go(sub(id, 20 + i as u64), on as u32 as f32, SNAP));
        if knob(ui, th, sub(id, 1 + i as u64), d, r.cx() + (i as f32 - 1.0) * 37.0, r.cy(), 34.0, 17.0, c) {
            cx.acts.push([Act::Pop(PopKind::Wifi), Act::Pop(PopKind::Blue), Act::TaskView].into_iter().nth(i).unwrap());
        }
    }
}

fn devices(ui: &mut Ui, cx: &mut Ctx, face: &str, id: u64, r: R) {
    let (th, l) = (cx.th, cx.l);
    if l.devices.is_empty() {
        ui.pen.icon(BATTERY, r.x + 22.0, r.cy(), 18.0, th.dim);
        ui.pen.text("No batteries", r.x + 38.0, r.cy(), 11.5, 500, th.dim, Al::L);
        return;
    }
    for (i, d) in l.devices.iter().enumerate() {
        let icon = [LAPTOP, HEADPHONES, MOUSE, KEYBOARD, GAMEPAD, PHONE, BT][d.kind.min(6) as usize];
        let f = ui.go(sub(id, 30 + i as u64), d.pct as f32 / 100.0, SOFT).clamp(0.0, 1.0);
        let low = C::hex(0xff5a4d);
        if face == "Numbers" {
            let x = r.x + 26.0 + i as f32 * 40.0;
            ui.pen.icon_w(icon, x, r.cy() - 9.0, 15.0, 2.0, th.dim);
            ui.pen.text(&d.pct.to_string(), x, r.cy() + 8.5, 14.0, 600, if d.pct <= 20 { low } else { th.text }, Al::M);
            continue;
        }
        let x = r.x + 12.0 + i as f32 * 58.0;
        ui.pen.icon_w(icon, x + 8.0, r.cy() - 9.5, 14.0, 2.0, th.text);
        ui.pen.text(&format!("{}%", d.pct), x + 19.0, r.cy() - 9.5, 10.0, 600, th.dim, Al::L);
        let q = R::new(x, r.cy() + 2.0, 44.0, 14.0);
        ui.pen.stroke(q, round(th, 4.5), 1.4, th.text.a(0.6));
        ui.pen.fill(R::new(q.r() + 1.2, q.cy() - 2.6, 2.2, 5.2), round(th, 1.0), th.text.a(0.6));
        ui.pen.fill(R::new(q.x + 2.8, q.y + 2.8, (q.w - 5.6) * f, q.h - 5.6), round(th, 2.2), if d.pct <= 20 { low } else { th.accent });
    }
}

fn lang(ui: &mut Ui, cx: &mut Ctx, face: &str, r: R) {
    let th = cx.th;
    let q = R::mid(r.cx(), r.cy(), 32.0, 29.0);
    let rad = round(th, 7.0);
    if face == "Filled" {
        ui.pen.fill(q, rad, th.accent);
        ui.pen.text(cx.lang, q.cx(), q.cy(), 13.0, 700, th.on_accent, Al::M);
        return;
    }
    // a key of the keyboard, seen from above
    ui.pen.fill(q.shift(0.0, 2.6), rad, th.text.a(0.30));
    ui.pen.fill2(q, rad, th.text.mix(th.pop, 0.06).a(1.0), th.text.mix(th.pop, 0.16).a(1.0));
    ui.pen.text(cx.lang, q.cx(), q.cy(), 12.5, 700, ink_on(th.text), Al::M);
}

fn number(ui: &mut Ui, cx: &mut Ctx, w: &str, id: u64, r: R) {
    let th = cx.th;
    let Some((k, _)) = counts::split(w) else { return };
    let s = cx.l.counts.get(w).filter(|c| c.at != 0).map(|c| c.shown()).unwrap_or("–".into());
    ai::plate(ui, th, k.logo, R::mid(r.x + 22.0, r.cy(), 24.0, 24.0), round(th, 7.0));
    let x = r.x + 42.0;
    if ui.pen.tw(&s, 18.0, 600) < r.r() - 10.0 - x {
        ui.roll(sub(id, 50), &s, x, r.cy(), 18.0, 600, th.text);
    } else {
        ui.pen.text_max(&s, x, r.cy(), 12.0, 600, th.text, Al::L, r.r() - 10.0 - x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fit() {
        let l = demo();
        for cfg in [Config { h24: true, seconds: true, ..Default::default() }, Config { h24: false, seconds: false, ..Default::default() }] {
            for (w, faces) in FACES {
                let w = if *w == "num" { "num:youtube:a" } else { w };
                assert!(faces.len() == 1 || slot(w).is_some());
                // the first one is drawn by widgets.rs, all others are here
                for (i, f) in faces.iter().enumerate() {
                    assert_eq!(width(w, f, &l, &cfg).is_none(), i == 0, "{w} {f}");
                }
            }
        }
        for k in KITS {
            for (w, f) in k.faces {
                let i = FACES.iter().position(|x| x.0 == *w).expect(w);
                assert!(FACES[i].1.contains(f), "{} {w} {f}", k.name);
            }
            for (w, c) in k.coats {
                assert!(slot(w).is_some() && COATS.iter().any(|x| x.name == *c), "{} {w} {c}", k.name);
            }
            assert!(k.all.is_empty() || COATS.iter().any(|x| x.name == k.all), "{}", k.name);
        }
        for w in config::WIDGETS {
            assert!(slot(w.0).is_some(), "{} has no place", w.0);
        }
    }

    #[test]
    fn kits_can_be_shared() {
        for k in KITS {
            let mut c = Custom::default();
            k.put_on(&mut c);
            assert_eq!(c, c.clone().clean(), "{}", k.name);
            let t = dress(find("liquid"), &c);
            assert_eq!(t.face("clock"), k.faces.iter().find(|f| f.0 == "clock").map(|f| f.1).unwrap_or("Classic"));
            c.undress();
            assert_eq!(c, Custom::default());
        }
        let mut c = Custom::default();
        c.n.insert("face.clock".into(), 200.0);
        c.n.insert("coat.nothing".into(), 1.0);
        c.n.insert("face.weather".into(), 1.5);
        c.c.insert("coat.clock".into(), "zz".into());
        c.c.insert("coat.weather".into(), "ff8800".into());
        let c = c.clean();
        assert!(c.n.is_empty() && c.c.len() == 1);
        let t = dress(find("liquid"), &c);
        assert_eq!((t.worn("clock"), t.tinted), (t, false));
        assert!(t.worn("weather").tile.0 != t.tile.0);
    }

    #[test]
    fn every_widget_can_be_see_through() {
        let mut c = Custom::default();
        let plain = dress(find("liquid"), &c);
        c.set_coat(slot("clock").unwrap(), 3);
        c.set_see(slot("clock").unwrap(), 40);
        c.set_see(slot("weather").unwrap(), 100);
        c.n.insert("see.steam".into(), 900.0);
        c.n.insert("see.nothing".into(), 10.0);
        let c = c.clean();
        assert_eq!((c.see(slot("steam").unwrap()), c.n.contains_key("see.nothing")), (100, false));
        let t = dress(find("liquid"), &c);
        let clock = t.worn("clock");
        assert!((clock.tile.0 .3 - 0.6).abs() < 0.01 && (clock.solid - 0.6).abs() < 0.01);
        assert_eq!((t.worn("weather").tile.0 .3, t.worn("weather").tile_edge.3), (0.0, 0.0));
        assert_eq!(t.worn("media").tile, plain.worn("media").tile);
        // paper has dark letters, nobody could read them on the dark bar
        let mut c = Custom::default();
        c.set_coat(0, 3);
        let dark = dress(find("liquid"), &c).worn("clock").text;
        c.set_see(0, 100);
        let t = dress(find("liquid"), &c);
        assert!(t.worn("clock").text == t.text && dark != t.text);
        // a ready set is about faces and colours, this stays
        KITS[1].put_on(&mut c);
        assert_eq!(c.see(0), 100);
        c.set_see(0, 0);
        assert!(!c.n.contains_key("see.clock"));
    }

    #[test]
    fn coats_can_be_read() {
        for c in &COATS[3..] {
            for b in [c.top, c.low] {
                assert!(contrast(C::hex(b), C::hex(c.ink)) >= 4.3, "{} {:.1}", c.name, contrast(C::hex(b), C::hex(c.ink)));
                assert!(contrast(C::hex(b), C::hex(c.accent)) >= 3.0, "{} accent {:.1}", c.name, contrast(C::hex(b), C::hex(c.accent)));
            }
        }
        for code in [0, 1, 2, 3, 45, 61, 73, 95] {
            for day in [true, false] {
                let (a, b) = heaven(code, day);
                assert!(contrast(C::hex(a), C::w(1.0)) >= 4.0 && contrast(C::hex(b), C::w(1.0)) >= 3.4, "{code} {day}");
            }
        }
    }

    #[test]
    fn time_in_words() {
        let s = |h, m| {
            let (a, b) = spoken(h, m);
            format!("{a} {b}")
        };
        assert_eq!([s(3, 0), s(3, 12), s(15, 30), s(11, 45), s(23, 59), s(0, 34)].join(", "), "It is three o'clock, Ten past three, Half past three, Quarter to twelve, Five to twelve, Half past twelve");
    }
}

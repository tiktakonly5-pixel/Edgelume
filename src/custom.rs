// Everything the user can change about the look, on top of the theme they picked
use crate::{faces, geom::*, theme::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit {
    Px,
    Percent,
    Times,
    Speed,
    // four of these follow each other, one for each corner
    Corner,
    Pick(&'static [&'static str]),
}
use Unit::*;

pub struct Knob {
    pub key: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub lo: f32,
    pub hi: f32,
    pub step: f32,
    pub unit: Unit,
}

macro_rules! knobs {
    ($($k:ident $key:literal $lo:literal $hi:literal $step:literal $unit:expr, $name:literal $note:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum K { $($k),* }
        pub const ALL: &[K] = &[$(K::$k),*];
        pub const KNOBS: &[Knob] = &[$(Knob { key: $key, name: $name, note: $note, lo: $lo, hi: $hi, step: $step, unit: $unit }),*];
    };
}

pub const SHAPES: &[&str] = &["Original", "Square", "Squircle", "Circle", "Drop", "Leaf", "Arch", "Hexagon", "Octagon", "Flower"];

knobs! {
    BarR "bar.r" 0.0 40.0 1.0 Corner, "Corners" "The bar itself";
    BarR2 "bar.r.2" 0.0 40.0 1.0 Corner, "" "";
    BarR3 "bar.r.3" 0.0 40.0 1.0 Corner, "" "";
    BarR4 "bar.r.4" 0.0 40.0 1.0 Corner, "" "";
    BarH "bar.h" 38.0 76.0 1.0 Px, "Height" "How tall the tiles are";
    BarPad "bar.pad" 0.0 16.0 1.0 Px, "Space around the tiles" "Between the tiles and the edge of the bar";
    BarGap "bar.gap" 0.0 20.0 1.0 Px, "Space between tiles" "";
    BarAway "bar.away" 0.0 40.0 1.0 Px, "Distance from the edge" "How high the bar floats";
    BarFill "bar.fill" 0.0 1.0 0.02 Percent, "Background" "0% shows only the tiles, 100% is solid";
    BarEdge "bar.edge" 0.0 5.0 0.2 Px, "Border" "How thick the line around the bar is";
    BarLine "bar.line" 0.0 2.0 0.05 Percent, "Border strength" "";
    BarShade "bar.shade" 0.0 1.5 0.05 Percent, "Shadow" "";
    BarBend "bar.bend" 0.0 1.0 0.05 Percent, "Curved glass" "How much the rim bends the wallpaper, only for glass themes";

    TileR "tile.r" 0.0 38.0 1.0 Corner, "Corners" "The boxes on the bar";
    TileR2 "tile.r.2" 0.0 38.0 1.0 Corner, "" "";
    TileR3 "tile.r.3" 0.0 38.0 1.0 Corner, "" "";
    TileR4 "tile.r.4" 0.0 38.0 1.0 Corner, "" "";
    TileFill "tile.fill" 0.0 1.0 0.02 Percent, "Background" "0% hides the boxes";
    TileLine "tile.line" 0.0 1.0 0.02 Percent, "Outline" "";
    TileGlow "tile.glow" 0.0 3.0 0.1 Percent, "Light under the mouse" "";
    Inner "tile.size" 0.6 1.6 0.05 Percent, "Widget size" "Clock, weather and the others. Large ones need a taller bar";

    IconShape "icon.shape" 0.0 9.0 1.0 Pick(SHAPES), "Shape" "";
    IconR "icon.r" 0.0 0.5 0.02 Percent, "Corners of square icons" "Only for the shape Square";
    IconFit "icon.fit" 0.4 1.0 0.02 Percent, "Sign on its plate" "How big logos are that have no background of their own";
    IconBack "icon.back" 0.0 4.0 1.0 Pick(&["Auto", "White", "Dark", "Accent", "Glass"]), "Plate" "What lies behind a logo";
    IconSize "icon.size" 14.0 60.0 1.0 Px, "Icon size" "";
    IconWide "icon.wide" 28.0 90.0 1.0 Px, "Width of app tiles" "";
    DotKind "dot.kind" 0.0 4.0 1.0 Pick(&["Pill", "Dots", "Line", "Frame", "Off"]), "Mark of open apps" "Dots shows one for each window";
    DotSize "dot.size" 0.5 2.5 0.1 Times, "Size of the mark" "";
    BadgeSize "badge.size" 0.6 1.8 0.1 Times, "Message badges" "The red number on an app with new messages";

    PopR "pop.r" 0.0 40.0 1.0 Corner, "Corners" "Start, menus and all panels";
    PopR2 "pop.r.2" 0.0 40.0 1.0 Corner, "" "";
    PopR3 "pop.r.3" 0.0 40.0 1.0 Corner, "" "";
    PopR4 "pop.r.4" 0.0 40.0 1.0 Corner, "" "";
    PopIn "pop.in" 0.0 24.0 1.0 Px, "Rows and fields inside" "Corners of what is on a panel";
    PopTip "pop.tip" 0.0 15.0 1.0 Px, "Small labels" "Corners of the names above the tiles";
    PopAway "pop.away" 0.0 40.0 1.0 Px, "Distance from the bar" "";
    PopFill "pop.fill" 0.1 1.0 0.02 Percent, "Background" "How solid panels are";
    PopEdge "pop.edge" 0.0 5.0 0.2 Px, "Border" "";
    PopLine "pop.line" 0.0 2.0 0.05 Percent, "Border strength" "";
    PopShade "pop.shade" 0.0 1.5 0.05 Percent, "Shadow" "";
    PeekR "peek.r" 0.0 40.0 1.0 Corner, "Corners" "The card with live pictures above an app";
    PeekR2 "peek.r.2" 0.0 40.0 1.0 Corner, "" "";
    PeekR3 "peek.r.3" 0.0 40.0 1.0 Corner, "" "";
    PeekR4 "peek.r.4" 0.0 40.0 1.0 Corner, "" "";
    PeekPic "peek.pic" 0.0 30.0 1.0 Px, "Corners of the pictures" "";
    PeekSize "peek.size" 80.0 280.0 2.0 Px, "Picture height" "";

    NoteR "note.r" 0.0 40.0 1.0 Corner, "Corners" "The notification card";
    NoteR2 "note.r.2" 0.0 40.0 1.0 Corner, "" "";
    NoteR3 "note.r.3" 0.0 40.0 1.0 Corner, "" "";
    NoteR4 "note.r.4" 0.0 40.0 1.0 Corner, "" "";
    NoteIn "note.in" 0.0 18.0 1.0 Px, "Buttons and pictures inside" "";
    NoteWide "note.wide" 300.0 560.0 4.0 Px, "Width" "";
    NotePlace "note.place" 0.0 5.0 1.0 Pick(&["Lower right", "Lower middle", "Lower left", "Upper right", "Upper middle", "Upper left"]), "Place" "";
    NoteAway "note.away" 0.0 80.0 2.0 Px, "Distance from the edge" "";
    NoteFill "note.fill" 0.1 1.0 0.02 Percent, "Background" "";
    NoteStay "note.stay" 0.5 4.0 0.1 Times, "How long it stays" "Compared with the time set in Windows";

    TabR "tab.r" 0.0 40.0 1.0 Corner, "Corners" "The whole Alt + Tab list";
    TabR2 "tab.r.2" 0.0 40.0 1.0 Corner, "" "";
    TabR3 "tab.r.3" 0.0 40.0 1.0 Corner, "" "";
    TabR4 "tab.r.4" 0.0 40.0 1.0 Corner, "" "";
    TabCard "tab.card" 0.0 30.0 1.0 Px, "Corners of the cards" "And of the frame around the picked one";
    TabPic "tab.pic" 0.0 30.0 1.0 Px, "Corners of the pictures" "";
    TabSize "tab.size" 0.5 2.0 0.05 Percent, "Picture size" "Gets smaller by itself when many windows are open";
    TabPad "tab.pad" 0.0 40.0 1.0 Px, "Space around the cards" "";
    TabGap "tab.gap" 0.0 30.0 1.0 Px, "Space between cards" "";
    TabFrame "tab.frame" 0.0 6.0 0.5 Px, "Frame of the picked window" "";
    TabFill "tab.fill" 0.1 1.0 0.02 Percent, "Background" "";

    WinR "win.r" 0.0 30.0 1.0 Corner, "Corners" "The cards and groups in this window";
    WinR2 "win.r.2" 0.0 30.0 1.0 Corner, "" "";
    WinR3 "win.r.3" 0.0 30.0 1.0 Corner, "" "";
    WinR4 "win.r.4" 0.0 30.0 1.0 Corner, "" "";
    WinIn "win.in" 0.0 17.0 1.0 Px, "Fields and buttons" "Corners of what you type in and press";
    WinNav "win.nav" 0.0 18.0 1.0 Px, "Marked page on the left" "";
    WinRow "win.row" 48.0 84.0 2.0 Px, "Height of the rows" "";
    WinSide "win.side" 180.0 300.0 2.0 Px, "Width of the page list" "";
    WinFill "win.fill" 0.1 1.0 0.02 Percent, "Background" "Lower shows more of the wallpaper, only for glass themes";

    ShutR "x.r" 0.0 15.0 1.0 Px, "Corners of the X box" "On previews, notifications and Alt + Tab";
    ShutSize "x.size" 0.4 1.0 0.02 Percent, "Size of the X" "";
    ShutLine "x.line" 1.0 5.0 0.2 Px, "Thickness of the X" "";
    CapR "cap.r" 0.0 17.0 1.0 Px, "Window buttons" "Close, maximize and minimize of this window";
    BtnR "btn.r" 0.0 18.0 1.0 Px, "Push buttons" "On all panels";
    FlipR "flip.r" 0.0 12.0 1.0 Px, "Switches" "0 is square, 12 is round";
    SlideR "slide.r" 0.0 1.0 0.05 Percent, "Slider knobs" "0% is square, 100% is round";
    SlideH "slide.h" 0.4 3.0 0.1 Times, "Slider thickness" "";

    Style "corner.style" 0.0 2.0 1.0 Pick(&["Round", "Smooth", "Cut"]), "Corner style" "Smooth is softer, like on a phone. Cut takes the corners straight off";
    TextSize "text.size" 0.85 1.2 0.01 Percent, "Text size" "";
    TextBold "text.bold" -200.0 300.0 50.0 Px, "Text weight" "Thinner or bolder than usual";
    MoveSpeed "move.speed" 0.3 4.0 0.1 Speed, "Speed" "All the way to the right turns animations off";
    MoveSwing "move.swing" 0.0 1.0 0.05 Percent, "Swing" "How much things bounce when they arrive";
}
pub const N: usize = ALL.len();
const _: () = assert!(N == KNOBS.len() && N <= 128);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hue {
    Accent,
    Text,
    Bar,
    Bar2,
    Edge,
    Tile,
    Dot,
    Plate,
    Pop,
    Note,
    Tab,
    Win,
    Shut,
    Badge,
}
// key, name and note, in the order from above
pub const HUES: &[(Hue, &str, &str, &str)] = &[
    (Hue::Accent, "accent", "Accent", "Switches, sliders and whatever is picked"),
    (Hue::Text, "text", "Text", "Where it could not be read it turns black or white"),
    (Hue::Bar, "bar", "Bar", "Upper half, or all of it"),
    (Hue::Bar2, "bar2", "Bar, lower half", "Makes the bar fade from one colour to the other"),
    (Hue::Edge, "edge", "Border", "Around the bar and all panels"),
    (Hue::Tile, "tile", "Tiles", "The boxes on the bar"),
    (Hue::Dot, "dot", "Mark of open apps", ""),
    (Hue::Plate, "plate", "Icon plates", "Behind logos, once icons have a shape"),
    (Hue::Pop, "panel", "Panels", "Start, menus and everything that opens above the bar"),
    (Hue::Note, "note", "Notifications", ""),
    (Hue::Tab, "tab", "Alt + Tab", ""),
    (Hue::Win, "window", "This window", ""),
    (Hue::Shut, "close", "Close buttons", "When the mouse is on them"),
    (Hue::Badge, "badge", "Message badges", "The number on an app with new messages"),
];

#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Custom {
    // what is not in here follows the theme
    pub n: BTreeMap<String, f32>,
    pub c: BTreeMap<String, String>,
    // empty = the one that comes with the app
    pub font: String,
}

// a whole look, to keep or to hand to somebody else
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Kept {
    pub name: String,
    pub theme: String,
    pub icons: String,
    pub custom: Custom,
}

impl Custom {
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.n.is_empty() && self.c.is_empty() && self.font.is_empty()
    }
    pub fn has(&self, k: K) -> bool {
        self.n.contains_key(KNOBS[k as usize].key)
    }
    fn get(&self, k: K) -> Option<f32> {
        let d = &KNOBS[k as usize];
        self.n.get(d.key).filter(|v| v.is_finite()).map(|v| v.clamp(d.lo, d.hi))
    }
    pub fn set(&mut self, k: K, v: f32) {
        self.n.insert(KNOBS[k as usize].key.into(), v);
    }
    pub fn forget(&mut self, k: K) {
        self.n.remove(KNOBS[k as usize].key);
    }
    pub fn hue(&self, h: Hue) -> Option<C> {
        hex(self.c.get(HUES[h as usize].1)?)
    }
    pub fn badge(&self) -> C {
        self.hue(Hue::Badge).unwrap_or(C::hex(0xe5323e))
    }
    pub fn paint(&mut self, h: Hue, c: Option<C>) {
        let k = HUES[h as usize].1;
        match c {
            Some(c) => self.c.insert(k.into(), hex_of(c)),
            None => self.c.remove(k),
        };
    }
    // without the colours
    pub fn only_shape(&self) -> Custom {
        let mut c = self.clone();
        c.c.retain(|k, _| k.starts_with("coat."));
        c
    }
    // all four corners the same
    pub fn even(&self, k: K) -> bool {
        (1..4).all(|i| !self.has(ALL[k as usize + i]))
    }
    // only what this version knows, for settings that were pasted or edited by hand
    pub fn clean(mut self) -> Custom {
        self.n.retain(|k, v| v.is_finite() && (KNOBS.iter().any(|d| d.key == k) || faces::knows(k, *v)));
        for (k, v) in self.n.iter_mut() {
            if k.starts_with("see.") {
                *v = v.clamp(0.0, 100.0).round();
            }
            if let Some(d) = KNOBS.iter().find(|d| d.key == k) {
                *v = v.clamp(d.lo, d.hi);
            }
        }
        self.c.retain(|k, v| (HUES.iter().any(|h| h.1 == k) || k.strip_prefix("coat.").is_some_and(|w| faces::slot(w).is_some())) && hex(v).is_some());
        self.font = self.font.chars().filter(|c| !c.is_control()).take(60).collect();
        self
    }
}

pub fn hex(s: &str) -> Option<C> {
    let s = s.trim().trim_start_matches('#');
    let s = if s.len() == 3 && s.is_ascii() { s.chars().flat_map(|c| [c, c]).collect() } else { s.to_string() };
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(&s, 16).ok().map(C::hex)
}
pub fn hex_of(c: C) -> String {
    let v = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    format!("{:02x}{:02x}{:02x}", v(c.0), v(c.1), v(c.2))
}

// hue, saturation and value, all from 0 to 1
pub fn hsv(h: f32, s: f32, v: f32) -> C {
    let f = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    C(f(5.0), f(3.0), f(1.0), 1.0)
}
pub fn to_hsv(c: C) -> (f32, f32, f32) {
    let (hi, lo) = (c.0.max(c.1).max(c.2), c.0.min(c.1).min(c.2));
    let d = hi - lo;
    let h = if d < 0.0005 {
        0.0
    } else if hi == c.0 {
        ((c.1 - c.2) / d).rem_euclid(6.0)
    } else if hi == c.1 {
        (c.2 - c.0) / d + 2.0
    } else {
        (c.0 - c.1) / d + 4.0
    };
    (h / 6.0, if hi > 0.0 { d / hi } else { 0.0 }, hi)
}

// how bright a colour looks, 0 to 1
pub fn glow_of(c: C) -> f32 {
    let f = |v: f32| if v <= 0.04 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
}
pub fn contrast(a: C, b: C) -> f32 {
    let (a, b) = (glow_of(a), glow_of(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
// black or white, whatever can be read on it
pub fn ink_on(c: C) -> C {
    if glow_of(c) > 0.32 { C::hex(0x141415) } else { C::hex(0xffffff) }
}

// parts of the app that have a look of their own
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Area {
    Bar,
    Pop,
    Note,
    Tab,
    Win,
}

// what a theme says about this knob
fn base(k: K, t: &Theme) -> f32 {
    let (r, tr) = (t.r, t.tr);
    let plain = if t.bevel { 0.0 } else { tr };
    match k {
        K::BarR => r,
        K::BarH | K::IconWide => 48.0,
        K::BarPad => 5.0,
        K::BarGap => 4.0,
        K::BarAway => 8.0,
        K::BarFill => (t.bar.0 .3 + t.bar.1 .3) / 2.0,
        K::BarEdge | K::PopEdge => t.edge_w,
        K::BarLine | K::PopLine | K::TileGlow | K::Inner | K::DotSize | K::BadgeSize | K::TabSize | K::NoteStay | K::SlideH | K::TextSize | K::MoveSpeed => 1.0,
        K::BarShade | K::PopShade => t.shadow,
        K::BarBend => t.bend,
        K::TileR => tr,
        K::TileFill => (t.tile.0 .3 + t.tile.1 .3) / 2.0,
        K::TileLine => t.tile_edge.3,
        K::IconR => 0.22,
        K::IconFit => 0.66,
        K::IconSize => 32.0,
        K::PopR => r,
        K::PopIn => tr,
        K::PopTip => (r * 0.94).min(15.0),
        K::PopAway => 9.0,
        K::PopFill | K::NoteFill | K::TabFill => t.pop.3,
        K::PeekR => (r * 0.7).min(12.0),
        K::PeekPic | K::TabPic | K::NoteIn => (tr * 0.46).min(6.0),
        K::PeekSize => 138.0,
        K::NoteR => (r * 0.55).min(10.0),
        K::NoteWide => 372.0,
        K::NoteAway => 14.0,
        K::TabR => (r * 0.8).min(14.0),
        K::TabCard => (plain * 0.7).min(9.0),
        K::TabPad => 12.0,
        K::TabFrame => 2.0,
        K::WinR => r.min(14.0),
        K::WinIn => tr * 0.7,
        K::WinNav => tr * 0.85,
        K::WinRow => 60.0,
        K::WinSide => 206.0,
        K::WinFill => t.pop.3 + 0.04,
        K::ShutR => 4.5f32.min(tr),
        K::ShutSize => 0.68,
        K::ShutLine => 2.8,
        K::CapR => if tr < 1.0 { 0.0 } else { 4.0 },
        K::BtnR => if tr < 5.0 { tr } else { tr * 0.8 },
        K::FlipR => if tr < 1.0 { 0.0 } else if tr < 5.0 { tr } else { 12.0 },
        K::SlideR => if tr < 5.0 { tr / 7.5 } else { 1.0 },
        _ => 0.0,
    }
}

// the theme with everything the user changed
pub fn dress(from: &Theme, c: &Custom) -> Theme {
    let mut t = *from;
    // bevelled boxes can't be round, so it loses the bevel when somebody wants that
    if t.bevel && ALL.iter().any(|k| KNOBS[*k as usize].unit == Corner && c.get(*k).is_some_and(|v| v > 0.0)) {
        t.bevel = false;
        t.edge = (C::hex(0xf4f4f4), C::hex(0x5a5a5a));
        t.tile_edge = C::k(0.2);
    }
    for k in ALL {
        let i = *k as usize;
        let first = i - (0..4).find(|d| i >= *d && KNOBS[i - d].unit == Corner && !KNOBS[i - d].name.is_empty()).unwrap_or(0);
        t.k[i] = c.get(*k).unwrap_or(if KNOBS[i].unit == Corner && first != i { t.k[first] } else { base(*k, &t) });
    }

    let v = |k: K| c.get(k);
    if let Some(h) = c.hue(Hue::Accent) {
        t.accent = h;
        t.on_accent = ink_on(h);
    }
    let see = |old: C, new: Option<C>| new.map(|n| C(n.0, n.1, n.2, old.3)).unwrap_or(old);
    let (up, low) = (c.hue(Hue::Bar), c.hue(Hue::Bar2));
    t.bar = (see(t.bar.0, up), see(t.bar.1, low.or(up)));
    t.edge = (see(t.edge.0, c.hue(Hue::Edge)), see(t.edge.1, c.hue(Hue::Edge)));
    t.tile = (see(t.tile.0, c.hue(Hue::Tile)), see(t.tile.1, c.hue(Hue::Tile)));
    // both ends change together, the difference between them stays as long as there is room
    let solid = |p: &mut (C, C), v: Option<f32>| {
        if let Some(v) = v {
            let d = (p.0 .3 - p.1 .3) / 2.0 * (4.0 * v * (1.0 - v)).min(1.0);
            (p.0 .3, p.1 .3) = ((v + d).clamp(0.0, 1.0), (v - d).clamp(0.0, 1.0));
        }
    };
    solid(&mut t.bar, v(K::BarFill));
    solid(&mut t.tile, v(K::TileFill));
    if let Some(a) = v(K::TileLine) {
        t.tile_edge = if t.tile_edge.3 > 0.0 { t.tile_edge } else { t.text }.a(1.0);
        t.tile_edge.3 = a;
    }
    t.hover.3 = (t.hover.3 * t.v(K::TileGlow)).min(1.0);
    t.dot = c.hue(Hue::Dot);
    t.plate = c.hue(Hue::Plate);
    t.shut = c.hue(Hue::Shut).unwrap_or(t.shut);
    let pop = c.hue(Hue::Pop);
    let back = |t: &Theme, own: Option<C>, k: K| {
        let p = own.or(pop).unwrap_or(t.pop);
        C(p.0, p.1, p.2, t.v(k))
    };
    t.backs = [back(&t, c.hue(Hue::Note), K::NoteFill), back(&t, c.hue(Hue::Tab), K::TabFill), back(&t, c.hue(Hue::Win), K::WinFill)];
    t.pop = back(&t, None, K::PopFill);
    if let Some(h) = c.hue(Hue::Text) {
        t.ink(h);
    }
    t.own = ALL.iter().filter(|k| c.has(**k)).fold(0, |b, k| b | 1 << *k as u32);
    t.own_text = c.hue(Hue::Text).is_some();
    t.tinted = HUES.iter().any(|h| c.c.contains_key(h.1));
    faces::pick(&mut t, c);
    // icons and tiles sit on the bar, so they go with its colour
    if t.tinted {
        t.light = t.on(Area::Bar).light;
    }
    t
}

impl Theme {
    pub fn v(&self, k: K) -> f32 {
        self.k[k as usize]
    }
    pub fn rad(&self, k: K) -> Rad {
        let i = k as usize;
        Rad([self.k[i], self.k[i + 1], self.k[i + 2], self.k[i + 3]])
    }
    // changed by the user
    pub fn is_own(&self, k: K) -> bool {
        self.own >> k as u32 & 1 == 1
    }
    pub fn pick(&self, k: K) -> usize {
        self.v(k).round().max(0.0) as usize
    }

    // the text in this colour, and everything that is made from it
    pub fn ink(&mut self, c: C) {
        self.text = c;
        self.light = glow_of(c) < 0.18;
        let f = if self.light { 0.66 } else { 0.64 };
        (self.dim, self.faint, self.track, self.hover) = (c.a(f), c.a(0.4), c.a(0.16), C(c.0, c.1, c.2, 0.085 * self.v(K::TileGlow)));
    }

    // the look of one part. Drawing code only knows r, tr and the colours
    pub fn on(&self, p: Area) -> Theme {
        let mut t = *self;
        let mut back = |i: usize| t.pop = self.backs[i];
        match p {
            Area::Note => back(0),
            Area::Tab => back(1),
            Area::Win => back(2),
            _ => {}
        }
        t.r = self.rad(match p {
            Area::Bar => K::BarR,
            Area::Pop => K::PopR,
            Area::Note => K::NoteR,
            Area::Tab => K::TabR,
            Area::Win => K::WinR,
        })
        .most();
        t.tr = match p {
            Area::Bar => self.rad(K::TileR).most(),
            Area::Pop => self.v(K::PopIn),
            _ => self.tr,
        };
        let (edge, line, shade) = if p == Area::Bar { (K::BarEdge, K::BarLine, K::BarShade) } else { (K::PopEdge, K::PopLine, K::PopShade) };
        (t.edge_w, t.shadow, t.bend) = (self.v(edge), self.v(shade), self.v(K::BarBend));
        let line = self.v(line);
        for c in [&mut t.edge.0, &mut t.edge.1] {
            c.3 = (c.3 * line).min(1.0);
        }
        // colours that were picked by hand can hide the text
        if self.tinted || self.own_text {
            let b = if p == Area::Bar { self.bar.0.mix(self.bar.1, 0.5) } else { t.pop };
            // something of the wallpaper shines through
            let b = b.mix(if self.light { C::w(1.0) } else { C::k(1.0) }, (1.0 - b.3) * 0.5);
            if contrast(b, t.text) < if self.own_text { 1.7 } else { 3.0 } {
                t.ink(ink_on(b));
            }
        }
        t
    }
}

// all corners from one number. Small things get less of it than big ones
pub fn corners(r: f32) -> Vec<(K, f32)> {
    use K::*;
    [(BarR, 1.2), (TileR, 0.95), (PopR, 1.1), (PopIn, 0.7), (PopTip, 0.6), (PeekR, 0.7), (PeekPic, 0.35), (NoteR, 0.7), (NoteIn, 0.4), (TabR, 0.9), (TabCard, 0.6), (TabPic, 0.35), (WinR, 0.8), (WinIn, 0.55), (WinNav, 0.7), (ShutR, 0.3), (CapR, 0.2), (BtnR, 0.7), (FlipR, 0.7), (SlideR, 0.08)]
        .into_iter()
        .map(|(k, f)| {
            let d = &KNOBS[k as usize];
            (k, ((r * f / d.step).round() * d.step).clamp(d.lo, d.hi))
        })
        .collect()
}

// ready-made looks that work with every theme: only what they change
pub fn styles() -> Vec<(&'static str, &'static str, Custom)> {
    use K::*;
    let all = corners;
    let make = |v: Vec<(K, f32)>, more: &[(K, f32)]| {
        let mut c = Custom::default();
        for (k, v) in v.iter().chain(more) {
            let d = &KNOBS[*k as usize];
            c.set(*k, v.clamp(d.lo, d.hi));
        }
        c
    };
    // one round corner, the next one sharp
    let leaf = |k: K, r: f32| -> Vec<(K, f32)> { (0..4).map(|i| (ALL[k as usize + i], if i % 2 == 0 { r } else { 3.0 })).collect() };
    let petals: Vec<(K, f32)> = [(BarR, 26.0), (TileR, 20.0), (PopR, 28.0), (PeekR, 18.0), (NoteR, 20.0), (TabR, 26.0), (WinR, 20.0)].into_iter().flat_map(|(k, r)| leaf(k, r)).collect();
    vec![
        ("As the theme", "Nothing changed", Custom::default()),
        ("Square", "No round corners at all", make(all(0.0), &[(IconShape, 1.0), (IconR, 0.0)])),
        ("Tight", "Just a hint of round", make(all(4.0), &[(IconShape, 1.0), (IconR, 0.12)])),
        ("Pill", "As round as it gets", make(all(12.0), &[(BarR, 32.0), (TileR, 24.0), (PopR, 26.0), (PopIn, 16.0), (PopTip, 15.0), (PeekR, 18.0), (NoteR, 20.0), (TabR, 24.0), (TabCard, 16.0), (WinR, 22.0), (WinNav, 18.0), (WinIn, 17.0), (BtnR, 16.0), (SlideR, 1.0), (IconShape, 3.0)])),
        ("Leaf", "One corner round, the next one sharp", make(petals, &[(IconShape, 5.0)])),
        ("Cut", "Corners taken off, like armour", make(all(8.0), &[(Style, 2.0), (BarR, 14.0), (TileR, 10.0), (PopR, 16.0), (NoteR, 12.0), (TabR, 16.0), (WinR, 12.0), (IconShape, 8.0)])),
        ("Islands", "No bar, only the tiles float", make(vec![], &[(BarFill, 0.0), (BarEdge, 0.0), (BarShade, 0.0), (BarBend, 0.0), (BarGap, 8.0), (TileFill, 0.86), (TileR, 16.0), (TileLine, 0.12)])),
        ("Outline", "Thin lines, almost no filling", make(vec![], &[(BarFill, 0.12), (BarEdge, 1.4), (BarLine, 1.6), (BarShade, 0.0), (TileFill, 0.0), (TileLine, 0.3)])),
        ("Compact", "Small and close together", make(vec![], &[(BarH, 40.0), (BarPad, 3.0), (BarGap, 2.0), (BarAway, 4.0), (IconSize, 26.0), (IconWide, 38.0), (WinRow, 50.0), (TabPad, 6.0), (PeekSize, 110.0)])),
        ("Airy", "Large, with lots of room", make(vec![], &[(BarH, 58.0), (BarPad, 9.0), (BarGap, 9.0), (BarAway, 16.0), (IconSize, 38.0), (IconWide, 58.0), (TabPad, 24.0), (TabGap, 12.0), (PopAway, 16.0)])),
    ]
}

// something new, but everything fits together
pub fn surprise(seed: u64) -> Custom {
    use K::*;
    let mut s = seed | 1;
    let mut roll = |n: f32| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f32 / (1u64 << 53) as f32 * n
    };
    let mut c = Custom::default();
    let r = [0.0, 4.0, 9.0, 16.0, 24.0][roll(5.0) as usize];
    corners(r).into_iter().for_each(|(k, v)| c.set(k, v));
    if r > 3.0 && roll(1.0) < 0.3 {
        for k in [BarR, TileR, PopR, NoteR, TabR, WinR] {
            for i in [1, 3] {
                c.set(ALL[k as usize + i], 2.0);
            }
        }
    }
    c.set(Style, [0.0, 0.0, 1.0, 2.0][roll(4.0) as usize]);
    c.set(IconShape, roll(SHAPES.len() as f32).floor());
    c.set(BarGap, roll(9.0).round());
    c.set(BarPad, 2.0 + roll(8.0).round());
    c.set(BarAway, 4.0 + roll(14.0).round());
    c.set(DotKind, roll(4.0).floor());
    let h = roll(1.0);
    let dark = roll(1.0) < 0.7;
    let (up, low, tile, pop) = if dark { (hsv(h, 0.55, 0.30), hsv((h + 0.06) % 1.0, 0.7, 0.10), hsv(h, 0.45, 0.40), hsv(h, 0.6, 0.12)) } else { (hsv(h, 0.08, 0.98), hsv((h + 0.05) % 1.0, 0.18, 0.92), hsv(h, 0.05, 1.0), hsv(h, 0.07, 0.96)) };
    let other = (h + [0.0, 0.5, 0.33, 0.08][roll(4.0) as usize]) % 1.0;
    for (k, v) in [(Hue::Bar, up), (Hue::Bar2, low), (Hue::Tile, tile), (Hue::Pop, pop), (Hue::Accent, if dark { hsv(other, 0.5, 1.0) } else { hsv(other, 0.8, 0.55) }), (Hue::Edge, hsv(h, 0.35, if dark { 0.95 } else { 0.7 }))] {
        c.paint(k, Some(v));
    }
    c.set(BarFill, 0.62 + (roll(0.38) * 50.0).round() / 50.0);
    c.set(PopFill, 0.9);
    c.set(NoteFill, 0.9);
    c.set(TabFill, 0.9);
    c
}

impl Kept {
    pub fn code(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
    // from text that was copied somewhere
    pub fn read(s: &str) -> Option<Kept> {
        let s = s.trim();
        if !s.starts_with('{') || s.len() > 20_000 {
            return None;
        }
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        v.get("custom")?.as_object()?;
        let mut l: Kept = serde_json::from_value(v).ok()?;
        l.theme = find(&l.theme).id.into();
        if !["theme", "mono", "tint", "color"].contains(&l.icons.as_str()) {
            l.icons = "theme".into();
        }
        l.name = l.name.chars().filter(|c| !c.is_control()).take(40).collect();
        l.custom = l.custom.clean();
        Some(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_in_order() {
        for (i, k) in ALL.iter().enumerate() {
            assert_eq!(*k as usize, i);
            let d = &KNOBS[i];
            assert!(d.lo < d.hi && d.step > 0.0 && KNOBS.iter().filter(|o| o.key == d.key).count() == 1, "{}", d.key);
            if let Pick(n) = d.unit {
                assert_eq!(d.hi as usize + 1, n.len(), "{}", d.key);
            }
        }
        for (i, h) in HUES.iter().enumerate() {
            assert_eq!(h.0 as usize, i);
        }
        // corners always come in fours
        for (i, d) in KNOBS.iter().enumerate().filter(|(_, d)| d.unit == Corner && !d.name.is_empty()) {
            for n in 2..5 {
                assert_eq!(KNOBS[i + n - 1].key, format!("{}.{n}", d.key));
            }
        }
    }

    #[test]
    fn nothing_changed_is_the_theme() {
        for t in THEMES {
            let d = dress(t, &Custom::default());
            let b = d.on(Area::Bar);
            assert_eq!((b.r, b.tr, b.bar, b.edge, b.edge_w, b.shadow, b.tile, b.tile_edge, b.text), (t.r, t.tr, t.bar, t.edge, t.edge_w, t.shadow, t.tile, t.tile_edge, t.text));
            for p in [Area::Pop, Area::Note, Area::Tab] {
                assert_eq!((d.on(p).pop, d.on(p).edge, d.on(p).hover, d.on(p).light), (t.pop, t.edge, t.hover, t.light));
            }
            // every value the theme gives has to be one that can be picked
            for (d, v) in KNOBS.iter().zip(d.k) {
                assert!(v >= d.lo && v <= d.hi + 0.05, "{} {} {v}", t.id, d.key);
            }
        }
    }

    #[test]
    fn text_can_be_read_on_any_colour() {
        for t in THEMES {
            for n in 0..40 {
                let mut c = Custom::default();
                let v = hsv(n as f32 / 40.0, [0.0, 0.5, 1.0][n % 3], [0.05, 0.35, 0.7, 1.0][n % 4]);
                for h in [Hue::Bar, Hue::Pop] {
                    c.paint(h, Some(v));
                }
                for k in [K::BarFill, K::PopFill, K::NoteFill, K::TabFill, K::WinFill] {
                    c.set(k, 1.0);
                }
                let d = dress(t, &c);
                for p in [Area::Bar, Area::Pop, Area::Note, Area::Tab, Area::Win] {
                    let q = d.on(p);
                    assert!(contrast(v, q.text) >= 2.9, "{} {p:?} {v:?} {:?}", t.id, q.text);
                }
            }
        }
    }

    #[test]
    fn looks_can_be_shared() {
        for n in 1..200 {
            let l = Kept { name: "A".into(), theme: "moss".into(), icons: "tint".into(), custom: surprise(n * 7919) };
            assert_eq!(l.custom, l.custom.clone().clean());
            assert_eq!(Kept::read(&l.code()), Some(l));
        }
        for (_, _, c) in styles() {
            assert_eq!(c, c.clone().clean());
        }
        let l = Kept::read(r#"{"theme":"no","custom":{"n":{"bar.r":900,"what":1},"c":{"bar":"red","tile":"FFAA00"}}}"#).unwrap();
        assert_eq!((l.theme.as_str(), l.custom.n.len(), l.custom.n["bar.r"], l.custom.c.len()), ("liquid", 1, 40.0, 1));
        assert!(Kept::read("hello").is_none() && Kept::read("{}").is_none() && Kept::read(r#"{"custom":5}"#).is_none());
    }

    #[test]
    fn colours_there_and_back() {
        for n in 0..500u32 {
            let c = C::hex(n.wrapping_mul(2654435761) >> 8);
            let (h, s, v) = to_hsv(c);
            assert_eq!(hex_of(hsv(h, s, v)), hex_of(c));
            assert_eq!(hex(&hex_of(c)), Some(c));
        }
        assert_eq!(hex("#fa0").map(hex_of), Some("ffaa00".into()));
        assert!(hex("ffaa0").is_none() && hex("ääß").is_none());
    }
}

use crate::{custom::*, geom::*};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icons {
    Mono { lo: C, hi: C, mean: f32 },
    // true = on a light bar
    Color(bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub light: bool,
    pub glass: bool,
    pub blur: f32,
    pub sat: f32,
    pub bend: f32,
    pub bar: (C, C),
    pub edge: (C, C),
    pub edge_w: f32,
    pub tile: (C, C),
    pub tile_edge: C,
    pub hover: C,
    pub text: C,
    pub dim: C,
    pub faint: C,
    pub track: C,
    pub accent: C,
    pub on_accent: C,
    pub pop: C,
    pub r: f32,
    pub tr: f32,
    pub shadow: f32,
    pub icons: Icons,
    pub bevel: bool,
    pub lines: bool,
    // from here on it is filled in by custom.rs: all sizes and corners,
    // the backgrounds of notifications, Alt + Tab and the settings
    pub k: [f32; N],
    pub backs: [C; 3],
    pub dot: Option<C>,
    pub plate: Option<C>,
    pub shut: C,
    pub own: u128,
    pub own_text: bool,
    pub tinted: bool,
    // which face and which colours every widget wears, see faces.rs. tints: a colour of the user's own
    pub faces: [u8; crate::faces::SLOTS],
    pub coats: [u8; crate::faces::SLOTS],
    pub tints: [u32; crate::faces::SLOTS],
    // how much of the wallpaper goes through the background of each one, in percent.
    // solid: what is left of it, for the tile this theme is worn by
    pub sees: [u8; crate::faces::SLOTS],
    pub solid: f32,
}

const LIQUID: Theme = Theme {
    id: "liquid",
    name: "Liquid Glass",
    note: "Dark glass over your wallpaper",
    light: false,
    glass: true,
    blur: 5.0,
    sat: 1.25,
    // the wallpaper goes straight on behind the bar. Bent, it looks like it is in the wrong place
    bend: 0.0,
    bar: (C::hexa(0x2c2c2e, 0.52), C::hexa(0x0b0b0c, 0.66)),
    edge: (C::w(0.36), C::w(0.58)),
    edge_w: 1.2,
    tile: (C::hexa(0x3a3a3c, 0.34), C::hexa(0x060607, 0.42)),
    tile_edge: C::w(0.035),
    hover: C::w(0.09),
    text: C::hex(0xf4f4f5),
    dim: C::w(0.62),
    faint: C::w(0.36),
    track: C::w(0.17),
    accent: C::hex(0xf0f0f1),
    on_accent: C::hex(0x161617),
    pop: C::hexa(0x141415, 0.74),
    r: 17.0,
    tr: 13.0,
    shadow: 0.55,
    icons: Icons::Mono { lo: C::hex(0x2b2b2d), hi: C::hex(0xfafafa), mean: 0.62 },
    bevel: false,
    lines: false,
    k: [0.0; N],
    backs: [C::k(0.0); 3],
    dot: None,
    plate: None,
    shut: C::hex(0xe5484d),
    own: 0,
    own_text: false,
    tinted: false,
    faces: [0; crate::faces::SLOTS],
    coats: [0; crate::faces::SLOTS],
    tints: [0; crate::faces::SLOTS],
    sees: [0; crate::faces::SLOTS],
    solid: 1.0,
};

pub const THEMES: &[Theme] = &[
    LIQUID,
    Theme {
        id: "clear",
        name: "Clear Water",
        note: "Almost no tint, the most see-through",
        blur: 2.2,
        sat: 1.4,
        bar: (C::w(0.10), C::hexa(0x0a0a0b, 0.26)),
        edge: (C::w(0.62), C::w(0.80)),
        tile: (C::w(0.07), C::k(0.14)),
        tile_edge: C::w(0.07),
        dim: C::w(0.76),
        faint: C::w(0.5),
        track: C::w(0.26),
        pop: C::hexa(0x161617, 0.62),
        r: 22.0,
        tr: 17.0,
        shadow: 0.4,
        icons: Icons::Mono { lo: C::hex(0x4a4a4c), hi: C::hex(0xffffff), mean: 0.74 },
        ..LIQUID
    },
    Theme {
        id: "frost",
        name: "Frost",
        note: "Milky light glass with dark ink",
        light: true,
        blur: 14.0,
        sat: 1.5,
        bar: (C::hexa(0xffffff, 0.74), C::hexa(0xe9ebee, 0.70)),
        edge: (C::w(0.95), C::w(0.7)),
        tile: (C::w(0.62), C::w(0.30)),
        tile_edge: C::k(0.045),
        hover: C::k(0.06),
        text: C::hex(0x17181a),
        dim: C::hexa(0x17181a, 0.64),
        faint: C::hexa(0x17181a, 0.4),
        track: C::k(0.13),
        accent: C::hex(0x1d1e20),
        on_accent: C::hex(0xffffff),
        pop: C::hexa(0xf4f5f7, 0.86),
        shadow: 0.34,
        icons: Icons::Mono { lo: C::hex(0x18191b), hi: C::hex(0xf2f3f5), mean: 0.36 },
        ..LIQUID
    },
    Theme {
        id: "vivid",
        name: "True Colour",
        note: "Dark glass, icons keep their own colours",
        icons: Icons::Color(false),
        accent: C::hex(0x4da3ff),
        on_accent: C::hex(0x04121f),
        ..LIQUID
    },
    Theme {
        id: "obsidian",
        name: "Obsidian",
        note: "Pure black, made for OLED",
        glass: false,
        bar: (C::hex(0x000000), C::hex(0x000000)),
        edge: (C::hex(0x2a2a2a), C::hex(0x1c1c1c)),
        edge_w: 1.0,
        tile: (C::hex(0x0d0d0d), C::hex(0x0d0d0d)),
        tile_edge: C::w(0.0),
        track: C::hex(0x2b2b2b),
        pop: C::hex(0x060606),
        r: 15.0,
        tr: 11.0,
        shadow: 0.7,
        icons: Icons::Mono { lo: C::hex(0x242424), hi: C::hex(0xffffff), mean: 0.6 },
        ..LIQUID
    },
    Theme {
        id: "graphite",
        name: "Graphite",
        note: "Flat and solid, no effects",
        glass: false,
        bar: (C::hex(0x26272a), C::hex(0x26272a)),
        edge: (C::hex(0x37393d), C::hex(0x37393d)),
        edge_w: 1.0,
        tile: (C::hex(0x303236), C::hex(0x303236)),
        tile_edge: C::w(0.0),
        track: C::hex(0x46494f),
        accent: C::hex(0xd6d9de),
        pop: C::hex(0x222326),
        r: 12.0,
        tr: 8.0,
        shadow: 0.4,
        icons: Icons::Mono { lo: C::hex(0x3c3f45), hi: C::hex(0xeceef1), mean: 0.62 },
        ..LIQUID
    },
    Theme {
        id: "paper",
        name: "Newsprint",
        note: "Warm paper and dark ink",
        light: true,
        glass: false,
        bar: (C::hex(0xf3eee3), C::hex(0xece6d8)),
        edge: (C::hex(0xcfc6b2), C::hex(0xb9ae96)),
        edge_w: 1.0,
        tile: (C::hex(0xfaf6ed), C::hex(0xf6f1e6)),
        tile_edge: C::hexa(0x6b5f45, 0.16),
        hover: C::hexa(0x4d3f22, 0.08),
        text: C::hex(0x241f17),
        dim: C::hexa(0x241f17, 0.68),
        faint: C::hexa(0x241f17, 0.44),
        track: C::hexa(0x241f17, 0.15),
        accent: C::hex(0x9c2f1c),
        on_accent: C::hex(0xfdf8ee),
        pop: C::hex(0xf5f0e5),
        r: 6.0,
        tr: 4.0,
        shadow: 0.3,
        icons: Icons::Mono { lo: C::hex(0x231d14), hi: C::hex(0xf7f1e4), mean: 0.34 },
        ..LIQUID
    },
    Theme {
        id: "titanium",
        name: "Titanium",
        note: "Cool brushed metal",
        light: true,
        glass: false,
        bar: (C::hex(0xd9dcdf), C::hex(0xa9aeb4)),
        edge: (C::hex(0xf7f8f9), C::hex(0x858b92)),
        tile: (C::hex(0xc9cdd2), C::hex(0xb7bcc2)),
        tile_edge: C::hexa(0x5c636b, 0.28),
        hover: C::w(0.28),
        text: C::hex(0x15181b),
        dim: C::hexa(0x15181b, 0.72),
        faint: C::hexa(0x15181b, 0.46),
        track: C::hexa(0x15181b, 0.2),
        accent: C::hex(0x1c2126),
        on_accent: C::hex(0xeef0f2),
        pop: C::hex(0xcfd3d7),
        r: 14.0,
        tr: 10.0,
        shadow: 0.5,
        icons: Icons::Mono { lo: C::hex(0x14171a), hi: C::hex(0xeff1f3), mean: 0.36 },
        ..LIQUID
    },
    Theme {
        id: "cobalt",
        name: "Deep Cobalt",
        note: "Blue glass, like the bottom of a pool",
        blur: 9.0,
        sat: 1.1,
        bar: (C::hexa(0x1d4e9e, 0.60), C::hexa(0x061a3f, 0.78)),
        edge: (C::hexa(0x9cc7ff, 0.5), C::hexa(0xb8d8ff, 0.7)),
        tile: (C::hexa(0x4e8ae0, 0.20), C::hexa(0x03102b, 0.42)),
        tile_edge: C::hexa(0xa9cdff, 0.06),
        hover: C::hexa(0x9cc7ff, 0.13),
        text: C::hex(0xeaf3ff),
        dim: C::hexa(0xcfe3ff, 0.7),
        faint: C::hexa(0xcfe3ff, 0.42),
        track: C::hexa(0xa9cdff, 0.22),
        accent: C::hex(0xa8d0ff),
        on_accent: C::hex(0x05183a),
        pop: C::hexa(0x0a2350, 0.84),
        icons: Icons::Mono { lo: C::hex(0x0b2a5e), hi: C::hex(0xeef6ff), mean: 0.62 },
        ..LIQUID
    },
    Theme {
        id: "moss",
        name: "Moss",
        note: "Forest green with cream details",
        blur: 10.0,
        sat: 0.9,
        bar: (C::hexa(0x33492f, 0.74), C::hexa(0x111c10, 0.84)),
        edge: (C::hexa(0xdce3bd, 0.34), C::hexa(0xdce3bd, 0.46)),
        tile: (C::hexa(0x7d9a68, 0.18), C::hexa(0x080f07, 0.36)),
        tile_edge: C::hexa(0xdce3bd, 0.05),
        hover: C::hexa(0xdce3bd, 0.10),
        text: C::hex(0xf1efd9),
        dim: C::hexa(0xe6e6c8, 0.68),
        faint: C::hexa(0xe6e6c8, 0.42),
        track: C::hexa(0xdce3bd, 0.2),
        accent: C::hex(0xd9e08f),
        on_accent: C::hex(0x18240f),
        pop: C::hexa(0x1a2818, 0.88),
        icons: Icons::Mono { lo: C::hex(0x22331d), hi: C::hex(0xf4f1da), mean: 0.62 },
        ..LIQUID
    },
    Theme {
        id: "ember",
        name: "Ember",
        note: "Dark cherry with a coal glow",
        blur: 10.0,
        sat: 1.0,
        bar: (C::hexa(0x4a1a15, 0.76), C::hexa(0x150504, 0.86)),
        edge: (C::hexa(0xffa27a, 0.42), C::hexa(0xff8a5c, 0.66)),
        tile: (C::hexa(0xb9472e, 0.17), C::hexa(0x0c0302, 0.42)),
        tile_edge: C::hexa(0xffb694, 0.05),
        hover: C::hexa(0xffa27a, 0.11),
        text: C::hex(0xffeee6),
        dim: C::hexa(0xffd9c8, 0.68),
        faint: C::hexa(0xffd9c8, 0.42),
        track: C::hexa(0xffb694, 0.2),
        accent: C::hex(0xff8c5a),
        on_accent: C::hex(0x230704),
        pop: C::hexa(0x220b08, 0.88),
        icons: Icons::Mono { lo: C::hex(0x4d1710), hi: C::hex(0xffe9dc), mean: 0.6 },
        ..LIQUID
    },
    Theme {
        id: "phosphor",
        name: "Phosphor",
        note: "An old amber terminal",
        glass: false,
        bar: (C::hex(0x120b02), C::hex(0x0c0701)),
        edge: (C::hex(0x6b4507), C::hex(0x6b4507)),
        edge_w: 1.0,
        tile: (C::hexa(0xffb000, 0.05), C::hexa(0xffb000, 0.05)),
        tile_edge: C::hexa(0xffb000, 0.12),
        hover: C::hexa(0xffb000, 0.12),
        text: C::hex(0xffb733),
        dim: C::hexa(0xffb000, 0.68),
        faint: C::hexa(0xffb000, 0.42),
        track: C::hexa(0xffb000, 0.2),
        accent: C::hex(0xffb733),
        on_accent: C::hex(0x140b00),
        pop: C::hex(0x100a02),
        r: 3.0,
        tr: 2.0,
        shadow: 0.4,
        icons: Icons::Mono { lo: C::hex(0x2e1c00), hi: C::hex(0xffc65c), mean: 0.6 },
        lines: true,
        ..LIQUID
    },
    Theme {
        id: "classic",
        name: "Classic 95",
        note: "Grey, square and bevelled",
        light: true,
        glass: false,
        bar: (C::hex(0xc0c0c0), C::hex(0xc0c0c0)),
        edge: (C::hex(0xffffff), C::hex(0x000000)),
        edge_w: 1.0,
        tile: (C::hex(0xc0c0c0), C::hex(0xc0c0c0)),
        tile_edge: C::w(0.0),
        hover: C::w(0.22),
        text: C::hex(0x000000),
        dim: C::hex(0x303030),
        faint: C::hex(0x6a6a6a),
        track: C::hex(0x8a8a8a),
        accent: C::hex(0x000080),
        on_accent: C::hex(0xffffff),
        pop: C::hex(0xc0c0c0),
        r: 0.0,
        tr: 0.0,
        shadow: 0.0,
        icons: Icons::Color(false),
        bevel: true,
        ..LIQUID
    },
];

pub fn find(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

impl Theme {
    // colours and sizes slide between themes, the rest switches halfway
    pub fn mix(&self, o: &Theme, t: f32) -> Theme {
        if t <= 0.0 {
            return *self;
        }
        if t >= 1.0 {
            return *o;
        }
        let base = if t < 0.5 { self } else { o };
        let p = |a: (C, C), b: (C, C)| (a.0.mix(b.0, t), a.1.mix(b.1, t));
        let mut k = o.k;
        for (i, v) in k.iter_mut().enumerate() {
            if !matches!(KNOBS[i].unit, Unit::Pick(_)) {
                *v = lerp(self.k[i], *v, t);
            }
        }
        Theme {
            blur: o.blur,
            sat: o.sat,
            bend: lerp(self.bend, o.bend, t),
            bar: p(self.bar, o.bar),
            edge: p(self.edge, o.edge),
            edge_w: lerp(self.edge_w, o.edge_w, t),
            tile: p(self.tile, o.tile),
            tile_edge: self.tile_edge.mix(o.tile_edge, t),
            hover: self.hover.mix(o.hover, t),
            text: self.text.mix(o.text, t),
            dim: self.dim.mix(o.dim, t),
            faint: self.faint.mix(o.faint, t),
            track: self.track.mix(o.track, t),
            accent: self.accent.mix(o.accent, t),
            on_accent: self.on_accent.mix(o.on_accent, t),
            pop: self.pop.mix(o.pop, t),
            r: lerp(self.r, o.r, t),
            tr: lerp(self.tr, o.tr, t),
            shadow: lerp(self.shadow, o.shadow, t),
            glass: self.glass || o.glass,
            k,
            backs: [0, 1, 2].map(|i| self.backs[i].mix(o.backs[i], t)),
            shut: self.shut.mix(o.shut, t),
            faces: o.faces,
            coats: o.coats,
            tints: o.tints,
            sees: o.sees,
            ..*base
        }
    }

    // the icon look, after the user's own choice
    pub fn look(&self, choice: &str) -> Icons {
        let ink = if self.light { (C::hex(0x18191b), C::hex(0xf4f4f5), 0.36) } else { (C::hex(0x2b2b2d), C::hex(0xfafafa), 0.62) };
        match choice {
            "color" => Icons::Color(self.light),
            "mono" => Icons::Mono { lo: ink.0, hi: ink.1, mean: ink.2 },
            "tint" => Icons::Mono { lo: self.accent.mix(C::hex(0), 0.78), hi: self.accent.mix(C::w(1.0), 0.35), mean: 0.58 },
            _ if self.icons == Icons::Color(false) => Icons::Color(self.light),
            _ => self.icons,
        }
    }
}

// recolour premultiplied rgba
pub fn recolor(px: &[u8], look: Icons) -> Vec<u8> {
    let (lo, hi, mean, light) = match look {
        Icons::Mono { lo, hi, mean } => (lo, hi, mean, mean < 0.5),
        Icons::Color(light) => (C::hex(0x18191b), C::hex(0xf4f4f5), 0.5, light),
    };
    let val = |p: &[u8]| {
        let a = p[3] as f32;
        let (r, g, b) = (p[0] as f32 / a, p[1] as f32 / a, p[2] as f32 / a);
        let l = r * 0.3 + g * 0.55 + b * 0.15;
        (l * 0.62 + r.max(g).max(b) * 0.38).min(1.0)
    };
    let mut hist = [0u32; 64];
    let mut n = 0u32;
    let mut sum = 0.0;
    for p in px.chunks_exact(4).filter(|p| p[3] > 100) {
        let v = val(p);
        hist[(v * 63.0) as usize] += 1;
        sum += v;
        n += 1;
    }
    if n == 0 {
        return px.to_vec();
    }
    let at = |f: f32| {
        let mut c = 0;
        for (i, h) in hist.iter().enumerate() {
            c += h;
            if c as f32 >= n as f32 * f {
                return i as f32 / 63.0;
            }
        }
        1.0
    };
    let (a, b) = (at(0.02), at(0.98));
    // a plain white sign can't be seen on a light bar, and a black one not on a dark bar
    let shape = (n as usize) < px.len() / 4 * 8 / 10 && at(0.94) - at(0.06) < 0.2;
    let turn = shape && if light { a > 0.75 } else { at(0.94) < 0.25 };
    if turn {
        let c = if light { lo } else { hi };
        return px.chunks_exact(4).flat_map(|p| [c.0, c.1, c.2].map(|c| (c * p[3] as f32) as u8).into_iter().chain([p[3]])).collect();
    }
    if let Icons::Color(_) = look {
        return px.to_vec();
    }
    let avg = (sum / n as f32).clamp(0.02, 0.98);
    // stretch contrast, but leave flat icons flat
    let k = ((b - a) / 0.35).clamp(0.0, 1.0) * 0.75;
    let (a2, b2) = (lerp(0.0, a, k), lerp(1.0, b, k).max(0.05));
    let m = ((avg - a2) / (b2 - a2).max(0.05)).clamp(0.03, 0.97);
    let gam = (mean.ln() / m.ln()).clamp(0.4, 2.4);
    let h = (px.len() / 4) as f32;
    let side = h.sqrt().max(1.0);
    let mut out = vec![0u8; px.len()];
    for (i, (p, o)) in px.chunks_exact(4).zip(out.chunks_exact_mut(4)).enumerate() {
        if p[3] == 0 {
            continue;
        }
        let v = ((val(p) - a2) / (b2 - a2).max(0.05)).clamp(0.0, 1.0).powf(gam);
        // light from above
        let y = (i as f32 / side).floor() / side;
        let v = (v * (1.09 - 0.2 * y)).min(1.0);
        let c = lo.mix(hi, v);
        let a = p[3] as f32;
        o[0] = (c.0 * a) as u8;
        o[1] = (c.1 * a) as u8;
        o[2] = (c.2 * a) as u8;
        o[3] = p[3];
    }
    out
}

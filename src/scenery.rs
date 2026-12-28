// Paints the weather as a small landscape. Slow, so it happens aside and the picture gets kept
use crate::{live::Weather, wallpaper::Rgba};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Scene {
    pub code: u32,
    pub day: bool,
    // the sun is about to go down, or to come up
    pub low_sun: bool,
    // 0 = new moon, 0.5 = full
    pub moon: f32,
}

type Key = (Scene, usize, usize, u32);
// what is finished, and if one is being painted
static DONE: Mutex<(Vec<(Key, Arc<Rgba>)>, bool)> = Mutex::new((vec![], false));

pub fn scene(v: &Weather) -> Scene {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() / 86400.0);
    // from the new moon of 6 January 2000
    let moon = (((days - 10962.7597) / 29.530588).rem_euclid(1.0) * 30.0).round() as f32 / 30.0;
    let low_sun = v.code <= 2 && v.hours.iter().take(2).any(|h| h.day != v.day);
    Scene { code: v.code, day: v.day, low_sun, moon: if v.day || v.code > 2 { 0.0 } else { moon } }
}

// the picture, or the last one until the new one is ready
pub fn picture(s: Scene, w: usize, h: usize, k: f32) -> Option<Arc<Rgba>> {
    if w < 8 || h < 8 || w * h > 4_000_000 {
        return None;
    }
    let key = (s, w, h, (k * 1000.0) as u32);
    let mut d = DONE.lock().unwrap();
    if let Some(i) = d.0.iter().position(|p| p.0 == key) {
        // the ones in use stay at the end
        let p = d.0.remove(i);
        d.0.push(p.clone());
        return Some(p.1);
    }
    if !d.1 {
        d.1 = true;
        std::thread::spawn(move || {
            let px = paint(w, h, k, &s);
            let mut d = DONE.lock().unwrap();
            d.1 = false;
            d.0.push((key, Arc::new(Rgba { w: w as _, h: h as _, px })));
            if d.0.len() > 4 {
                d.0.remove(0);
            }
            drop(d);
            crate::live::poke();
        });
    }
    d.0.iter().rev().find(|p| p.0.0 == s).or(d.0.last()).map(|p| p.1.clone())
}

type V = [f32; 3];
fn hex(c: u32) -> V {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}
fn mix(a: V, b: V, t: f32) -> V {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn add(a: V, b: V, t: f32) -> V {
    [a[0] + b[0] * t, a[1] + b[1] * t, a[2] + b[2] * t]
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn rnd(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1).wrapping_add(0x6A09_E667);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    h = (h ^ h >> 14).wrapping_mul(0x9E37_79B1);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}
fn noise(x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy, x, y) = (fx as i32, fy as i32, x - fx, y - fy);
    let (x, y) = (x * x * x * (x * (x * 6.0 - 15.0) + 10.0), y * y * y * (y * (y * 6.0 - 15.0) + 10.0));
    let a = rnd(ix, iy) + (rnd(ix + 1, iy) - rnd(ix, iy)) * x;
    let b = rnd(ix, iy + 1) + (rnd(ix + 1, iy + 1) - rnd(ix, iy + 1)) * x;
    a + (b - a) * y
}
// about 0..1, the middle is 0.5
fn fbm(mut x: f32, mut y: f32, n: i32) -> f32 {
    let (mut s, mut a, mut all) = (0.0, 0.5, 0.0);
    for _ in 0..n {
        s += noise(x, y) * a;
        all += a;
        a *= 0.5;
        // turned a little each time, else a grid shows
        (x, y) = (x * 1.62 + y * 1.18 + 3.7, y * 1.62 - x * 1.18 + 9.2);
    }
    s / all
}

// one heap of cloud: middle, bottom, half width, height
struct Heap(f32, f32, f32, f32);

fn heap(h: &Heap, x: f32, y: f32, n: i32) -> f32 {
    let (u, v) = ((x - h.0) / h.2, (h.1 - y) / h.3);
    if u.abs() > 1.5 || !(-0.5..1.7).contains(&v) {
        return 0.0;
    }
    // towers of different height on a flat bottom
    let top = (1.0 - u * u).max(0.0).sqrt() * (0.45 + 0.75 * noise(x * 0.11 + h.0, h.1));
    let puff = fbm(x * 0.17 + h.0, y * 0.2 + h.1, n) - 0.5;
    let up = top - v + puff * 1.15;
    let under = v + 0.10 + puff * 0.35;
    step(0.0, 0.42, up) * step(0.0, 0.22, under)
}

struct Look {
    top: V,
    low: V,
    lit: V,
    dark: V,
    hill: V,
    haze: V,
}
fn look(s: &Scene) -> Look {
    let l = |a, b, c, d, e, f| Look { top: hex(a), low: hex(b), lit: hex(c), dark: hex(d), hill: hex(e), haze: hex(f) };
    let clear = s.code <= 2;
    match (s.code, s.day) {
        _ if clear && s.low_sun && s.day => l(0x2f4a86, 0xf0955a, 0xffd9a8, 0x8a5f80, 0x2a2440, 0xe08a62),
        _ if clear && s.low_sun => l(0x141c46, 0xa8637a, 0xd99a9a, 0x3a3560, 0x14142c, 0x7a4f70),
        (0..=2, true) => l(0x1f62b4, 0x8cc3ea, 0xffffff, 0x7f9cc0, 0x24506a, 0x8fbbd8),
        (0..=2, false) => l(0x070c22, 0x27386c, 0x8b9ac8, 0x1c2648, 0x080d1e, 0x24335f),
        (45 | 48, true) => l(0x76838f, 0xa9b1b6, 0xc9ced1, 0x7d888f, 0x47545c, 0x9aa4aa),
        (45 | 48, false) => l(0x1c232c, 0x424c57, 0x5a6470, 0x232b34, 0x11171d, 0x38424d),
        (71..=77 | 85 | 86, true) => l(0x5f7890, 0xa9bccb, 0xd3dfe8, 0x647b91, 0xc7d6e2, 0x9db1c1),
        (71..=77 | 85 | 86, false) => l(0x151e30, 0x46566f, 0x6d7d96, 0x1c2639, 0x66778f, 0x3c4a61),
        (95..=99, true) => l(0x20243a, 0x6a6f8c, 0x8d90ac, 0x23263b, 0x141827, 0x555a78),
        (95..=99, false) => l(0x0e1020, 0x373a58, 0x5a5c80, 0x131526, 0x07080f, 0x2c2f4a),
        (51..=99, true) => l(0x38485a, 0x8296a6, 0x9fb0bd, 0x3a4958, 0x24323c, 0x748896),
        (51..=99, false) => l(0x0e141d, 0x33414f, 0x4c5a69, 0x141b25, 0x090d12, 0x2a3643),
        (_, true) => l(0x5b7188, 0xa9b9c6, 0xdde4ea, 0x5f7285, 0x31434f, 0x9aabb8),
        _ => l(0x121925, 0x37434f, 0x53606f, 0x18202b, 0x0a0f15, 0x2d3843),
    }
}

// k = pixels per unit. Gives rgba
pub fn paint(w: usize, h: usize, k: f32, s: &Scene) -> Vec<u8> {
    let l = look(s);
    let (fw, fh) = (w as f32 / k, h as f32 / k);
    let clear = s.code <= 2;
    let fog = matches!(s.code, 45 | 48);
    let snow = matches!(s.code, 71..=77 | 85 | 86);
    let storm = matches!(s.code, 95..=99);
    let rain = matches!(s.code, 51..=67 | 80..=82) || storm;
    let hard = matches!(s.code, 55 | 57 | 63 | 65 | 67 | 75 | 81 | 82 | 86 | 95..=99);
    let mut px = vec![[0f32; 3]; w * h];

    let sun = if s.low_sun { (fw - 34.0, fh - 17.0) } else { (fw - 27.0, fh * 0.36) };
    let glow = match (s.day, s.low_sun) {
        (true, true) => hex(0xffb060),
        (true, false) => hex(0xfff0c0),
        _ => hex(0xb9c8ff),
    };
    let heaps: Vec<Heap> = match s.code {
        1 => vec![Heap(fw - 62.0, fh * 0.66, 13.0, 8.5), Heap(fw - 6.0, fh * 0.80, 11.0, 6.0)],
        2 => vec![Heap(fw - 74.0, fh * 0.40, 11.0, 6.0), Heap(fw - 4.0, fh * 0.66, 15.0, 13.0), Heap(fw - 32.0, fh * 0.80, 23.0, 20.0)],
        _ => vec![],
    };
    // hills, the far ones first: how high, how rough, how much haze
    let ridge = |x: f32, i: i32| match i {
        0 => fh - 7.5 - 7.0 * (fbm(x * 0.035 + 11.0, 2.0, 4) - 0.35),
        1 => fh - 4.5 - 6.0 * (fbm(x * 0.055 + 31.0, 7.0, 4) - 0.42),
        _ => fh - 2.2 - 4.5 * (fbm(x * 0.045 + 53.0, 5.0, 3) - 0.45),
    };
    // a wood on the nearest hill
    let wood = |x: f32| {
        let mut y = ridge(x, 2);
        for i in (x / 1.7) as i32 - 3..=(x / 1.7) as i32 + 3 {
            let (a, b) = (rnd(i, 71), rnd(i, 72));
            // groups, lower at their edges
            let group = noise(i as f32 * 0.10 + 2.0, 3.0) * 0.75 + noise(i as f32 * 0.31, 8.0) * 0.25;
            if group < 0.42 {
                continue;
            }
            let (cx, tall) = ((i as f32 + a) * 1.7, (1.4 + 5.6 * b * b) * step(0.36, 0.62, group) + 1.0);
            let d = (x - cx).abs() / (0.24 * tall + 0.25);
            // steps in the branches
            y = y.min(ridge(cx, 2) - tall * (1.0 - d - 0.10 * (d * 9.0).sin().abs() * step(0.1, 0.4, d)));
        }
        y
    };

    for i in 0..w {
        let x = (i as f32 + 0.5) / k;
        let lines = [ridge(x, 0), ridge(x, 1), wood(x)];
        for j in 0..h {
            let y = (j as f32 + 0.5) / k;
            let t = (y / fh).clamp(0.0, 1.0);
            let mut c = mix(l.top, l.low, t.powf(1.35));
            let (dx, dy) = (x - sun.0, y - sun.1);
            let d = dx.hypot(dy);

            if clear {
                if !s.day {
                    // a band of faint stars from corner to corner
                    let band = (-((x - fw * 0.55) * 0.42 + (y - fh * 0.4)).powi(2) / 130.0).exp();
                    c = add(c, hex(0x8790d8), band * 0.20 * fbm(x * 0.09, y * 0.12, 4) * (1.0 - t));
                }
                let (a, b) = if s.day { (0.42, 0.30) } else { (0.10 + 0.2 * lit_part(s.moon), 0.06) };
                // the dark part of the moon must not shine
                let e = if s.day { d } else { d.max(MOON) };
                c = add(c, glow, a * (-e / 7.0).exp() + b * (-e / 24.0).exp());
                if s.low_sun {
                    // the light lies along the horizon
                    c = add(c, glow, 0.30 * (-(y - sun.1).powi(2) / 60.0).exp() * (-dx.abs() / 60.0).exp());
                }
                if s.day {
                    let rim = (d / 7.0).min(1.0).powi(3);
                    let disc = if s.low_sun { mix(hex(0xfff0c4), hex(0xffc46a), rim) } else { mix(hex(0xffffff), hex(0xfff0b4), rim) };
                    c = mix(c, disc, step(7.0 + 0.7 / k, 7.0 - 0.7 / k, d));
                }
                // thin ice clouds, drawn out by the wind
                let thin = fbm(x * 0.030 + y * 0.05, y * 0.30 - x * 0.055 + 4.0, 5);
                let some = step(0.42, 0.66, noise(x * 0.028 + 7.0, y * 0.06 + 1.0));
                let much = if s.code == 0 { 0.30 } else { 0.48 } * some * if s.day { 1.0 } else { 0.6 };
                c = mix(c, l.lit, much * step(0.44, 0.80, thin) * (1.0 - t * 0.6));
            } else {
                // a closed cover that gets flatter towards the horizon
                let far = 1.0 / (0.42 + (1.0 - t) * 0.75);
                let (u, v) = ((x - fw * 0.5) * far.sqrt() * 0.056 + 40.0, far * 2.7);
                let bend = 0.55 * fbm(u * 1.1, v * 1.3, 3);
                let q = fbm(u + bend, v + bend * 0.6, 5);
                // lit from above, so every bulge has a darker belly
                let e = fbm(u + bend + 0.05, v + bend * 0.6 + 0.20, 4);
                let edge = ((e - q) * 2.3).clamp(-0.32, 0.40);
                let m = 0.16 + 0.55 * step(0.26, 0.74, q) + edge;
                let m = if rain || snow { m * 0.72 + 0.06 } else { m };
                let m = if fog { 0.4 + 0.25 * (q - 0.5) } else { m };
                let cover = mix(l.dark, l.lit, m.clamp(0.0, 1.0));
                c = mix(cover, l.low, step(0.45, 1.0, t) * 0.75);
                if s.day && !storm {
                    c = add(c, hex(0xfff4dc), (if rain { 0.05 } else { 0.13 }) * (-d / 15.0).exp());
                }
                if fog && s.day {
                    c = mix(c, hex(0xf2f0e6), 0.55 * step(6.8, 5.8, d));
                } else if fog {
                    // the moon behind it is only a bright spot
                    c = add(c, hex(0xb4c0d8), 0.30 * (-d / 8.0).exp() + 0.10 * (-d / 26.0).exp());
                }
            }

            for q in &heaps {
                let a = heap(q, x, y, 5);
                if a < 0.004 {
                    continue;
                }
                // how much cloud lies between here and the light
                let (ux, uy) = (-dx / d.max(1.0), -dy / d.max(1.0));
                let (ux, uy) = if s.low_sun { (ux, uy) } else { (ux * 0.55, (uy - 0.9).max(-1.0)) };
                let thick: f32 = [1.3, 3.0, 5.6].iter().map(|m| heap(q, x + ux * m, y + uy * m, 4)).sum();
                let light = (-thick * 0.62).exp();
                let low = ((q.1 - y) / q.3).clamp(0.0, 1.0);
                let mut e = mix(l.dark, l.lit, (0.16 + 0.95 * light + 0.26 * low).min(1.0));
                // thin edges in front of the light shine
                e = add(e, glow, (1.0 - a) * 0.5 * (-d / 13.0).exp());
                c = mix(c, e, a * 0.97);
            }
            px[j * w + i] = c;

            // the ground
            for (n, top) in lines.iter().enumerate() {
                let a = ((y - top) * k + 0.5).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let away: f32 = [0.68, 0.38, 0.0][n] + if fog { [0.14, 0.22, 0.12][n] } else { 0.0 };
                let mut g = mix(l.hill, l.haze, away.min(1.0));
                if snow {
                    // white slopes, the wood stays dark
                    g = if n == 2 && y < ridge(x, 2) { mix(l.dark, l.haze, 0.15) } else { mix(g, l.dark, 0.25 * fbm(x * 0.3, y * 0.6, 3)) };
                } else {
                    let rough = fbm(x * 0.5, y * 0.9 + n as f32 * 9.0, 3) - 0.5;
                    g = add(g, l.haze, rough * 0.22);
                    if clear {
                        // the side towards the light
                        g = add(g, glow, 0.16 * step(3.0, 0.0, y - top) * (-dx.abs() / 32.0).exp());
                    }
                }
                let c = &mut px[j * w + i];
                *c = mix(*c, g, a);
            }
            if fog {
                // it lies in stripes
                let f = fbm(x * 0.030, y * 0.22 + 20.0, 4);
                let c = &mut px[j * w + i];
                *c = mix(*c, l.lit, step(0.36, 0.74, f) * (0.12 + 0.62 * t * t));
            }
        }
    }

    let tops: Vec<f32> = (0..w).map(|i| (i as f32 + 0.5) / k).map(|x| wood(x).min(ridge(x, 1)).min(ridge(x, 0))).collect();
    let ground = |x: f32| tops[((x * k) as usize).min(w - 1)];
    if clear && !s.day {
        let free = |x: f32, y: f32| y < ground(x) - 1.5 && heaps.iter().all(|q| heap(q, x, y, 4) < 0.05);
        stars(&mut px, w, h, k, (fw, fh), sun, &free);
        moon(&mut px, w, h, k, sun, s, &heaps);
    }
    if storm {
        bolt(&mut px, w, h, k, (fw - 30.0, fh * 0.28), &ground);
    }
    if rain {
        // slanted veils far away, then drops at three distances
        let many = if hard { 1.0 } else { 0.62 };
        for (n, (len, wide, a, count)) in [(3.0, 0.45, 0.30, 0.050), (5.2, 0.6, 0.42, 0.026), (8.5, 0.85, 0.55, 0.0085)].into_iter().enumerate() {
            for i in 0..(fw * fh * count * many) as i32 {
                let (x, y) = (rnd(i, 100 + n as i32) * (fw + 10.0), rnd(i, 200 + n as i32) * (fh + len) - len);
                let len = len * (0.7 + 0.6 * rnd(i, 300));
                streak(&mut px, w, h, k, (x, y), (x - len * 0.24, y + len), wide, hex(if s.day { 0xdcebf7 } else { 0x9db4cc }), a * (0.55 + 0.45 * rnd(i, 400)));
            }
        }
    }
    if snow {
        let many = if hard { 1.0 } else { 0.7 };
        for (n, (r, soft, a, count)) in [(0.45, 0.3, 0.65, 0.035), (0.8, 0.5, 0.85, 0.016), (1.45, 1.3, 0.55, 0.0042)].into_iter().enumerate() {
            for i in 0..(fw * fh * count * many) as i32 {
                let (x, y, z) = (rnd(i, 500 + n as i32) * fw, rnd(i, 600 + n as i32) * fh, 0.75 + 0.5 * rnd(i, 700));
                spot(&mut px, w, h, k, x, y, r * z, soft, hex(0xffffff), a * if s.day { 1.0 } else { 0.8 });
            }
        }
    }

    let dark = match s.code {
        _ if !s.day => 0.22,
        0..=2 | 51..=67 | 80..=82 | 95..=99 => 0.36,
        _ => 0.50,
    };
    let mut out = Vec::with_capacity(w * h * 4);
    for (i, c) in px.iter().enumerate() {
        let (x, y) = ((i % w) as f32 / k, (i / w) as f32 / k);
        // darker behind the words
        let shade = 1.0 - dark * step(106.0, 30.0, x) * (0.75 + 0.25 * (y / fh));
        // a little grain, else soft colours show steps
        let g = (rnd(i as i32, 900) - 0.5) / 160.0;
        out.extend(c.iter().map(|v| ((v * shade + g).clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
        out.push(255);
    }
    out
}

fn over(px: &mut [V], w: usize, h: usize, k: f32, b: (f32, f32, f32, f32), mut f: impl FnMut(f32, f32, V) -> V) {
    let c = |v: f32, m: usize| (v * k).clamp(0.0, m as f32) as usize;
    for j in c(b.1, h)..c(b.3 + 1.0, h) {
        for i in c(b.0, w)..c(b.2 + 1.0, w) {
            let p = &mut px[j * w + i];
            *p = f((i as f32 + 0.5) / k, (j as f32 + 0.5) / k, *p);
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn spot(px: &mut [V], w: usize, h: usize, k: f32, x: f32, y: f32, r: f32, soft: f32, c: V, a: f32) {
    let soft = soft.max(0.5 / k);
    let e = r + soft;
    // smaller than a pixel: fainter instead
    let a = a * (r * k * 1.6).min(1.0);
    over(px, w, h, k, (x - e, y - e, x + e, y + e), |u, v, p| mix(p, c, a * step(e, (r - soft).max(0.0), (u - x).hypot(v - y))));
}
#[allow(clippy::too_many_arguments)]
fn streak(px: &mut [V], w: usize, h: usize, k: f32, p0: (f32, f32), p1: (f32, f32), wide: f32, c: V, a: f32) {
    let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
    let l2 = (dx * dx + dy * dy).max(0.001);
    let e = wide / 2.0 + 0.5 / k;
    let a = a * (wide * k).min(1.0);
    over(px, w, h, k, (p0.0.min(p1.0) - e, p0.1.min(p1.1) - e, p0.0.max(p1.0) + e, p0.1.max(p1.1) + e), |x, y, p| {
        let t = (((x - p0.0) * dx + (y - p0.1) * dy) / l2).clamp(0.0, 1.0);
        let d = (x - p0.0 - dx * t).hypot(y - p0.1 - dy * t);
        // bright at the lower end, like something that falls
        mix(p, c, a * (0.15 + 0.85 * t) * ((e - d) * k).clamp(0.0, 1.0))
    });
}

fn stars(px: &mut [V], w: usize, h: usize, k: f32, (fw, fh): (f32, f32), moon: (f32, f32), free: &dyn Fn(f32, f32) -> bool) {
    for i in 0..(fw * fh / 70.0) as i32 {
        let (x, y, m) = (rnd(i, 1) * fw, rnd(i, 2).powf(1.25) * fh, rnd(i, 3).powi(5));
        let away = (x - moon.0).hypot(y - moon.1);
        if away < MOON + 1.5 || y > fh * 0.7 && m > 0.4 || !free(x, y) {
            continue;
        }
        let c = [hex(0xffffff), hex(0xcfdcff), hex(0xffe7c8)][(rnd(i, 4) * 3.0) as usize % 3];
        let a = (0.28 + 0.72 * m) * (1.0 - 0.6 * y / fh) * step(8.0, 26.0, away).max(0.35);
        spot(px, w, h, k, x, y, 0.33 + 0.42 * m, 0.28, c, a);
        if m > 0.7 {
            spot(px, w, h, k, x, y, 0.4, 2.2, c, 0.22);
        }
    }
}

const MOON: f32 = 8.2;
// how much of the moon is lit
fn lit_part(m: f32) -> f32 {
    (1.0 - (m * std::f32::consts::TAU).cos()) / 2.0
}
fn moon(px: &mut [V], w: usize, h: usize, k: f32, at: (f32, f32), s: &Scene, heaps: &[Heap]) {
    let r = MOON;
    let a = s.moon * std::f32::consts::TAU;
    let light = [a.sin(), 0.0, -a.cos()];
    over(px, w, h, k, (at.0 - r - 1.0, at.1 - r - 1.0, at.0 + r + 1.0, at.1 + r + 1.0), |x, y, p| {
        let (u, v) = ((x - at.0) / r, (y - at.1) / r);
        let d = u.hypot(v);
        let edge = ((1.0 - d) * r * k + 0.5).clamp(0.0, 1.0);
        if edge <= 0.0 {
            return p;
        }
        // tilted a little, like it is in the sky
        let (tu, tv) = (u * 0.94 + v * 0.34, v * 0.94 - u * 0.34);
        let z = (1.0 - d * d).max(0.0).sqrt();
        let lit = step(-0.04, 0.22, tu * light[0] + z * light[2]);
        // dark seas and a few craters
        let seas = step(0.50, 0.66, fbm(tu * 1.5 + 5.3, tv * 1.5 + 2.1, 4));
        let mut c = mix(hex(0xf7f3e6), hex(0xb0b0b8), seas * 0.75);
        c = add(c, [1.0; 3], (fbm(tu * 6.0, tv * 6.0, 3) - 0.5) * 0.22);
        for (cx, cy, cr) in [(-0.25, 0.62, 0.13), (0.42, -0.30, 0.10), (-0.52, -0.18, 0.09), (0.30, 0.38, 0.08)] {
            let e = (tu - cx).hypot(tv - cy) / cr;
            c = add(c, [1.0; 3], 0.13 * step(1.7, 1.0, e) - 0.20 * step(1.0, 0.6, e));
        }
        c = mix(c, hex(0x8e93a6), 0.30 * d.powi(3));
        let cloud = heaps.iter().map(|q| heap(q, x, y, 5)).fold(0.0, f32::max);
        mix(p, mix(add(p, hex(0x39436a), 0.06), c, lit), edge * (1.0 - cloud * 0.94))
    });
}

fn bolt(px: &mut [V], w: usize, h: usize, k: f32, from: (f32, f32), ground: &dyn Fn(f32) -> f32) {
    let mut lines = vec![];
    let mut walk = |mut x: f32, mut y: f32, end: f32, lean: f32, wide: f32, seed: i32| {
        let mut all = vec![(x, y)];
        let mut i = 0;
        while y < end && i < 40 {
            let (nx, ny) = (x + lean + (rnd(i, seed) - 0.5) * 5.4, y + 1.6 + 2.2 * rnd(i, seed + 1));
            lines.push(((x, y), (nx, ny.min(end)), wide * (1.0 - 0.45 * (i as f32 / 14.0).min(1.0))));
            (x, y) = (nx, ny);
            all.push((x, y));
            i += 1;
        }
        all
    };
    let main = walk(from.0, from.1, h as f32 / k, -0.35, 1.25, 41);
    for (n, (at, lean)) in [(2, 1.9), (4, -2.1), (6, 1.5)].into_iter().enumerate() {
        if let Some(p) = main.get(at) {
            walk(p.0, p.1, p.1 + 8.0 + 3.0 * n as f32, lean, 0.6, 60 + n as i32 * 7);
        }
    }
    // the clouds light up from inside
    let (fw, fh) = (w as f32 / k, h as f32 / k);
    over(px, w, h, k, (0.0, 0.0, fw, fh), |x, y, p| {
        let d = ((x - from.0) * 0.55).hypot(y - from.1 + 3.0);
        let q = fbm(x * 0.10, y * 0.22, 4);
        add(p, hex(0xb7a8ff), (0.75 * (-d / 9.0).exp() + 0.15 * (-d / 26.0).exp()) * (0.45 + q))
    });
    for (a, b, wide) in &lines {
        glow_line(px, w, h, k, *a, *b, 5.0, hex(0x9f92ff), 0.16, ground);
        glow_line(px, w, h, k, *a, *b, 0.4 + wide / 2.0, hex(0xfbf8ff), 1.0, ground);
    }
}
#[allow(clippy::too_many_arguments)]
fn glow_line(px: &mut [V], w: usize, h: usize, k: f32, p0: (f32, f32), p1: (f32, f32), e: f32, c: V, a: f32, ground: &dyn Fn(f32) -> f32) {
    let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
    let l2 = (dx * dx + dy * dy).max(0.001);
    over(px, w, h, k, (p0.0.min(p1.0) - e, p0.1 - e, p0.0.max(p1.0) + e, p1.1 + e), |x, y, p| {
        let t = (((x - p0.0) * dx + (y - p0.1) * dy) / l2).clamp(0.0, 1.0);
        // it strikes behind the hills
        let a = a * ((ground(x) - y) * k + 0.5).clamp(0.0, 1.0);
        mix(p, c, a * step(e, 0.0, (x - p0.0 - dx * t).hypot(y - p0.1 - dy * t)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::Hour;

    #[test]
    fn every_weather() {
        for code in (0..=3).chain([45, 48]).chain(51..=99) {
            for (day, low_sun) in [(true, false), (true, true), (false, false), (false, true)] {
                for (w, h, k) in [(142, 48, 1.0), (9, 8, 1.0), (60, 90, 1.5)] {
                    let v = paint(w, h, k, &Scene { code, day, low_sun, moon: 0.4 });
                    assert_eq!(v.len(), w * h * 4);
                    assert!(v.chunks(4).all(|p| p[3] == 255));
                }
            }
        }
    }
    #[test]
    fn evening() {
        let h = |day| Hour { day, ..Default::default() };
        let v = |day, a, b, c| scene(&Weather { day, code: 1, hours: vec![h(a), h(b), h(c)], ..Default::default() }).low_sun;
        assert!(v(true, true, false, false) && v(false, true, false, false) && v(false, false, true, true));
        assert!(!v(true, true, true, false) && !v(false, false, false, true));
        assert!(!scene(&Weather::default()).low_sun);
    }
}

use crate::{custom::*, geom::*, gfx::*, theme::*};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

// icons that are a plain square get round corners like all the others
pub fn round_square(px: &mut [u8], w: usize) {
    let e = w.max(2) - 1;
    // a bit inside, because shrinking softens the very edge
    let (a, b) = (w / 32 + 1, e - (w / 32 + 1).min(e));
    if w < 8 || px.len() != w * w * 4 || [a * w + a, a * w + b, b * w + a, b * w + b].iter().any(|i| px[i * 4 + 3] < 240) {
        return;
    }
    let r = w as f32 * 0.22;
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let far = |v: usize| (r - v.min(e - v) as f32 - 0.5).max(0.0);
        let d = far(i % w).hypot(far(i / w));
        let k = (r - d + 0.5).clamp(0.0, 1.0);
        if k < 1.0 {
            p.iter_mut().for_each(|c| *c = (*c as f32 * k) as u8);
        }
    }
}

// the shape all app icons get, and what lies behind them
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Skin {
    pub shape: usize,
    pub round: f32,
    fit: f32,
    back: usize,
    plate: Option<C>,
    accent: C,
    light: bool,
}

impl Skin {
    pub fn of(t: &Theme) -> Skin {
        let shape = t.pick(K::IconShape);
        if shape == 0 {
            return Skin::default();
        }
        let back = t.pick(K::IconBack);
        Skin { shape, round: if shape == 1 { t.v(K::IconR) } else { 0.0 }, fit: t.v(K::IconFit), back, plate: t.plate, accent: if back == 3 { t.accent } else { C::default() }, light: t.light }
    }
    pub fn id(&self) -> u64 {
        if self.shape == 0 { 0 } else { crate::ui::id(&format!("{self:?}")) }
    }

    // the finished icon: recoloured, on its plate and cut into shape
    pub fn wear(&self, src: &[u8], w: usize, look: Icons) -> Vec<u8> {
        if self.shape == 0 || w < 8 || src.len() != w * w * 4 {
            let mut px = recolor(src, look);
            round_square(&mut px, w);
            return px;
        }
        // where the picture is, and how much of that box it fills
        let (mut x0, mut y0, mut x1, mut y1) = (w, w, 0, 0);
        for (i, p) in src.chunks_exact(4).enumerate() {
            if p[3] > 60 {
                let (x, y) = (i % w, i / w);
                (x0, x1, y0, y1) = (x0.min(x), x1.max(x + 1), y0.min(y), y1.max(y + 1));
            }
        }
        if x1 <= x0 {
            return src.to_vec();
        }
        let (bw, bh) = (x1 - x0, y1 - y0);
        let there = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (y * w + x) * 4 + 3)).filter(|i| src[*i] > 200).count() as f32 / (bw * bh) as f32;
        let square = bw.abs_diff(bh) * 10 <= bw.max(bh);
        let full = square && (there > 0.86 || self.shape == 3 && there > 0.76);
        let side = bw.max(bh) as f32 / if full { 1.0 } else { self.fit.max(0.3) };
        let at = |a: usize, b: usize| (a + b) as f32 / 2.0 - side / 2.0;
        let px = resize(src, w, w, at(x0, x1), at(y0, y1), side, w);

        // colour behind it. Without a wish it comes from the icon itself
        let mut sum = [0f32; 4];
        for (i, p) in px.chunks_exact(4).enumerate() {
            let (x, y) = (i % w, i / w);
            if p[3] > 200 && (!full || x.min(w - 1 - x).min(y.min(w - 1 - y)) < w / 10) {
                (0..4).for_each(|c| sum[c] += p[c] as f32);
            }
        }
        let mean = C(sum[0] / sum[3].max(1.0), sum[1] / sum[3].max(1.0), sum[2] / sum[3].max(1.0), 1.0);
        let own = if full { None } else { self.plate.or([None, Some(C::hex(0xf6f6f7)), Some(C::hex(0x27282b)), Some(self.accent), Some(if self.light { C::k(0.10) } else { C::w(0.16) })][self.back.min(4)]) };
        let mut px = match own {
            Some(p) => {
                let bright = glow_of(p) > 0.32;
                let look = match look {
                    _ if p.3 < 0.5 => look,
                    Icons::Color(_) => Icons::Color(bright),
                    // the sign has to stand out from its plate
                    Icons::Mono { .. } if bright => Icons::Mono { lo: ink_on(p), hi: ink_on(p).mix(p, 0.8), mean: 0.34 },
                    Icons::Mono { .. } => Icons::Mono { lo: ink_on(p).mix(p, 0.75), hi: ink_on(p), mean: 0.66 },
                };
                under(recolor(&px, look), p)
            }
            None => {
                let p = if full { mean } else if glow_of(mean) > 0.5 { C::hex(0x2a2b2e) } else { C::hex(0xf6f6f7) };
                recolor(&under(px, p), look)
            }
        };
        let h = w as f32 / 2.0;
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let (u, v) = (((i % w) as f32 + 0.5 - h) / h, ((i / w) as f32 + 0.5 - h) / h);
            let k = (self.inside(u, v) * h + 0.5).clamp(0.0, 1.0);
            if k < 1.0 {
                p.iter_mut().for_each(|c| *c = (*c as f32 * k) as u8);
            }
        }
        px
    }

    // how far a point is from the edge, middle = 0, 0. Below zero it is outside
    fn inside(&self, u: f32, v: f32) -> f32 {
        let boxy = |r: [f32; 4]| {
            let r = r[match (u > 0.0, v > 0.0) {
                (false, false) => 0,
                (true, false) => 1,
                (true, true) => 2,
                _ => 3,
            }];
            let (x, y) = (u.abs() - (1.0 - r), v.abs() - (1.0 - r));
            if x > 0.0 && y > 0.0 { r - x.hypot(y) } else { r - x.max(y) }
        };
        const S: f32 = 0.24;
        match self.shape {
            1 => boxy([self.round * 2.0; 4]),
            2 => 1.0 - (u.abs().powf(4.4) + v.abs().powf(4.4)).powf(1.0 / 4.4),
            3 => 1.0 - u.hypot(v),
            4 => boxy([1.0, 1.0, S, 1.0]),
            5 => boxy([0.9, S, 0.9, S]),
            6 => boxy([0.96, 0.96, S, S]),
            7 => {
                // points up and down, a little rounded
                let (r, (x, y)) = (0.16, (v.abs(), u.abs()));
                let a = (1.0 - r) * 0.866_025_4;
                let d = (0.5 * y - 0.866_025_4 * x).min(0.0) * 2.0;
                let (x, y) = (x + d * 0.866_025_4, y - d * 0.5);
                let (x, y) = (x - x.clamp(-0.577_350_3 * a, 0.577_350_3 * a), y - a);
                r - x.hypot(y).copysign(y)
            }
            8 => 1.0 - u.abs().max(v.abs()).max((u.abs() + v.abs()) * std::f32::consts::FRAC_1_SQRT_2),
            _ => 0.925 + 0.075 * (v.atan2(u) * 8.0).cos() - u.hypot(v),
        }
    }
}

// puts a colour below a premultiplied picture
fn under(mut px: Vec<u8>, c: C) -> Vec<u8> {
    let c = [c.0 * c.3, c.1 * c.3, c.2 * c.3, c.3].map(|v| v * 255.0);
    for p in px.chunks_exact_mut(4) {
        let k = 1.0 - p[3] as f32 / 255.0;
        for i in 0..4 {
            p[i] = (p[i] as f32 + c[i] * k).round().min(255.0) as u8;
        }
    }
    px
}

// Lanczos: cuts a square out of premultiplied rgba and makes it n by n
pub fn resize(src: &[u8], w: usize, h: usize, x: f32, y: f32, side: f32, n: usize) -> Vec<u8> {
    let k = side / n as f32;
    let wide = k.max(1.0);
    let reach = 3.0 * wide;
    let sinc = |t: f32| if t.abs() < 1.0e-4 { 1.0 } else { (t * std::f32::consts::PI).sin() / (t * std::f32::consts::PI) };
    // which source pixels count for each new pixel, and how much
    let taps = |from: f32| -> Vec<(i32, Vec<f32>)> {
        (0..n)
            .map(|i| {
                let c = from + (i as f32 + 0.5) * k - 0.5;
                let a = (c - reach).ceil() as i32;
                let mut v: Vec<f32> = (a..=(c + reach).floor() as i32)
                    .map(|j| {
                        let t = (j as f32 - c) / wide;
                        if t.abs() < 3.0 { sinc(t) * sinc(t / 3.0) } else { 0.0 }
                    })
                    .collect();
                let sum: f32 = v.iter().sum();
                v.iter_mut().for_each(|t| *t /= sum);
                (a, v)
            })
            .collect()
    };
    let mut mid = vec![[0f32; 4]; n * h];
    for (i, (a, v)) in taps(x).iter().enumerate() {
        for row in 0..h {
            let o = &mut mid[row * n + i];
            for (j, t) in v.iter().enumerate() {
                let sx = a + j as i32;
                if sx >= 0 && sx < w as i32 {
                    let p = &src[(row * w + sx as usize) * 4..][..4];
                    for c in 0..4 {
                        o[c] += p[c] as f32 * t;
                    }
                }
            }
        }
    }
    let mut out = vec![0u8; n * n * 4];
    for (i, (a, v)) in taps(y).iter().enumerate() {
        for col in 0..n {
            let mut o = [0f32; 4];
            for (j, t) in v.iter().enumerate() {
                let sy = a + j as i32;
                if sy >= 0 && sy < h as i32 {
                    let p = &mid[sy as usize * n + col];
                    for c in 0..4 {
                        o[c] += p[c] * t;
                    }
                }
            }
            let q = &mut out[(i * n + col) * 4..][..4];
            let al = o[3].clamp(0.0, 255.0);
            for c in 0..3 {
                q[c] = o[c].clamp(0.0, al).round() as u8;
            }
            q[3] = al.round() as u8;
        }
    }
    out
}

// brings back the small details that shrinking softens, edges of the shape stay as they are
fn sharpen(px: &mut [u8], n: usize, much: f32) {
    let src = px.to_vec();
    for y in 0..n {
        for x in 0..n {
            let i = (y * n + x) * 4;
            let a = src[i + 3] as f32;
            if a < 8.0 {
                continue;
            }
            let mut sum = [0f32; 4];
            for (dy, wy) in [(-1i32, 1.0), (0, 2.0), (1, 1.0)] {
                for (dx, wx) in [(-1i32, 1.0), (0, 2.0), (1, 1.0)] {
                    let (u, v) = (x as i32 + dx, y as i32 + dy);
                    if u >= 0 && v >= 0 && u < n as i32 && v < n as i32 {
                        let q = &src[(v as usize * n + u as usize) * 4..][..4];
                        for c in 0..4 {
                            sum[c] += q[c] as f32 * wx * wy;
                        }
                    }
                }
            }
            for c in 0..3 {
                let v = src[i + c] as f32;
                px[i + c] = (v + much * (v - sum[c] / sum[3] * a)).clamp(0.0, a).round() as u8;
            }
        }
    }
}

// a square picture with a sharp copy for every size it is shown in
pub struct Art {
    side: usize,
    px: Vec<u8>,
    // made when a small size is wanted
    half: std::cell::OnceCell<Vec<u8>>,
    made: RefCell<HashMap<usize, ID2D1Bitmap1>>,
}

impl Art {
    pub fn new(px: Vec<u8>, side: u32) -> Rc<Art> {
        let s = side as usize;
        Rc::new(Art { side: s, px, half: Default::default(), made: Default::default() })
    }

    fn at(&self, g: &Gfx, n: usize) -> Option<ID2D1Bitmap1> {
        if let Some(b) = self.made.borrow().get(&n) {
            return Some(b.clone());
        }
        let h = self.side / 2;
        let mut px = if n == self.side {
            self.px.clone()
        } else if n * 2 <= h {
            resize(self.half.get_or_init(|| resize(&self.px, self.side, self.side, 0.0, 0.0, self.side as f32, h.max(1))), h, h, 0.0, 0.0, h as f32, n)
        } else {
            resize(&self.px, self.side, self.side, 0.0, 0.0, self.side as f32, n)
        };
        if n < self.side {
            sharpen(&mut px, n, 0.55);
        }
        let b = g.bitmap(&px, n as u32, n as u32)?;
        self.made.borrow_mut().insert(n, b.clone());
        Some(b)
    }
}

impl Pen {
    // still = 1: sits exactly on the screen's pixels. 0: free to glide between them
    pub fn art(&self, a: &Art, r: R, alpha: f32, still: f32) {
        let m = self.at();
        let size = (r.w * m.M11).max(1.0);
        let (x, y) = (r.x * m.M11 + m.M31, r.y * m.M22 + m.M32);
        let n = size.round();
        let (sx, sy) = ((x + (size - n) / 2.0).round(), (y + (size - n) / 2.0).round());
        let (px, py, ps) = (lerp(x, sx, still), lerp(y, sy, still), lerp(size, n, still));
        let pick = if still > 0.5 { n as usize } else { (size / 4.0).ceil() as usize * 4 };
        if let Some(b) = a.at(&self.g, pick) {
            self.image(&b, R::new((px - m.M31) / m.M11, (py - m.M32) / m.M22, ps / m.M11, ps / m.M22), alpha);
        }
    }
    // for things that only move while their panel opens
    pub fn art_in(&self, a: &Art, r: R, alpha: f32, scale: f32) {
        let off = (self.at().M11 / scale - 1.0).abs();
        self.art(a, r, alpha, (1.0 - off * 60.0).clamp(0.0, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_fits() {
        let w = 64;
        let flat = [200u8, 100, 50, 255].repeat(w * w);
        for shape in 0..SHAPES.len() {
            let s = Skin { shape, round: 0.2, fit: 0.66, ..Default::default() };
            let px = s.wear(&flat, w, Icons::Color(false));
            let a = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
            assert_eq!((px.len(), a(32, 32)), (w * w * 4, 255), "{shape}");
            // it is not cut off at the sides, and really has a shape. A hexagon fills 65%, less than all others
            let n = px.chunks_exact(4).filter(|p| p[3] > 128).count() as f32 / (w * w) as f32;
            assert!((0.64..0.995).contains(&n), "{} {n}", SHAPES[shape]);
            assert!(px.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3]));
        }
        // a small sign gets a plate that shows it
        let mut sign = vec![0u8; w * w * 4];
        for y in 20..44 {
            for x in 28..36 {
                sign[(y * w + x) * 4..][..4].copy_from_slice(&[250, 250, 250, 255]);
            }
        }
        for back in 0..5 {
            let s = Skin { shape: 3, fit: 0.6, back, ..Default::default() };
            let px = s.wear(&sign, w, Icons::Color(false));
            let (m, e) = (px[(32 * w + 32) * 4] as i32, px[(32 * w + 6) * 4] as i32);
            assert!((m - e).abs() > 90, "{back} {m} {e}");
        }
    }

    #[test]
    fn shrinking_keeps_colour_and_shape() {
        let flat = [200u8, 100, 50, 255].repeat(160 * 160);
        let s = resize(&flat, 160, 160, 0.0, 0.0, 160.0, 32);
        assert_eq!(s.len(), 32 * 32 * 4);
        let p = &s[(16 * 32 + 16) * 4..][..4];
        assert!(p.iter().zip([200u8, 100, 50, 255]).all(|(a, b)| a.abs_diff(b) <= 1), "{p:?}");
        // colour never gets stronger than its own opacity
        assert!(s.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
    }
}

// The three ways a window can travel into its icon. Only drawing, fly.rs moves the real windows
use crate::{geom::*, gfx::*};
use windows::{core::*, Win32::Graphics::{Direct2D::{Common::*, *}, Dxgi::Common::*}};
use windows_numerics::*;

// name, what it looks like
pub const KINDS: [(&str, &str); 3] = [("Genie", "Pours into the icon"), ("Droplet", "Melts and splashes in"), ("Swirl", "Spins in piece by piece")];

// a window as a picture, with smaller copies so it stays clean while it shrinks
pub struct Pic {
    levels: Vec<ID2D1Bitmap1>,
    w: f32,
    h: f32,
}

impl Pic {
    pub fn new(g: &Gfx, first: ID2D1Bitmap1) -> Result<Pic> {
        let s = unsafe { first.GetPixelSize() };
        let mut p = Pic { levels: vec![first], w: s.width as f32, h: s.height as f32 };
        unsafe {
            let dc = g.dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let (mut w, mut h) = (s.width, s.height);
            while p.levels.len() < 5 && w.min(h) > 40 {
                (w, h) = (w / 2, h / 2);
                let to = blank(&dc, w, h)?;
                dc.SetTarget(&to);
                dc.BeginDraw();
                dc.Clear(None);
                let all = px(R::new(0.0, 0.0, w as f32, h as f32));
                dc.DrawBitmap(p.levels.last().unwrap(), Some(&all), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                dc.EndDraw(None, None)?;
                p.levels.push(to);
            }
            dc.SetTarget(None);
        }
        Ok(p)
    }

    // the copy that fits when a pixel becomes k pixels, and how much smaller it is
    fn level(&self, k: f32) -> (&ID2D1Bitmap1, f32, f32) {
        let n = ((1.0 / k.max(0.001)).log2().floor().max(0.0) as usize).min(self.levels.len() - 1);
        let s = unsafe { self.levels[n].GetPixelSize() };
        (&self.levels[n], s.width as f32 / self.w, s.height as f32 / self.h)
    }
}

pub fn blank(dc: &ID2D1DeviceContext, w: u32, h: u32) -> Result<ID2D1Bitmap1> {
    let p = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
        ..Default::default()
    };
    unsafe { dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &p) }
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
// the part of t between a and b, from 0 to 1
fn part(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

// how it picks up speed: 0 gentle, 1 even, 2 quick
pub fn pace(x: f32, how: u8) -> f32 {
    let x = x.clamp(0.0, 1.0);
    match how {
        0 => smooth(x) * 0.55 + smooth(smooth(x)) * 0.45,
        1 => lerp(x, smooth(x), 0.35),
        _ => 1.0 - (1.0 - x).powf(2.1),
    }
}

// t: 0 = the window, 1 = gone into the icon. bend = how much of it, 1 is normal
pub fn draw(pen: &Pen, p: &Pic, kind: u8, from: R, to: R, t: f32, bend: f32) {
    if t >= 0.999 || from.w < 4.0 || from.h < 4.0 {
        return;
    }
    if t <= 0.001 {
        return pen.image_part(&p.levels[0], from, R::new(0.0, 0.0, p.w, p.h), 1.0);
    }
    match kind {
        1 => genie(pen, p, from, to, t, bend),
        2 => droplet(pen, p, from, to, t, bend),
        _ => swirl(pen, p, from, to, t, bend),
    }
}

// left and right edge of the funnel at the height y. Everything is told as if the icon was below
struct Funnel {
    from: R,
    to: R,
    t: f32,
    open: f32,
    bend: f32,
}
impl Funnel {
    fn edges(&self, y: f32) -> (f32, f32) {
        let q = part(y, self.from.y, self.to.cy());
        let f = smooth(q.powf(1.0 + 0.25 * self.bend)) * self.open;
        // it starts and ends softly, or the window seems to shake before it goes
        let env = (std::f32::consts::PI * q).sin() * (std::f32::consts::PI * self.t).sin().powi(3);
        let sway = (std::f32::consts::TAU * (q * 1.15 - self.t * 1.7)).sin() * env * self.bend * (self.from.w * 0.028).min(46.0);
        (lerp(self.from.x, self.to.x, f) + sway, lerp(self.from.r(), self.to.r(), f) + sway)
    }
    // where a row of the window is, v = 0 upper edge
    fn row(&self, v: f32) -> f32 {
        let lag = 0.32 * self.bend.min(1.5);
        let s = part(self.t, 0.16, 1.0) * (1.0 + lag) - (1.0 - v) * lag;
        let s = s.clamp(0.0, 1.0);
        lerp(self.from.y + v * self.from.h, self.to.cy(), s * s * (1.6 - 0.6 * s))
    }
}

fn genie(pen: &Pen, p: &Pic, from: R, to: R, t: f32, bend: f32) {
    let base = pen.at();
    // upside down when the icon is above
    let up = to.cy() < from.cy();
    let flip = |r: R| if up { R::new(r.x, -r.b(), r.w, r.h) } else { r };
    let f = Funnel { from: flip(from), to: flip(to), t, open: smooth(part(t, 0.0, 0.46)), bend };
    let n = ((from.h * base.M22 / 7.0) as usize).clamp(16, 130);
    let a = 1.0 - smooth(part(t, 0.9, 1.0));
    let step = 1.0 / n as f32;
    let fold = if up { Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: -1.0, M31: 0.0, M32: 0.0 } } else { Matrix3x2::identity() };
    unsafe {
        pen.dc.SetTransform(&(fold * base));
        for i in 0..n {
            let v0 = i as f32 * step;
            // a bit of the next one, so there is never a gap
            let v1 = (v0 + step * 1.3).min(1.0);
            let (y0, y1) = (f.row(v0), f.row(v1));
            if y1 - y0 < 0.02 {
                continue;
            }
            let ((l0, r0), (l1, r1)) = (f.edges(y0), f.edges(y1));
            let (w0, w1) = ((r0 - l0).max(0.5), (r1 - l1).max(0.5));
            let (b, kx, ky) = p.level(((w0 * base.M11) / p.w).max((y1 - y0) * base.M22 / ((v1 - v0) * p.h)).min(1.0));
            // the strip is a box of 1 x 1 that this pulls into shape. The first edge is the upper one of the picture
            let (s0, s1) = if up { (1.0 - v1, 1.0 - v0) } else { (v0, v1) };
            let (y0, l0, w0, y1, l1, w1) = if up { (y1, l1, w1, y0, l0, w0) } else { (y0, l0, w0, y1, l1, w1) };
            let k = w0 / w1;
            let m = Matrix4x4 { M11: w0, M12: 0.0, M13: 0.0, M14: 0.0, M21: l1 * k - l0, M22: y1 * k - y0, M23: 0.0, M24: k - 1.0, M31: 0.0, M32: 0.0, M33: 1.0, M34: 0.0, M41: l0, M42: y0, M43: 0.0, M44: 1.0 };
            let src = R::new(0.0, s0 * p.h * ky, p.w * kx, (s1 - s0) * p.h * ky);
            pen.dc.DrawBitmap(b, Some(&px(R::new(0.0, 0.0, 1.0, 1.0))), a * pen.alpha, D2D1_INTERPOLATION_MODE_LINEAR, Some(&px(src)), Some(&m));
        }
        shade(pen, &f, a * smooth(part(t, 0.0, 0.2)));
        pen.dc.SetTransform(&base);
    }
}

// light and shadow along the folds
fn shade(pen: &Pen, f: &Funnel, a: f32) {
    let (y0, y1) = (f.row(0.0), f.row(1.0));
    if y1 - y0 < 3.0 || a < 0.01 {
        return;
    }
    const N: usize = 40;
    let at = |i: usize| lerp(y0, y1, i as f32 / N as f32);
    unsafe {
        let _ = (|| -> Result<()> {
            let g = pen.g.d2d.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(v2(f.edges(y0).0, y0), D2D1_FIGURE_BEGIN_FILLED);
            let mut line: Vec<Vector2> = (1..=N).map(|i| v2(f.edges(at(i)).0, at(i))).collect();
            line.extend((0..=N).rev().map(|i| v2(f.edges(at(i)).1, at(i))));
            s.AddLines(&line);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            let stops: Vec<D2D1_GRADIENT_STOP> = (0..=14)
                .map(|i| {
                    let (q, d) = (i as f32 / 14.0, (y1 - y0) / 60.0);
                    let y = lerp(y0, y1, q);
                    let mid = |y: f32| { let e = f.edges(y); e.0 + e.1 };
                    // how much the middle leans here, and that it gets narrower
                    let lean = (mid(y + d) - mid(y - d)) / (4.0 * d);
                    let e = (f.edges(y - d), f.edges(y + d));
                    let narrow = ((e.0 .1 - e.0 .0) - (e.1 .1 - e.1 .0)) / (2.0 * d);
                    let v = lean * 0.5 - narrow * 0.07;
                    let c = if v > 0.0 { C::w(v.min(1.0) * 0.26 * a) } else { C::k((-v).min(1.0) * 0.42 * a) };
                    D2D1_GRADIENT_STOP { position: q, color: col(c.a(pen.alpha)) }
                })
                .collect();
            let b = pen.dc.CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)?;
            let b = pen.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(0.0, y0), endPoint: v2(0.0, y1) }, None, &b)?;
            pen.dc.FillGeometry(&g, &b, None);
            Ok(())
        })();
    }
}

type P = (f32, f32);
fn curve(a: P, b: P, c: P, t: f32) -> P {
    let (x, y, z) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
    (a.0 * x + b.0 * y + c.0 * z, a.1 * x + b.1 * y + c.1 * z)
}

// a brush that shows the whole picture in the box r
unsafe fn paint(pen: &Pen, p: &Pic, k: f32) -> Option<(ID2D1BitmapBrush1, f32, f32)> {
    let (b, kx, ky) = p.level(k);
    let e = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
    Some((pen.dc.CreateBitmapBrush(b, Some(&e), None).ok()?, 1.0 / kx, 1.0 / ky))
}
fn round(r: R, rad: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: px(r), radiusX: rad, radiusY: rad }
}

fn droplet(pen: &Pen, p: &Pic, from: R, to: R, t: f32, bend: f32) {
    let base = pen.at();
    let (start, end) = ((from.cx(), from.cy()), (to.cx(), to.cy()));
    let side = if to.cy() > from.cy() { 1.0 } else { -1.0 };
    // it hops a little before it falls
    let top = (lerp(start.0, end.0, 0.5), start.1 - side * from.h * 0.26 * bend);
    let m = smooth(part(t, 0.0, 0.42));
    let way = |t: f32| part(t, 0.06, 0.95).powf(1.3);
    let at = |t: f32| curve(start, top, end, way(t));
    let c = at(t);
    let big = (from.w.min(from.h) * 0.36).clamp(to.w * 1.6, (from.w * 0.5).max(to.w * 1.7));
    let small = lerp(big, to.w * 0.8, smooth(part(t, 0.42, 0.93)));
    let wob = 1.0 + 0.11 * bend * (t * 26.0).sin() * m * (1.0 - part(t, 0.4, 0.9));
    let gone = 1.0 - smooth(part(t, 0.93, 1.0));
    let (w, h) = (lerp(from.w, small * wob, m), lerp(from.h, small / wob, m));
    let rad = lerp(8.0f32.min(w / 4.0), w.min(h) / 2.0, smooth(part(t, 0.0, 0.34)));
    // stretched along the way it goes
    let (a, b) = (at(t - 0.012), at(t + 0.012));
    let d = (b.0 - a.0, b.1 - a.1);
    let len = d.0.hypot(d.1).max(0.001);
    let u = (d.0 / len, d.1 / len);
    let long = 1.0 + (len / small * 1.1).min(0.75) * bend * smooth(part(t, 0.25, 0.6));
    let thin = 1.0 / long.sqrt();
    let e = long - thin;
    let pull = Matrix3x2 { M11: thin + e * u.0 * u.0, M12: e * u.0 * u.1, M21: e * u.0 * u.1, M22: thin + e * u.1 * u.1, M31: c.0, M32: c.1 };
    let al = gone * pen.alpha;
    unsafe {
        // drops that follow
        let k = ((w / p.w).max(h / p.h) * base.M11).min(1.0);
        let Some((brush, bx, by)) = paint(pen, p, k) else { return };
        brush.SetOpacity(al);
        // the picture fills the drop, whatever its shape
        let s = (w / p.w).max(h / p.h);
        let cover = |x: f32, y: f32| Matrix3x2 { M11: s * bx, M12: 0.0, M21: 0.0, M22: s * by, M31: x - p.w * s / 2.0, M32: y - p.h * s / 2.0 };
        for i in 1..=4 {
            let q = t - 0.05 * i as f32 - 0.02;
            let show = smooth(part(q, 0.3, 0.42)) * (1.0 - smooth(part(q, 0.86, 0.93)));
            if show > 0.01 {
                let (x, y) = at(q);
                let r = small * (0.17 - 0.03 * i as f32) * show;
                let off = (i as f32 * 2.4).sin() * small * 0.16 * bend;
                let (x, y) = (x - u.1 * off, y + u.0 * off);
                brush.SetTransform(&cover(x, y));
                pen.dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: r, radiusY: r }, &brush);
            }
        }
        pen.dc.SetTransform(&(pull * base));
        brush.SetTransform(&cover(0.0, 0.0));
        let r = R::mid(0.0, 0.0, w, h);
        pen.dc.FillRoundedRectangle(&round(r, rad), &brush);
        // it shines like glass
        let g = m * al;
        if g > 0.01 {
            let two = |a: C, b: C| {
                let s = [(0.0, a), (0.48, C::w(0.0)), (0.52, C::k(0.0)), (1.0, b)].map(|(position, c)| D2D1_GRADIENT_STOP { position, color: col(c.a(g)) });
                let s = pen.dc.CreateGradientStopCollection(&s, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED).ok()?;
                pen.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(0.0, r.y), endPoint: v2(0.0, r.b()) }, None, &s).ok()
            };
            if let Some(b) = two(C::w(0.34), C::k(0.36)) {
                pen.dc.FillRoundedRectangle(&round(r, rad), &b);
            }
            let line = (small * 0.022).clamp(0.8, 3.0);
            if let Some(b) = two(C::w(0.85), C::w(0.22)) {
                pen.dc.DrawRoundedRectangle(&round(r.grow(-line / 2.0), rad - line / 2.0), &b, line, None);
            }
            if let Ok(b) = pen.dc.CreateSolidColorBrush(&col(C::w(0.5 * g)), None) {
                pen.dc.SetTransform(&(Matrix3x2::rotation(-24.0) * Matrix3x2::translation(-w * 0.2, -h * 0.25) * pull * base));
                pen.dc.FillEllipse(&D2D1_ELLIPSE { point: v2(0.0, 0.0), radiusX: w * 0.13, radiusY: h * 0.06 }, &b);
            }
        }
        pen.dc.SetTransform(&base);
    }
    // the splash
    let q = part(t, 0.86, 1.0);
    if q > 0.0 {
        pen.circle(end.0, end.1, to.w * (0.4 + 0.75 * q * bend.min(1.3)), 2.2 * (1.0 - q) + 0.2, C::w(0.7 * (1.0 - q)));
    }
}

fn noise(n: u32) -> f32 {
    let n = n.wrapping_mul(0x9e37_79b1) ^ 0x5bd1_e995;
    let n = (n ^ (n >> 15)).wrapping_mul(0x85eb_ca6b);
    ((n ^ (n >> 13)) & 0xffff) as f32 / 65535.0
}

fn swirl(pen: &Pen, p: &Pic, from: R, to: R, t: f32, bend: f32) {
    let base = pen.at();
    let size = (from.w * from.h / 300.0).sqrt();
    let (nx, ny) = ((from.w / size).round().max(2.0), (from.h / size).round().max(2.0));
    let (cw, ch) = (from.w / nx, from.h / ny);
    let (mid, end) = ((from.cx(), from.cy()), (to.cx(), to.cy()));
    let far = (from.w / 2.0).hypot(from.h / 2.0);
    // all turn the same way, towards the icon
    let way = if end.0 < mid.0 { -1.0 } else { 1.0 };
    let side = (mid.0 + (end.0 - mid.0) * 0.15, lerp(mid.1, end.1, 0.55));
    const LATE: f32 = 0.42;
    unsafe {
        let k = |s: f32| (from.w / p.w * base.M11 * s).min(1.0);
        let Some(full) = paint(pen, p, k(1.0)) else { return };
        let Some(half) = paint(pen, p, k(0.4)) else { return };
        // one brush for all of them
        let Ok(light) = pen.dc.CreateSolidColorBrush(&col(C::w(1.0)), None) else { return };
        // the ones that are on their way lie on top
        for flying in [false, true] {
            for i in 0..(nx * ny) as u32 {
                let (gx, gy) = ((i % nx as u32) as f32, (i / nx as u32) as f32);
                let (x, y) = (from.x + (gx + 0.5) * cw, from.y + (gy + 0.5) * ch);
                let (n0, n1) = (noise(i), noise(i + 7919));
                let (dx, dy) = (x - mid.0, y - mid.1);
                // the middle goes first and pulls the rest behind it
                let wait = dx.hypot(dy) / far * 0.96 + n0 * 0.04;
                let u = part(t, wait * LATE, wait * LATE + 1.0 - LATE);
                if (u > 0.0) != flying || u >= 1.0 {
                    continue;
                }
                let turn = way * bend * 3.8 * u.powf(1.25);
                let near = (1.0 - smooth(u)) * (1.0 + 0.05 * (n1 - 0.5) * (u * 8.0).sin());
                let (c, z) = (turn.cos() * near, turn.sin() * near);
                let o = curve(mid, side, end, u.powf(1.7));
                let q = (o.0 + dx * c - dy * z, o.1 + dx * z + dy * c);
                let s = lerp(1.0, (to.w * 0.3 / cw).min(1.0), smooth(u));
                let grow = if u > 0.0 { 0.0 } else { 0.4 / base.M11 };
                let soft = cw.min(ch) * 0.5 * smooth(u * 1.8);
                let m = Matrix3x2::rotation((turn + (n1 - 0.5) * 1.2 * bend * u).to_degrees()) * Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: q.0, M32: q.1 };
                let (b, bx, by) = if s < 0.5 { &half } else { &full };
                b.SetOpacity(pen.alpha * (1.0 - smooth(part(u, 0.9, 1.0))));
                let (sx, sy) = (from.w / p.w, from.h / p.h);
                b.SetTransform(&Matrix3x2 { M11: sx * bx, M12: 0.0, M21: 0.0, M22: sy * by, M31: from.x - x, M32: from.y - y });
                pen.dc.SetTransform(&(m * base));
                let r = R::mid(0.0, 0.0, cw, ch).grow(grow);
                // those that wait are plain boxes, that is a lot less work
                if soft < 0.05 { pen.dc.FillRectangle(&px(r), b) } else { pen.dc.FillRoundedRectangle(&round(r, soft), b) }
                if u > 0.02 {
                    // turning away from the light and back
                    let l = (turn * 1.5 + n0 * 2.0).sin() * smooth(u * 3.0) * (1.0 - u);
                    let c = if l > 0.0 { C::w(0.22 * l) } else { C::k(-0.30 * l) };
                    // too weak to see
                    if c.3 > 0.02 {
                        light.SetColor(&col(c.a(pen.alpha)));
                        pen.dc.FillRoundedRectangle(&round(r, soft), &light);
                    }
                }
            }
        }
        pen.dc.SetTransform(&base);
    }
}

// a little window for the examples in the settings
pub fn sample(g: &Gfx, w: u32, h: u32, light: bool, accent: C) -> Option<Pic> {
    unsafe {
        let dc = g.dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).ok()?;
        let b = blank(&dc, w, h).ok()?;
        dc.SetTarget(&b);
        dc.BeginDraw();
        dc.Clear(None);
        let fill = |x: f32, y: f32, w: f32, h: f32, r: f32, c: C| {
            if let Ok(b) = dc.CreateSolidColorBrush(&col(c), None) {
                dc.FillRoundedRectangle(&round(R::new(x, y, w, h), r), &b);
            }
        };
        let (fw, fh) = (w as f32, h as f32);
        let u = fh / 100.0;
        let (body, ink) = if light { (C::hex(0xf6f7f9), C::hex(0x1c2026)) } else { (C::hex(0x23262d), C::hex(0xf2f4f7)) };
        fill(0.0, 0.0, fw, fh, 4.0 * u, body);
        fill(0.0, 13.0 * u, fw * 0.27, fh - 17.0 * u, 0.0, ink.a(0.05));
        for i in 0..3 {
            fill(fw - (8.0 + 8.0 * i as f32) * u, 5.0 * u, 3.4 * u, 3.4 * u, 1.7 * u, ink.a(0.45));
        }
        fill(5.0 * u, 5.0 * u, 24.0 * u, 3.4 * u, 1.7 * u, ink.a(0.6));
        for i in 0..5 {
            let y = (20.0 + 10.0 * i as f32) * u;
            if i == 1 {
                fill(4.0 * u, y - 3.0 * u, fw * 0.27 - 8.0 * u, 9.4 * u, 2.5 * u, accent.a(0.9));
            }
            fill(8.0 * u, y, (18.0 + (i * 7 % 11) as f32) * u, 3.2 * u, 1.6 * u, if i == 1 { body } else { ink.a(0.4) });
        }
        let (x, cw) = (fw * 0.27 + 6.0 * u, fw * 0.73 - 12.0 * u);
        fill(x, 19.0 * u, cw, 34.0 * u, 3.0 * u, accent.a(0.85));
        fill(x + cw * 0.08, 28.0 * u, cw * 0.42, 4.4 * u, 2.2 * u, body);
        fill(x + cw * 0.08, 36.0 * u, cw * 0.28, 3.2 * u, 1.6 * u, body.a(0.7));
        for i in 0..3 {
            let w = (cw - 8.0 * u) / 3.0;
            let x = x + i as f32 * (w + 4.0 * u);
            fill(x, 58.0 * u, w, 34.0 * u, 3.0 * u, ink.a(0.09));
            fill(x + 3.0 * u, 80.0 * u, w * 0.6, 3.0 * u, 1.5 * u, ink.a(0.45));
            fill(x + 3.0 * u, 62.0 * u, w - 6.0 * u, 14.0 * u, 2.0 * u, [C::hex(0xff9f5a), C::hex(0x5ac8a8), C::hex(0xb58cff)][i].a(0.85));
        }
        dc.EndDraw(None, None).ok()?;
        dc.SetTarget(None);
        Pic::new(g, b).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_trip_starts_and_ends_in_place() {
        for how in 0..3 {
            assert!(pace(0.0, how).abs() < 1e-5 && (pace(1.0, how) - 1.0).abs() < 1e-5);
            let v: Vec<f32> = (0..=50).map(|i| pace(i as f32 / 50.0, how)).collect();
            assert!(v.windows(2).all(|w| w[1] >= w[0]), "{how}");
        }
        let (from, to) = (R::new(100.0, 50.0, 900.0, 600.0), R::new(500.0, 900.0, 40.0, 40.0));
        let f = Funnel { from, to, t: 0.0, open: 0.0, bend: 1.0 };
        assert!((f.row(0.0) - 50.0).abs() < 0.01 && (f.row(1.0) - 650.0).abs() < 0.01 && f.edges(300.0) == (100.0, 1000.0));
        let f = Funnel { t: 1.0, open: 1.0, ..f };
        assert!((f.row(0.0) - 920.0).abs() < 0.01 && (f.row(1.0) - 920.0).abs() < 0.01);
        assert!((f.edges(920.0).0 - 500.0).abs() < 0.01);
    }
    #[test]
    fn rows_never_overtake() {
        for bend in [0.0, 0.5, 1.0, 1.6] {
            for i in 0..=40 {
                let t = i as f32 / 40.0;
                let f = Funnel { from: R::new(0.0, 0.0, 800.0, 500.0), to: R::new(300.0, 700.0, 40.0, 40.0), t, open: 1.0, bend };
                assert!((0..100).all(|v| f.row(v as f32 / 100.0) <= f.row((v + 1) as f32 / 100.0) + 0.001), "{bend} {t}");
            }
        }
    }
}

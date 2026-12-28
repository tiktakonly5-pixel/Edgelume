#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C(pub f32, pub f32, pub f32, pub f32);

impl C {
    pub const fn hex(v: u32) -> C {
        C(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0)
    }
    pub const fn hexa(v: u32, a: f32) -> C {
        let c = C::hex(v);
        C(c.0, c.1, c.2, a)
    }
    pub const fn w(a: f32) -> C {
        C(1.0, 1.0, 1.0, a)
    }
    pub const fn k(a: f32) -> C {
        C(0.0, 0.0, 0.0, a)
    }
    pub fn a(self, m: f32) -> C {
        C(self.0, self.1, self.2, self.3 * m)
    }
    pub fn mix(self, o: C, t: f32) -> C {
        C(lerp(self.0, o.0, t), lerp(self.1, o.1, t), lerp(self.2, o.2, t), lerp(self.3, o.3, t))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> R {
        R { x, y, w, h }
    }
    pub fn mid(cx: f32, cy: f32, w: f32, h: f32) -> R {
        R { x: cx - w / 2.0, y: cy - h / 2.0, w, h }
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn r(&self) -> f32 {
        self.x + self.w
    }
    pub fn b(&self) -> f32 {
        self.y + self.h
    }
    pub fn grow(&self, d: f32) -> R {
        R { x: self.x - d, y: self.y - d, w: (self.w + 2.0 * d).max(0.0), h: (self.h + 2.0 * d).max(0.0) }
    }
    pub fn shift(&self, dx: f32, dy: f32) -> R {
        R { x: self.x + dx, y: self.y + dy, ..*self }
    }
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.r() && p.1 >= self.y && p.1 < self.b()
    }
    pub fn scale_at(&self, s: f32, ox: f32, oy: f32) -> R {
        R { x: ox + (self.x - ox) * s, y: oy + (self.y - oy) * s, w: self.w * s, h: self.h * s }
    }
}

// how round the corners of a box are: left upper, right upper, right lower, left lower
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rad(pub [f32; 4]);

impl From<f32> for Rad {
    fn from(v: f32) -> Rad {
        Rad([v; 4])
    }
}

impl Rad {
    pub fn most(&self) -> f32 {
        self.0.iter().copied().fold(0.0, f32::max)
    }
    pub fn even(&self) -> bool {
        self.0.iter().all(|v| *v == self.0[0])
    }
    pub fn more(&self, d: f32) -> Rad {
        Rad(self.0.map(|v| (v + d).max(0.0)))
    }
    pub fn times(&self, k: f32) -> Rad {
        Rad(self.0.map(|v| v * k))
    }
    // two corners on one side can't be longer than that side
    pub fn fit(&self, w: f32, h: f32) -> Rad {
        let [a, b, c, d] = self.0.map(|v| v.max(0.0));
        let k = [(a + b, w), (d + c, w), (a + d, h), (b + c, h)].iter().fold(1.0f32, |k, (sum, side)| if *sum > *side { k.min(side / sum) } else { k });
        Rad([a * k, b * k, c * k, d * k])
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
}

// speed in Hz, damping 1.0 = no bounce
#[derive(Clone, Copy)]
pub struct Feel(pub f32, pub f32);
pub const SNAP: Feel = Feel(5.2, 1.0);
pub const SOFT: Feel = Feel(3.0, 1.0);
pub const SLIDE: Feel = Feel(2.9, 0.86);
pub const POP: Feel = Feel(3.4, 0.72);
pub const BOUNCE: Feel = Feel(2.6, 0.5);

thread_local! {
    // how fast everything moves, and how much it swings
    pub static MOVE: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((1.0, 0.0)) };
}

impl Spring {
    pub fn at(x: f32) -> Spring {
        Spring { x, v: 0.0 }
    }
    // returns true while still moving
    pub fn step(&mut self, target: f32, feel: Feel, dt: f32) -> bool {
        let d = self.x - target;
        if d.abs() < 0.004 && self.v.abs() < 0.08 {
            self.x = target;
            self.v = 0.0;
            return false;
        }
        let (fast, swing) = MOVE.get();
        let dt = dt * fast;
        let w = std::f32::consts::TAU * feel.0;
        let z = feel.1 * (1.0 - 0.6 * swing);
        if z < 0.999 {
            let wd = w * (1.0 - z * z).sqrt();
            let e = (-z * w * dt).exp();
            let (s, c) = (wd * dt).sin_cos();
            let k = (self.v + z * w * d) / wd;
            self.x = target + e * (d * c + k * s);
            self.v = e * ((k * wd - z * w * d) * c - (d * wd + z * w * k) * s);
        } else {
            let e = (-w * dt).exp();
            let k = self.v + w * d;
            self.x = target + e * (d + k * dt);
            self.v = e * (self.v - w * k * dt);
        }
        true
    }
}

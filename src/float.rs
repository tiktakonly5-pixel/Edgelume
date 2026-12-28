// A glass window of its own, away from the bar: the window switcher and notifications live in one
use crate::{bar::*, blur::Blur, custom::*, geom::*, gfx::*, icons::*, theme::*, thumbs::*, ui::*, Ev};
use std::time::Instant;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Threading::WaitForSingleObject,
        UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub struct Float {
    pub hwnd: HWND,
    pub surf: Surface,
    pub ui: Ui,
    pub thumbs: Thumbs,
    pub mon: RECT,
    // real pixels on the desktop
    pub at: (i32, i32),
    pub on: bool,
    pub dirty: bool,
    pub ready: bool,
    pub last: Instant,
    blur: Blur,
}

impl Float {
    pub fn new(sh: &Shared) -> Result<Float> {
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let blur = Blur::new(&sh.g, RECT::default());
        let hwnd = crate::window(w!("EdgelumeFloat"), ex, RECT::default());
        let surf = Surface::new(&sh.g, hwnd, 8, 8)?;
        let ui = Ui::new(Pen::new(&sh.g, &surf.dc), 1.0);
        Ok(Float { hwnd, surf, ui, thumbs: Thumbs::default(), mon: RECT::default(), at: (0, 0), on: false, dirty: false, ready: false, last: Instant::now(), blur })
    }

    // the screen it shows up on. Returns its size as if it had 96 dpi
    pub fn choose(&mut self, m: HMONITOR) -> (f32, f32) {
        unsafe {
            let m = if m.is_invalid() { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) } else { m };
            let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            self.mon = i.rcMonitor;
            // one row less, or it would look like a program in full screen
            self.blur.room = RECT { top: self.mon.top + 1, ..self.mon };
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            self.ui.scale = crate::scale_of(x);
        }
        let k = self.ui.scale;
        ((self.mon.right - self.mon.left) as f32 / k, (self.mon.bottom - self.mon.top) as f32 / k)
    }

    // left upper corner on that screen and size
    pub fn place(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let k = self.ui.scale;
        let at = (self.mon.left + (x * k).round() as i32, self.mon.top + (y * k).round() as i32);
        let (w, h) = ((w * k).ceil() as u32, (h * k).ceil() as u32);
        if at == self.at && (w, h) == (self.surf.w, self.surf.h) {
            return;
        }
        self.at = at;
        let _ = self.surf.resize(w, h);
        if !crate::unseen() {
            unsafe {
                let _ = SetWindowPos(self.hwnd, None, at.0, at.1, w as i32, h as i32, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER);
            }
        }
    }

    // call it after something was drawn, so there is never an empty window
    pub fn show(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        if !on {
            self.blur.place(R::default(), 0.0, false);
            self.thumbs.clear(&self.surf);
            self.ui.left();
        }
        if crate::unseen() {
            return;
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        if on {
            self.raise();
        }
    }

    pub fn raise(&self) {
        if crate::unseen() || !self.on {
            return;
        }
        unsafe {
            let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, f);
            let _ = SetWindowPos(self.blur.hwnd, Some(self.hwnd), 0, 0, 0, 0, f);
        }
    }

    // is the screen ready for the next picture. A window that was hidden may never get to hear that
    pub fn free(&mut self) -> bool {
        // Take the signal even when nobody asks for it. Left over ones let pictures pile up
        // on the graphics card, and then everything else on the screen waits behind them
        while unsafe { WaitForSingleObject(self.surf.wait, 0) } == WAIT_OBJECT_0 {
            self.ready = true;
        }
        std::mem::take(&mut self.ready) || !self.on || self.last.elapsed().as_millis() > 150
    }

    pub fn begin(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().clamp(0.001, 0.033);
        self.last = now;
        self.dirty = false;
        self.ui.begin(dt);
        self.surf.begin();
    }
    pub fn end(&mut self) {
        self.surf.end(1);
        self.thumbs.end(&self.surf);
        self.ui.end(true);
        self.dirty |= self.ui.busy;
    }

    // the panel everything lies on, a = how much of it is there already
    // soft = the part with blur behind it
    pub fn glass(&mut self, th: &Theme, real: bool, r: R, soft: R, rad: Rad, a: f32) {
        slab(&self.ui.pen, th, r, rad, a, false);
        let m = self.ui.pen.at();
        let q = R::new(soft.x * m.M11 + m.M31 + self.at.0 as f32, soft.y * m.M22 + m.M32 + self.at.1 as f32, soft.w * m.M11, soft.h * m.M22);
        self.blur.place(q, rad.times(m.M11), th.glass && real && a > 0.45);
    }

    // live picture of a window in the area r. view = the panel around it
    pub fn picture(&mut self, src: isize, r: R, view: R, rad: f32) {
        live_picture(&mut self.thumbs, &self.surf, self.hwnd, &self.ui.pen, src, r, view, rad);
    }

    // true = it was for the mouse
    pub fn mouse(&mut self, e: &Ev) -> bool {
        let (x, y) = ((e.l.0 & 0xffff) as i16 as f32, ((e.l.0 >> 16) & 0xffff) as i16 as f32);
        match e.msg {
            WM_MOUSEMOVE => self.ui.moved(x, y),
            WM_MOUSELEAVE => self.ui.left(),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                self.ui.moved(x, y);
                self.ui.pressed();
                unsafe { SetCapture(self.hwnd) };
            }
            WM_LBUTTONUP => {
                self.ui.moved(x, y);
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.ui.released();
            }
            WM_RBUTTONUP => {
                self.ui.moved(x, y);
                self.ui.rclick = self.ui.hot.max(1);
            }
            WM_MBUTTONUP => self.ui.mclick = self.ui.hot,
            WM_MOUSEWHEEL => self.ui.wheel += (e.w.0 >> 16) as u16 as i16 as f32 / 120.0,
            WM_CHAR => self.ui.text.extend(char::from_u32(e.w.0 as u32)),
            WM_KEYDOWN => self.ui.keys.push(key_with_mods(e.w.0 as u16)),
            _ => return false,
        }
        self.dirty = true;
        true
    }

    pub fn close(&mut self) {
        self.show(false);
        unsafe {
            for h in [self.hwnd, self.blur.hwnd] {
                let _ = DestroyWindow(h);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn live_picture(t: &mut Thumbs, s: &Surface, dest: HWND, pen: &Pen, src: isize, r: R, view: R, rad: f32) {
    let m = pen.at();
    let px = |r: R| R::new(r.x * m.M11 + m.M31, r.y * m.M22 + m.M32, r.w * m.M11, r.h * m.M22);
    t.put(s, dest, src, px(r), px(view), rad * m.M11, pen.alpha);
}

// The small x of windows and notifications: a real square, red under the mouse
// how far the X has to move in, so that its box stays inside a very round corner
pub fn inset(r: Rad, room: f32) -> f32 {
    let k = if CORNER.get() == 1 { 0.4 } else { 0.293 };
    (r.0[1] * k - room).max(0.0).round()
}

pub fn cross(ui: &mut Ui, th: &Theme, k: u64, cx: f32, cy: f32, ink: f32) -> bool {
    let r = ui.pen.snap(R::mid(cx, cy, CROSS, CROSS));
    ui.hit(k, r);
    let (h, p) = (ui.hover(k), ui.press(k));
    ui.pen.fill(r, edge(th, CROSS), th.shut.a(h).mix(th.shut.mix(C::k(1.0), 0.13).a(h), p));
    x_mark(&mut ui.pen, th, r, th.text.a(ink).mix(if glow_of(th.shut) > 0.5 { C::k(1.0) } else { C::w(1.0) }, h));
    ui.clicked(k)
}
pub fn x_mark(p: &mut Pen, th: &Theme, r: R, c: C) {
    p.icon_w(CLOSE, r.cx(), r.cy(), r.h * th.v(K::ShutSize), th.v(K::ShutLine), c);
}
// corners of small square buttons
pub fn edge(th: &Theme, size: f32) -> f32 {
    th.v(K::ShutR) * size / CROSS
}
pub const CROSS: f32 = 30.0;

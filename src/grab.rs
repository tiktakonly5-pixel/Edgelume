// Freezes the picture on all screens, so text, a colour or an area can be taken from it
use crate::{apps, geom::*, gfx::*, icons::*, pics::*, ui::*, wallpaper::*};
use std::{
    rc::Rc,
    sync::mpsc::*,
    time::Instant,
};
use windows::{
    core::*,
    Graphics::Imaging::*,
    Media::Ocr::*,
    Storage::Streams::DataWriter,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::ID2D1Bitmap1, Dwm::*, Gdi::*},
        System::Com::*,
        System::Threading::*,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Text,
    Colour,
    Shot,
}

pub enum Got {
    Nothing,
    Text(String),
    Colour(u32),
    Shot(Rgba),
}

pub struct Grab {
    tool: Tool,
    pub surf: Surface,
    pub ui: Ui,
    shot: Rgba,
    // the picture on the graphics card
    bmp: Option<ID2D1Bitmap1>,
    // windows from front to back, and every screen
    wins: Vec<R>,
    mons: Vec<(R, f32)>,
    from: Option<(f32, f32)>,
    x: [Spring; 4],
    born: Spring,
    last: Instant,
    reading: Option<(Receiver<String>, R)>,
    since: Instant,
    pub got: Option<Got>,
}

const INK: C = C::hexa(0x101012, 0.94);

impl Grab {
    pub fn new(g: &Rc<Gfx>, h: HWND, tool: Tool, shot: Rgba, wins: Vec<R>, mons: Vec<(R, f32)>) -> Result<Grab> {
        let surf = Surface::new(g, h, shot.w, shot.h)?;
        let ui = Ui::new(Pen::new(g, &surf.dc), 1.0);
        let bmp = g.bitmap(&shot.px, shot.w, shot.h);
        let now = Instant::now();
        Ok(Grab { tool, surf, ui, shot, bmp, wins, mons, from: None, x: [Spring::at(0.0); 4], born: Spring::at(0.0), last: now, reading: None, since: now, got: None })
    }

    fn all(&self) -> R {
        R::new(0.0, 0.0, self.shot.w as f32, self.shot.h as f32)
    }
    fn mon(&self, p: (f32, f32)) -> (R, f32) {
        self.mons.iter().find(|m| m.0.has(p)).or(self.mons.first()).copied().unwrap_or((self.all(), 1.0))
    }
    // the area that would be taken now
    fn area(&self, m: (f32, f32)) -> R {
        if let Some((_, r)) = &self.reading {
            return *r;
        }
        if let Some(f) = self.from.filter(|f| (f.0 - m.0).abs().max((f.1 - m.1).abs()) > 4.0) {
            let (x, y) = (f.0.min(m.0), f.1.min(m.1));
            return meet(R::new(x, y, (f.0 - m.0).abs(), (f.1 - m.1).abs()), self.all());
        }
        let s = self.mon(m).0;
        self.wins.iter().find(|w| w.has(m)).map(|w| meet(*w, s)).filter(|w| w.w > 20.0 && w.h > 20.0).unwrap_or(s)
    }

    pub fn press(&mut self) {
        if self.reading.is_none() {
            self.from = Some(self.ui.mouse_at());
        }
    }
    pub fn release(&mut self) {
        let m = self.ui.mouse_at();
        if self.from.is_none() || self.reading.is_some() {
            return;
        }
        let r = self.area(m);
        self.from = None;
        match self.tool {
            Tool::Colour => self.got = Some(Got::Colour(self.colour(m))),
            Tool::Shot => self.got = Some(Got::Shot(cut(&self.shot, r.x as u32, r.y as u32, r.w as u32, r.h as u32))),
            Tool::Text => {
                let p = cut(&self.shot, r.x as u32, r.y as u32, r.w as u32, r.h as u32);
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    unsafe {
                        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    }
                    let _ = tx.send(read(&p).unwrap_or_default());
                });
                self.reading = Some((rx, r));
                self.since = Instant::now();
            }
        }
    }
    pub fn key(&mut self, k: u16) {
        let mut m = self.ui.mouse_at();
        match VIRTUAL_KEY(k) {
            VK_ESCAPE => self.got = Some(Got::Nothing),
            VK_RETURN | VK_SPACE => {
                self.from = Some(m);
                self.release();
            }
            // one pixel at a time
            v @ (VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) => {
                match v {
                    VK_LEFT => m.0 -= 1.0,
                    VK_RIGHT => m.0 += 1.0,
                    VK_UP => m.1 -= 1.0,
                    _ => m.1 += 1.0,
                }
                self.ui.moved(m.0, m.1);
                if !crate::testing() {
                    unsafe {
                        let _ = SetCursorPos(GetSystemMetrics(SM_XVIRTUALSCREEN) + m.0 as i32, GetSystemMetrics(SM_YVIRTUALSCREEN) + m.1 as i32);
                    }
                }
            }
            _ => {}
        }
    }

    fn colour(&self, m: (f32, f32)) -> u32 {
        let (x, y) = ((m.0.max(0.0) as u32).min(self.shot.w - 1), (m.1.max(0.0) as u32).min(self.shot.h - 1));
        let p = &self.shot.px[((y * self.shot.w + x) * 4) as usize..];
        (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32
    }

    pub fn frame(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().clamp(0.001, 0.033);
        self.last = now;
        if let Some((rx, _)) = &self.reading {
            if let Ok(s) = rx.try_recv() {
                self.got = Some(Got::Text(s));
            }
        }
        self.ui.scale = 1.0;
        self.ui.begin(dt);
        self.surf.begin();
        let all = self.all();
        if let Some(b) = &self.bmp {
            self.ui.pen.pixels(b, all, all);
        }
        self.born.step(1.0, Feel(4.5, 1.0), dt);
        let a = self.born.x.clamp(0.0, 1.0);
        let m = self.ui.mouse_at();
        let (mon, k) = self.mon(m);
        if self.tool == Tool::Colour {
            self.loupe(m, mon, k, a);
        } else {
            let to = self.area(m);
            let to = [to.x, to.y, to.r(), to.b()];
            // glides from window to window, but follows the hand at once
            let free = self.from.is_none() && self.reading.is_none();
            for (s, t) in self.x.iter_mut().zip(to) {
                if free && self.born.x > 0.03 {
                    s.step(t, Feel(5.5, 1.0), dt);
                } else {
                    *s = Spring::at(t);
                }
            }
            let [x0, y0, x1, y1] = self.x.map(|s| s.x.round());
            let r = R::new(x0, y0, x1 - x0, y1 - y0);
            let p = &self.ui.pen;
            let veil = C::k(0.46 * a);
            for q in [R::new(0.0, 0.0, all.w, r.y), R::new(0.0, r.b(), all.w, all.h - r.b()), R::new(0.0, r.y, r.x, r.h), R::new(r.r(), r.y, all.w - r.r(), r.h)] {
                if q.w > 0.0 && q.h > 0.0 {
                    p.fill(q, 0.0, veil);
                }
            }
            let w = (1.6 * k).round().max(1.0);
            p.stroke(r.grow(w), 0.0, w, C::w(0.92 * a));
            if self.reading.is_some() {
                let q = R::mid(r.cx(), r.cy(), 64.0 * k, 34.0 * k);
                self.ui.pen.fill(q, 17.0 * k, INK);
                self.ui.pen.push(k, 0.0, 0.0, 0.0, 0.0);
                crate::panel::waiting(&mut self.ui, q.cx() / k, q.cy() / k, C::w(1.0), self.since);
                self.ui.pen.pop();
            } else {
                let s = format!("{:.0} × {:.0}", r.w, r.h);
                let w = self.ui.pen.tw(&s, 12.0 * k, 600) + 20.0 * k;
                let y = if r.b() + 40.0 * k < mon.b() { r.b() + 22.0 * k } else { r.b() - 22.0 * k };
                let x = (r.r() - w / 2.0).clamp(mon.x + w / 2.0 + 6.0, mon.r() - w / 2.0 - 6.0);
                let q = R::mid(x, y, w, 26.0 * k);
                self.ui.pen.fill(q, 8.0 * k, INK.a(a));
                self.ui.pen.text(&s, q.cx(), q.cy(), 12.0 * k, 600, C::w(a), Al::M);
            }
        }
        // what to do, at the top of the screen in use
        if self.reading.is_none() {
            let (d, s) = match self.tool {
                Tool::Text => (SCAN, "Drag over the text you want, or click a whole window"),
                Tool::Shot => (CROP, "Drag over an area, or click a whole window"),
                Tool::Colour => (DROPPER, "Click to copy the colour, arrow keys move one pixel"),
            };
            let (n, e) = (self.ui.pen.tw(s, 13.0 * k, 500), self.ui.pen.tw("Esc", 11.0 * k, 600) + 14.0 * k);
            let w = 44.0 * k + n + 14.0 * k + e + 10.0 * k;
            // out of the way when the mouse comes close
            let near = m.1 < mon.y + 110.0 * k && (m.0 - mon.cx()).abs() < w / 2.0 + 60.0 * k;
            let v = self.ui.go(id("grab-hint"), if near { 0.0 } else { 1.0 }, SNAP) * a;
            let q = R::mid(mon.cx().round(), mon.y + 44.0 * k - 16.0 * k * (1.0 - v), w, 42.0 * k);
            let p = &mut self.ui.pen;
            p.shadow(q, 14.0 * k, 22.0 * k, 6.0 * k, 0.6 * v);
            p.fill(q, 14.0 * k, INK.a(v));
            p.stroke(q, 14.0 * k, 1.0, C::w(0.14 * v));
            p.icon(d, q.x + 24.0 * k, q.cy(), 17.0 * k, C::w(v));
            p.text(s, q.x + 44.0 * k, q.cy(), 13.0 * k, 500, C::w(v), Al::L);
            let b = R::new(q.r() - 10.0 * k - e, q.cy() - 11.0 * k, e, 22.0 * k);
            p.fill(b, 7.0 * k, C::w(0.15 * v));
            p.text("Esc", b.cx(), b.cy(), 11.0 * k, 600, C::w(0.8 * v), Al::M);
        }
        self.surf.end(1);
        self.ui.end(true);
    }

    // the pixels around the mouse, big enough to see each one
    fn loupe(&mut self, m: (f32, f32), mon: R, k: f32, a: f32) {
        const N: f32 = 13.0;
        let cell = (11.0 * k).round();
        let side = cell * N;
        let (w, h) = (side, side + 44.0 * k);
        let off = 26.0 * k;
        // on the other side of the mouse near the edges
        let x = if m.0 + off + w < mon.r() - 6.0 { m.0 + off } else { m.0 - off - w };
        let y = if m.1 + off + h < mon.b() - 6.0 { m.1 + off } else { m.1 - off - h };
        let r = R::new(x.round(), y.round(), w, h);
        let rad = 16.0 * k;
        let c = self.colour(m);
        let p = &self.ui.pen;
        p.shadow(r, rad, 24.0 * k, 8.0 * k, 0.8 * a);
        p.fill(r, rad, C::hexa(0x101012, a));
        p.clip_round(r, rad);
        let (px, py) = (m.0.floor(), m.1.floor());
        if let Some(b) = &self.bmp {
            let half = (N - 1.0) / 2.0;
            p.pixels(b, R::new(r.x, r.y, side, side), R::new(px - half, py - half, N, N));
        }
        for i in 1..N as i32 {
            let d = i as f32 * cell;
            p.fill(R::new(r.x + d, r.y, 1.0, side), 0.0, C::k(0.10));
            p.fill(R::new(r.x, r.y + d, side, 1.0), 0.0, C::k(0.10));
        }
        let q = R::mid(r.x + side / 2.0, r.y + side / 2.0, cell, cell);
        p.stroke(q.grow(2.0 * k), 0.0, 2.0 * k, C::k(0.75));
        p.stroke(q.grow(1.0 * k), 0.0, 1.5 * k, C::w(1.0));
        p.unclip_round();
        let y = r.y + side + 22.0 * k;
        let s = R::mid(r.x + 24.0 * k, y, 20.0 * k, 20.0 * k);
        p.fill(s, 6.0 * k, C::hex(c));
        p.stroke(s, 6.0 * k, 1.0, C::w(0.3));
        p.text(&crate::tools::hex(c), r.x + 42.0 * k, y, 14.0 * k, 600, C::w(1.0), Al::L);
        p.stroke(r, rad, 1.0, C::w(0.22 * a));
    }
}

fn meet(a: R, b: R) -> R {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    R::new(x, y, (a.r().min(b.r()) - x).max(0.0), (a.b().min(b.b()) - y).max(0.0))
}

// everything on all screens as one picture
fn screen(x: i32, y: i32, w: i32, h: i32) -> Option<Rgba> {
    unsafe {
        let dc = GetDC(None);
        let mem = CreateCompatibleDC(Some(dc));
        let mut bits = std::ptr::null_mut();
        let i = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let b = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(mem, b.into());
        let ok = BitBlt(mem, 0, 0, w, h, Some(dc), x, y, SRCCOPY | CAPTUREBLT).is_ok();
        let mut px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        SelectObject(mem, old);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, dc);
        ok.then_some(Rgba { w: w as u32, h: h as u32, px })
    }
}

fn windows(x: i32, y: i32) -> Vec<R> {
    let mut v = vec![];
    unsafe {
        let mut h = GetTopWindow(None);
        while let Ok(w) = h {
            let own = matches!(apps::class(w).as_str(), "EdgelumeBar" | "EdgelumePart" | "EdgelumeGrab" | "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd");
            let ex = WINDOW_EX_STYLE(GetWindowLongW(w, GWL_EXSTYLE) as u32);
            if !own && IsWindowVisible(w).as_bool() && !IsIconic(w).as_bool() && !apps::cloaked(w) && !ex.contains(WS_EX_TRANSPARENT) {
                let mut r = RECT::default();
                if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, 16).is_ok() {
                    v.push(R::new((r.left - x) as f32, (r.top - y) as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32));
                }
            }
            h = GetWindow(w, GW_HWNDNEXT);
        }
    }
    v
}

// takes over all screens until something was picked
pub fn go(g: &Rc<Gfx>, tool: Tool) -> Got {
    if crate::dry(&format!("tool {tool:?}")) {
        return Got::Nothing;
    }
    unsafe {
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        let Some(shot) = screen(x, y, w, h) else { return Got::Nothing };
        let mons = crate::monitors()
            .iter()
            .map(|(m, r, _)| {
                let (mut dx, mut dy) = (96, 96);
                let _ = GetDpiForMonitor(*m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                (R::new((r.left - x) as f32, (r.top - y) as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32), crate::scale_of(dx))
            })
            .collect();
        let before = GetForegroundWindow();
        let wins = windows(x, y);
        let hwnd = crate::window(w!("EdgelumeGrab"), WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, RECT { left: x, top: y, right: x + w, bottom: y + h });
        SetClassLongPtrW(hwnd, GCLP_HCURSOR, LoadCursorW(None, IDC_CROSS).unwrap_or_default().0 as isize);
        let Ok(mut s) = Grab::new(g, hwnd, tool, shot, wins, mons) else {
            let _ = DestroyWindow(hwnd);
            return Got::Nothing;
        };
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        s.ui.moved((p.x - x) as f32, (p.y - y) as f32);
        s.frame();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], std::mem::size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(hwnd);
        let (mut keep, mut quit) = (vec![], false);
        while s.got.is_none() && !quit {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                quit |= m.message == WM_QUIT;
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            for e in crate::events() {
                if e.hwnd != hwnd {
                    // for the bar, when it is its turn again
                    keep.push(e);
                    continue;
                }
                let at = ((e.l.0 & 0xffff) as i16 as f32, ((e.l.0 >> 16) & 0xffff) as i16 as f32);
                match e.msg {
                    WM_MOUSEMOVE => s.ui.moved(at.0, at.1),
                    WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                        s.ui.moved(at.0, at.1);
                        SetCapture(hwnd);
                        s.press();
                    }
                    WM_LBUTTONUP => {
                        s.ui.moved(at.0, at.1);
                        s.release();
                        let _ = ReleaseCapture();
                    }
                    WM_RBUTTONUP => s.got = Some(Got::Nothing),
                    WM_KEYDOWN => s.key(e.w.0 as u16),
                    // another window came to the front
                    WM_KILLFOCUS if s.since.elapsed().as_millis() > 400 && s.reading.is_none() => s.got = Some(Got::Nothing),
                    _ => {}
                }
            }
            if g.lost.get() {
                break;
            }
            WaitForSingleObject(s.surf.wait, 50);
            s.frame();
        }
        let got = s.got.take().unwrap_or(Got::Nothing);
        drop(s);
        let _ = SetForegroundWindow(before);
        let _ = DestroyWindow(hwnd);
        crate::EVENTS.with_borrow_mut(|v| v.splice(0..0, keep).for_each(drop));
        if quit {
            PostQuitMessage(0);
        }
        got
    }
}

// Pictures\Screenshots, where Windows puts its own
pub fn save(p: &Rgba) -> Option<String> {
    let b = png(p).ok()?;
    if crate::dry("save screenshot") {
        return None;
    }
    let dir = unsafe {
        let d = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_CREATE, None).or_else(|_| SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None)).ok()?;
        let s = d.to_string().ok();
        CoTaskMemFree(Some(d.0 as _));
        s?
    };
    let t = crate::widgets::now();
    let name = format!("Screenshot {}-{:02}-{:02} {:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    let f = (0..50).map(|i| format!("{dir}\\{name}{}.png", if i == 0 { String::new() } else { format!(" ({i})") })).find(|f| !std::path::Path::new(f).exists())?;
    std::fs::write(&f, b).ok()?;
    Some(f)
}

// the text in a picture, read by Windows itself
pub fn read(p: &Rgba) -> Result<String> {
    // letters on a screen are small for it, twice the size gives far better results
    let most = OcrEngine::MaxImageDimension()?.min(9000);
    let k = if p.w.max(p.h) * 2 + 100 < most && p.w as u64 * p.h as u64 <= 6_000_000 { 2 } else { 1 };
    let (px, w, h) = ready(p, k);
    let d = DataWriter::new()?;
    d.WriteBytes(&px)?;
    let s = SoftwareBitmap::CreateCopyFromBuffer(&d.DetachBuffer()?, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
    let r = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&s)?.join()?;
    let mut rows: Vec<(R, String)> = vec![];
    for l in r.Lines()? {
        let mut b: Option<R> = None;
        for w in l.Words()? {
            let q = w.BoundingRect()?;
            let q = R::new(q.X, q.Y, q.Width, q.Height);
            b = Some(b.map_or(q, |b| R::new(b.x.min(q.x), b.y.min(q.y), b.r().max(q.r()) - b.x.min(q.x), b.b().max(q.b()) - b.y.min(q.y))));
        }
        let (Some(b), t) = (b, close(&l.Text()?.to_string())) else { continue };
        rows.push((b, t));
    }
    Ok(join(rows))
}

// It likes to tear a line in two where there is a bigger gap
fn join(rows: Vec<(R, String)>) -> String {
    let mut out: Vec<(R, String)> = vec![];
    for (b, t) in rows {
        let next = out.iter_mut().find(|(a, _)| {
            let h = a.h.min(b.h);
            let both = a.b().min(b.b()) - a.y.max(b.y);
            both > h * 0.5 && b.x > a.r() - h * 0.5 && b.x - a.r() < h * 2.2
        });
        match next {
            Some((a, s)) => {
                *s += " ";
                *s += &t;
                *a = R::new(a.x, a.y.min(b.y), b.r() - a.x, a.b().max(b.b()) - a.y.min(b.y));
            }
            None => out.push((b, t)),
        }
    }
    out.into_iter().map(|r| r.1).collect::<Vec<_>>().join("\r\n")
}

// k times as big, dark on light, with some empty space around
fn ready(p: &Rgba, k: u32) -> (Vec<u8>, u32, u32) {
    let pad = 12 * k;
    let (w, h) = (p.w * k + pad * 2, p.h * k + pad * 2);
    let light: Vec<u8> = p.px.chunks_exact(4).map(|c| ((c[0] as u32 * 77 + c[1] as u32 * 150 + c[2] as u32 * 29) >> 8) as u8).collect();
    let mean = light.iter().map(|v| *v as u64).sum::<u64>() / light.len().max(1) as u64;
    let flip = mean < 110;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    let at = |x: i32, y: i32| light[(y.clamp(0, p.h as i32 - 1) * p.w as i32 + x.clamp(0, p.w as i32 - 1)) as usize] as f32;
    for y in 0..h {
        let v = (y as f32 - pad as f32 + 0.5) / k as f32 - 0.5;
        let (y0, fy) = (v.floor() as i32, v - v.floor());
        for x in 0..w {
            let u = (x as f32 - pad as f32 + 0.5) / k as f32 - 0.5;
            let (x0, fx) = (u.floor() as i32, u - u.floor());
            let g = lerp(lerp(at(x0, y0), at(x0 + 1, y0), fx), lerp(at(x0, y0 + 1), at(x0 + 1, y0 + 1), fx), fy);
            let g = if flip { 255.0 - g } else { g } as u8;
            out.extend([g, g, g, 255]);
        }
    }
    (out, w, h)
}

// Chinese and Japanese have no spaces between their signs
fn close(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let wide = |c: Option<&char>| c.is_some_and(|c| matches!(*c as u32, 0x3000..=0x30ff | 0x3400..=0x9fff | 0xff00..=0xffef));
    (0..c.len()).filter(|i| !(c[*i] == ' ' && *i > 0 && wide(c.get(i - 1)) && wide(c.get(i + 1)))).map(|i| c[i]).collect()
}

#[cfg(debug_assertions)]
pub fn stage(g: &Rc<Gfx>, tool: &str, file: &str) -> Result<Grab> {
    let shot = decode(&wic()?, file, 8000)?;
    let k = crate::scale_of(96);
    let mons = vec![(R::new(0.0, 0.0, shot.w as f32, shot.h as f32), k)];
    let tool = match tool {
        "text" => Tool::Text,
        "colour" => Tool::Colour,
        _ => Tool::Shot,
    };
    Grab::new(g, HWND::default(), tool, shot, vec![R::new(300.0, 200.0, 900.0, 600.0), R::new(200.0, 100.0, 1700.0, 1000.0)], mons)
}
#[cfg(debug_assertions)]
impl Grab {
    pub fn play(&mut self, ms: u64) {
        let end = Instant::now() + std::time::Duration::from_millis(ms);
        while Instant::now() < end {
            self.frame();
            std::thread::sleep(std::time::Duration::from_millis(6));
        }
    }
    pub fn result(&self) -> String {
        match &self.got {
            None => "waiting".into(),
            Some(Got::Nothing) => "nothing".into(),
            Some(Got::Text(s)) => format!("text {s:?}"),
            Some(Got::Colour(c)) => format!("colour {}", crate::tools::hex(*c)),
            Some(Got::Shot(p)) => format!("picture {}x{}", p.w, p.h),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn torn_lines() {
        let l = |x, y, w, t: &str| (R::new(x, y, w, 20.0), t.to_string());
        // a small gap belongs together, the next column and the next line don't
        let v = vec![l(0.0, 0.0, 100.0, "let total"), l(130.0, 2.0, 80.0, "= 5"), l(500.0, 0.0, 80.0, "side"), l(0.0, 30.0, 90.0, "next")];
        assert_eq!(join(v), "let total = 5\r\nside\r\nnext");
    }
    #[test]
    fn spaces() {
        assert_eq!(close("日 本 語 is fun"), "日本語 is fun");
        assert_eq!(close("a b c"), "a b c");
    }
}

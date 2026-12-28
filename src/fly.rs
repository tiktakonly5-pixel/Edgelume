// Windows travel into their icon when they get minimized, and back out of it.
// A clear layer over the screen shows a picture of the window, the real one is hidden or shown behind that
use crate::{apps, bar::*, config::Config, float::Float, geom::*, gfx::*, thumbs::Thumbs, warp};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc::{channel, Receiver, TryRecvError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::ID2D1Bitmap1, Direct3D11::{ID3D11Device, ID3D11Texture2D}, Dwm::*, Gdi::*},
        Storage::Xps::*,
        UI::{Accessibility::*, HiDpi::*, WindowsAndMessaging::*},
    },
};

thread_local! {
    static ON: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    // window, away or back, whether we have to fight for the keyboard
    static WISH: RefCell<Vec<(isize, bool, bool)>> = const { RefCell::new(vec![]) };
    // the window on its way, and whether it goes away
    static HEAD: Cell<(isize, bool)> = const { Cell::new((0, false)) };
    static WENT: RefCell<Vec<isize>> = const { RefCell::new(vec![]) };
    // windows that took the mouse (true) or let go of it
    static HELD: RefCell<Vec<(isize, bool)>> = const { RefCell::new(vec![]) };
}

// true = it will be done here, with a picture of it on its way
pub fn ask(h: isize, away: bool, bring: bool) -> bool {
    let (out, back) = ON.get();
    if !(if away { out } else { back }) || away && fills(h) {
        return false;
    }
    WISH.with_borrow_mut(|v| v.push((h, away, bring)));
    true
}

// where a window is going right now, true = away
pub fn heads(h: isize) -> Option<bool> {
    let wish = WISH.with_borrow(|v| v.iter().rev().find(|w| w.0 == h).map(|w| w.1));
    wish.or_else(|| Some(HEAD.get()).filter(|j| j.0 == h).map(|j| j.1))
}

unsafe extern "system" fn on_mini(_: HWINEVENTHOOK, _: u32, h: HWND, what: i32, _: i32, _: u32, _: u32) {
    if what == 0 {
        WENT.with_borrow_mut(|v| v.push(h.0 as isize));
    }
}

unsafe extern "system" fn on_hold(_: HWINEVENTHOOK, e: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    let top = GetAncestor(h, GA_ROOT);
    HELD.with_borrow_mut(|v| v.push((top.0 as isize, e == EVENT_SYSTEM_CAPTURESTART)));
}

// is the mouse on the button that minimizes it
fn on_button(h: isize, r: &RECT) -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("EDGELUME_BUTTON").is_some() {
        return true;
    }
    let mut p = POINT::default();
    let mut hit = 0;
    unsafe {
        let _ = GetCursorPos(&mut p);
        let at = LPARAM(((p.y as i16 as u16 as isize) << 16) | p.x as i16 as u16 as isize);
        if SendMessageTimeoutW(HWND(h as _), WM_NCHITTEST, WPARAM(0), at, SMTO_ABORTIFHUNG | SMTO_BLOCK, 30, Some(&mut hit)).0 == 0 {
            return false;
        }
        // another window can lie over it
        if GetAncestor(WindowFromPoint(p), GA_ROOT).0 as isize != h {
            return false;
        }
        // Some programs draw their buttons themselves. And Windows calls most of its own button
        // the title when somebody else asks, it still counts with the narrow ones from long ago
        let z = zone(h, r);
        hit as u32 == HTMINBUTTON || (hit as u32 == HTCLIENT || hit as u32 == HTCAPTION) && p.x > z.left && p.x < z.right && p.y >= z.top && p.y < z.bottom
    }
}

// A tap on a touchpad presses and lets go at the same moment, that is too late to get ready.
// So a thread looks whether the mouse comes near the button. It sleeps longer the further away it is
static ZONE: Mutex<Option<RECT>> = Mutex::new(None);
static HOVER: AtomicBool = AtomicBool::new(false);
static WATCH: AtomicBool = AtomicBool::new(false);
static WAKE: AtomicIsize = AtomicIsize::new(0);

fn watch() {
    // tests say themselves where the mouse is
    if cfg!(debug_assertions) && std::env::var_os("EDGELUME_BUTTON").is_some() || WATCH.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        let mut old = POINT::default();
        // since when it lies still
        let mut still = Instant::now();
        loop {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            let zone = ZONE.lock().map(|z| *z).unwrap_or(None);
            let far = zone.map(|z| (z.left - p.x).max(p.x - z.right).max(z.top - p.y).max(p.y - z.bottom).max(0));
            if p != old {
                still = Instant::now();
            }
            // a mouse that was left there has nothing to say
            let rests = still.elapsed().as_secs() >= 8;
            let over = far == Some(0);
            if HOVER.swap(over, Ordering::Relaxed) != over || over && !rests {
                let _ = unsafe { PostMessageW(Some(HWND(WAKE.load(Ordering::Relaxed) as _)), WM_NULL, WPARAM(0), LPARAM(0)) };
            }
            let ms = match far {
                None => 150,
                Some(0) if !rests => 40,
                Some(_) if p == old => 120,
                Some(d) => (d / 6).clamp(15, 120),
            };
            old = p;
            std::thread::sleep(Duration::from_millis(ms as u64));
        }
    });
}
#[cfg(debug_assertions)]
pub fn pretend_hover(h: isize) {
    if std::env::var_os("EDGELUME_BUTTON").is_some() {
        HOVER.store(h != 0, Ordering::Relaxed);
    }
}

// where windows have their button to minimize
fn zone(h: isize, r: &RECT) -> RECT {
    let k = unsafe { GetDpiForWindow(HWND(h as _)) }.max(96) as i32;
    RECT { left: r.right - 160 * k / 96, top: r.top, right: r.right - 86 * k / 96, bottom: r.top + 48 * k / 96 }
}

fn wide(r: &RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}
fn screen(r: &RECT) -> (HMONITOR, RECT, RECT) {
    unsafe {
        let m = MonitorFromRect(r, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        (m, i.rcMonitor, i.rcWork)
    }
}

// what people see of it, on the desktop
fn place(h: isize) -> Option<RECT> {
    let h = HWND(h as _);
    let mut r = RECT::default();
    unsafe {
        if IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() {
            return None;
        }
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, 16).ok()?;
    }
    (wide(&r).0 > 60 && wide(&r).1 > 40).then_some(r)
}

// games and films in full screen are left alone
fn fills(h: isize) -> bool {
    place(h).is_some_and(|r| {
        let m = screen(&r).1;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    })
}

// where a minimized window will come back
fn home(h: isize) -> RECT {
    let (w, tall) = crate::thumbs::shape(h);
    let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe {
        let _ = GetWindowPlacement(HWND(h as _), &mut p);
    }
    let n = p.rcNormalPosition;
    let (_, m, work) = screen(&n);
    if p.flags.contains(WPF_RESTORETOMAXIMIZED) {
        return work;
    }
    // these numbers start at the free part of the screen, and count the invisible edge
    let edge = ((wide(&n).0 as f32 - w) / 2.0).max(0.0) as i32;
    let (x, y) = (n.left + edge + work.left - m.left, n.top + work.top - m.top);
    RECT { left: x, top: y, right: x + w as i32, bottom: y + tall as i32 }
}

// a picture in memory that can go to another thread
struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    px: *mut c_void,
    w: i32,
    h: i32,
}
unsafe impl Send for Dib {}
impl Dib {
    fn new(w: i32, h: i32) -> Option<Dib> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut px = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut px, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            Some(Dib { dc, bmp, old: SelectObject(dc, bmp.into()), px, w, h })
        }
    }
    fn data(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.px as *const u8, (self.w * self.h * 4) as usize) }
    }
    // a window that never drew anything has no picture
    fn empty(&self) -> bool {
        let d = self.data();
        let n = (d.len() / 4 / 997).max(1);
        d.chunks_exact(4).step_by(997).filter(|c| c[3] > 0).count() * 4 < n
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

// the picture of a window, on the graphics card already if that worked
enum Shot {
    Card(ID3D11Texture2D),
    Memory(Dib),
}
// Windows allows these two from any thread
struct Card(ID3D11Device);
unsafe impl Send for Card {}
unsafe impl Send for Shot {}
impl Shot {
    fn new(d: Dib, card: &Card) -> Option<Shot> {
        if d.empty() {
            return None;
        }
        Some(texture(&card.0, d.data(), d.w as u32, d.h as u32).map_or_else(|| Shot::Memory(d), Shot::Card))
    }
    fn bitmap(&self, g: &Gfx) -> Option<ID2D1Bitmap1> {
        match self {
            Shot::Card(t) => g.bitmap_of(t),
            Shot::Memory(d) => g.bitmap_bgr(d.data(), d.w as u32, d.h as u32),
        }
    }
}

#[derive(PartialEq)]
enum Step {
    // the picture is still being taken
    Look,
    Move,
    // the real window is coming, ours stays until it is there
    Land,
}

struct Job {
    win: isize,
    out: bool,
    bring: bool,
    // the real one is still open, below its picture
    open: bool,
    from: R,
    to: R,
    place: RECT,
    // the bar, it stays in front
    over: Option<HWND>,
    // how far, 0 to 1
    x: f32,
    step: Step,
    since: Instant,
    pic: Option<warp::Pic>,
    // pictures drawn while the live one is still there
    warm: u8,
    // the live one is on the screen
    seen: Arc<AtomicBool>,
    news: Receiver<Option<Shot>>,
}

// The mouse is on its button: a live picture waits behind the window, so there is no hole when it goes,
// and the picture for the way is there already
struct Early {
    win: isize,
    r: RECT,
    until: Instant,
    since: Instant,
    shot: Instant,
    seen: Arc<AtomicBool>,
    news: Receiver<Option<Shot>>,
    pic: Option<Shot>,
}
// an older picture could look different from what is in the window now
const FRESH: Duration = Duration::from_millis(700);

struct Layer {
    f: Float,
    // a window outside of every screen, only there to take pictures
    dark: HWND,
    stage: Surface,
    model: Thumbs,
}

#[derive(Default)]
pub struct Fly {
    l: Option<Layer>,
    job: Option<Job>,
    hook: HWINEVENTHOOK,
    hold: HWINEVENTHOOK,
    early: Option<Early>,
    // the mouse rests on the button for too long
    tired: bool,
    // the window that Windows doesn't animate right now, and where it is
    quiet: isize,
    spot: (isize, RECT),
    homes: HashMap<isize, RECT>,
    // when the last trip was over
    rested: Option<Instant>,
    // the picture of the window that went last, it looks the same when it comes back
    kept: Option<(isize, RECT, warp::Pic)>,
}

fn calm(h: isize, on: bool) -> bool {
    let v = BOOL(on as i32);
    h != 0 && unsafe { DwmSetWindowAttribute(HWND(h as _), DWMWA_TRANSITIONS_FORCEDISABLED, &v as *const _ as _, 4).is_ok() }
}

impl Fly {
    pub fn set(&mut self, c: &Config) {
        let test = cfg!(debug_assertions) && std::env::var_os("EDGELUME_TRACE").is_some();
        let on = c.fly > 0 && (!crate::dry_run() || test);
        ON.set((on, on && c.fly_back));
        unsafe {
            if on && self.hook.is_invalid() {
                self.hook = SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZESTART, None, Some(on_mini), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
                self.hold = SetWinEventHook(EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTUREEND, None, Some(on_hold), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            } else if !on && !self.hook.is_invalid() {
                let _ = UnhookWinEvent(std::mem::take(&mut self.hook));
                let _ = UnhookWinEvent(std::mem::take(&mut self.hold));
            }
        }
        if on {
            watch();
        } else {
            self.blind();
            self.hush(0);
        }
    }

    // Windows would play its own animation at the same time
    fn hush(&mut self, h: isize) -> bool {
        if h != self.quiet {
            calm(self.quiet, false);
            self.quiet = if calm(h, true) { h } else { 0 };
        }
        h == self.quiet
    }

    // the window in use changed or moved
    pub fn front(&mut self, sh: &Shared, h: isize) {
        if !ON.get().0 {
            return;
        }
        if self.l.is_none() {
            self.l = Layer::new(sh).ok();
        }
        if let Some(r) = place(h) {
            self.spot = (h, r);
            let ok = !fills(h) && self.hush(h);
            if !ok {
                self.hush(0);
            }
            if let Some(l) = &self.l {
                WAKE.store(l.f.hwnd.0 as isize, Ordering::Relaxed);
            }
            if let Ok(mut z) = ZONE.lock() {
                *z = ok.then(|| zone(h, &r));
            }
        }
    }

    // the window on its way, whether it goes away, and where it is when it is open
    pub fn trip(&self) -> Option<(isize, bool, RECT)> {
        // Windows stands still for a moment while it takes the picture, so nothing starts before that
        self.job.as_ref().map(|j| (j.win, j.out != (j.step == Step::Look), j.place))
    }
    pub fn on(&self) -> bool {
        self.job.is_some() || self.early.is_some()
    }
    pub fn wait(&self) -> Option<HANDLE> {
        let j = self.job.as_ref()?;
        (j.step != Step::Look).then(|| self.l.as_ref().map(|l| l.f.surf.wait)).flatten()
    }
    pub fn woke(&mut self, h: HANDLE) {
        if let Some(l) = self.l.as_mut().filter(|l| l.f.surf.wait == h) {
            l.f.ready = true;
        }
    }

    // where = the icon of a window for the screen it is on. Returns the window whose icon should hop
    pub fn step(&mut self, sh: &Shared, bars: &[HWND], place_of: &dyn Fn(isize, RECT) -> R) -> Option<isize> {
        for (h, down) in HELD.take() {
            if !down {
                if let Some(e) = &mut self.early {
                    e.until = Instant::now() + Duration::from_millis(350);
                }
            } else if h == self.quiet && self.job.is_none() && self.early.is_none() {
                if let Some(r) = place(h).filter(|r| on_button(h, r)) {
                    self.stand(sh, h, r);
                }
            }
        }
        self.hover(sh);
        // A picture as big as the screen is not needed for long. But making it takes a while,
        // so it stays for somebody who opens and closes windows all the time
        if self.job.is_none() && self.early.is_none() && self.rested.is_some_and(|t| t.elapsed().as_secs() >= 8) {
            (self.rested, self.kept) = (None, None);
            if let Some(l) = &mut self.l {
                let _ = l.f.surf.resize(8, 8);
            }
        }
        let went = WENT.take();
        // it moved, or the button was let go somewhere else
        if self.early.as_ref().is_some_and(|e| Instant::now() > e.until || !went.contains(&e.win) && place(e.win).is_some_and(|r| r != e.r)) {
            self.lie();
        }
        for h in went {
            if self.job.as_ref().is_some_and(|j| j.win == h) || h != self.quiet || self.spot.0 != h {
                continue;
            }
            let r = self.spot.1;
            self.begin(sh, bars, h, true, false, false, r, place_of);
        }
        for (h, away, bring) in WISH.take() {
            if let Some(j) = self.job.as_mut().filter(|j| j.win == h && j.step != Step::Land) {
                if j.out != away {
                    // turn around on the way
                    let c = &sh.cfg;
                    let t = where_is(j, c);
                    j.out = away;
                    HEAD.set((h, away));
                    j.bring = bring;
                    j.x = (0..=200).map(|i| i as f32 / 200.0).min_by(|a, b| (at(*a, away, c) - t).abs().total_cmp(&(at(*b, away, c) - t).abs())).unwrap_or(0.0);
                }
                continue;
            }
            let r = if away { place(h) } else { Some(self.homes.get(&h).copied().unwrap_or_else(|| home(h))) };
            let ok = r.is_some_and(|r| (!away || self.hush(h)) && self.begin(sh, bars, h, away, bring, away, r, place_of));
            if !ok {
                if away { apps::minimize_now(h) } else { apps::activate_now(h, bring) }
            }
        }
        self.run(sh)
    }

    fn blind(&self) {
        if let Ok(mut z) = ZONE.lock() {
            *z = None;
        }
    }
    fn hover(&mut self, sh: &Shared) {
        let on = HOVER.load(Ordering::Relaxed);
        self.tired &= on;
        if on && !self.tired && self.early.is_none() && self.job.is_none() {
            let h = self.quiet;
            if let Some(r) = place(h).filter(|r| on_button(h, r)) {
                self.stand(sh, h, r);
            }
        }
        let Some(e) = &mut self.early else { return };
        if on && !self.tired {
            e.until = e.until.max(Instant::now() + Duration::from_millis(350));
            self.tired = e.since.elapsed().as_secs() >= 6;
        }
        match e.news.try_recv() {
            Ok(d) => e.pic = d,
            Err(TryRecvError::Disconnected) if e.shot.elapsed() > FRESH - Duration::from_millis(150) => {
                if let Some(l) = &mut self.l {
                    e.pic = None;
                    e.shot = Instant::now();
                    e.news = l.shoot(e.win, wide(&e.r), e.seen.clone());
                }
            }
            _ => {}
        }
    }

    // the live picture goes right behind its window
    fn stand(&mut self, sh: &Shared, win: isize, r: RECT) {
        if self.l.is_none() {
            self.l = Layer::new(sh).ok();
        }
        let Some(l) = &mut self.l else { return };
        l.copy(win, r, Some(HWND(win as _)));
        let seen = Arc::new(AtomicBool::new(false));
        let news = l.shoot(win, wide(&r), seen.clone());
        let now = Instant::now();
        self.early = Some(Early { win, r, until: now + Duration::from_secs(3), since: now, shot: now, seen, news, pic: None });
    }
    fn lie(&mut self) {
        if self.early.take().is_some() && self.job.is_none() {
            if let Some(l) = &mut self.l {
                l.model.clear(&l.stage);
                l.f.show(false);
                self.rested = Some(Instant::now());
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn begin(&mut self, sh: &Shared, bars: &[HWND], win: isize, out: bool, bring: bool, open: bool, r: RECT, place_of: &dyn Fn(isize, RECT) -> R) -> bool {
        self.finish();
        if self.early.as_ref().is_some_and(|e| e.win != win || !out || e.r != r) {
            self.lie();
        }
        let early = self.early.take();
        if out {
            self.homes.retain(|h, _| unsafe { IsWindow(Some(HWND(*h as _))).as_bool() });
            self.homes.insert(win, r);
        }
        if self.l.is_none() {
            self.l = Layer::new(sh).ok();
        }
        let old = self.kept.take().filter(|k| !out && k.0 == win && k.1 == r).map(|k| k.2);
        let Some(l) = &mut self.l else { return false };
        // first a live picture in its place, everything else can come after that
        let (from, whole) = if early.is_some() { l.spot(&r) } else { l.copy(if out { win } else { 0 }, r, if open { Some(HWND(win as _)) } else { bars.first().copied() }) };
        // Behind the bar, in front of all the rest. But a new layer is empty for one picture,
        // so it waits behind the window as long as that is still there
        let over = bars.first().copied();
        if !open {
            l.under(over);
        }
        let (seen, news) = match early {
            Some(e) if e.shot.elapsed() < FRESH => {
                // the picture is ready, or almost
                let news = match e.pic {
                    Some(d) => {
                        let (tx, rx) = channel();
                        let _ = tx.send(Some(d));
                        rx
                    }
                    None => e.news,
                };
                (e.seen, news)
            }
            _ if old.is_some() => (Arc::default(), channel().1),
            _ => {
                let seen = Arc::new(AtomicBool::new(false));
                (seen.clone(), l.shoot(win, wide(&r), seen))
            }
        };
        let i = place_of(win, whole);
        let to = l.local(&whole, i);
        self.job = Some(Job { win, out, bring, open, from, to, place: r, over, x: 0.0, step: Step::Look, since: Instant::now(), pic: old, warm: 0, seen, news });
        HEAD.set((win, out));
        true
    }

    fn run(&mut self, sh: &Shared) -> Option<isize> {
        let (Some(j), Some(l)) = (&mut self.job, &mut self.l) else { return None };
        let ms = j.since.elapsed().as_millis();
        if j.open && (ms > 22 && j.seen.load(Ordering::Relaxed) || ms > 150) {
            j.open = false;
            l.under(j.over);
            apps::minimize_now(j.win);
        }
        if j.step == Step::Look {
            match j.news.try_recv() {
                _ if j.pic.is_some() => {}
                Ok(Some(d)) => {
                    j.pic = d.bitmap(&sh.g).and_then(|b| warp::Pic::new(&sh.g, b).ok());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) if j.since.elapsed().as_millis() < 700 => return None,
                _ => {}
            }
            l.model.clear(&l.stage);
            if j.pic.is_none() {
                // no picture, no trip
                self.finish();
                return None;
            }
            j.step = Step::Move;
            l.f.last = Instant::now();
        }
        if !l.f.free() {
            return None;
        }
        l.f.begin();
        let c = &sh.cfg;
        let mut hop = None;
        let mut a = 1.0;
        // The live one stays until ours is on the screen, a slow graphics card needs a while for the first one
        if j.step == Step::Move && j.out && (j.warm < 2 || j.open) {
            j.warm = (j.warm + 1).min(2);
            l.f.thumbs.keep(j.win);
        } else if j.step == Step::Move {
            j.x += l.f.ui.dt * 1000.0 / (if j.out { c.fly_ms } else { c.fly_back_ms }).max(80.0);
            if j.x >= 1.0 && !j.open {
                hop = j.out.then_some(j.win);
                if j.out {
                    l.f.end();
                    self.finish();
                    return hop;
                }
                j.step = Step::Land;
                j.since = Instant::now();
                calm(self.quiet, false);
                self.quiet = if calm(j.win, true) { j.win } else { 0 };
                apps::activate_now(j.win, j.bring);
            }
        }
        if j.step == Step::Land {
            let there = unsafe { !IsIconic(HWND(j.win as _)).as_bool() };
            let ms = j.since.elapsed().as_millis() as f32;
            // the fade starts when the window had time to draw itself
            if there && j.x < 2.0 && ms > 60.0 || ms > 700.0 && j.x < 2.0 {
                j.x = 2.0;
                j.since = Instant::now();
            } else if j.x >= 2.0 {
                a = 1.0 - ms / 110.0;
            }
            if a <= 0.0 {
                l.f.end();
                self.finish();
                return None;
            }
        }
        if let Some(p) = &j.pic {
            l.f.ui.pen.alpha = a;
            warp::draw(&l.f.ui.pen, p, c.fly, j.from, j.to, where_is(j, c), c.fly_bend);
            l.f.ui.pen.alpha = 1.0;
        }
        l.f.end();
        hop
    }

    // whatever is on its way arrives at once
    fn finish(&mut self) {
        let Some(mut j) = self.job.take() else { return };
        HEAD.set((0, false));
        if let Some(p) = j.pic.take().filter(|_| j.out) {
            self.kept = Some((j.win, j.place, p));
        }
        if j.open {
            apps::minimize_now(j.win);
        } else if !j.out && j.step != Step::Land {
            apps::activate_now(j.win, j.bring);
        }
        if let Some(l) = &mut self.l {
            l.model.clear(&l.stage);
            l.f.show(false);
            self.rested = Some(Instant::now());
        }
    }

    pub fn close(&mut self) {
        self.finish();
        self.kept = None;
        self.lie();
        self.blind();
        self.hush(0);
        if let Some(l) = &mut self.l {
            l.f.close();
            unsafe {
                let _ = DestroyWindow(l.dark);
            }
        }
        self.l = None;
        unsafe {
            if !self.hook.is_invalid() {
                let _ = UnhookWinEvent(std::mem::take(&mut self.hook));
                let _ = UnhookWinEvent(std::mem::take(&mut self.hold));
            }
        }
        ON.set((false, false));
    }
}

fn at(x: f32, out: bool, c: &Config) -> f32 {
    let t = warp::pace(x, c.fly_pace);
    if out { t } else { 1.0 - t }
}
fn where_is(j: &Job, c: &Config) -> f32 {
    at(j.x, j.out, c)
}

impl Layer {
    fn new(sh: &Shared) -> Result<Layer> {
        let f = Float::new(sh)?;
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT;
        let dark = crate::window(w!("EdgelumeFloat"), ex, RECT { left: -20000, top: 0, right: -19990, bottom: 10 });
        unsafe {
            // the mouse goes right through it
            let ex = GetWindowLongPtrW(f.hwnd, GWL_EXSTYLE) | (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
            SetWindowLongPtrW(f.hwnd, GWL_EXSTYLE, ex);
            let _ = ShowWindow(dark, SW_SHOWNOACTIVATE);
        }
        Ok(Layer { stage: Surface::new(&sh.g, dark, 8, 8)?, dark, model: Thumbs::default(), f })
    }

    // right behind another window
    fn under(&self, w: Option<HWND>) {
        if w.is_some() {
            unsafe {
                let _ = SetWindowPos(self.f.hwnd, w, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
        }
    }

    // a box on the desktop as it is on the layer
    fn local(&self, whole: &RECT, r: R) -> R {
        let k = self.f.ui.scale;
        R::new((r.x - whole.left as f32) / k, (r.y - whole.top as f32 - 1.0) / k, r.w / k, r.h / k)
    }

    fn spot(&self, r: &RECT) -> (R, RECT) {
        let whole = screen(r).1;
        (self.local(&whole, R::new(r.left as f32, r.top as f32, wide(r).0 as f32, wide(r).1 as f32)), whole)
    }

    // Covers the screen of r, with a live picture of the window in its place. 0 = without one.
    // front = the window it stays behind
    fn copy(&mut self, win: isize, r: RECT, front: Option<HWND>) -> (R, RECT) {
        let (w, h) = self.f.choose(screen(&r).0);
        let k = self.f.ui.scale;
        let (from, whole) = self.spot(&r);
        self.f.place(0.0, 1.0 / k, w, h - 1.0 / k);
        let _ = self.f.free();
        self.f.begin();
        if win != 0 {
            self.f.picture(win, from, R::new(0.0, 0.0, w, h), 0.0);
        }
        self.f.end();
        if front.is_some() && !self.f.on {
            // it goes to its place first, or it would lie over everything for a moment
            self.under(front);
            self.f.on = true;
            unsafe {
                let _ = ShowWindow(self.f.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        self.f.show(true);
        (from, whole)
    }

    fn shoot(&mut self, win: isize, (w, h): (i32, i32), seen: Arc<AtomicBool>) -> Receiver<Option<Shot>> {
        let (tx, rx) = channel();
        unsafe {
            let _ = SetWindowPos(self.dark, None, -20000, 0, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
        }
        let all = R::new(0.0, 0.0, w as f32, h as f32);
        self.model.clear(&self.stage);
        self.model.put(&self.stage, self.dark, win, all, all, 0.0, 1.0);
        self.model.end(&self.stage);
        let (dark, over) = (self.dark.0 as isize, self.f.hwnd.0 as isize);
        let card = Card(self.f.surf.g.d3d.clone());
        std::thread::spawn(move || unsafe {
            let card = card;
            let _ = DwmFlush();
            let _ = DwmFlush();
            seen.store(true, Ordering::Relaxed);
            let _ = PostMessageW(Some(HWND(over as _)), WM_NULL, WPARAM(0), LPARAM(0));
            let d = Dib::new(w, h).filter(|d| {
                // 2 = everything that Windows itself would show of it
                let ok = PrintWindow(HWND(dark as _), d.dc, PRINT_WINDOW_FLAGS(2)).as_bool();
                let _ = GdiFlush();
                ok
            });
            let _ = tx.send(d.and_then(|d| Shot::new(d, &card)));
            let _ = PostMessageW(Some(HWND(over as _)), WM_NULL, WPARAM(0), LPARAM(0));
        });
        rx
    }
}

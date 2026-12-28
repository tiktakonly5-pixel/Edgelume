// Hides what Explorer does with the desktop icons while it loads them again.
// This has its own thread that never asks Explorer for anything: it has to be done before Explorer paints
use crate::{apps::class, desktop::*};
use std::{
    sync::{
        atomic::{AtomicIsize, Ordering},
        mpsc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Threading::*,
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

static HOLD: LazyLock<Mutex<Hold>> = LazyLock::new(Default::default);
pub fn hold<R>(f: impl FnOnce(&mut Hold) -> R) -> R {
    f(&mut HOLD.lock().unwrap_or_else(|e| e.into_inner()))
}
// the list of icons, and the window of this thread
static LIST: AtomicIsize = AtomicIsize::new(0);
static EAR: AtomicIsize = AtomicIsize::new(0);
pub fn list() -> HWND {
    HWND(LIST.load(Ordering::Relaxed) as _)
}
fn ear() -> HWND {
    HWND(EAR.load(Ordering::Relaxed) as _)
}

pub const MANY: usize = 20;
// Explorer often loads all icons again: after signing in, or when a program adds a file type.
// It says so before it paints, so a still picture of the desktop stands in front until every icon is back
#[derive(Default)]
pub struct Hold {
    pub since: Option<Instant>,
    pub still: Option<Still>,
    // the last time an icon came or went, and how many came
    pub news: Option<Instant>,
    pub came: usize,
    // we know where they belong
    pub sure: bool,
    pub drag: bool,
    // screens that have icons, as the list counts them, and some of these icons
    pub area: RECT,
    pub some: Vec<(i32, i32)>,
    // after signing in the list is not shown before all icons are right
    pub hid: bool,
    pub found: Option<Instant>,
    // when to take one without being asked, and how long it stays at least
    pub soon: Option<Instant>,
    pub least: Option<Instant>,
    // Explorer lays them out again some seconds after its start and doesn't tell, until then the picture stays
    pub watch: Option<Instant>,
    // it didn't work or took too long, no more until then
    pub tired: Option<Instant>,
}

impl Hold {
    fn on(&mut self) {
        if !self.may() {
            return;
        }
        self.still = Still::new(list(), self.area, &self.some);
        if self.still.is_some() {
            self.since = Some(Instant::now());
        } else {
            self.tired = Some(Instant::now() + Duration::from_secs(1));
        }
    }
    fn may(&self) -> bool {
        !self.busy() && self.sure && !self.drag && self.tired.is_none_or(|t| t <= Instant::now())
    }
    pub fn off(&mut self) {
        (self.still, self.since, self.least, self.watch, self.came) = (None, None, None, None, 0);
        if std::mem::take(&mut self.hid) {
            let _ = unsafe { ShowWindowAsync(list(), SW_SHOWNA) };
        }
    }
    pub fn busy(&self) -> bool {
        self.since.is_some() || self.hid
    }
    // true = more is coming
    pub fn wait(&self) -> bool {
        // after loading all of them it lays them out once more
        self.busy() && !self.too_long() && (!self.quiet(if self.came >= MANY { 450 } else { 25 }) || self.least.is_some_and(|t| t > Instant::now()))
    }
    pub fn too_long(&self) -> bool {
        if self.hid {
            return self.found.is_some_and(|t| t.elapsed().as_secs() > 30);
        }
        self.since.is_some_and(|t| t.elapsed().as_millis() > if self.watch.is_some() { 15_000 } else { 3000 })
    }
    pub fn quiet(&self, ms: u128) -> bool {
        self.news.is_none_or(|t| t.elapsed().as_millis() >= ms)
    }
}
// the user does something with the icons
pub fn clicks() -> bool {
    (held(VK_LBUTTON) || held(VK_RBUTTON)) && unsafe { WindowFromPoint(cursor()) } == list()
}

// A picture of the desktop right above it and below all windows, clicks go through
pub struct Still {
    h: isize,
    area: RECT,
}
impl Still {
    fn new(list: HWND, area: RECT, some: &[(i32, i32)]) -> Option<Still> {
        let c = WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: w!("EdgelumeStill"), ..Default::default() };
        unsafe {
            RegisterClassW(&c);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(ex, c.lpszClassName, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).ok()?;
            let s = Still { h: h.0 as isize, area };
            s.copy(list, some)?;
            let root = GetAncestor(list, GA_ROOT);
            let above = GetWindow(root, GW_HWNDPREV).ok();
            let _ = SetWindowPos(h, above.or(Some(HWND_TOP)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            Some(s)
        }
    }
    // some = places of icons that have to be in it
    pub fn copy(&self, list: HWND, some: &[(i32, i32)]) -> Option<()> {
        unsafe {
            let root = GetAncestor(list, GA_ROOT);
            // Windows 11 can draw the desktop without a picture we could read
            if GetWindowLongW(root, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 {
                return None;
            }
            let (mut o, mut r) = (RECT::default(), RECT::default());
            GetWindowRect(root, &mut o).ok()?;
            // the icons can have a layer of their own above the wallpaper
            let mut low = None;
            let mut h = root;
            while let (true, Ok(n)) = (class(root) == "WorkerW", GetWindow(h, GW_HWNDNEXT)) {
                h = n;
                if IsWindowVisible(h).as_bool() && matches!(class(h).as_str(), "WorkerW" | "Progman") && GetWindowRect(h, &mut r).is_ok() && r == o {
                    low = Some(h);
                    break;
                }
            }
            if low.is_none() && class(root) == "WorkerW" {
                return None;
            }
            let a = self.area;
            let (w, t) = (a.right - a.left, a.bottom - a.top);
            let dc = GetDC(Some(root));
            let m = CreateCompatibleDC(Some(dc));
            let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -t, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut px = std::ptr::null_mut();
            let b = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut px, None, 0);
            let mut good = false;
            if let Ok(b) = &b {
                let old = SelectObject(m, (*b).into());
                good = BitBlt(m, 0, 0, w, t, Some(dc), a.left, a.top, SRCCOPY).is_ok();
                let _ = GdiFlush();
                let all = std::slice::from_raw_parts(px as *const u32, (w * t) as usize);
                // too late, they are gone already
                let there = |x: i32, y: i32| (4..46).step_by(3).any(|d| all.get(((y + d - a.top) * w + x + 24 - a.left) as usize).is_some_and(|p| *p != 0));
                good &= some.iter().all(|p| there(p.0, p.1));
                if let (true, Some(low)) = (good, low) {
                    // icons over the wallpaper
                    let icons = CreateCompatibleDC(Some(dc));
                    let mut q = std::ptr::null_mut();
                    if let Ok(c) = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut q, None, 0) {
                        let was = SelectObject(icons, c.into());
                        let ld = GetDC(Some(low));
                        good = BitBlt(icons, 0, 0, w, t, Some(ld), a.left, a.top, SRCCOPY).is_ok();
                        ReleaseDC(Some(low), ld);
                        let f = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                        good &= AlphaBlend(icons, 0, 0, w, t, m, 0, 0, w, t, f).as_bool();
                        good &= self.show(icons, o);
                        SelectObject(icons, was);
                        let _ = DeleteObject(c.into());
                    }
                    let _ = DeleteDC(icons);
                } else if good {
                    good = self.show(m, o);
                }
                SelectObject(m, old);
                let _ = DeleteObject((*b).into());
            }
            let _ = DeleteDC(m);
            ReleaseDC(Some(root), dc);
            good.then_some(())
        }
    }
    fn show(&self, from: HDC, o: RECT) -> bool {
        let a = self.area;
        let f = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, ..Default::default() };
        let (at, size, zero) = (POINT { x: o.left + a.left, y: o.top + a.top }, SIZE { cx: a.right - a.left, cy: a.bottom - a.top }, POINT::default());
        unsafe { UpdateLayeredWindow(HWND(self.h as _), None, Some(&at), Some(&size), Some(from), Some(&zero), COLORREF(0), Some(&f), ULW_ALPHA) }.is_ok()
    }
}
impl Drop for Still {
    fn drop(&mut self) {
        // only the thread that made it can destroy it
        let _ = unsafe { PostMessageW(Some(HWND(self.h as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}
unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

// ---- its thread ----

// a program added a file type
const TYPES: u32 = WM_APP;
const ASK: u32 = WM_APP + 1;
const FOLLOW: u32 = WM_APP + 2;

// a picture, if there is time for one
pub fn ask() {
    if hold(|b| b.may()) {
        let _ = unsafe { SendMessageTimeoutW(ear(), ASK, WPARAM(0), LPARAM(0), SMTO_NORMAL, 300, None) };
    }
}
// a new Explorer
pub fn follow(list: HWND) {
    LIST.store(list.0 as isize, Ordering::Relaxed);
    let _ = unsafe { SendMessageTimeoutW(ear(), FOLLOW, WPARAM(0), LPARAM(0), SMTO_NORMAL, 1000, None) };
}

unsafe extern "system" fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let on = |ms: u64| {
        hold(|b| {
            b.on();
            if b.since.is_some() && ms > 0 {
                b.least = Some(Instant::now() + Duration::from_millis(ms));
            }
        });
        unsafe { SetTimer(Some(h), 2, 1000, None) };
    };
    match (m, w.0) {
        // Half a second later Explorer shows all icons as blank sheets, before it says anything about it
        (TYPES, _) => unsafe {
            if hold(|b| b.since.is_some()) { on(1100) } else { SetTimer(Some(h), 1, 100, None); }
        },
        (WM_TIMER, 1) => {
            let _ = unsafe { KillTimer(Some(h), 1) };
            // not while somebody draws a frame around icons
            if !clicks() {
                on(1000);
            }
        }
        // the other thread takes it away, but it can be stuck with Explorer
        (WM_TIMER, 2) => {
            let late = hold(|b| {
                let late = b.since.is_some_and(|t| t.elapsed().as_secs() > if b.watch.is_some() { 17 } else { 5 });
                if late {
                    b.off();
                }
                late || b.since.is_none()
            });
            if late {
                let _ = unsafe { KillTimer(Some(h), 2) };
            }
        }
        (ASK, _) => on(0),
        (FOLLOW, _) => HOOKS.with_borrow_mut(|v| unsafe {
            for h in v.0.drain(..).filter(|h| !h.is_invalid()) {
                let _ = UnhookWinEvent(h);
            }
            if v.1 != 0 {
                let _ = SHChangeNotifyDeregister(v.1);
            }
            let mut pid = 0;
            let t = GetWindowThreadProcessId(list(), Some(&mut pid));
            let hook = |a, b| SetWinEventHook(a, b, None, Some(changed), pid, t, WINEVENT_OUTOFCONTEXT);
            v.0 = vec![hook(EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTUREEND), hook(EVENT_OBJECT_CREATE, EVENT_OBJECT_REORDER)];
            let all = SHChangeNotifyEntry { pidl: std::ptr::null_mut(), fRecursive: true.into() };
            v.1 = SHChangeNotifyRegister(h, SHCNRF_ShellLevel, SHCNE_ASSOCCHANGED.0 as i32, TYPES, 1, &all);
        }),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}
thread_local!(static HOOKS: std::cell::RefCell<(Vec<HWINEVENTHOOK>, u32)> = const { std::cell::RefCell::new((vec![], 0)) });

unsafe extern "system" fn changed(_: HWINEVENTHOOK, e: u32, h: HWND, _: i32, one: i32, _: u32, _: u32) {
    if h == list() && (EVENT_OBJECT_CREATE..=EVENT_OBJECT_REORDER).contains(&e) {
        let new = hold(|b| {
            let was = b.since.is_some();
            b.on();
            b.news = Some(Instant::now());
            b.came += match e {
                // all of them went away, so many will come
                EVENT_OBJECT_DESTROY if one == 0 => MANY,
                EVENT_OBJECT_CREATE => 1,
                _ => 0,
            };
            b.since.is_some() && !was
        });
        if new {
            unsafe { SetTimer(Some(ear()), 2, 1000, None) };
        }
    } else if e <= EVENT_SYSTEM_CAPTUREEND && class(h) == "CLIPBRDWNDCLASS" {
        // the window that has the mouse while something is dragged
        hold(|b| b.drag = e == EVENT_SYSTEM_CAPTURESTART);
    }
}

static THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
pub fn start() {
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || unsafe {
        // sleeps nearly all the time, but has to be quicker than the next picture
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let c = WNDCLASSW { lpfnWndProc: Some(heard), lpszClassName: w!("EdgelumeDesk"), ..Default::default() };
        RegisterClassW(&c);
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), c.lpszClassName, None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap_or_default();
        EAR.store(h.0 as isize, Ordering::Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
    *THREAD.lock().unwrap() = Some(t);
}
pub fn stop() {
    if let Some(t) = THREAD.lock().unwrap().take() {
        let _ = unsafe { PostThreadMessageW(GetThreadId(HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&t))), WM_QUIT, WPARAM(0), LPARAM(0)) };
        let _ = t.join();
        EAR.store(0, Ordering::Relaxed);
        LIST.store(0, Ordering::Relaxed);
    }
}

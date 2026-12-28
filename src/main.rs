#![windows_subsystem = "windows"]
#![allow(static_mut_refs)]
mod ai;
mod apps;
mod art;
mod banner;
mod badges;
mod bar;
mod beat;
mod blue;
mod blur;
mod cal;
mod clips;
mod config;
mod counts;
mod custom;
mod desktop;
mod still;
mod faces;
mod find;
mod float;
mod fly;
mod geom;
mod gfx;
mod grab;
mod habits;
mod icons;
mod inbox;
mod keys;
mod lean;
mod live;
mod logos;
mod notes;
mod panel;
mod pics;
#[cfg(debug_assertions)]
mod play;
mod pops;
mod scenery;
mod screen;
mod settings;
mod shelf;
mod sound;
mod start;
mod steam;
mod switch;
mod taskbar;
mod theme;
mod thumbs;
mod toast;
mod tools;
mod tray;
mod ui;
mod units;
mod update;
mod wallpaper;
mod warp;
mod web;
mod widgets;
mod wifi;
mod work;

use bar::*;
use config::Config;
use gfx::Gfx;
use std::{
    cell::RefCell,
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::*, RemoteDesktop, Threading::*},
        UI::{
            Accessibility::*,
            Controls::WM_MOUSELEAVE,
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, Copy)]
pub struct Ev {
    pub hwnd: HWND,
    pub msg: u32,
    pub w: WPARAM,
    pub l: LPARAM,
}

thread_local! {
    pub static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(vec![]) };
}

pub fn events() -> Vec<Ev> {
    EVENTS.with_borrow_mut(std::mem::take)
}

pub fn msg_id(name: PCWSTR) -> u32 {
    unsafe { RegisterWindowMessageW(name) }
}

// how big Windows draws things here, 96 dpi = 1. Tests can ask for another one
pub fn scale_of(dpi: u32) -> f32 {
    #[cfg(debug_assertions)]
    if let Some(k) = std::env::var("EDGELUME_DPI").ok().and_then(|v| v.parse().ok()) {
        return k;
    }
    dpi as f32 / 96.0
}

// "real" shows the real networks and devices, but clicks still do nothing
pub fn testing() -> bool {
    std::env::var("EDGELUME_TEST").is_ok_and(|v| v != "real")
}
fn harmless() -> bool {
    std::env::var_os("EDGELUME_TEST").is_some()
}

pub fn dry_run() -> bool {
    harmless()
}

// tests that draw in memory and never show a window
pub fn unseen() -> bool {
    cfg!(debug_assertions) && std::env::var("EDGELUME_TEST").is_ok_and(|v| v == "unseen")
}

// test runs only note what a click would have done, nothing on the PC changes
pub fn dry(what: &str) -> bool {
    if harmless() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(config::dir().join("clicks.txt")) {
            let _ = writeln!(f, "{what}");
        }
    }
    harmless()
}

// where everything clickable is, for the test scripts
#[cfg(debug_assertions)]
pub fn hits<'a>(tiles: impl Iterator<Item = (&'a str, geom::R)>, all: &[(geom::R, u64)]) {
    if !harmless() && std::env::var("EDGELUME_TWICE").is_err() || std::env::var_os("EDGELUME_LOG").is_some() || std::env::var_os("EDGELUME_QUIET").is_some() {
        return;
    }
    let mut s = format!("pid\t{}\n", std::process::id());
    for (k, r) in tiles {
        s += &format!("tile\t{k}\t{}\t{}\t{}\t{}\n", r.x, r.y, r.w, r.h);
    }
    for (r, i) in all {
        s += &format!("hit\t{i}\t{}\t{}\t{}\t{}\n", r.x, r.y, r.w, r.h);
    }
    let _ = std::fs::write(config::dir().join("hits.txt"), s);
}

extern "system" fn wnd(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_ENDSESSION if w.0 != 0 => {
                // signing out: Explorer still writes down where the icons are, so don't make it move them now
                if l.0 as u32 & ENDSESSION_CLOSEAPP != 0 {
                    taskbar::restore();
                } else {
                    desktop::leave();
                    toast::restore();
                }
                return LRESULT(0);
            }
            // black counts as see-through for the blur windows
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                FillRect(HDC(w.0 as _), &r, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                return LRESULT(1);
            }
            WM_PAINT => return DefWindowProcW(h, m, w, l),
            // links and text on the answer page have their own mouse pointer
            WM_SETCURSOR => {
                if let Some(c) = web::cursor() {
                    SetCursor(Some(c));
                    return LRESULT(1);
                }
            }
            WM_MOUSEMOVE if !testing() && !(cfg!(debug_assertions) && std::env::var_os("EDGELUME_TWICE").is_some()) => {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            _ => {}
        }
        if m != WM_NCHITTEST && m != WM_SETCURSOR && m != WM_GETICON {
            EVENTS.with_borrow_mut(|v| v.push(Ev { hwnd: h, msg: m, w, l }));
        }
        DefWindowProcW(h, m, w, l)
    }
}

pub fn window(class: PCWSTR, ex: WINDOW_EX_STYLE, r: RECT) -> HWND {
    unsafe {
        let i: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let c = WNDCLASSW { lpfnWndProc: Some(wnd), hInstance: i, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&c);
        CreateWindowExW(ex, class, w!("Edgelume"), WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(i), None).unwrap_or_default()
    }
}

pub fn tell(class: PCWSTR, what: PCWSTR) {
    tell_with(class, what, 0);
}
pub fn tell_with(class: PCWSTR, what: PCWSTR, n: usize) {
    unsafe {
        let mut h = HWND::default();
        while let Ok(w) = FindWindowExW(None, Some(h).filter(|h| !h.is_invalid()), class, None) {
            let _ = PostMessageW(Some(w), msg_id(what), WPARAM(n), LPARAM(0));
            h = w;
        }
    }
}
pub fn tell_settings() {
    tell(w!("EdgelumeSettings"), w!("EdgelumeReload"));
}
pub fn open_settings() {
    if dry("settings") {
        return;
    }
    if let Ok(e) = std::env::current_exe() {
        let _ = std::process::Command::new(e).spawn();
    }
}
// the settings where the look of one widget is picked
pub fn open_style(n: usize) {
    if dry("settings, style") {
        return;
    }
    if let Ok(e) = std::env::current_exe() {
        let _ = std::process::Command::new(e).arg(format!("--style={n}")).spawn();
    }
}
pub fn open_bar() {
    if let Ok(e) = std::env::current_exe() {
        let _ = std::process::Command::new(e).arg("--bar").spawn();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    std::panic::set_hook(Box::new(|i| {
        let _ = std::fs::write(config::dir().join("error.txt"), i.to_string());
    }));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    if let Some(i) = args.iter().position(|a| a == "--guard") {
        return taskbar::guard(args.get(i + 1).and_then(|p| p.parse().ok()).unwrap_or(0));
    }
    #[cfg(debug_assertions)]
    if let Some(i) = args.iter().position(|a| a == "--try") {
        return play::attempt(&args[i + 1], &args[i + 2]);
    }
    #[cfg(debug_assertions)]
    if let Some(i) = args.iter().position(|a| a == "--play") {
        if let Err(e) = play::run(&args[i + 1], &args[i + 2]) {
            let _ = std::fs::write(config::dir().join("error.txt"), format!("{e:?}"));
        }
        return;
    }
    if has("--restore") {
        // a running bar would only hide it again
        let mut c = Config::load();
        if c.enabled {
            c.enabled = false;
            c.save();
        }
        tell(w!("EdgelumeBar"), w!("EdgelumeStop"));
        for _ in 0..60 {
            if unsafe { FindWindowW(w!("EdgelumeBar"), None).is_err() } {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if taskbar::missing() {
            taskbar::restore();
        }
        taskbar::autostart(false);
        return tell_settings();
    }
    if has("--bar") || has("--preview") {
        if has("--bar") && !Config::load().enabled {
            return;
        }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_bar(has("--preview"))));
        if !has("--preview") && !matches!(r, Ok(Ok(true))) {
            taskbar::restore();
        }
        if let Ok(Err(e)) = r {
            let _ = std::fs::write(config::dir().join("error.txt"), format!("{e:?}"));
        }
        return;
    }
    if let Err(e) = settings::run() {
        let _ = std::fs::write(config::dir().join("error.txt"), format!("{e:?}"));
    }
}

fn monitors() -> Vec<(HMONITOR, RECT, bool)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut i).as_bool() {
            (*(l.0 as *mut Vec<(HMONITOR, RECT, bool)>)).push((m, i.rcMonitor, i.dwFlags & 1 != 0));
        }
        true.into()
    }
    let mut v = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

fn make_bars(sh: &Shared) -> Vec<Bar> {
    let only: Option<i32> = std::env::var("EDGELUME_TEST").ok().and_then(|v| v.parse().ok());
    monitors()
        .into_iter()
        .filter(|m| match only {
            Some(x) => m.1.left == x,
            None => sh.cfg.all_screens || m.2,
        })
        .filter_map(|(h, r, _)| Bar::new(sh, r, h).ok())
        .collect()
}

static mut FRONT: bool = true;

// Tests: what took how long, EDGELUME_TRACE = the file for it
#[cfg(debug_assertions)]
pub fn trace(what: &str, from: Instant, more: f32) {
    use std::io::Write;
    thread_local!(static F: Option<(std::cell::RefCell<std::io::LineWriter<std::fs::File>>, Instant)> = std::env::var_os("EDGELUME_TRACE").and_then(|p| std::fs::File::create(p).ok()).map(|f| (std::cell::RefCell::new(std::io::LineWriter::new(f)), Instant::now())));
    F.with(|f| if let Some((f, t)) = f {
        let _ = writeln!(f.borrow_mut(), "{:.2} {:.2} {what} {more:.4}", from.saturating_duration_since(*t).as_secs_f64() * 1000.0, from.elapsed().as_secs_f32() * 1000.0);
    });
}
#[cfg(not(debug_assertions))]
pub fn trace(_: &str, _: Instant, _: f32) {}

// The window in front fills the whole screen now, or stopped doing that: look at once, not at the next round
static mut WHOLE: bool = false;
unsafe extern "system" fn on_size(_: HWINEVENTHOOK, _: u32, h: HWND, what: i32, _: i32, _: u32, _: u32) {
    if what != 0 || h != GetForegroundWindow() {
        return;
    }
    let mut r = RECT::default();
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetWindowRect(h, &mut r);
    let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
    let m = i.rcMonitor;
    let whole = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
    if whole != WHOLE {
        WHOLE = whole;
        FRONT = true;
    }
}
fn watch_size(h: HWND, hook: &mut HWINEVENTHOOK) {
    unsafe {
        if !hook.is_invalid() {
            let _ = UnhookWinEvent(*hook);
        }
        let mut pid = 0;
        let t = GetWindowThreadProcessId(h, Some(&mut pid));
        *hook = if t == 0 { HWINEVENTHOOK::default() } else { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_size), pid, t, WINEVENT_OUTOFCONTEXT) };
    }
}
unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    FRONT = true;
}

fn in_use(host: HWND) -> HWND {
    // a hidden desktop has no window in use, so a test names one
    if cfg!(debug_assertions) && std::env::var_os("EDGELUME_TWICE").is_some() {
        let f = unsafe { GetPropW(host, w!("front")) };
        if !f.is_invalid() {
            return HWND(f.0);
        }
    }
    unsafe { GetForegroundWindow() }
}

// where the mouse is, if it shows and nothing holds it
fn free_mouse(host: HWND) -> Option<POINT> {
    let mut i = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
    let mut r = RECT::default();
    unsafe {
        // a hidden desktop has no mouse either: 1 = held, else where it is + 2
        if cfg!(debug_assertions) && std::env::var_os("EDGELUME_TWICE").is_some() {
            match GetPropW(host, w!("mouse")).0 as isize {
                0 => {}
                1 => return None,
                x => return Some(POINT { x: x as i32 - 2, y: 200 }),
            }
        }
        GetCursorInfo(&mut i).ok()?;
        let held = GetClipCursor(&mut r).is_ok() && (r.right - r.left < 9 || r.bottom - r.top < 9);
        (i.flags == CURSOR_SHOWING && !i.hCursor.is_invalid() && !held).then_some(i.ptScreenPos)
    }
}

// true = another bar takes over, leave the Windows taskbar hidden
fn run_bar(preview: bool) -> Result<bool> {
    unsafe {
        let _one = CreateMutexW(None, true, w!("EdgelumeBarOne"))?;
        let alone = cfg!(debug_assertions) && std::env::var_os("EDGELUME_TWICE").is_some();
        if GetLastError() == ERROR_ALREADY_EXISTS && !alone {
            return Ok(true);
        }
        let reload = msg_id(w!("EdgelumeReload"));
        let stop = msg_id(w!("EdgelumeStop"));
        let show = msg_id(w!("EdgelumeShow"));
        let created = msg_id(w!("TaskbarCreated"));
        let shell = msg_id(w!("SHELLHOOK"));

        let mut g = Gfx::new()?;
        let mut sh = Shared::new(g.clone(), Config::load());
        sh.quiet = testing();
        apps::start();
        apps::scan();
        let host = window(w!("EdgelumeHost"), WS_EX_TOOLWINDOW, RECT::default());
        live::start(host, &sh.cfg);
        // says when the PC is unlocked
        let _ = RemoteDesktop::WTSRegisterSessionNotification(host, RemoteDesktop::NOTIFY_FOR_THIS_SESSION);
        std::thread::sleep(Duration::from_millis(60));
        sh.refresh();
        let mut bars = make_bars(&sh);
        // something was picked in the settings while we were starting
        if Config::load() != sh.cfg {
            tell(w!("EdgelumeBar"), w!("EdgelumeReload"));
        }
        if !preview {
            taskbar::spawn_guard();
            taskbar::hide();
            taskbar::watch();
            std::thread::spawn(|| {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                taskbar::start_sooner();
            });
            bars.iter_mut().for_each(|b| b.dock(&sh, true));
        }
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT);
        SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT);
        if !testing() {
            keys::START.store(sh.cfg.own_start, Relaxed);
            keys::TAB.store(sh.cfg.own_tab, Relaxed);
            keys::beat();
            keys::watch();
            toast::run(sh.cfg.own_notes);
            tray::look();
            start::learn();
        }
        clips::watch(&sh.cfg);
        notes::load();
        cal::load();
        habits::load();
        std::thread::spawn(shelf::tidy);
        let mut carry = Carry::default();
        if !preview {
            desktop::keep();
        }
        let mut list = switch::Switch::new(&sh)?;
        let mut note = banner::Banner::new(&sh)?;
        let (mut slow, mut paper_at, mut stamp) = (Instant::now(), Instant::now(), wallpaper::stamp());
        let mut top = Instant::now();
        let mut last = Instant::now();
        let mut second = 99;
        let mut sizes = HWINEVENTHOOK::default();
        let mut keys_down = false;
        let mut lean = lean::Lean::new();
        let mut fly = fly::Fly::default();
        fly.set(&sh.cfg);
        let mut was: Option<(isize, bool, RECT)> = None;

        loop {
            keys::beat();
            let at = Instant::now();
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    sh.quit = true;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            for e in events() {
                if e.msg == live::WM_LIVE {
                    sh.refresh();
                    // 1 = only numbers that no tile shows
                    bars.iter_mut().filter(|b| e.w.0 != 1 || b.pop.is_some()).for_each(|b| b.dirty = true);
                } else if e.msg == stop {
                    sh.quit = true;
                } else if e.msg == show {
                    match e.w.0 {
                        1 => note.show_sample(),
                        _ => list.show_sample(&mut sh),
                    }
                } else if e.msg == keys::WM_START && e.hwnd == host {
                    key_panel(&mut bars, &mut sh, widgets::PopKind::Start, &["start"]);
                } else if e.msg == keys::WM_CLIP && e.hwnd == host {
                    key_panel(&mut bars, &mut sh, widgets::PopKind::Clip, &["clip", "tools", "start"]);
                } else if e.msg == keys::WM_TAB && e.hwnd == host {
                    bars.iter_mut().filter(|b| b.busy_pop()).for_each(|b| b.close_pop());
                    list.tab(&mut sh, e.w.0 == 1);
                } else if e.msg == keys::WM_NAV && e.hwnd == host {
                    list.nav(&mut sh, VIRTUAL_KEY(e.w.0 as u16));
                } else if e.msg == keys::WM_PICK && e.hwnd == host {
                    list.pick(&mut sh);
                } else if e.hwnd == list.f.hwnd {
                    list.event(&e);
                } else if e.hwnd == note.f.hwnd {
                    note.event(&e);
                } else if e.msg == WM_WTSSESSION_CHANGE && e.hwnd == host {
                    if e.w.0 as u32 == WTS_SESSION_UNLOCK {
                        update::back();
                    }
                } else if e.msg == toast::WM_TOAST && e.hwnd == host {
                    if toast::ring() {
                        ding(&sh);
                    }
                    note.news();
                    bars.iter_mut().filter(|b| b.busy_pop()).for_each(|b| b.dirty = true);
                } else if e.msg == keys::WM_AWAY && e.hwnd == host {
                    bars.iter_mut().filter(|b| b.busy_pop()).for_each(|b| b.close_pop());
                } else if e.msg == created && !preview {
                    // Explorer has a new taskbar, and knows nothing about the space we need
                    taskbar::watch();
                    taskbar::hide();
                    for b in &mut bars {
                        b.raise();
                    }
                    apps::scan();
                    tray::look();
                } else if e.msg == reload {
                    let old = std::mem::replace(&mut sh.cfg, Config::load());
                    if sh.cfg == old {
                        continue;
                    }
                    if !sh.cfg.enabled && !preview {
                        sh.quit = true;
                    }
                    sh.order = sh.cfg.items.clone();
                    sh.set_theme();
                    sh.refresh();
                    if old.timer_min != sh.cfg.timer_min || old.focus_min != sh.cfg.focus_min {
                        sh.cw = widgets::Clockwork::new(&sh.cfg);
                    }
                    live::want(&sh.cfg);
                    fly.set(&sh.cfg);
                    keys::START.store(sh.cfg.own_start && !testing(), Relaxed);
                    keys::TAB.store(sh.cfg.own_tab && !testing(), Relaxed);
                    toast::run(sh.cfg.own_notes);
                    toast::wake();
                    clips::watch(&sh.cfg);
                    if old.all_screens != sh.cfg.all_screens {
                        bars.drain(..).for_each(|mut b| b.close());
                        bars = make_bars(&sh);
                    }
                    for b in &mut bars {
                        if !preview {
                            b.dock_soon();
                        }
                        b.dirty = true;
                    }
                    (note.f.dirty, list.f.dirty) = (true, true);
                } else if e.msg == WM_DISPLAYCHANGE && e.hwnd == host
                    || e.msg == WM_DPICHANGED && bars.iter().any(|b| b.input == e.hwnd && b.dpi_changed(e.w)) {
                    bars.drain(..).for_each(|mut b| b.close());
                    bars = make_bars(&sh);
                    if !preview {
                        taskbar::hide_again();
                        bars.iter_mut().for_each(|b| b.dock(&sh, true));
                    }
                } else if e.msg == shell {
                    let k = e.w.0 as u32 & 0x7fff;
                    if k == HSHELL_WINDOWCREATED || k == HSHELL_WINDOWDESTROYED || k == HSHELL_REDRAW {
                        apps::scan();
                    }
                    FRONT |= k == HSHELL_WINDOWCREATED || k == HSHELL_WINDOWACTIVATED || k == HSHELL_WINDOWDESTROYED;
                    if e.w.0 as u32 == 0x8006 {
                        if let Some(w) = sh.wins.iter().find(|w| w.hwnd == e.l.0).filter(|w| w.hwnd != sh.active) {
                            let key = format!("app:{}", w.key);
                            sh.flash.insert(w.key.clone());
                            for b in &mut bars {
                                if let Some(t) = b.tiles.iter_mut().find(|t| t.key == key) {
                                    t.hop.v = -230.0;
                                }
                                b.dirty = true;
                            }
                        }
                    }
                } else if let Some(b) = bars.iter_mut().find(|b| b.input == e.hwnd) {
                    let (x, y) = ((e.l.0 & 0xffff) as i16 as f32, ((e.l.0 >> 16) & 0xffff) as i16 as f32);
                    let mut hit = true;
                    if web::event(b.input, e.msg, e.w, x, y) {
                        continue;
                    }
                    match e.msg {
                        WM_MOUSEMOVE => b.ui.moved(x, y),
                        WM_MOUSELEAVE => b.ui.left(),
                        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                            b.ui.moved(x, y);
                            b.press();
                        }
                        WM_LBUTTONUP => {
                            b.ui.moved(x, y);
                            b.release(&mut sh);
                        }
                        WM_CAPTURECHANGED if b.drag.is_some() => b.release(&mut sh),
                        WM_RBUTTONUP => {
                            b.ui.moved(x, y);
                            b.ui.rclick = b.ui.hot.max(1);
                        }
                        WM_MBUTTONUP => b.ui.mclick = b.ui.hot,
                        WM_MOUSEWHEEL => b.ui.wheel += (e.w.0 >> 16) as u16 as i16 as f32 / 120.0,
                        WM_CHAR => b.ui.text.extend(char::from_u32(e.w.0 as u32)),
                        WM_KEYDOWN => b.ui.keys.push(ui::key_with_mods(e.w.0 as u16)),
                        _ => hit = false,
                    }
                    b.dirty |= hit;
                }
            }
            if sh.quit {
                break;
            }

            trace("events", at, 0.0);
            #[cfg(debug_assertions)]
            {
                // a test says which window goes away or comes back
                let h = GetPropW(host, w!("fly")).0 as isize;
                if h != 0 {
                    let _ = RemovePropW(host, w!("fly"));
                    trace("click", Instant::now(), IsIconic(HWND(h as _)).as_bool() as u32 as f32);
                    if IsIconic(HWND(h as _)).as_bool() { apps::back(h) } else { apps::away(h) }
                }
                // the same as a click on its icon
                let h = GetPropW(host, w!("tap")).0 as isize;
                if h != 0 {
                    let _ = RemovePropW(host, w!("tap"));
                    let did = sh.tap(&h.to_string());
                    trace(if did { "click" } else { "spam" }, Instant::now(), apps::leaves(h, true) as u32 as f32);
                    if did {
                        if apps::leaves(h, true) { apps::away(h) } else { apps::back(h) }
                    }
                }
            }
            let at = Instant::now();
            // before anything slow, a window that just went away would leave a hole
            let over: Vec<HWND> = bars.iter().map(|b| b.hwnd).collect();
            let arrived = fly.step(&sh, &over, &|w, m| {
                let key = sh.wins.iter().find(|x| x.hwnd == w).map(|x| x.key.clone()).unwrap_or_default();
                let size = sh.th.on(custom::Area::Bar).v(custom::K::IconSize);
                match bars.iter().find(|b| b.mon == m).or(bars.first()) {
                    Some(b) => b.icon_of(&key, size),
                    None => geom::R::mid((m.left + m.right) as f32 / 2.0, m.bottom as f32 - 20.0, 40.0, 40.0),
                }
            });
            trace("fly", at, 0.0);
            let trip = fly.trip();
            if trip.map(|t| (t.0, t.1)) != was.map(|t| (t.0, t.1)) {
                let f = in_use(host);
                bars.iter_mut().for_each(|b| b.check(&sh, f, trip));
            }
            was = trip;
            if let Some(w) = arrived.and_then(|h| sh.wins.iter().find(|w| w.hwnd == h)) {
                bars.iter_mut().for_each(|b| b.hop(&w.key, 120.0));
            }

            let full = bars.iter().any(|b| b.is_full());
            let game = full && sh.cfg.free > 0;
            if full {
                let at = if game { free_mouse(host) } else { None };
                bars.iter_mut().for_each(|b| b.mouse_free(&sh, at));
            }

            // nothing may cover the bar, look more often while it is in use
            let used = bars.iter().any(|b| b.busy_pop() || b.ui.inside || b.drag.is_some());
            if FRONT || top.elapsed().as_millis() > if used { 40 } else { 200 } {
                top = Instant::now();
                let f = in_use(host);
                bars.iter_mut().for_each(|b| b.stay_on_top(f));
            }
            let at = Instant::now();
            if FRONT || slow.elapsed().as_millis() > 240 {
                FRONT = false;
                slow = Instant::now();
                let f = in_use(host);
                if sh.count_badges() {
                    bars.iter_mut().for_each(|b| b.dirty = true);
                }
                let mine = bars.iter().any(|b| b.input == f);
                if !mine && sh.active != f.0 as isize {
                    sh.active = f.0 as isize;
                    sh.used(sh.active);
                    // windows that opened while the bar was starting were never announced
                    apps::scan();
                    watch_size(f, &mut sizes);
                    if let Some(w) = sh.wins.iter().find(|w| w.hwnd == sh.active) {
                        sh.flash.remove(&w.key.clone());
                    }
                    for b in &mut bars {
                        if b.busy_pop() && !testing() && !b.waits_for_menu() {
                            b.close_pop();
                        }
                        b.dirty = true;
                    }
                }
                if !mine {
                    fly.front(&sh, f.0 as isize);
                    let l = foreground_lang();
                    if l != sh.lang {
                        sh.lang = l;
                        bars.iter_mut().for_each(|b| b.dirty = true);
                    }
                }
                if !preview {
                    taskbar::hide_again();
                    // Windows sometimes puts its own space back
                    for (_, m, _) in monitors() {
                        let h = bars.iter().map(|b| b.space()).find(|s| s.0 == m).map(|s| s.1).unwrap_or(0);
                        taskbar::reserve(m, h);
                    }
                }
                for b in &mut bars {
                    b.check(&sh, f, trip);
                    // workers behind a panel stop when it isn't drawn for a while
                    b.dirty |= b.busy_pop();
                }
                if let Some(t) = sh.cw.tick(&sh.cfg) {
                    ding(&sh);
                    let k = if t.starts_with("Timer") { "timer" } else { "focus" };
                    bars.iter_mut().for_each(|b| b.open(pops::Body::Toast(t.into(), 5.0), k));
                }
                if let Some((id, t)) = notes::due() {
                    toast::say(&t, "You wanted to be reminded", &["Done", "In 10 minutes"], &format!("todo:{id}"), true);
                }
                cal::tick();
                habits::tick();
            }
            trace("round", at, 0.0);
            if web::news() {
                bars.iter_mut().filter(|b| b.busy_pop()).for_each(|b| b.dirty = true);
            }
            if paper_at.elapsed().as_secs() >= 4 {
                paper_at = Instant::now();
                if web::tick() {
                    lean.again();
                }
                if !bars.iter().any(|b| b.busy_pop()) {
                    find::forget();
                }
                apps::scan();
                let s = wallpaper::stamp();
                if s != stamp {
                    stamp = s;
                    bars.iter_mut().for_each(|b| b.reload_paper());
                }
            }
            // a click anywhere else closes panels
            let down = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0;
            if down && !keys_down && !testing() {
                for b in &mut bars {
                    if !b.ui.inside && b.busy_pop() && !web::menu_of(b.input) {
                        b.close_pop();
                    }
                }
            }
            keys_down = down;

            if lean.step(bars.iter().any(|b| b.busy_pop() || b.pop.is_some() || b.old.is_some()) || list.is_open() || note.f.on || carry.on() || fly.on() || sh.mix.x < 1.0) {
                lean::tidy(&mut bars, &mut sh);
            }

            give_back(&mut bars, &sh);
            paste(&bars, &mut sh);
            carry.step(&mut bars, &mut sh);
            if sh.tool.is_some_and(|t| t.1.elapsed().as_millis() > 220) && bars.iter().all(|b| b.pop.is_none() && b.old.is_none()) {
                let (t, _) = sh.tool.take().unwrap();
                use_tool(&g, &mut bars, t);
                last = Instant::now();
            }
            keys::PANEL.store(bars.iter().any(|b| b.busy_pop() && !b.pop.as_ref().is_some_and(|p| p.typing())), Relaxed);

            let s = widgets::now().wSecond;
            if s != second {
                second = s;
                let song = sh.to.face("media") == "Line" && sh.live.media.as_ref().is_some_and(|m| m.playing);
                if s == 0 || sh.cw.running() || song {
                    bars.iter_mut().for_each(|b| b.dirty = true);
                } else if sh.cfg.seconds {
                    bars.iter_mut().for_each(|b| b.second());
                }
            }

            let dt = last.elapsed().as_secs_f32().min(0.033);
            last = Instant::now();
            let mixing = sh.mix.x < 1.0;
            if sh.tick_theme(dt) || mixing {
                bars.iter_mut().for_each(|b| b.dirty = true);
                note.f.dirty |= note.f.on;
                list.f.dirty |= list.f.on;
            }
            let (mut waits, mut who) = (vec![], vec![]);
            for (i, b) in bars.iter_mut().enumerate() {
                if b.ui.later && b.last.elapsed().as_millis() > 32 {
                    b.again();
                }
                if b.wants() && !b.ready {
                    b.ready = WaitForSingleObject(b.surf.wait, 0) == WAIT_OBJECT_0;
                }
                if b.wants() && b.ready {
                    b.ready = false;
                    let at = Instant::now();
                    b.frame(&mut sh);
                    trace(if i == 0 { "bar0" } else { "bar1" }, at, b.wide_now());
                }
                if b.wants() {
                    waits.push(b.surf.wait);
                    who.push(i);
                }
            }
            if list.wants() && list.f.free() {
                list.frame(&mut sh);
            }
            if note.wants() && note.f.free() {
                note.frame(&mut sh);
            }
            if g.lost.get() {
                // the graphics driver restarted: build everything again
                web::end();
                list.f.close();
                note.f.close();
                fly.close();
                fly.set(&sh.cfg);
                bars.drain(..).for_each(|mut b| b.close());
                std::thread::sleep(Duration::from_millis(500));
                g = Gfx::new()?;
                sh.new_gfx(g.clone());
                keys::SWITCH.store(false, Relaxed);
                list = switch::Switch::new(&sh)?;
                note = banner::Banner::new(&sh)?;
                bars = make_bars(&sh);
                if !preview {
                    bars.iter_mut().for_each(|b| b.dock(&sh, true));
                }
            }
            if !sh.out.is_empty() {
                let files = std::mem::take(&mut sh.out);
                let _ = ReleaseCapture();
                shelf::drag_out(&files, &mut || drag_tick(&mut bars, &mut sh));
                events();
                for b in &mut bars {
                    b.ui.left();
                    b.dirty = true;
                }
                sh.refresh();
            }
            let soon = list.soon() || note.soon() || sh.tool.is_some() || sh.paste.is_some() || carry.on() || fly.on() || bars.iter().any(|b| b.busy_pop() || b.ui.later);
            if list.wants() {
                waits.push(list.f.surf.wait);
            }
            if note.wants() {
                waits.push(note.f.surf.wait);
            }
            waits.extend(fly.wait());
            let t = if list.is_open() && !list.f.on { 10 } else if !waits.is_empty() { 100 } else if soon { 30 } else if game { 50 } else { (1001 - widgets::now().wMilliseconds as u32).min(250) };
            let r = MsgWaitForMultipleObjectsEx(Some(&waits), t, QS_ALLINPUT, MWMO_INPUTAVAILABLE).0 as usize;
            // the wait uses up the signal, so remember it
            if let Some(b) = who.get(r).and_then(|i| bars.get_mut(*i)) {
                b.ready = true;
            } else if let Some(h) = waits.get(r) {
                fly.woke(*h);
                (list.f.ready, note.f.ready) = (list.f.ready || *h == list.f.surf.wait, note.f.ready || *h == note.f.surf.wait);
            }
        }
        web::end();
        fly.close();
        list.f.close();
        note.f.close();
        bars.drain(..).for_each(|mut b| b.close());
        toast::restore();
        if !preview {
            taskbar::restore();
        }
        Ok(false)
    }
}

// a key opens or closes a panel, over the first tile that is there
fn key_panel(bars: &mut [Bar], sh: &mut Shared, kind: widgets::PopKind, over: &[&str]) {
    let open = bars.iter().any(|b| b.pop.as_ref().is_some_and(|p| p.kind() == Some(kind)));
    bars.iter_mut().filter(|b| b.busy_pop()).for_each(|b| b.close_pop());
    if open {
        return;
    }
    let m = unsafe {
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        // Start comes where the mouse is, what gets pasted belongs to the window in use
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let m = if kind == widgets::PopKind::Start { MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY) } else { MonitorFromWindow(HWND(sh.active as _), MONITOR_DEFAULTTOPRIMARY) };
        let _ = GetMonitorInfoW(m, &mut i);
        i.rcMonitor
    };
    let n = bars.iter().position(|b| b.mon == m).unwrap_or(0);
    if let Some(b) = bars.get_mut(n) {
        let at = over.iter().find(|k| b.tiles.iter().any(|t| t.key == **k)).unwrap_or(&over[0]);
        b.toggle(sh, kind, at);
    }
}

fn ding(sh: &Shared) {
    if !sh.quiet && !dry("ding") {
        use windows::Win32::Media::Audio::*;
        unsafe {
            let _ = PlaySoundW(w!("SystemNotification"), None, SND_ALIAS | SND_ASYNC);
        }
    }
}

// text from the clipboard list goes into the window that had the keyboard before
fn paste(bars: &[Bar], sh: &mut Shared) {
    let Some(t) = sh.paste else { return };
    let f = unsafe { GetForegroundWindow() };
    let held = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, VK_RETURN].iter().any(|v| unsafe { GetAsyncKeyState(v.0 as i32) } < 0);
    if t.elapsed().as_millis() > 2000 {
        sh.paste = None;
    } else if !held && t.elapsed().as_millis() > 70 && (testing() || !f.is_invalid() && !bars.iter().any(|b| b.input == f)) {
        sh.paste = None;
        // on the desktop it would make copies of files
        if f != unsafe { GetShellWindow() } && !matches!(apps::class(f).as_str(), "WorkerW" | "Progman") {
            tap(&[VK_CONTROL, VK_V]);
        }
    }
}

fn use_tool(g: &std::rc::Rc<Gfx>, bars: &mut [Bar], t: grab::Tool) {
    let got = grab::go(g, t);
    let Some(say) = tools::done(got) else { return };
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    let n = bars.iter().position(|b| unsafe { PtInRect(&b.mon, p) }.as_bool()).unwrap_or(0);
    if let Some(b) = bars.get_mut(n) {
        b.ui.left();
        b.open(pops::Body::Toast(say, 4.0), if t == grab::Tool::Shot { "shelf" } else { "tools" });
    }
}

// keeps the bars alive while Windows drags our files around
fn drag_tick(bars: &mut [Bar], sh: &mut Shared) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    for b in bars {
        // the shelf gets out of the way
        let mut q = p;
        unsafe {
            let _ = ScreenToClient(b.input, &mut q);
        }
        let k = b.ui.scale;
        if b.busy_pop() && !b.pop.as_ref().is_some_and(|x| x.rect().grow(24.0).has((q.x as f32 / k, q.y as f32 / k))) {
            b.close_pop();
        }
        if b.wants() && unsafe { WaitForSingleObject(b.surf.wait, 0) } == WAIT_OBJECT_0 {
            b.frame(sh);
        }
    }
}

// files that are dragged over the bar
#[derive(Default)]
struct Carry {
    over: bool,
    // the shelf was opened by this drag
    opened: bool,
    // the app under the mouse, and since when
    app: Option<(String, Instant)>,
}

impl Carry {
    fn on(&self) -> bool {
        self.over
    }
    fn step(&mut self, bars: &mut [Bar], sh: &mut Shared) {
        let Some(o) = shelf::over() else {
            if std::mem::take(&mut self.over) {
                for b in bars {
                    b.ui.left();
                    b.dirty = true;
                    if self.opened && b.busy_pop() {
                        b.close_pop();
                    }
                }
                *self = Carry::default();
            }
            return;
        };
        let Some(b) = bars.iter_mut().find(|b| b.input.0 as isize == o.hwnd) else { return };
        self.over = true;
        let mut p = POINT { x: o.at.0, y: o.at.1 };
        unsafe {
            let _ = ScreenToClient(b.input, &mut p);
        }
        b.ui.moved(p.x as f32, p.y as f32);
        b.dirty = true;
        let m = b.ui.mouse_at();
        let in_pop = b.busy_pop() && b.pop.as_ref().is_some_and(|p| p.rect().has(m));
        let app = if in_pop { None } else { b.tile_at(m).and_then(|t| t.key.strip_prefix("app:")).map(String::from) };
        if o.dropped {
            if !app.as_ref().is_some_and(|k| shelf::open_with(&sh.path_of(k), &o.files)) {
                shelf::add(&o.files);
                // stays open to show that they are there
                self.opened = false;
                show_shelf(b, sh);
            }
            return;
        }
        if let Some(k) = app {
            // resting on an app brings its window, to drop the files in there
            if self.app.as_ref().is_none_or(|a| a.0 != k) {
                self.app = Some((k, Instant::now()));
            } else if self.app.as_ref().is_some_and(|a| a.1.elapsed().as_millis() > 550) {
                if let Some(w) = sh.wins_of(&k).first() {
                    if sh.active != w.hwnd {
                        apps::activate(w.hwnd);
                    }
                }
                self.app = Some((k, Instant::now() + Duration::from_secs(3600)));
            }
            return;
        }
        self.app = None;
        self.opened |= show_shelf(b, sh);
    }
}

fn show_shelf(b: &mut Bar, sh: &Shared) -> bool {
    let closed = b.pop.as_ref().is_none_or(|p| p.kind() != Some(widgets::PopKind::Shelf));
    if closed {
        let at = ["shelf", "tools"].into_iter().find(|k| b.tiles.iter().any(|t| t.key == *k)).unwrap_or("");
        b.toggle(sh, widgets::PopKind::Shelf, at);
    }
    closed
}

// after typing in a panel the keyboard goes back to the window that had it
fn give_back(bars: &mut [Bar], sh: &Shared) {
    for b in bars {
        if b.back.is_some_and(|t| t <= Instant::now()) {
            b.back = None;
            if unsafe { GetForegroundWindow() } == b.input && !testing() {
                let h = HWND(sh.active as _);
                unsafe {
                    let h = if sh.active != 0 && IsWindow(Some(h)).as_bool() && !IsIconic(h).as_bool() { h } else { GetShellWindow() };
                    let _ = SetForegroundWindow(h);
                }
            }
        }
    }
}

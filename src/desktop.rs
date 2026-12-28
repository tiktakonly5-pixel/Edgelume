// The icons on the desktop. Explorer keeps them inside the space above its own taskbar,
// and spreads them out when that space changes. Both look wrong with our bar.
// So we remember where every icon was, and put them back whenever Explorer moved them by itself
use crate::{apps::class, config, still, still::*};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::{mpsc, Mutex},
    time::{Duration, Instant, SystemTime},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Diagnostics::Debug::*, Memory::*, Threading::*},
        UI::{Accessibility::*, Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const SPACE: usize = 4096;

// name of an icon and where it is
type Spot = (String, i32, i32);

// Explorer's icon list, with a bit of memory in Explorer to talk through
struct List {
    h: HWND,
    p: HANDLE,
    mem: *mut core::ffi::c_void,
}

impl Drop for List {
    fn drop(&mut self) {
        unsafe {
            let _ = VirtualFreeEx(self.p, self.mem, 0, MEM_RELEASE);
            let _ = CloseHandle(self.p);
        }
    }
}

fn find() -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        if matches!(class(h).as_str(), "Progman" | "WorkerW") {
            if let Ok(v) = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None) {
                if let Ok(v) = FindWindowExW(Some(v), None, w!("SysListView32"), None) {
                    *(l.0 as *mut HWND) = v;
                    return false.into();
                }
            }
        }
        true.into()
    }
    let mut h = HWND::default();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut h as *mut _ as isize));
    }
    (!h.is_invalid()).then_some(h)
}

impl List {
    fn open() -> Option<List> {
        let h = find()?;
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let p = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mem = VirtualAllocEx(p, None, SPACE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if mem.is_null() {
                let _ = CloseHandle(p);
                return None;
            }
            Some(List { h, p, mem })
        }
    }
    // never waits for an Explorer that hangs
    fn ask(&self, msg: u32, w: usize, l: isize) -> Option<usize> {
        let mut r = 0;
        let ok = unsafe { SendMessageTimeoutW(self.h, msg, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 500, Some(&mut r)) };
        (ok.0 != 0).then_some(r)
    }
    fn get<T: Default + Clone>(&self, n: usize) -> Option<Vec<T>> {
        let mut v = vec![T::default(); n];
        unsafe { ReadProcessMemory(self.p, self.mem, v.as_mut_ptr() as _, n * std::mem::size_of::<T>(), None).ok()? };
        Some(v)
    }

    fn areas(&self) -> Option<Vec<RECT>> {
        self.ask(LVM_GETNUMBEROFWORKAREAS, 0, self.mem as isize)?;
        let n = self.get::<u32>(1)?[0] as usize;
        if n == 0 || n > 16 {
            return None;
        }
        self.ask(LVM_GETWORKAREAS, n, self.mem as isize)?;
        self.get(n)
    }
    fn set_areas(&self, v: &[RECT]) {
        unsafe {
            if WriteProcessMemory(self.p, self.mem, v.as_ptr() as _, std::mem::size_of_val(v), None).is_ok() {
                self.ask(LVM_SETWORKAREAS, v.len(), self.mem as isize);
            }
        }
    }
    fn gap(&self) -> Option<(i32, i32)> {
        let v = self.ask(LVM_GETITEMSPACING, 0, 0)?;
        Some(((v & 0xffff) as i32, (v >> 16 & 0xffff) as i32))
    }
    fn name(&self, i: usize) -> Option<String> {
        let to = self.mem as usize + 1024;
        let v = LVITEMW { mask: LVIF_TEXT, iItem: i as i32, pszText: PWSTR(to as _), cchTextMax: 260, ..Default::default() };
        let mut b = [0u16; 260];
        unsafe {
            WriteProcessMemory(self.p, self.mem, &v as *const _ as _, std::mem::size_of::<LVITEMW>(), None).ok()?;
            let n = self.ask(LVM_GETITEMTEXTW, i, self.mem as isize)?.min(260);
            ReadProcessMemory(self.p, to as _, b.as_mut_ptr() as _, 520, None).ok()?;
            Some(String::from_utf16_lossy(&b[..n]))
        }
    }
    fn places(&self) -> Option<Vec<Spot>> {
        let n = self.ask(LVM_GETITEMCOUNT, 0, 0)?;
        (0..n.min(3000))
            .map(|i| {
                let s = self.name(i)?;
                self.ask(LVM_GETITEMPOSITION, i, self.mem as isize)?;
                let p = self.get::<POINT>(1)?[0];
                Some((s, p.x, p.y))
            })
            .collect()
    }

    fn picked(&self) -> Option<Vec<usize>> {
        let (mut v, mut i) = (vec![], usize::MAX);
        loop {
            let n = self.ask(LVM_GETNEXTITEM, i, LVNI_SELECTED as isize)? as i32;
            if n < 0 || v.len() > 3000 {
                return Some(v);
            }
            i = n as usize;
            v.push(i);
        }
    }
    // An icon pushes away the one it is put on, so this goes over them until all are right
    fn place(&self, to: &[(i32, i32)]) -> Option<()> {
        for _ in 0..8 {
            let now = self.places()?;
            if now.len() != to.len() {
                return None;
            }
            let mut off: Vec<usize> = (0..to.len()).filter(|i| (now[*i].1, now[*i].2) != to[*i]).collect();
            if off.is_empty() {
                break;
            }
            // the ones going up start at the top, so their place is free already
            off.sort_by_key(|i| if to[*i].1 < now[*i].2 { now[*i].2 } else { 1 << 20 | -now[*i].2 & 0xfffff });
            for i in off {
                self.move_to(i, to[i])?;
            }
        }
        Some(())
    }
    fn move_to(&self, i: usize, (x, y): (i32, i32)) -> Option<()> {
        self.ask(LVM_SETITEMPOSITION, i, ((y & 0xffff) << 16 | x & 0xffff) as isize).map(|_| ())
    }

    // how tall the picture of an icon is
    fn tall(&self) -> Option<i32> {
        let r = RECT { left: LVIR_ICON as i32, ..Default::default() };
        unsafe { WriteProcessMemory(self.p, self.mem, &r as *const _ as _, 16, None).ok()? };
        (self.ask(LVM_GETITEMRECT, 0, self.mem as isize)? != 0).then_some(())?;
        let r = self.get::<RECT>(1)?[0];
        Some(r.bottom - r.top)
    }
    // icons stand on a grid, and the user places them
    fn grid(&self) -> Option<(bool, bool)> {
        let ex = self.ask(LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0)? as u32;
        let own = unsafe { GetWindowLongW(self.h, GWL_STYLE) } as u32 & LVS_AUTOARRANGE != 0;
        Some((ex & LVS_EX_SNAPTOGRID != 0, !own))
    }
    // seconds since this Explorer started
    fn age(&self) -> u64 {
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        if unsafe { GetProcessTimes(self.p, a, b, c, d) }.is_err() {
            return u64::MAX;
        }
        let began = ((t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64) / 10_000_000;
        // Windows counts from 1601
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) + 11_644_473_600;
        now.saturating_sub(began)
    }
}

impl List {
    // where the icons belong now that some were dropped
    fn after(&self, d: &Drag, up: POINT, keep: bool) -> Option<Vec<(i32, i32)>> {
        let now = self.places()?;
        // some went into a folder or the bin
        if now.len() != d.from.len() || now.iter().zip(&d.from).any(|(a, b)| a.0 != b.0) {
            return Some(home(now, &d.from));
        }
        let moved = d.picked.iter().any(|i| now.get(*i) != d.from.get(*i));
        let mut o = RECT::default();
        let _ = unsafe { GetWindowRect(self.h, &mut o) };
        let (x, y, tall) = (up.x - o.left, up.y - o.top, self.tall()?);
        let on = d.from.iter().enumerate().any(|(i, p)| !d.picked.contains(&i) && x >= p.1 && x < p.1 + tall && y >= p.2 && y < p.2 + tall);
        if keep || on && !moved {
            return Some(d.from.iter().map(|p| (p.1, p.2)).collect());
        }
        Some(drop_at(&d.from, &d.picked, (up.x - d.down.x, up.y - d.down.y), &self.areas()?, self.gap()?))
    }
}

// the row an icon is in stays the same when the gap changes
fn in_rows(v: &[Spot], areas: &[RECT], from: i32, to: i32) -> Vec<Spot> {
    v.iter().map(|(n, x, y)| (n.clone(), *x, row(y - top(areas, *x, *y), from, to) + top(areas, *x, *y))).collect()
}
fn top(areas: &[RECT], x: i32, y: i32) -> i32 {
    areas.iter().find(|a| x >= a.left && x < a.right && y >= a.top && y < a.bottom).map(|a| a.top).unwrap_or(0)
}

// Which gap the icons really stand on. Explorer can load them a moment after we set ours,
// and then the next icon somebody moves pushes all the others down
fn pitch(v: &[Spot], areas: &[RECT], gap: i32) -> Option<i32> {
    let ys: Vec<i32> = v.iter().map(|(_, x, y)| y - top(areas, *x, *y)).collect();
    let first = *ys.iter().min()?;
    let on = |p: &i32| ys.iter().all(|y| (y - first) % p == 0);
    let wide = gap + gap / 8;
    std::iter::once(gap).chain(gap + 1..=wide).chain((gap - gap / 8..gap).rev()).filter(|p| *p > 0).find(on)
}

fn row(y: i32, from: i32, to: i32) -> i32 {
    y - (y as f32 / from as f32).round() as i32 * (from - to)
}

// A full column pushes all icons behind it along, so each one goes where its name was before.
// New ones stay in their row
fn home(rows: Vec<Spot>, was: &[Spot]) -> Vec<(i32, i32)> {
    let mut left: Vec<&Spot> = was.iter().collect();
    rows.into_iter()
        .map(|(n, x, y)| match left.iter().position(|w| w.0 == n) {
            Some(i) => {
                let w = left.remove(i);
                (w.1, w.2)
            }
            None => (x, y),
        })
        .collect()
}

// Explorer keeps its own idea of how tall a row is, and nobody can tell it another one.
// With every drop and refresh it lays out all icons with that, and most of them end up one row off
fn slid(now: &[Spot], to: &[(i32, i32)], gap: i32) -> bool {
    let off: Vec<_> = now.iter().zip(to).filter(|(n, t)| (n.1, n.2) != **t).collect();
    let row = off.iter().filter(|(n, t)| n.1 == t.0 && (n.2 - t.1).abs() == gap).count();
    !off.is_empty() && row * 10 >= off.len() * 9
}

// Where all icons belong after some of them were dropped: only these move,
// and the ones that stand in their way step aside to the nearest free place
fn drop_at(from: &[Spot], picked: &[usize], by: (i32, i32), areas: &[RECT], gap: (i32, i32)) -> Vec<(i32, i32)> {
    let mut to: Vec<(i32, i32)> = from.iter().map(|p| (p.1, p.2)).collect();
    let screen = |x: i32, y: i32| {
        let far = |a: &RECT| (a.left - x).max(x - a.right + 1).max(0) + (a.top - y).max(y - a.bottom + 1).max(0);
        areas.iter().min_by_key(|a| far(a)).copied().unwrap_or_default()
    };
    // the grid starts a bit inside of the screen
    let Some(&(x, y)) = to.first() else { return to };
    let a = screen(x, y);
    let inner = ((x - a.left).rem_euclid(gap.0), (y - a.top).rem_euclid(gap.1));
    let size = |a: &RECT| (((a.right - a.left) / gap.0).max(1), ((a.bottom - a.top) / gap.1).max(1));
    let cell = |a: &RECT, c: i32, r: i32| (a.left + inner.0 + c * gap.0, a.top + inner.1 + r * gap.1);
    let round = |v: i32, g: i32| (v as f32 / g as f32).round() as i32;

    let mut own: Vec<usize> = picked.iter().copied().filter(|i| *i < to.len()).collect();
    own.sort_by_key(|i| (to[*i].0, to[*i].1));
    let mut taken: HashMap<(i32, i32), usize> = to.iter().enumerate().filter(|(i, _)| !own.contains(i)).map(|(i, p)| (*p, i)).collect();
    let mut set = std::collections::HashSet::new();
    for i in own {
        let (x, y) = (to[i].0 + by.0, to[i].1 + by.1);
        let a = screen(x + gap.0 / 2, y + gap.1 / 2);
        let (cols, rows) = size(&a);
        let (mut c, mut r) = (round(x - a.left - inner.0, gap.0).clamp(0, cols - 1), round(y - a.top - inner.1, gap.1).clamp(0, rows - 1));
        let free = |r: &i32| !taken.contains_key(&cell(&a, c, *r));
        let (up, down) = ((0..r).rev().find(free), (r + 1..rows).find(free));
        let step = if up.is_some_and(|u| down.is_none_or(|d| r - u < d - r)) { -1 } else { 1 };
        // each one that is in the way takes the next place
        let mut who = i;
        for _ in 0..cols * rows {
            let p = cell(&a, c, r);
            if !set.contains(&p) {
                to[who] = p;
                if who == i {
                    set.insert(p);
                }
                match taken.insert(p, who) {
                    Some(o) => who = o,
                    None => break,
                }
            }
            r += step;
            if r == rows {
                (c, r) = ((c + 1) % cols, 0);
            }
        }
    }
    to
}

// what the mouse does on the desktop
#[derive(Default)]
struct Drag {
    down: POINT,
    from: Vec<Spot>,
    picked: Vec<usize>,
}
thread_local! {
    static DOWN: Cell<POINT> = const { Cell::new(POINT { x: 0, y: 0 }) };
    static NEWS: RefCell<Vec<News>> = const { RefCell::new(vec![]) };
}

enum News {
    Drag,
    Drop(POINT),
    // icons came or went
    Icons,
}

pub fn cursor() -> POINT {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    p
}
pub fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}
unsafe extern "system" fn on_event(_: HWINEVENTHOOK, e: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    // this runs inside of GetMessage, which goes on waiting
    let _ = unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0)) };
    if h == still::list() {
        match e {
            EVENT_SYSTEM_CAPTURESTART => DOWN.set(cursor()),
            EVENT_OBJECT_CREATE..=EVENT_OBJECT_REORDER => NEWS.with_borrow_mut(|n| {
                if !matches!(n.last(), Some(News::Icons)) {
                    n.push(News::Icons)
                }
            }),
            _ => {}
        }
    } else if matches!(e, EVENT_SYSTEM_CAPTURESTART | EVENT_SYSTEM_CAPTUREEND) && class(h) == "CLIPBRDWNDCLASS" {
        // the window that has the mouse while something is dragged
        NEWS.with_borrow_mut(|n| n.push(if e == EVENT_SYSTEM_CAPTURESTART { News::Drag } else { News::Drop(cursor()) }));
    }
}
struct Hooks(Vec<HWINEVENTHOOK>);
impl Hooks {
    fn new(h: HWND) -> Hooks {
        NEWS.take();
        unsafe {
            let mut pid = 0;
            let t = GetWindowThreadProcessId(h, Some(&mut pid));
            let on = |a, b| SetWinEventHook(a, b, None, Some(on_event), pid, t, WINEVENT_OUTOFCONTEXT);
            Hooks(vec![on(EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTUREEND), on(EVENT_OBJECT_CREATE, EVENT_OBJECT_REORDER)])
        }
    }
    fn on(&self) -> bool {
        self.0.first().is_some_and(|h| !h.is_invalid())
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        for h in self.0.drain(..).filter(|h| !h.is_invalid()) {
            let _ = unsafe { UnhookWinEvent(h) };
        }
    }
}

// the screens as the list counts them, in the order it has them
fn screens(h: HWND, areas: &[RECT], work: bool) -> Vec<RECT> {
    let mut o = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut o);
    }
    areas
        .iter()
        .map(|a| unsafe {
            let c = POINT { x: (a.left + a.right) / 2 + o.left, y: (a.top + a.bottom) / 2 + o.top };
            let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let m = MonitorFromPoint(c, MONITOR_DEFAULTTONULL);
            if m.is_invalid() || !GetMonitorInfoW(m, &mut i).as_bool() {
                return *a;
            }
            let r = if work { i.rcWork } else { i.rcMonitor };
            RECT { left: r.left - o.left, top: r.top - o.top, right: r.right - o.left, bottom: r.bottom - o.top }
        })
        .collect()
}

// One line for every set of screens and icon width: "0,0,2560,1440; 75 99".
// A game that changes the size of the screen must not spoil the gap of the normal one
fn known(text: &str, key: &str) -> Option<i32> {
    text.lines().find_map(|l| l.strip_prefix(key)?.trim().parse().ok())
}

pub struct Desktop {
    list: Option<List>,
    text: String,
    // where the icons were when all was well, for every set of screens
    was: HashMap<String, Vec<Spot>>,
    key: String,
    // look often until then, Explorer lays them out a few times after signing in
    busy: Instant,
    // icons still have to go to their places
    put: u32,
    read: Instant,
    gave_up: Option<Instant>,
    // the places we have are the real ones
    sure: bool,
    // what Explorer shows, and since when
    still: (Vec<Spot>, Instant),
    front: bool,
    fresh: bool,
    hooks: Hooks,
    drag: Option<Drag>,
    // when we last moved some
    placed: Instant,
}

const TRIES: u32 = 12;

impl Desktop {
    pub fn new() -> Self {
        let t = Instant::now();
        Self { list: None, text: std::fs::read_to_string(file()).unwrap_or_default(), was: HashMap::new(), key: String::new(), busy: t, put: 0, read: t, gave_up: None, sure: false, still: (vec![], t), front: false, fresh: true, hooks: Hooks(vec![]), drag: None, placed: t }
    }

    // looks once, and says how long to wait until the next time
    pub fn look(&mut self) -> Duration {
        if !self.list.as_ref().is_some_and(|l| unsafe { IsWindow(Some(l.h)) }.as_bool()) {
            self.list = List::open();
            self.drag = None;
            self.hooks = Hooks(vec![]);
            if let Some(l) = &self.list {
                self.hooks = Hooks::new(l.h);
                // Explorer just started: what we wrote down is right. Else somebody may have moved icons without us
                if std::mem::take(&mut self.fresh) {
                    self.was = load(l.age() < 180);
                    self.sure = !self.was.is_empty();
                }
                self.busy = Instant::now() + Duration::from_secs(20);
                self.put = TRIES;
                if still::list() != l.h {
                    still::follow(l.h);
                    let hid = self.sure && l.age() < 60 && !no_icons();
                    hold(|b| *b = Hold { sure: self.sure, found: Some(Instant::now()), hid, ..Default::default() });
                }
            }
        }
        if hold(|b| b.soon.take_if(|t| *t <= Instant::now()).is_some()) {
            still::ask();
            // no picture, nothing to watch
            hold(|b| b.watch = b.watch.filter(|_| b.busy()));
        }
        // Explorer can show it once more while it starts
        if hold(|b| b.hid) && seen(still::list()) {
            let _ = unsafe { ShowWindowAsync(still::list(), SW_HIDE) };
        }
        let (more, watch) = hold(|b| (b.wait(), b.watch.is_some()));
        if more {
            return Duration::from_millis(10);
        }
        if watch {
            self.put = self.put.max(1);
        }
        if self.fix().is_none() {
            // only busy, or gone for good?
            if !unsafe { IsWindow(Some(still::list())) }.as_bool() {
                hold(|b| b.off());
            }
            self.list = None;
            return Duration::from_millis(100);
        }
        if self.held() {
            return Duration::from_millis(if watch { 120 } else { 10 });
        }
        if let Some(t) = hold(|b| b.soon) {
            return t.saturating_duration_since(Instant::now());
        }
        Duration::from_millis(if self.put > 0 || self.busy > Instant::now() { 40 } else { 1000 })
    }

    // shows the icons again once all are right
    fn held(&self) -> bool {
        let there = self.list.as_ref().and_then(|l| l.ask(LVM_GETITEMCOUNT, 0, 0)).unwrap_or(0);
        let all = self.was.get(&self.key).is_none_or(|w| there + 5 >= w.len());
        hold(|b| {
            let (now, long) = (Instant::now(), b.too_long());
            if !b.busy() || b.hid && there == 0 && !long {
                return b.busy();
            }
            // it may have begun while we looked at the icons
            if b.wait() {
                return true;
            }
            // the last ones that were moved have to be painted too
            let good = self.put == 0 && self.placed.elapsed().as_millis() >= 100 && b.quiet(if there == 0 { 1200 } else if all { 60 } else { 300 });
            if b.hid {
                if good || long {
                    b.off();
                    (b.soon, b.watch) = (Some(now + Duration::from_millis(300)), Some(now + Duration::from_secs(9)));
                }
                return b.hid;
            }
            if b.watch.is_some_and(|t| t > now) && !long && !clicks() {
                if let (true, Some(l), Some(s)) = (good, &self.list, &b.still) {
                    let _ = s.copy(l.h, &b.some);
                }
                return true;
            }
            if good || long || b.watch.is_some() {
                b.off();
                if long {
                    b.tired = Some(now + Duration::from_secs(2));
                }
            }
            b.busy()
        })
    }

    // what happened since the last time, true = look at the icons now
    fn news(&mut self) -> bool {
        let mut look = false;
        for n in NEWS.take() {
            match n {
                News::Drag => self.drag = self.dragged(),
                News::Drop(p) => {
                    if let Some(d) = self.drag.take() {
                        look |= self.dropped(d, p).is_some();
                    }
                }
                News::Icons => {
                    self.read = Instant::now() - Duration::from_secs(1);
                    self.front = true;
                    look = true;
                }
            }
        }
        look
    }
    fn dragged(&self) -> Option<Drag> {
        let l = self.list.as_ref()?;
        let other = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_LBUTTON } else { VK_RBUTTON };
        // the right button asks what to do first
        if l.grid()? != (true, true) || held(other) || self.put > 0 || !self.sure {
            return None;
        }
        Some(Drag { down: DOWN.get(), picked: l.picked()?, from: l.places()? })
    }
    fn dropped(&mut self, d: Drag, up: POINT) -> Option<()> {
        let l = self.list.as_ref()?;
        let keep = held(VK_ESCAPE) || held(VK_CONTROL) || held(VK_MENU) || unsafe { WindowFromPoint(up) } != l.h;
        // nobody has to see how they jump down and up again
        l.ask(WM_SETREDRAW, 0, 0);
        let to = l.after(&d, up, keep);
        let ok = to.as_ref().and_then(|to| l.place(to));
        if l.ask(WM_SETREDRAW, 1, 0).is_none() {
            let _ = unsafe { PostMessageW(Some(l.h), WM_SETREDRAW, WPARAM(1), LPARAM(0)) };
        }
        ok?;
        self.was.insert(self.key.clone(), l.places()?);
        save(&self.was, false);
        // it may do it again a moment later
        self.put = 3;
        self.busy = self.busy.max(Instant::now() + Duration::from_millis(600));
        Some(())
    }

    fn fix(&mut self) -> Option<()> {
        let l = self.list.as_ref()?;
        let n = l.ask(LVM_GETITEMCOUNT, 0, 0)?;
        let (mut gap, areas) = (l.gap()?, l.areas()?);
        let want = screens(l.h, &areas, false);
        if n == 0 {
            self.busy = self.busy.max(Instant::now() + Duration::from_secs(1));
            // icons that come in later have to fit
            if !self.was.is_empty() && areas != want {
                l.set_areas(&want);
            }
            return Some(());
        }
        let old = format!("{} {} ", want.iter().map(|r| format!("{},{},{},{};", r.left, r.top, r.right, r.bottom)).collect::<String>(), gap.0);
        let key = format!("{old}{}: ", l.tall()?);
        let new = key != self.key;
        if new {
            self.sure = self.was.contains_key(&key);
            self.key = key.clone();
            self.still = (vec![], Instant::now());
        }
        // Nothing written down yet, so Explorer's own layout is right. Let it finish before we touch anything
        if !self.sure && !self.was.contains_key(&key) {
            self.busy = self.busy.max(Instant::now() + Duration::from_secs(1));
            if self.read.elapsed().as_millis() > 150 {
                self.read = Instant::now();
                let now = l.places()?;
                if now != self.still.0 {
                    self.still = (now, Instant::now());
                }
            }
            if self.still.0.is_empty() || self.still.1.elapsed().as_millis() < 1600 {
                return Some(());
            }
        }
        hold(|b| {
            b.sure = self.sure;
            if let (true, Some(w)) = (b.some.is_empty() || new, self.was.get(&self.key).filter(|w| !w.is_empty())) {
                b.some = (0..4).map(|i| &w[i * (w.len() - 1) / 3]).map(|p| (p.1, p.2)).collect();
                let full = want.iter().filter(|a| w.iter().any(|p| p.1 >= a.left && p.1 < a.right && p.2 >= a.top && p.2 < a.bottom));
                b.area = full.copied().reduce(|a, b| RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }).unwrap_or_default();
            }
            // all of them were loaded again
            if self.sure && std::mem::take(&mut b.came) >= MANY.min(n) {
                self.put = TRIES;
            }
        });
        let mut moved = new || areas != want;
        if areas != want {
            still::ask();
        }
        // first the room, else the lowest row doesn't fit
        if areas != want {
            l.set_areas(&want);
            gap = l.gap()?;
        }
        let good = match known(&self.text, &key).or(known(&self.text, &old)) {
            Some(y) if near(gap.1, y) => y,
            // new screens, or icons of another size
            _ => gap.1,
        };
        if known(&self.text, &key) != Some(good) {
            self.text = self.text.lines().filter(|l| !l.starts_with(&key) && !l.starts_with(&old)).map(|l| format!("{l}\n")).collect::<String>() + &format!("{key}{good}\n");
            let _ = std::fs::write(file(), &self.text);
        }
        if gap.1 != good {
            still::ask();
            l.ask(LVM_SETICONSPACING, 0, (good << 16 | gap.0) as isize)?;
            moved = true;
        }
        if moved {
            self.busy = self.busy.max(Instant::now() + Duration::from_secs(4));
            self.put = TRIES;
        }
        let was = self.was.get(&self.key);
        let other = was.is_none_or(|w| w.len() != n);
        if other && self.busy > Instant::now() {
            self.put = self.put.max(3);
        }
        // icons only move while somebody uses the desktop, or when one comes or goes
        let f = unsafe { GetForegroundWindow() };
        let front = f.is_invalid() || matches!(class(f).as_str(), "Progman" | "WorkerW");
        let used = front || std::mem::replace(&mut self.front, front);
        if self.put == 0 && !other && !(used && self.read.elapsed().as_millis() > 400) {
            return Some(());
        }
        self.read = Instant::now();
        let (snap, free) = l.grid()?;
        let now = l.places()?;
        if !free {
            self.put = 0;
            hold(|b| b.sure = false);
            return Some(());
        }
        let on = if snap { pitch(&now, &want, good) } else { Some(good) };
        if !self.sure && was.is_none() {
            let from = std::mem::take(&mut self.still.0);
            let p = if snap { pitch(&from, &want, good).unwrap_or(good) } else { good };
            self.was.insert(self.key.clone(), in_rows(&from, &want, p, good));
            self.put = TRIES;
        }
        let loose = on != Some(good);
        let back = snap && on == Some(good) && self.hooks.on() && self.was.get(&self.key).is_some_and(|w| slid(&now, &home(now.clone(), w), good));
        if self.put > 0 || (loose || back) && self.gave_up.is_none_or(|t| t.elapsed().as_secs() > 60) {
            let rows = on.map(|p| in_rows(&now, &want, p, good)).unwrap_or_else(|| now.clone());
            let to = home(rows, self.was.get(&self.key).map(|w| w.as_slice()).unwrap_or(&[]));
            let off: Vec<_> = to.iter().enumerate().filter(|(i, p)| (now[*i].1, now[*i].2) != **p).collect();
            if !off.is_empty() {
                self.put = if self.put == 0 { TRIES } else { self.put - 1 };
                still::ask();
                l.place(&to)?;
                self.placed = Instant::now();
                if self.put == 0 {
                    self.gave_up = Some(Instant::now());
                }
                return Some(());
            }
        }
        self.put = 0;
        // half of them on another grid is nothing to remember
        if on == Some(good) {
            let first = !std::mem::replace(&mut self.sure, true);
            if first || self.was.get(&self.key) != Some(&now) {
                self.was.insert(self.key.clone(), now);
                save(&self.was, false);
            }
        }
        Some(())
    }
}

// Explorer only ever shifts the gap by a few pixels, more means that somebody chose another size
fn near(now: i32, was: i32) -> bool {
    (now - was).abs() <= was / 8
}

fn places_file() -> std::path::PathBuf {
    config::dir().join("desktop-icons.txt")
}
const CLOSED: &str = "closed";

fn save(all: &HashMap<String, Vec<Spot>>, closed: bool) {
    let mut t = format!("{}\n", if closed { CLOSED } else { "" });
    for (k, v) in all {
        t += &format!("={k}\n");
        v.iter().for_each(|(n, x, y)| t += &format!("{x} {y} {n}\n"));
    }
    // a power cut must not leave half a file
    let new = places_file().with_extension("new");
    if std::fs::write(&new, t).is_ok() {
        let _ = std::fs::rename(new, places_file());
    }
}
fn read(t: &str) -> HashMap<String, Vec<Spot>> {
    let (mut all, mut key): (HashMap<String, Vec<Spot>>, _) = (HashMap::new(), String::new());
    for l in t.lines().skip(1) {
        if let Some(k) = l.strip_prefix('=') {
            key = k.into();
        } else {
            let mut p = l.splitn(3, ' ');
            if let (Some(Ok(x)), Some(Ok(y)), Some(n)) = (p.next().map(|v| v.parse()), p.next().map(|v| v.parse()), p.next()) {
                all.entry(key.clone()).or_default().push((n.into(), x, y));
            }
        }
    }
    all
}
fn load(signed_in: bool) -> HashMap<String, Vec<Spot>> {
    let t = std::fs::read_to_string(places_file()).unwrap_or_default();
    let new = std::fs::metadata(places_file()).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|e| e.as_secs() < 60);
    // closed on purpose: only good for a quick restart
    if new || signed_in && t.lines().next() != Some(CLOSED) {
        read(&t)
    } else {
        HashMap::new()
    }
}

// Explorer can be busy for a while after signing in, so all this has its own thread
static KEEPER: Mutex<Option<(mpsc::Sender<()>, std::thread::JoinHandle<()>)>> = Mutex::new(None);

pub fn keep() {
    still::start();
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || {
        let mut d = Desktop::new();
        loop {
            let next = Instant::now() + d.look();
            loop {
                let left = next.saturating_duration_since(Instant::now()).as_millis() as u32;
                let mut m = MSG::default();
                unsafe {
                    // MsgWaitForMultipleObjects sleeps on when Explorer has news, GetMessage doesn't
                    let t = SetTimer(None, 0, left.max(1), None);
                    let _ = GetMessageW(&mut m, None, 0, 0);
                    let _ = KillTimer(None, t);
                    DispatchMessageW(&m);
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                }
                if !matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                    hold(|b| b.off());
                    return;
                }
                if d.news() || Instant::now() >= next {
                    break;
                }
            }
        }
    });
    *KEEPER.lock().unwrap() = Some((tx, t));
}
pub fn leave() {
    if let Some((tx, t)) = KEEPER.lock().unwrap().take() {
        let _ = tx.send(());
        // wakes it up
        let _ = unsafe { PostThreadMessageW(GetThreadId(HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&t))), WM_NULL, WPARAM(0), LPARAM(0)) };
        let _ = t.join();
        still::stop();
    }
}

fn file() -> std::path::PathBuf {
    config::dir().join("desktop-gap.txt")
}

fn seen(list: HWND) -> bool {
    unsafe { GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0 }
}
// the user has them turned off
fn no_icons() -> bool {
    use windows::Win32::System::Registry::*;
    let (mut off, mut n) = (0u32, 4u32);
    let k = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
    let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, k, w!("HideIcons"), RRF_RT_REG_DWORD, None, Some(&mut off as *mut _ as _), Some(&mut n)) };
    off != 0
}
// they are hidden for a moment after signing in. If the bar dies right then, somebody has to bring them back
fn show(l: &List) {
    if !seen(l.h) && !no_icons() {
        let _ = unsafe { ShowWindowAsync(l.h, SW_SHOWNA) };
    }
}
pub fn show_icons() {
    if let Some(l) = List::open() {
        show(&l);
    }
}

// the Windows taskbar is back and needs its strip again
pub fn give_back() {
    leave();
    if let Ok(t) = std::fs::read_to_string(places_file()) {
        save(&read(&t), true);
    }
    if let Some(l) = List::open() {
        l.ask(WM_SETREDRAW, 1, 0);
        show(&l);
        if let Some(a) = l.areas() {
            l.set_areas(&screens(l.h, &a, true));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_keep_their_row() {
        for r in 0..13 {
            assert_eq!(row(2 + 104 * r, 104, 99), 2 + 99 * r);
        }
        assert_eq!(row(2, 104, 99), 2);
    }

    #[test]
    fn a_full_column_comes_back() {
        let was: Vec<Spot> = [("a", 0, 2), ("b", 0, 101), ("a", 0, 200), ("c", 75, 2)].map(|(n, x, y)| (n.into(), x, y)).into();
        // in another order, everything pushed along, one new
        let now: Vec<Spot> = [("c", 75, 101), ("a", 0, 101), ("new", 75, 200), ("b", 0, 2), ("a", 75, 2)].map(|(n, x, y)| (n.into(), x, y)).into();
        assert_eq!(home(now, &was), [(75, 2), (0, 2), (75, 200), (0, 101), (0, 200)]);
    }

    #[test]
    fn only_small_shifts_are_undone() {
        assert!(near(104, 94) && near(99, 94) && near(89, 94));
        assert!(!near(130, 99) && !near(75, 99));
    }

    #[test]
    fn icons_on_a_wider_grid_are_noticed() {
        let a = [RECT { left: 0, top: 0, right: 2560, bottom: 1440 }];
        let at = |p: i32| -> Vec<Spot> { [0, 1, 4, 5, 10, 12].map(|r| (format!("i{r}"), 13, 2 + p * r)).into() };
        assert_eq!(pitch(&at(94), &a, 94), Some(94));
        assert_eq!(pitch(&at(104), &a, 94), Some(104));
        assert_eq!(in_rows(&at(104), &a, 104, 94), at(94));
        assert_eq!(pitch(&at(94), &a, 99), Some(94));
        // no grid at all
        assert_eq!(pitch(&[("a".into(), 0, 0), ("b".into(), 0, 7)], &a, 94), None);
    }

    #[test]
    fn only_the_dropped_icon_moves() {
        let a = [RECT { left: 2560, top: 0, right: 5120, bottom: 1440 }, RECT { left: 0, top: 0, right: 2560, bottom: 1440 }];
        let at = |c: i32, r: i32| (2573 + 75 * c, 2 + 94 * r);
        let v: Vec<Spot> = [(0, 4), (0, 5), (0, 6), (1, 5), (1, 13)].map(|(c, r)| (format!("{c}{r}"), at(c, r).0, at(c, r).1)).into();
        let go = |p: &[usize], by| drop_at(&v, p, by, &a, (75, 94));
        // one down, a bit crooked
        assert_eq!(go(&[4], (9, 80)), [at(0, 4), at(0, 5), at(0, 6), at(1, 5), at(1, 14)]);
        // not below the last row
        assert_eq!(go(&[4], (0, 900))[4], at(1, 14));
        // on another one: that goes up, where it is free
        assert_eq!(go(&[3], (-75, -94)), [at(0, 3), at(0, 5), at(0, 6), at(0, 4), at(1, 13)]);
        // or down, and the next too
        assert_eq!(go(&[3], (-75, 0)), [at(0, 4), at(0, 6), at(0, 7), at(0, 5), at(1, 13)]);
        // a free place right above is nearer
        assert_eq!(go(&[0], (0, 94)), [at(0, 5), at(0, 4), at(0, 6), at(1, 5), at(1, 13)]);
        // two of them, over the place of one of them
        assert_eq!(go(&[0, 1], (0, 94)), [at(0, 5), at(0, 6), at(0, 7), at(1, 5), at(1, 13)]);
        // to the other screen
        assert_eq!(go(&[0], (-2560, 0))[0], (13, at(0, 4).1));
    }

    #[test]
    fn a_new_layout_by_explorer_is_seen() {
        let v: Vec<Spot> = (0..13).map(|r| (format!("{r}"), 13, 2 + 94 * (r + (r > 4) as i32))).collect();
        let was: Vec<(i32, i32)> = (0..13).map(|r| (13, 2 + 94 * r)).collect();
        assert!(slid(&v, &was, 94));
        assert!(!slid(&v[..5], &was[..5], 94));
        // sorted by name
        let sorted: Vec<(i32, i32)> = (0..13).map(|r| (13 + 75 * (r % 3), 2 + 94 * (12 - r))).collect();
        assert!(!slid(&v, &sorted, 94));
    }

    #[test]
    fn places_survive_the_file() {
        let t = "\n=0,0,9,9; 75 49: \n13 2 my file.txt\n88 -96 b\n=other\n1 2  two  spaces\n";
        let m = read(t);
        assert_eq!(m["0,0,9,9; 75 49: "], [("my file.txt".into(), 13, 2), ("b".into(), 88, -96)]);
        assert_eq!(m["other"], [(" two  spaces".into(), 1, 2)]);
    }

    #[test]
    fn a_gap_belongs_to_its_screens() {
        let t = "0,0,2560,1440; 75 99\n0,0,1280,960; 75 92\n";
        assert_eq!(known(t, "0,0,2560,1440; 75 "), Some(99));
        assert_eq!(known(t, "0,0,1280,960; 75 "), Some(92));
        assert_eq!(known(t, "0,0,1280,960; 90 "), None);
    }
}

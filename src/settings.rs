use crate::{warp, ai, bar::*, config::*, counts, custom::*, geom::*, gfx::*, icons::*, live, panel, taskbar, theme::*, ui::*, wallpaper::{self, *}, widgets::*};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::ID2D1Bitmap1, Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Threading::*},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

#[path = "tune.rs"]
mod tune;
#[path = "welcome.rs"]
mod welcome;

const TOP: f32 = 46.0;
// numbers of the pages that are more than a list
const TUNE: usize = 2;
const PAGES: [(&str, &str); 9] = [("General", HOME), ("Look", PALETTE), ("Customize", BRUSH), ("Widgets", GRID), ("Apps and services", USER), ("AI", ASK), ("Behaviour", SLIDERS), ("Animations", POUR), ("About", INFO)];

pub const CITIES: &[(&str, &str, &str)] = &[
    ("LAX", "Los Angeles", "Pacific Standard Time"),
    ("DEN", "Denver", "Mountain Standard Time"),
    ("CHI", "Chicago", "Central Standard Time"),
    ("NYC", "New York", "Eastern Standard Time"),
    ("SAO", "São Paulo", "E. South America Standard Time"),
    ("LON", "London", "GMT Standard Time"),
    ("PAR", "Paris", "Romance Standard Time"),
    ("BER", "Berlin", "W. Europe Standard Time"),
    ("KYV", "Kyiv", "FLE Standard Time"),
    ("IST", "Istanbul", "Turkey Standard Time"),
    ("DXB", "Dubai", "Arabian Standard Time"),
    ("DEL", "Delhi", "India Standard Time"),
    ("BKK", "Bangkok", "SE Asia Standard Time"),
    ("SHA", "Shanghai", "China Standard Time"),
    ("SIN", "Singapore", "Singapore Standard Time"),
    ("SEL", "Seoul", "Korea Standard Time"),
    ("TYO", "Tokyo", "Tokyo Standard Time"),
    ("SYD", "Sydney", "AUS Eastern Standard Time"),
    ("AKL", "Auckland", "New Zealand Standard Time"),
];

thread_local! {
    static APP: RefCell<Option<Set>> = const { RefCell::new(None) };
    static BUTTONS: Cell<(i32, i32, i32)> = const { Cell::new((0, 0, 0)) };
    static BEAM: Cell<bool> = const { Cell::new(false) };
    static ROWS: Cell<f32> = const { Cell::new(60.0) };
}

extern "system" fn wnd(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            // no system frame, but keep its shadow, snapping and animations
            WM_NCCALCSIZE if w.0 != 0 => {
                if IsZoomed(h).as_bool() {
                    let d = GetDpiForWindow(h);
                    let p = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d);
                    let (x, y) = (GetSystemMetricsForDpi(SM_CXSIZEFRAME, d) + p, GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + p);
                    let r = &mut *(l.0 as *mut RECT);
                    (r.left, r.right, r.top, r.bottom) = (r.left + x, r.right - x, r.top + y, r.bottom - y);
                }
                return LRESULT(0);
            }
            WM_NCHITTEST => {
                let mut p = POINT { x: (l.0 & 0xffff) as i16 as i32, y: ((l.0 >> 16) & 0xffff) as i16 as i32 };
                let _ = ScreenToClient(h, &mut p);
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let (wide, tall, e) = BUTTONS.get();
                if p.y >= 0 && p.y < tall && p.x >= r.right - wide {
                    return LRESULT(HTCLIENT as isize);
                }
                if !IsZoomed(h).as_bool() {
                    let (a, b, c, d) = (p.x < e, p.x >= r.right - e, p.y < e, p.y >= r.bottom - e);
                    let hit = match (a, b, c, d) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, ..) => HTLEFT,
                        (_, true, ..) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        (_, _, _, true) => HTBOTTOM,
                        _ => HTNOWHERE,
                    };
                    if hit != HTNOWHERE {
                        return LRESULT(hit as isize);
                    }
                }
                return LRESULT(if p.y < tall { HTCAPTION } else { HTCLIENT } as isize);
            }
            WM_GETMINMAXINFO => {
                let k = GetDpiForWindow(h) as f32 / 96.0;
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (860.0 * k) as i32, y: (560.0 * k) as i32 };
                return LRESULT(0);
            }
            WM_SETCURSOR if BEAM.get() && (l.0 & 0xffff) as u32 == HTCLIENT => {
                SetCursor(LoadCursorW(None, IDC_IBEAM).ok());
                return LRESULT(1);
            }
            WM_NCACTIVATE => return DefWindowProcW(h, m, w, LPARAM(-1)),
            WM_ERASEBKGND => return LRESULT(1),
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            WM_MOUSEMOVE if !crate::testing() => {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            // moving and resizing run their own loop, so draw from here
            WM_ENTERSIZEMOVE => {
                SetTimer(Some(h), 1, 5, None);
            }
            WM_EXITSIZEMOVE => {
                let _ = KillTimer(Some(h), 1);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => {}
        }
        if m != WM_SETCURSOR && m != WM_GETICON {
            crate::EVENTS.with_borrow_mut(|v| v.push(crate::Ev { hwnd: h, msg: m, w, l }));
        }
        if m == WM_SIZE || m == WM_TIMER {
            tick();
        }
        DefWindowProcW(h, m, w, l)
    }
}

fn tick() {
    APP.with(|a| {
        if let Ok(mut a) = a.try_borrow_mut() {
            if let Some(s) = a.as_mut() {
                s.tick();
            }
        }
    });
}

pub fn run() -> Result<()> {
    unsafe {
        let class = w!("EdgelumeSettings");
        let style = std::env::args().find_map(|a| a.strip_prefix("--style=")?.parse::<usize>().ok());
        if let Ok(h) = FindWindowW(class, None) {
            if let Some(n) = style {
                crate::tell_with(class, w!("EdgelumeShow"), n);
            }
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
            return Ok(());
        }
        let i: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = LoadIconW(Some(i), PCWSTR(1 as _)).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wnd), hInstance: i, lpszClassName: class, hIcon: icon, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });

        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        if let Some(x) = std::env::var("EDGELUME_TEST").ok().and_then(|v| v.parse::<i32>().ok()) {
            p = POINT { x: x + 40, y: 40 };
        }
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let k = dx as f32 / 96.0;
        let a = mi.rcWork;
        let (w, h) = (((1080.0 * k) as i32).min(a.right - a.left - 40), ((740.0 * k) as i32).min(a.bottom - a.top - 40));
        let (x, y) = ((a.left + a.right - w) / 2, (a.top + a.bottom - h) / 2);
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, class, w!("Edgelume"), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, Some(i), None)?;
        DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 1 })?;
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);

        crate::apps::start();
        live::host(hwnd);
        let g = Gfx::new()?;
        let mut set = Set::new(g, hwnd)?;
        if let Some(n) = style {
            set.open_style(n);
        } else if !set.sh.cfg.met {
            set.hello = Some(0);
        }
        APP.with(|a| *a.borrow_mut() = Some(set));
        tick();
        let _ = ShowWindow(hwnd, if crate::testing() { SW_SHOWNOACTIVATE } else { SW_SHOW });
        // the first start: our bar is there at once, so every choice shows on the real one
        APP.with(|a| {
            if let Some(s) = a.borrow_mut().as_mut().filter(|s| s.hello.is_some() && !s.sh.cfg.enabled) {
                s.choose(true);
            }
        });

        loop {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    // everything that draws has to go before the program ends
                    if let Some(mut s) = APP.take() {
                        s.flush();
                    }
                    return Ok(());
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            tick();
            let (wait, t) = APP.with(|a| {
                let a = a.borrow();
                let s = a.as_ref().unwrap();
                (s.dirty.then_some(s.surf.wait), if s.dirty { 100 } else if s.unsaved || s.asked.is_some() || s.ui.later { 30 } else { (1001 - now().wMilliseconds as u32).min(500) })
            });
            let v: Vec<HANDLE> = wait.into_iter().collect();
            let r = MsgWaitForMultipleObjectsEx(Some(&v), t, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            if !v.is_empty() && r == WAIT_OBJECT_0 {
                APP.with(|a| a.borrow_mut().as_mut().unwrap().ready = true);
            }
        }
    }
}

// what comes back from the threads that ask around
enum News {
    Cities(String, Vec<(String, City)>),
    Ai(&'static str, ai::Report),
    Num(String, counts::Count),
}

// an AI service as this window knows it
#[derive(Default)]
struct Seen {
    since: Option<Instant>,
    rep: ai::Report,
    key: bool,
}

pub struct Set {
    hwnd: HWND,
    surf: Surface,
    ui: Ui,
    sh: Shared,
    demo: live::Live,
    page: usize,
    // the welcome screen: 0 hello, then three steps
    hello: Option<usize>,
    enter: Spring,
    scroll: Spring,
    to: f32,
    tall: f32,
    grab: Option<f32>,
    mon: (isize, RECT),
    pics: [Option<ID2D1Bitmap1>; 3],
    // the little window on the page for animations, when the big example was started, and which way
    toy: Option<(String, warp::Pic)>,
    trip: (f32, bool),
    dirty: bool,
    ready: bool,
    last: Instant,
    second: u16,
    unsaved: bool,
    saved: Instant,
    // the field with the caret, and all fields on the page
    focus: u64,
    fields: Vec<u64>,
    city: Field,
    found: Vec<(String, City)>,
    asked: Option<Instant>,
    key: Field,
    key_for: usize,
    ai: HashMap<&'static str, Seen>,
    // adding a follower or app tile: which service, and what was typed
    num: Field,
    num_key: Field,
    num_for: usize,
    num_open: bool,
    num_has: bool,
    num_wait: Option<Instant>,
    num_say: String,
    counts: BTreeMap<String, counts::Count>,
    net: (Sender<News>, Receiver<News>),
    tune: tune::Tune,
    pub jump: bool,
    // the wallpaper leaves a part of the screen empty
    stripes: bool,
    armed: bool,
    auto: bool,
    eleven: bool,
}

impl Set {
    fn new(g: std::rc::Rc<Gfx>, hwnd: HWND) -> Result<Set> {
        let mut r = RECT::default();
        unsafe { GetClientRect(hwnd, &mut r)? };
        let surf = Surface::new(&g, hwnd, r.right as u32, r.bottom as u32)?;
        let ui = Ui::new(Pen::new(&g, &surf.dc), 1.0);
        let sh = Shared::new(g, Config::load());
        let page = std::env::var("EDGELUME_PAGE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        Ok(Set {
            hwnd,
            surf,
            ui,
            sh,
            demo: live::demo(),
            page,
            hello: None,
            enter: Spring::at(0.0),
            scroll: Spring::at(0.0),
            to: 0.0,
            tall: 0.0,
            grab: None,
            mon: (0, RECT::default()),
            pics: [None, None, None],
            toy: None,
            trip: (-300.0, true),
            dirty: true,
            ready: false,
            last: Instant::now(),
            second: 99,
            unsaved: false,
            saved: Instant::now(),
            focus: 0,
            fields: vec![],
            city: Field::default(),
            found: vec![],
            asked: None,
            key: Field::secret(),
            key_for: 0,
            ai: ai::MAKERS.iter().map(|m| (m.id, Seen { key: ai::key_of(m.id).is_some(), ..Default::default() })).collect(),
            num: Field::default(),
            num_key: Field::secret(),
            num_for: 0,
            num_open: false,
            num_has: false,
            num_wait: None,
            num_say: String::new(),
            counts: if crate::testing() { counts::demo() } else { counts::saved() },
            net: channel(),
            tune: Default::default(),
            jump: false,
            stripes: false,
            armed: false,
            auto: taskbar::autostart_on(),
            eleven: windows_build() >= 22000,
        })
    }

    fn change(&mut self) {
        self.sh.cfg.items = self.sh.order.clone();
        self.sh.set_theme();
        self.unsaved = true;
        self.dirty = true;
    }

    fn flush(&mut self) {
        if self.unsaved {
            self.unsaved = false;
            self.saved = Instant::now();
            self.sh.cfg.save();
            crate::tell(w!("EdgelumeBar"), w!("EdgelumeReload"));
        }
    }

    // the big switch: our bar or the one from Windows
    fn choose(&mut self, on: bool) {
        self.sh.cfg.enabled = on;
        self.dirty = true;
        if crate::dry(&format!("own bar {on}")) {
            return;
        }
        self.unsaved = true;
        self.flush();
        self.set_auto(on);
        let running = unsafe { FindWindowW(w!("EdgelumeBar"), None).is_ok() };
        if on && !running {
            crate::open_bar();
        } else if !on && !running && taskbar::is_hidden_by_us() {
            taskbar::restore();
        }
    }
    fn set_auto(&mut self, on: bool) {
        taskbar::autostart(on);
        self.auto = taskbar::autostart_on();
    }

    fn go_to(&mut self, p: usize) {
        if p != self.page {
            self.page = p;
            self.enter = Spring::at(0.0);
            self.scroll = Spring::at(0.0);
            self.to = 0.0;
            self.focus = 0;
            self.armed = false;
            self.num_open = false;
            (self.toy, self.trip) = (None, (-300.0, true));
            if p == 4 && !crate::testing() {
                self.counts = counts::saved();
            }
        }
    }

    // the style of one widget, n = its place in faces::FACES
    fn open_style(&mut self, n: usize) {
        self.go_to(TUNE);
        self.tune_to(tune::WIDGET_TAB);
        self.dress_at(n);
        // past the ready sets, to the faces
        self.jump = true;
    }

    fn events(&mut self) {
        let (reload, show) = (crate::msg_id(w!("EdgelumeReload")), crate::msg_id(w!("EdgelumeShow")));
        for e in crate::events() {
            let (x, y) = ((e.l.0 & 0xffff) as i16 as f32, ((e.l.0 >> 16) & 0xffff) as i16 as f32);
            self.dirty = true;
            match e.msg {
                WM_MOUSEMOVE => self.ui.moved(x, y),
                WM_MOUSELEAVE => self.ui.left(),
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    self.ui.moved(x, y);
                    self.ui.pressed();
                    if self.ui.hot != self.focus {
                        self.focus = 0;
                    }
                    unsafe { SetCapture(self.hwnd) };
                }
                WM_LBUTTONUP => {
                    self.ui.moved(x, y);
                    self.ui.released();
                    self.grab = None;
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
                WM_MOUSEWHEEL => self.to -= (e.w.0 >> 16) as u16 as i16 as f32 / 120.0 * 96.0,
                WM_CHAR => self.ui.text.extend(char::from_u32(e.w.0 as u32)),
                WM_KEYDOWN => self.ui.keys.push(key_with_mods(e.w.0 as u16)),
                m if m == reload => {
                    let c = Config::load();
                    if !self.unsaved && c != self.sh.cfg {
                        self.sh.order = c.items.clone();
                        self.sh.cfg = c;
                        self.sh.set_theme();
                    }
                }
                m if m == show => self.open_style(e.w.0),
                live::WM_LIVE | WM_SIZE | WM_MOVE | WM_TIMER | WM_ACTIVATE | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                    if matches!(e.msg, WM_DISPLAYCHANGE | WM_SETTINGCHANGE) {
                        self.mon.0 = 0;
                    }
                }
                _ => {}
            }
        }
    }

    fn typing(&mut self) {
        if let Some(n) = self.hello {
            return self.hello_keys(n);
        }
        if self.focus != 0 {
            let city = self.focus == id("city");
            let (num, num_key) = (self.focus == id("num"), self.focus == id("num-key"));
            let hue = self.focus == id("hue-hex");
            if hue {
                if self.tune.hex.feed(&mut self.ui, 9) {
                    self.typed_hex();
                }
            } else if num {
                if self.num.feed(&mut self.ui, 300) {
                    self.num_say.clear();
                }
            } else if num_key {
                if self.num_key.feed(&mut self.ui, 6000) {
                    self.num_say.clear();
                }
            } else if city && self.city.feed(&mut self.ui, 60) {
                self.asked = Some(Instant::now());
            } else if !city {
                self.key.feed(&mut self.ui, 300);
            }
            for k in std::mem::take(&mut self.ui.keys) {
                match (VIRTUAL_KEY(k & 255), self.found.first().cloned()) {
                    (VK_ESCAPE, _) => self.focus = 0,
                    (VK_RETURN, _) if hue => self.focus = 0,
                    (VK_RETURN, _) if num => self.num_add(),
                    (VK_RETURN, _) if num_key => self.num_save(),
                    (VK_RETURN, _) if !city => self.save_key(),
                    (VK_RETURN, Some((_, c))) => self.pick(c),
                    _ => {}
                }
            }
            return;
        }
        self.ui.text.clear();
        let keys = std::mem::take(&mut self.ui.keys);
        let page = self.surf.h as f32 / self.ui.scale - TOP;
        for k in keys {
            match VIRTUAL_KEY(k & 255) {
                VK_Z if k & CTRL != 0 && self.page == TUNE => self.take_back(),
                VK_DOWN => self.to += 60.0,
                VK_UP => self.to -= 60.0,
                VK_NEXT | VK_SPACE => self.to += page * 0.85,
                VK_PRIOR => self.to -= page * 0.85,
                VK_HOME => self.to = 0.0,
                VK_END => self.to = self.tall,
                VK_TAB => {
                    self.go_to((self.page + if k & SHIFT != 0 { PAGES.len() - 1 } else { 1 }) % PAGES.len());
                }
                _ => {}
            }
        }
    }

    fn pick(&mut self, c: City) {
        self.sh.cfg.city = c;
        self.focus = 0;
        self.found.clear();
        self.change();
    }

    fn tick(&mut self) {
        self.events();
        self.typing();
        if self.asked.is_some_and(|a| a.elapsed().as_millis() > 280) {
            self.asked = None;
            let q = self.city.s.clone();
            self.ask(move || {
                let r = if q.trim().len() > 1 { live::find_city(&q) } else { vec![] };
                News::Cities(q, r)
            });
        }
        while let Ok(n) = self.net.1.try_recv() {
            self.dirty = true;
            match n {
                News::Cities(q, r) if q == self.city.s => self.found = r,
                News::Cities(..) => {}
                News::Num(k, c) => self.num_done(k, c),
                News::Ai(m, r) => {
                    let s = self.ai.entry(m).or_default();
                    (s.since, s.rep) = (None, r);
                }
            }
        }
        self.dirty |= self.ui.later && self.last.elapsed().as_millis() > 32;
        if self.unsaved && self.saved.elapsed().as_millis() > 60 {
            self.flush();
        }
        let s = now().wSecond;
        if s != self.second {
            self.second = s;
            self.dirty = true;
        }
        if unsafe { IsIconic(self.hwnd).as_bool() } {
            self.dirty = false;
        }
        if self.dirty && !self.ready {
            self.ready = unsafe { WaitForSingleObject(self.surf.wait, 0) } == WAIT_OBJECT_0;
        }
        if self.dirty && self.ready {
            self.ready = false;
            self.frame();
            if self.surf.g.lost.get() {
                self.rebuild();
            }
        }
    }

    // asks something in the background and wakes the window with the answer
    fn ask(&self, f: impl FnOnce() -> News + Send + 'static) {
        let (tx, h) = (self.net.0.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let _ = tx.send(f());
            unsafe {
                let _ = PostMessageW(Some(HWND(h as _)), live::WM_LIVE, WPARAM(0), LPARAM(0));
            }
        });
    }

    // the graphics driver restarted
    fn rebuild(&mut self) {
        std::thread::sleep(Duration::from_millis(400));
        if let Ok(g) = Gfx::new() {
            if let Ok(s) = Surface::new(&g, self.hwnd, self.surf.w, self.surf.h) {
                self.ui = Ui::new(Pen::new(&g, &s.dc), 1.0);
                self.surf = s;
                self.sh.new_gfx(g);
                self.mon.0 = 0;
            }
        }
        self.dirty = true;
    }

    // small copies of the wallpaper: sharp, glassy and very soft
    fn pictures(&mut self) {
        let m = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
        if m.0 as isize == self.mon.0 && self.pics[0].is_some() {
            return;
        }
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let _ = GetMonitorInfoW(m, &mut i);
        }
        let r = i.rcMonitor;
        self.mon = (m.0 as isize, r);
        self.stripes = wallpaper::stripes();
        let p = for_monitor((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let g = &self.sh.g;
        let cut = |w: f32, blur: f32, sat: f32| p.strip(g, w, w * h / self.wide(), R::new(0.0, 0.0, w, w * h / self.wide()), blur, sat, 0.0);
        let _ = w;
        self.pics = [cut(1100.0, 0.0, 1.0), cut(1100.0, 6.0, 1.25), cut(240.0, 11.0, 1.2)];
    }
    fn wide(&self) -> f32 {
        (self.mon.1.right - self.mon.1.left).max(1) as f32
    }

    fn frame(&mut self) {
        let t = Instant::now();
        let dt = (t - self.last).as_secs_f32().clamp(0.001, 0.033);
        self.last = t;
        self.dirty = false;
        let mut rc = RECT::default();
        let k = unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
            crate::scale_of(GetDpiForWindow(self.hwnd))
        };
        let (pw, ph) = (rc.right.max(8) as u32, rc.bottom.max(8) as u32);
        if (pw, ph) != (self.surf.w, self.surf.h) {
            let _ = self.surf.resize(pw, ph);
        }
        self.fields.clear();
        BUTTONS.set(((138.0 * k) as i32, (TOP * k) as i32, (6.0 * k) as i32));
        self.pictures();
        let mut busy = self.sh.tick_theme(dt);
        let th = self.sh.th.on(Area::Win);
        self.sh.ink = (th.text, th.track);
        ROWS.set(th.v(K::WinRow));
        self.ui.scale = k;
        self.ui.begin(dt);
        let (w, h) = (pw as f32 / k, ph as f32 / k);
        let all = R::new(0.0, 0.0, w, h);
        self.surf.begin();

        // window body
        self.ui.pen.fill(all, 0.0, C(th.pop.0, th.pop.1, th.pop.2, 1.0));
        let glass = match (self.sh.from.glass, self.sh.to.glass) {
            (true, true) => 1.0,
            (false, true) => self.sh.mix.x,
            (true, false) => 1.0 - self.sh.mix.x,
            _ => 0.0,
        };
        if glass > 0.01 {
            if let Some(b) = &self.pics[2] {
                let mut p = POINT::default();
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut p);
                }
                let s = 240.0 / self.wide();
                let src = R::new((p.x - self.mon.1.left) as f32 * s, (p.y - self.mon.1.top) as f32 * s, pw as f32 * s, ph as f32 * s);
                self.ui.pen.image_part(b, all, src, glass);
                self.ui.pen.fill(all, 0.0, C(th.pop.0, th.pop.1, th.pop.2, th.pop.3 * glass));
            }
        }

        // page
        busy |= self.enter.step(1.0, Feel(3.4, 1.0), dt);
        if let Some(n) = self.hello {
            self.welcome(&th, w, h, n);
        } else {
            busy |= self.pages(&th, w, h, dt);
        }
        self.buttons(&th, w);

        self.surf.end(1);
        self.ui.end(true);
        #[cfg(debug_assertions)]
        crate::hits(std::iter::empty(), self.ui.all());
        BEAM.set(self.fields.contains(&self.ui.hot));
        self.dirty |= busy | self.ui.busy;
    }

    fn pages(&mut self, th: &Theme, w: f32, h: f32, dt: f32) -> bool {
        let k = self.ui.scale;
        let side = th.v(K::WinSide);
        let (x, cw) = (side + 14.0, (w - side - 14.0 - 30.0).min(1180.0));
        let pin = if self.page == TUNE { self.tune_head(th, R::new(x, TOP, cw, h - TOP)) } else { 0.0 };
        let view = R::new(side, TOP + pin, w - side, h - TOP - pin);
        let max = (self.tall - view.h).max(0.0);
        self.to = self.to.clamp(0.0, max);
        let busy = self.scroll.step(self.to, Feel(4.2, 1.0), dt);
        let y0 = view.y + 6.0 - self.scroll.x + (1.0 - self.enter.x) * 18.0;
        self.ui.clip = Some(view.scale_at(k, 0.0, 0.0));
        self.ui.pen.clip(view);
        self.ui.pen.alpha = self.enter.x.clamp(0.0, 1.0);
        if pin == 0.0 {
            self.ui.pen.text(PAGES[self.page].0, x + 2.0, y0 + 20.0, 25.0, 600, th.text, Al::L);
        }
        let y = y0 + if pin == 0.0 { 54.0 } else { 0.0 };
        let end = match self.page {
            0 => self.general(th, x, y, cw),
            1 => self.looks(th, x, y, cw),
            TUNE => self.tune_page(th, x, y, cw),
            3 => self.widgets(th, x, y, cw),
            4 => self.apps(th, x, y, cw),
            5 => self.ai(th, x, y, cw),
            6 => self.behaviour(th, x, y, cw),
            7 => self.animations(th, x, y, cw),
            _ => self.about(th, x, y, cw),
        };
        self.tall = end - y0 + 34.0;
        self.ui.pen.alpha = 1.0;
        self.ui.pen.unclip();
        self.ui.clip = None;
        self.scrollbar(th, view, max);
        self.sidebar(th);
        busy
    }

    fn scrollbar(&mut self, th: &Theme, v: R, max: f32) {
        if max < 1.0 {
            return;
        }
        let ui = &mut self.ui;
        let k = id("scroll");
        let run = v.h - 20.0;
        let len = (run * v.h / self.tall).max(44.0);
        let y = v.y + 10.0 + (run - len) * (self.scroll.x / max).clamp(0.0, 1.0);
        ui.hit(k, R::new(v.r() - 16.0, y, 16.0, len));
        let h = ui.hover(k).max((ui.active == k) as u32 as f32);
        let t = 3.0 + 3.0 * h;
        ui.pen.fill(R::new(v.r() - 6.0 - t, y, t, len), if th.tr < 1.0 { 0.0 } else { t / 2.0 }, th.faint.a(0.55 + 0.45 * h));
        if ui.active == k {
            let m = ui.mouse_at().1;
            let g = *self.grab.get_or_insert(m - y);
            self.to = ((m - g - v.y - 10.0) / (run - len).max(1.0) * max).clamp(0.0, max);
            self.scroll = Spring::at(self.to);
        }
    }

    fn sidebar(&mut self, th: &Theme) {
        let ui = &mut self.ui;
        let side = th.v(K::WinSide);
        ui.pen.icon2(LOGO, 25.0, TOP / 2.0, 17.0, th.text, th.text.mix(if th.light { C::w(1.0) } else { C::k(1.0) }, 0.25).a(1.0));
        ui.pen.text("Edgelume", 41.0, TOP / 2.0, 13.0, 600, th.text, Al::L);
        let y = TOP + 10.0;
        let s = ui.go(id("nav-at"), self.page as f32, SLIDE);
        let sel = R::new(10.0, y + s * 40.0, side - 22.0, 36.0);
        let rad = th.v(K::WinNav);
        if th.bevel {
            ui.pen.fill(sel, 0.0, th.hover);
            bevel(&ui.pen, sel, true);
        } else {
            ui.pen.fill(sel, rad, th.hover.a(1.35));
        }
        let mut to = None;
        for (i, (name, icon)) in PAGES.iter().enumerate() {
            let r = R::new(10.0, y + i as f32 * 40.0, side - 22.0, 36.0);
            let k = sub(id("nav"), i as u64);
            ui.hit(k, r);
            let v = ui.hover(k);
            let on = (1.0 - (s - i as f32).abs()).clamp(0.0, 1.0);
            ui.pen.fill(r, rad, th.hover.a(v * 0.7 * (1.0 - on)));
            let c = th.dim.mix(th.text, on.max(v));
            ui.pen.icon(icon, r.x + 21.0, r.cy(), 17.0, c);
            ui.pen.text(name, r.x + 41.0, r.cy(), 13.0, if on > 0.5 { 600 } else { 500 }, c, Al::L);
            if ui.clicked(k) {
                to = Some(i);
            }
        }
        if let Some(i) = to {
            self.go_to(i);
        }
    }

    fn buttons(&mut self, th: &Theme, w: f32) {
        let big = unsafe { IsZoomed(self.hwnd).as_bool() };
        for i in 0..3 {
            let cell = R::new(w - (3 - i) as f32 * TOP, 0.0, TOP, TOP);
            let k = sub(id("cap"), i as u64);
            let ui = &mut self.ui;
            ui.hit(k, cell);
            let (h, d) = (ui.hover(k), ui.press(k));
            let red = i == 2;
            let c = if red { th.shut.a(h) } else { C::hexa(if th.light { 0x000000 } else { 0xffffff }, 0.13 * h) };
            ui.pen.fill(R::mid(cell.cx(), cell.cy(), 34.0, 34.0), th.v(K::CapR), c.a(1.0 - 0.3 * d));
            let ink = if th.light { th.text.mix(C::w(1.0), if red { h } else { 0.0 }) } else { C::w(1.0) };
            let (x, y) = (cell.cx(), cell.cy());
            let p = &ui.pen;
            match i {
                0 => p.line_flat(x - 6.0, y, x + 6.0, y, 1.5, ink),
                1 if big => {
                    p.stroke(R::new(x - 6.0, y - 3.0, 9.0, 9.0), 0.0, 1.5, ink);
                    p.line_flat(x - 3.0, y - 5.25, x + 6.0, y - 5.25, 1.5, ink);
                    p.line_flat(x + 5.25, y - 6.0, x + 5.25, y + 3.0, 1.5, ink);
                }
                1 => p.stroke(R::mid(x, y, 12.0, 12.0), 0.0, 1.5, ink),
                _ => {
                    p.line_flat(x - 5.6, y - 5.6, x + 5.6, y + 5.6, 1.5, ink);
                    p.line_flat(x - 5.6, y + 5.6, x + 5.6, y - 5.6, 1.5, ink);
                }
            }
            if ui.clicked(k) {
                unsafe {
                    let _ = match i {
                        0 => ShowWindow(self.hwnd, SW_MINIMIZE).ok(),
                        1 => ShowWindow(self.hwnd, if big { SW_RESTORE } else { SW_MAXIMIZE }).ok(),
                        _ => PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)),
                    };
                }
            }
        }
    }

    // wallpaper corner a preview sits on. Returns the part of the picture that is shown
    fn scene(&self, r: R, zoom: f32) -> R {
        let ph = 1100.0 * (self.mon.1.bottom - self.mon.1.top) as f32 / self.wide();
        let w = 1100.0 * 0.62 / zoom;
        let h = w * r.h / r.w;
        let src = R::new((1100.0 - w) / 2.0, (ph - h - 12.0).max(0.0), w, h);
        if let Some(b) = &self.pics[0] {
            self.ui.pen.image_part(b, r, src, 1.0);
        }
        src
    }

    // a working copy of the bar, only smaller. t = the whole theme, not just the part for this window
    #[allow(clippy::too_many_arguments)]
    fn mini(&mut self, t: &Theme, look: Icons, items: &[String], at: (f32, f32), k: f32, card: R, src: R, seed: u64) {
        let th = &t.on(Area::Bar);
        let (pad, gap, tall) = (th.v(K::BarPad), th.v(K::BarGap), bar_h(th));
        let widths = self.mini_widths(th, items);
        let total = widths.iter().sum::<f32>() + gap * (items.len().max(1) - 1) as f32 + pad * 2.0;
        let body = R::new(at.0 - total / 2.0, at.1 - tall, total, tall);
        self.mini_in(t, look, items, at, k, body, body.x, th.rad(K::BarR), card, src, seed);
    }
    // the same with a body of any width. left = where the tiles begin
    #[allow(clippy::too_many_arguments)]
    fn mini_in(&mut self, t: &Theme, look: Icons, items: &[String], at: (f32, f32), k: f32, body: R, left: f32, rad: Rad, card: R, src: R, seed: u64) {
        let th = &t.on(Area::Bar);
        let (pad, gap, high) = (th.v(K::BarPad), th.v(K::BarGap), th.v(K::BarH));
        let widths = self.mini_widths(th, items);
        let small = body.scale_at(k, at.0, at.1);
        self.ui.pen.push(k, at.0, at.1, 0.0, 0.0);
        self.ui.pen.shadow(body, rad, 24.0, 7.0, th.shadow);
        self.ui.pen.pop();
        self.shine(th, small, rad.times(k), card, src);
        self.ui.ghost = true;
        self.ui.pen.push(k, at.0, at.1, 0.0, 0.0);
        plate(&self.ui.pen, th, body, rad, false);
        let mut x = left + pad;
        let mut n = 0;
        for (i, w) in items.iter().zip(widths) {
            let r = R::new(x, body.y + pad, w, high);
            let own = &if i.starts_with("app:") { *th } else { th.worn(i) };
            tile_box(&self.ui.pen, own, r, th.rad(K::TileR), 0.0);
            if let Some(key) = i.strip_prefix("app:") {
                let path = self.sh.path_of(key);
                if let Some(b) = self.sh.bmp(key, &path, look) {
                    let s = th.v(K::IconSize);
                    self.ui.pen.art(&b, R::mid(r.cx(), r.cy(), s, s), 1.0, 1.0);
                }
                if n < 2 {
                    mark(&self.ui.pen, th, r, body.y + bar_h(th), 1 + n, 1.0, (n == 0) as u32 as f32, None);
                }
                n += 1;
            } else {
                let mut cx = Ctx { th: own, l: &self.demo, cfg: &self.sh.cfg, cw: &mut self.sh.cw, lang: "EN", acts: vec![] };
                draw_in(&mut self.ui, &mut cx, i, sub(seed, id(i)), r);
            }
            x += w + gap;
        }
        self.ui.pen.pop();
        self.ui.ghost = false;
    }
    fn mini_widths(&self, th: &Theme, items: &[String]) -> Vec<f32> {
        items.iter().map(|i| if i.starts_with("app:") { th.v(K::IconWide) } else { tile_w(th, i, &self.demo, &self.sh.cfg) }).collect()
    }
    fn mini_width(&self, th: &Theme, items: &[String]) -> f32 {
        self.mini_widths(th, items).iter().sum::<f32>() + th.v(K::BarGap) * (items.len().max(1) - 1) as f32 + th.v(K::BarPad) * 2.0
    }
    // the wallpaper behind glass. r lies on card, which shows src of the picture
    fn shine(&self, th: &Theme, r: R, rad: Rad, card: R, src: R) {
        if !th.glass {
            return;
        }
        if let Some(b) = &self.pics[1] {
            let s = src.w / card.w;
            let part = R::new(src.x + (r.x - card.x) * s, src.y + (r.y - card.y) * s, r.w * s, r.h * s);
            self.ui.pen.clip_round(r, rad);
            self.ui.pen.image_part(b, r, part, 1.0);
            self.ui.pen.unclip_round();
        }
    }

    fn sample(&self, apps: usize, rest: &[&str]) -> Vec<String> {
        let mut v = vec!["start".to_string()];
        v.extend(self.sh.cfg.pins.iter().take(apps).map(|p| format!("app:{}", p.key)));
        v.extend(rest.iter().map(|s| s.to_string()));
        v
    }

    fn windows_bar(&mut self, r: R) {
        let k = 0.62;
        let b = R::new(r.x, r.b() - 40.0 * k, r.w, 40.0 * k);
        let ink = C::w(0.95);
        self.ui.pen.fill(b, 0.0, C::hexa(0x1a1a1c, 0.98));
        let pins: Vec<_> = self.sh.cfg.pins.iter().take(5).cloned().collect();
        let step = 44.0 * k;
        let n = pins.len() as f32 + 1.0;
        let mut x = if self.eleven { b.cx() - (n - 1.0) * step / 2.0 } else { b.x + step * 0.55 };
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            self.ui.pen.fill(R::mid(x + dx * 2.7, b.cy() + dy * 2.7, 4.7, 4.7), 0.0, if self.eleven { C::hex(0x4cc2ff) } else { ink });
        }
        for p in pins {
            x += step;
            if let Some(i) = self.sh.bmp(&p.key, &p.path, Icons::Color(false)) {
                self.ui.pen.art(&i, R::mid(x, b.cy(), 24.0 * k, 24.0 * k), 1.0, 1.0);
            }
        }
        let t = now();
        let h = if self.sh.cfg.h24 { t.wHour } else { (t.wHour + 11) % 12 + 1 };
        let s = format!("{h}:{:02}{}", t.wMinute, if self.sh.cfg.h24 { "" } else if t.wHour < 12 { " AM" } else { " PM" });
        self.ui.pen.text(&s, b.r() - 34.0, b.cy() - 5.0, 7.6, 500, ink, Al::M);
        self.ui.pen.text(&format!("{}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay), b.r() - 34.0, b.cy() + 5.5, 7.6, 500, ink, Al::M);
        for (i, d) in [WIFI, VOL2].iter().enumerate() {
            self.ui.pen.icon(d, b.r() - 86.0 + i as f32 * 15.0, b.cy(), 10.0, ink);
        }
    }

    fn general(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        let gap = 16.0;
        let cw = (w - gap) / 2.0;
        let ih = (cw * 0.50).min(230.0);
        let ch = ih + 62.0;
        let mut set = None;
        for i in 0..2 {
            let r = R::new(x + i as f32 * (cw + gap), y, cw, ch);
            let mine = i == 0;
            let on = self.sh.cfg.enabled == mine;
            let k = sub(id("pick"), i);
            let v = self.card(th, k, r, on);
            let q = R::new(r.x + 6.0, r.y + 6.0, r.w - 12.0, ih - 6.0);
            let rad = rad(th).more(-5.0);
            self.ui.pen.clip_round(q, rad);
            let src = self.scene(q, 1.0 + 0.03 * v);
            if mine {
                let (t, look) = (self.sh.th, self.sh.look.1);
                let items = self.sample(3, &["weather", "clock"]);
                let s = (q.w - 36.0) / self.mini_width(&t, &items).max(480.0);
                self.mini(&t, look, &items, (q.cx(), q.b() - (t.v(K::BarAway) + 4.0) * s), s.min(0.95), q, src, k);
            } else {
                self.windows_bar(q);
            }
            self.ui.pen.unclip_round();
            let ty = r.y + ih + 22.0;
            self.ui.pen.text(if mine { "Edgelume" } else { "Windows default" }, r.x + 48.0, ty, 14.0, 600, th.text, Al::L);
            self.ui.pen.text_max(if mine { "Floating bar with widgets" } else { "The taskbar that came with your PC" }, r.x + 48.0, ty + 18.0, 11.5, 500, th.dim, Al::L, r.w - 60.0);
            self.radio(th, sub(k, 5), r.x + 26.0, ty + 9.0, on);
            if self.ui.clicked(k) && !on {
                set = Some(mine);
            }
        }
        if let Some(m) = set {
            self.choose(m);
        }
        y += ch + 20.0;
        let on = self.sh.cfg.enabled;
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 2.0), 2);
        let r = row(&self.ui.pen, th, x, y, w, "Start with Windows", if on { "The bar comes back after every restart" } else { "Only when Edgelume is picked above" });
        let a = self.auto;
        if toggle(&mut self.ui, th, id("auto"), r, a, on) {
            self.set_auto(!a);
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Show on every screen", "When off, the bar is only on the main screen");
        if toggle(&mut self.ui, th, id("screens"), r, self.sh.cfg.all_screens, true) {
            self.sh.cfg.all_screens ^= true;
            self.change();
        }
        y += row_h() * 2.0 + 20.0;
        let s = format!("Hold any tile on the bar for {} to pick it up and move it. Pull it up and away to remove it. Right-click for more.", secs(self.sh.cfg.hold));
        y + self.ui.pen.para(&s, x + 4.0, y, w - 8.0, 12.0, 500, th.dim)
    }

    fn looks(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        if self.stripes {
            group(&self.ui.pen, th, R::new(x, y, w, row_h()), 1);
            let r = row(&self.ui.pen, th, x, y, w, "Your wallpaper leaves black lines at the edge", "The picture has another shape than the screen. This makes it cover all of it");
            if button(&mut self.ui, th, id("stripes"), r, "Fill the screen") {
                wallpaper::fill();
                (self.stripes, self.mon.0) = (false, 0);
            }
            y += row_h() + 18.0;
        }
        let gap = 14.0;
        let n = ((w + gap) / (262.0 + gap)).floor().max(2.0);
        let cw = (w - gap * (n - 1.0)) / n;
        let ih = (cw * 0.42).round();
        let ch = ih + 52.0;
        let items = self.sample(3, &["weather", "clock"]);
        let mut pick = None;
        let shape = self.sh.cfg.custom.only_shape();
        for (i, t) in THEMES.iter().enumerate() {
            let (c, l) = (i as f32 % n, (i as f32 / n).floor());
            let r = R::new(x + c * (cw + gap), y + l * (ch + gap), cw, ch);
            if r.b() < TOP || r.y > self.surf.h as f32 / self.ui.scale {
                continue;
            }
            let on = self.sh.cfg.theme == t.id;
            let k = sub(id("theme"), i as u64);
            let v = self.card(th, k, r, on);
            let q = R::new(r.x + 5.0, r.y + 5.0, r.w - 10.0, ih - 5.0);
            self.ui.pen.clip_round(q, rad(th).more(-4.0));
            let src = self.scene(q, 1.0 + 0.04 * v);
            // in the shape the user made, but with the colours of the theme
            let t = &dress(t, &shape);
            let s = ((q.w - 24.0) / self.mini_width(t, &items).max(482.0)).min((q.h - 10.0) / bar_h(t));
            let look = t.look(&self.sh.cfg.icons);
            self.mini(t, look, &items, (q.cx(), q.cy() + bar_h(t) * s / 2.0), s, q, src, k);
            self.ui.pen.unclip_round();
            self.ui.pen.text(t.name, r.x + 14.0, r.y + ih + 17.0, 13.0, 600, th.text, Al::L);
            self.ui.pen.text_max(t.note, r.x + 14.0, r.y + ih + 34.0, 11.0, 500, th.dim, Al::L, r.w - 28.0);
            if self.ui.clicked(k) {
                pick = Some(t.id);
            }
        }
        if let Some(t) = pick {
            self.remember(id("theme"));
            self.sh.cfg.theme = t.into();
            self.sh.cfg.custom = shape;
            self.change();
        }
        y += (THEMES.len() as f32 / n).ceil() * (ch + gap) + 8.0;

        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 7.0), 7);
        let r = row(&self.ui.pen, th, x, y, w, "Icon colours", "Icons are redrawn to match the bar");
        let ids = ["theme", "mono", "tint", "color"];
        let at = ids.iter().position(|i| *i == self.sh.cfg.icons).unwrap_or(0);
        if let Some(i) = segment(&mut self.ui, th, id("icons"), r, &["Theme", "Grey", "Accent", "Original"], at) {
            self.sh.cfg.icons = ids[i].into();
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Size", "Everything on the bar grows together");
        let v = self.sh.cfg.size;
        if let Some(v) = slider(&mut self.ui, th, id("size"), r, v, (0.7, 1.5, 0.05), &format!("{:.0}%", v * 100.0)) {
            self.sh.cfg.size = v;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 2.0, w, "Magnify", "How much icons grow under the cursor");
        let v = self.sh.cfg.zoom;
        let s = if v < 1.02 { "Off".into() } else { format!("{v:.1}×") };
        if let Some(v) = slider(&mut self.ui, th, id("zoom"), r, v, (1.0, 2.0, 0.05), &s) {
            self.sh.cfg.zoom = v;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 3.0, w, "Glass blur", "Only for the glass themes");
        let v = self.sh.cfg.blur;
        if let Some(v) = slider(&mut self.ui, th, id("blur"), r, v, (0.0, 3.0, 0.1), &format!("{:.0}%", v * 100.0)) {
            self.sh.cfg.blur = v;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 4.0, w, "Full width", "Stretch the bar from edge to edge");
        if toggle(&mut self.ui, th, id("wide"), r, self.sh.cfg.full_width, true) {
            self.sh.cfg.full_width ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 5.0, w, "Fill the gap below", "Goes full width for big or low windows, and on small screens");
        if toggle(&mut self.ui, th, id("fill"), r, self.sh.cfg.fill, !self.sh.cfg.full_width) {
            self.sh.cfg.fill ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 6.0, w, "Position", "Which side everything sits on, for the floating and the full bar");
        if let Some(i) = segment(&mut self.ui, th, id("side"), r, &["Left", "Middle", "Right"], self.sh.cfg.side.min(2) as usize) {
            self.sh.cfg.side = i as u8;
            self.change();
        }
        y + row_h() * 7.0
    }

    fn put_tile(&mut self, k: &str, on: bool) {
        let o = &mut self.sh.order;
        o.retain(|o| o != k);
        if on {
            // Start goes first, the tray stays last
            let at = if k == "start" { 0 } else { o.iter().position(|o| o == "tray").unwrap_or(o.len()) };
            o.insert(at, k.into());
        }
        self.change();
    }

    fn widgets(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        group(&self.ui.pen, th, R::new(x, y, w, row_h()), 1);
        let r = row_with(&self.ui.pen, th, R::new(x, y, w, row_h()), "Widget themes", "Ready sets, and other faces and colours for each one", 130.0);
        if button(&mut self.ui, th, id("dress-open"), r, "Open") {
            self.go_to(TUNE);
            self.tune_to(tune::WIDGET_TAB);
            return y;
        }
        y += row_h() + 10.0;
        group(&self.ui.pen, th, R::new(x, y, w, row_h()), 1);
        let r = row_with(&self.ui.pen, th, R::new(x, y, w, row_h()), "Apps and services", "GitHub, Stripe, Supabase, Search Console, Resend, LeetCode and more", 130.0);
        if button(&mut self.ui, th, id("apps-open"), r, "Set up") {
            self.go_to(4);
            return y;
        }
        y += row_h() + 18.0;
        let gap = 14.0;
        let n = ((w + gap) / (262.0 + gap)).floor().max(2.0);
        let cw = (w - gap * (n - 1.0)) / n;
        let (ih, ch) = (88.0, 88.0 + 56.0);
        let bar = &self.sh.th.on(Area::Bar);
        let (mut flip, mut style) = (None, None);
        for (i, (key, name, note)) in WIDGETS.iter().enumerate() {
            let (c, l) = (i as f32 % n, (i as f32 / n).floor());
            let r = R::new(x + c * (cw + gap), y + l * (ch + gap), cw, ch);
            if r.b() < TOP || r.y > self.surf.h as f32 / self.ui.scale {
                continue;
            }
            let on = self.sh.order.iter().any(|o| o == key);
            let k = sub(id("widget"), i as u64);
            self.card(th, k, r, false);
            let ww = width(bar, key, &self.demo, &self.sh.cfg);
            let s = ((r.w - 24.0) / ww).min(1.0);
            let t = R::mid(r.cx(), r.y + ih / 2.0 + 4.0, ww, H);
            let a = self.ui.go(sub(k, 3), if on { 1.0 } else { 0.5 }, SNAP);
            let was = self.ui.pen.alpha;
            self.ui.pen.alpha = was * a;
            self.ui.ghost = true;
            self.ui.pen.push(s, t.cx(), t.cy(), 0.0, 0.0);
            let own = &bar.worn(key);
            tile_box(&self.ui.pen, own, t, bar.rad(K::TileR), 0.0);
            self.ui.pen.stroke(t, bar.rad(K::TileR), 1.0, th.track.a(0.7));
            let own = &if *own == *bar { *th } else { *own };
            let mut cx = Ctx { th: own, l: &self.demo, cfg: &self.sh.cfg, cw: &mut self.sh.cw, lang: "EN", acts: vec![] };
            draw(&mut self.ui, &mut cx, key, sub(k, 9), t);
            self.ui.pen.pop();
            self.ui.ghost = false;
            self.ui.pen.alpha = was;
            let nw = self.ui.pen.text(name, r.x + 16.0, r.y + ih + 19.0, 13.0, 600, th.text, Al::L);
            self.ui.pen.text_max(note, r.x + 16.0, r.y + ih + 36.0, 11.0, 500, th.dim, Al::L, r.w - 84.0);
            switch(&mut self.ui, th, sub(k, 4), r.r() - 16.0, r.y + ih + 27.0, on, 1.0, k);
            if knob(&mut self.ui, th, sub(k, 5), BRUSH, r.x + 16.0 + nw + 16.0, r.y + ih + 18.5, 24.0, 13.0, th.dim) {
                style = crate::faces::slot(key);
            }
            if self.ui.clicked(k) {
                flip = Some((*key, on));
            }
        }
        if let Some((k, on)) = flip {
            self.put_tile(k, !on);
        }
        if let Some(n) = style {
            self.open_style(n);
        }
        y + (WIDGETS.len() as f32 / n).ceil() * (ch + gap) - gap
    }

    // windows on their way into the icon
    fn animations(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        let look = look_of(th);
        if self.toy.as_ref().is_none_or(|t| t.0 != look) {
            self.toy = warp::sample(&self.sh.g, 900, 560, th.light, th.accent).map(|p| (look, p));
        }
        let Some((_, toy)) = self.toy.take() else { return y };
        let c = self.sh.cfg.clone();
        let on = c.fly > 0;

        // the big one runs with the real speed, away and back
        let dt = self.ui.dt * 1000.0;
        let (go, back) = (c.fly_ms, c.fly_back_ms);
        let mut play = None;
        let r = R::new(x, y, w, (w * 0.36).clamp(230.0, 330.0));
        let k = id("fly-big");
        let v = self.card(th, k, r, false);
        let q = r.grow(-6.0);
        self.ui.pen.clip_round(q, rad(th).more(-5.0));
        let src = self.scene(q, 1.0);
        let ww = (q.h * 0.60 * 900.0 / 560.0).min(q.w * 0.6);
        let win = R::new(q.cx() - ww * 0.62, q.y + q.h * 0.07, ww, ww * 560.0 / 900.0);
        let (t, look) = (self.sh.th, self.sh.look.1);
        let items = self.sample(4, &["clock"]);
        let s = (q.w * 0.5 / self.mini_width(&t, &items)).min(0.8);
        let low = q.b() - (t.v(K::BarAway) + 3.0) * s;
        // the first app after Start
        let bt = &t.on(Area::Bar);
        let ws = self.mini_widths(bt, &items);
        let gap = bt.v(K::BarGap);
        let n = 2.min(items.len() - 1);
        let left = q.cx() - self.mini_width(&t, &items) / 2.0 * s;
        let icon = R::mid(left + (bt.v(K::BarPad) + ws[..n].iter().sum::<f32>() + gap * n as f32 + ws[n] / 2.0) * s, low - bar_h(bt) / 2.0 * s, bt.v(K::IconSize) * s, bt.v(K::IconSize) * s);
        let (ms, out) = self.trip;
        let f = |x: f32| warp::pace(x, c.fly_pace);
        let at = if !on { 0.0 } else if out { f(ms / go) } else if c.fly_back { 1.0 - f(ms / back) } else { 0.0 };
        self.ui.pen.shadow(win, 6.0, 22.0, 8.0, 0.30 * (1.0 - at * 5.0).max(0.0));
        warp::draw(&self.ui.pen, &toy, c.fly, win, icon, at, c.fly_bend);
        self.mini(&t, look, &items, (q.cx(), low), s, q, src, k);
        self.ui.pen.unclip_round();
        let say = if !on { "Pick one below" } else if out && ms > go { "Click to bring it back" } else { "Click to play it" };
        let tw = self.ui.pen.tw(say, 12.0, 600) + 26.0;
        let b = R::new(q.r() - tw - 12.0, q.y + 12.0, tw, 30.0);
        self.ui.pen.fill(b, th.tr * 0.6, C::k(0.42 + 0.2 * v));
        self.ui.pen.text(say, b.cx(), b.cy(), 12.0, 600, C::w(0.95), Al::M);
        let still = ms >= if out { go } else { back };
        if self.ui.clicked(k) && on && still {
            play = Some(!out);
        }
        if on && (!still || ms < 0.0) {
            self.trip.0 = ms + dt.min(34.0);
            self.ui.busy = true;
        }
        y = r.b() + 20.0;

        // the choice, each one shows itself under the mouse
        y = head(&self.ui.pen, th, x, y, "When a window gets minimized");
        let gap = 14.0;
        let cw = (w - gap * 3.0) / 4.0;
        let ih = (cw * 0.62).min(170.0);
        let mut pick = None;
        for i in 0..4u8 {
            let r = R::new(x + i as f32 * (cw + gap), y, cw, ih + 58.0);
            let k = sub(id("fly"), i as u64);
            let v = self.card(th, k, r, c.fly == i);
            let q = R::new(r.x + 6.0, r.y + 6.0, r.w - 12.0, ih - 6.0);
            self.ui.pen.clip_round(q, rad(th).more(-5.0));
            self.scene(q, 1.0);
            let wh = q.h * 0.62;
            let win = R::new(q.cx() - wh * 0.8, q.y + q.h * 0.08, wh * 1.607, wh);
            let to = R::mid(q.cx() + q.w * 0.12, q.b() - q.h * 0.10, q.h * 0.11, q.h * 0.11);
            self.ui.pen.fill(to, to.w * 0.28, C::w(0.85));
            // stands still half way, the mouse makes it go
            let run = self.ui.go(sub(k, 9), v.round(), Feel(0.55, 1.0)).clamp(0.0, 1.0);
            let t = if i == 0 { 0.0 } else { let a = 0.42 + run * 2.0; if a <= 1.0 { a } else if a < 1.16 { 1.0 } else { ((2.42 - a) / 1.26 * 1.0).max(0.0) } };
            warp::draw(&self.ui.pen, &toy, i, win, to, t, c.fly_bend);
            self.ui.pen.unclip_round();
            let (name, note) = if i == 0 { ("Off", "The one from Windows") } else { warp::KINDS[i as usize - 1] };
            let ty = r.y + ih + 18.0;
            self.ui.pen.text(name, r.x + 14.0, ty, 13.5, 600, th.text, Al::L);
            self.ui.pen.text_max(note, r.x + 14.0, ty + 18.0, 11.5, 500, th.dim, Al::L, r.w - 24.0);
            if self.ui.clicked(k) && c.fly != i {
                pick = Some(i);
            }
        }
        if let Some(i) = pick {
            self.sh.cfg.fly = i;
            self.change();
            play = Some(true);
        }
        y += ih + 58.0 + 20.0;

        y = head(&self.ui.pen, th, x, y, "Speed and duration");
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 3.0), 3);
        let ms = |v: f32| format!("{:.2} s", v / 1000.0);
        let r = row(&self.ui.pen, th, x, y, w, "Duration", "How long the way into the icon takes");
        if let Some(v) = slider(&mut self.ui, th, id("fly-ms"), r, c.fly_ms, (150.0, 1500.0, 10.0), &ms(c.fly_ms)) {
            self.sh.cfg.fly_ms = v;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Speed", "How it picks up on the way");
        if let Some(i) = segment(&mut self.ui, th, id("fly-pace"), r, &["Gentle", "Even", "Quick"], c.fly_pace.min(2) as usize) {
            self.sh.cfg.fly_pace = i as u8;
            self.change();
            play = Some(true);
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 2.0, w, "Strength", "How much the window bends, stretches or spins");
        if let Some(v) = slider(&mut self.ui, th, id("fly-bend"), r, c.fly_bend, (0.2, 1.8, 0.05), &format!("{:.0} %", c.fly_bend * 100.0)) {
            self.sh.cfg.fly_bend = v;
            self.change();
        }
        y += row_h() * 3.0 + 20.0;

        y = head(&self.ui.pen, th, x, y, "Coming back");
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 2.0), 2);
        let r = row(&self.ui.pen, th, x, y, w, "Also when a window opens again", "The same way backwards, out of its icon or from Alt + Tab");
        if toggle(&mut self.ui, th, id("fly-back"), r, c.fly_back, on) {
            self.sh.cfg.fly_back ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Duration", "How long the way out of the icon takes");
        if let Some(v) = slider(&mut self.ui, th, id("fly-back-ms"), r, c.fly_back_ms, (150.0, 1500.0, 10.0), &ms(c.fly_back_ms)) {
            self.sh.cfg.fly_back_ms = v;
            self.change();
        }
        y += row_h() * 2.0 + 14.0;
        self.ui.pen.text_max("Games and videos in full screen are left alone.", x + 4.0, y + 8.0, 11.5, 500, th.dim, Al::L, w);
        if let Some(out) = play {
            self.trip = (0.0, out);
            self.dirty = true;
        }
        self.toy = Some((look_of(th), toy));
        y + 24.0
    }

    fn behaviour(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        y = head(&self.ui.pen, th, x, y, "Bar");
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 8.0), 8);
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Pause between clicks", "How soon the same app icon can be clicked again");
        let v = self.sh.cfg.pause;
        if let Some(v) = slider(&mut self.ui, th, id("pause"), r, v, (0.0, 1500.0, 50.0), &format!("{v:.0} ms")) {
            self.sh.cfg.pause = v;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y, w, "Hold to move", "How long to press a tile before it comes loose");
        let v = self.sh.cfg.hold;
        if let Some(v) = slider(&mut self.ui, th, id("hold"), r, v, (0.3, 3.0, 0.1), &format!("{v:.1} s")) {
            self.sh.cfg.hold = v;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 2.0, w, "Hide when covered", "Slides away under windows, comes back at the screen edge");
        if toggle(&mut self.ui, th, id("hide"), r, self.sh.cfg.autohide, true) {
            self.sh.cfg.autohide ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 3.0, w, "Show when the mouse is free", "Over full screen programs, like in the menu of a game");
        if let Some(i) = segment(&mut self.ui, th, id("free"), r, &["Off", "In games", "Always"], self.sh.cfg.free.min(2) as usize) {
            self.sh.cfg.free = i as u8;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 4.0, w, "Window previews", "Live pictures of open windows above an app");
        if toggle(&mut self.ui, th, id("peek"), r, self.sh.cfg.previews, true) {
            self.sh.cfg.previews ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 5.0, w, "Message badges", "A red number on an app that has new messages");
        if toggle(&mut self.ui, th, id("badges"), r, self.sh.cfg.badges, true) {
            self.sh.cfg.badges ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 6.0, w, "Own Start menu", "For the Start button and the Windows key. Off opens the one from Windows");
        if toggle(&mut self.ui, th, id("start"), r, self.sh.cfg.own_start, true) {
            self.sh.cfg.own_start ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 7.0, w, "Recent files in Start", "What you opened lately, never leaves this PC");
        if toggle(&mut self.ui, th, id("recent"), r, self.sh.cfg.recent, self.sh.cfg.own_start) {
            self.sh.cfg.recent ^= true;
            self.change();
        }
        y += row_h() * 8.0 + 22.0;

        y = head(&self.ui.pen, th, x, y, "Instead of Windows");
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 2.0), 2);
        let r = row(&self.ui.pen, th, x, y, w, "Own Alt + Tab", "Live pictures of all open windows. Off brings back the one from Windows");
        if toggle(&mut self.ui, th, id("own-tab"), r, self.sh.cfg.own_tab, true) {
            self.sh.cfg.own_tab ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Own notifications", "Shows what your apps send in this look, with replies and buttons");
        if toggle(&mut self.ui, th, id("own-notes"), r, self.sh.cfg.own_notes, true) {
            self.sh.cfg.own_notes ^= true;
            self.change();
        }
        y += row_h() * 2.0 + 22.0;

        y = head(&self.ui.pen, th, x, y, "Extras");
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 3.0), 3);
        let r = row(&self.ui.pen, th, x, y, w, "Clipboard history", "The last 60 things you copied, only in memory. Skips password managers");
        if toggle(&mut self.ui, th, id("clips"), r, self.sh.cfg.clips, true) {
            self.sh.cfg.clips ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Open it with Win + V", "Instead of the clipboard from Windows");
        if toggle(&mut self.ui, th, id("clip-key"), r, self.sh.cfg.clip_key, self.sh.cfg.clips) {
            self.sh.cfg.clip_key ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 2.0, w, "Live music bars", "The song tile moves with the sound");
        if toggle(&mut self.ui, th, id("beat"), r, self.sh.cfg.beat, true) {
            self.sh.cfg.beat ^= true;
            self.change();
        }
        y += row_h() * 3.0 + 22.0;

        y = head(&self.ui.pen, th, x, y, "Clock");
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 5.0), 5);
        let r = row(&self.ui.pen, th, x, y, w, "24-hour time", "");
        if toggle(&mut self.ui, th, id("h24"), r, self.sh.cfg.h24, true) {
            self.sh.cfg.h24 ^= true;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Show seconds", "");
        if toggle(&mut self.ui, th, id("secs"), r, self.sh.cfg.seconds, true) {
            self.sh.cfg.seconds ^= true;
            self.change();
        }
        for i in 0..self.sh.cfg.clocks.len().min(3) {
            let now = &self.sh.cfg.clocks[i];
            let at = CITIES.iter().position(|c| c.2 == now.1);
            let name = at.map(|a| CITIES[a].1).unwrap_or(&now.0).to_string();
            let r = row(&self.ui.pen, th, x, y + row_h() * (2 + i) as f32, w, ["First world clock", "Second world clock", "Third world clock"][i], "");
            let d = stepper(&mut self.ui, th, sub(id("zone"), i as u64), r, &name, 190.0);
            if d != 0 {
                let c = CITIES[(at.unwrap_or(0) as i32 + d).rem_euclid(CITIES.len() as i32) as usize];
                self.sh.cfg.clocks[i] = (c.0.into(), c.2.into());
                self.change();
            }
        }
        y += row_h() * 5.0 + 22.0;

        y = head(&self.ui.pen, th, x, y, "Weather");
        let show = if self.focus == id("city") { self.found.len().min(5) } else { 0 };
        let extra = self.ui.go(id("found-h"), show as f32 * 40.0 + if show > 0 { 8.0 } else { 0.0 }, SLIDE);
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 2.0 + extra), 1);
        let r = row(&self.ui.pen, th, x, y, w, "City", "Where the forecast is for");
        self.city(th, r);
        let mut pick = None;
        if extra > 1.0 {
            let a = R::new(x, y + row_h(), w, extra);
            self.ui.pen.clip(a);
            for (i, (place, c)) in self.found.iter().take(5).enumerate() {
                let q = R::new(x + 8.0, y + row_h() + i as f32 * 40.0, w - 16.0, 38.0);
                let k = sub(id("place"), i as u64);
                if q.b() <= a.b() + 1.0 {
                    self.ui.hit(k, q);
                }
                let v = self.ui.hover(k);
                self.ui.pen.fill(q, th.v(K::WinIn), th.hover.a(v * 1.3));
                let tw = self.ui.pen.text(&c.name, q.x + 10.0, q.cy(), 13.0, 600, th.text, Al::L);
                self.ui.pen.text_max(place, q.x + 20.0 + tw, q.cy(), 12.0, 500, th.dim, Al::L, q.w - 40.0 - tw);
                if self.ui.clicked(k) {
                    pick = Some(c.clone());
                }
            }
            self.ui.pen.unclip();
        }
        if let Some(c) = pick {
            self.pick(c);
        }
        let ty = y + row_h() + extra;
        self.ui.pen.fill(R::new(x + 18.0, ty, w - 36.0, 1.0), 0.0, th.track.a(0.45));
        let r = row(&self.ui.pen, th, x, ty, w, "Temperature", "");
        if let Some(i) = segment(&mut self.ui, th, id("unit"), r, &["Celsius", "Fahrenheit"], self.sh.cfg.fahrenheit as usize) {
            self.sh.cfg.fahrenheit = i == 1;
            self.change();
        }
        y += row_h() * 2.0 + extra + 22.0;

        y = head(&self.ui.pen, th, x, y, "Timers");
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 2.0), 2);
        let r = row(&self.ui.pen, th, x, y, w, "Timer", "The length it starts with");
        let v = self.sh.cfg.timer_min;
        let d = stepper(&mut self.ui, th, id("t-min"), r, &format!("{v} min"), 140.0);
        if d != 0 {
            self.sh.cfg.timer_min = (v as i32 + d).clamp(1, 90) as u32;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Focus round", "Work time between breaks");
        let v = self.sh.cfg.focus_min;
        let d = stepper(&mut self.ui, th, id("f-min"), r, &format!("{v} min"), 140.0);
        if d != 0 {
            self.sh.cfg.focus_min = (v as i32 + d * 5).clamp(5, 90) as u32;
            self.change();
        }
        y + row_h() * 2.0
    }

    fn city(&mut self, th: &Theme, r: R) {
        let k = id("city");
        self.fields.push(k);
        let on = self.focus == k;
        if !on {
            self.city.set(&self.sh.cfg.city.name);
        }
        let b = R::new(r.r() - 18.0 - 240.0, r.cy() - 17.0, 240.0, 34.0);
        input(&mut self.ui, th, k, b, &mut self.city, SEARCH, "Type a city", on);
        if self.ui.clicked(k) && !on {
            self.focus = k;
            self.city.select();
            self.found.clear();
        }
    }

    fn save_key(&mut self) {
        let m = &ai::MAKERS[self.key_for];
        let s = self.key.s.trim().to_string();
        if !s.is_empty() {
            ai::set_key(m.id, &s);
            self.key.set("");
            self.focus = 0;
            self.ai.entry(m.id).or_default().key = true;
            self.check(m);
        }
    }

    // asks a service for its numbers, to show here that it works
    fn check(&mut self, m: &'static ai::Maker) {
        let s = self.ai.entry(m.id).or_default();
        if crate::testing() {
            s.rep = self.demo.ai.get(m.id).cloned().unwrap_or_default();
        } else if s.since.is_none() {
            s.since = Some(Instant::now());
            self.ask(move || News::Ai(m.id, ai::read(m)));
        }
    }

    fn ai(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        const TALL: f32 = 62.0;
        y = head(&self.ui.pen, th, x, y, "Answers in the search");
        group(&self.ui.pen, th, R::new(x, y, w, row_h()), 1);
        let r = row(&self.ui.pen, th, x, y, w, "Who answers", "Free, without an account. Only when you press Ask in the search");
        let names: Vec<&str> = crate::web::KINDS.iter().map(|k| k.0).collect();
        if let Some(i) = segment(&mut self.ui, th, id("answers"), r, &names, self.sh.cfg.answers as usize) {
            self.sh.cfg.answers = i as u8;
            self.change();
        }
        y += row_h() + 22.0;
        y = head(&self.ui.pen, th, x, y, "Usage on the bar");
        let mut flip = None;
        for (i, m) in ai::MAKERS.iter().enumerate() {
            let tile = format!("ai:{}", m.id);
            let on = self.sh.order.contains(&tile);
            let k = sub(id("ai"), i as u64);
            let open = self.ui.go(sub(k, 1), on as u32 as f32, SLIDE).max(0.0);
            let r = R::new(x, y, w, TALL + 52.0 * open);
            y += r.h + 10.0;
            if r.b() < TOP - 40.0 || r.y > self.surf.h as f32 / self.ui.scale + 40.0 {
                continue;
            }
            group(&self.ui.pen, th, r, 1);
            let top = R::new(r.x, r.y, r.w, TALL);
            self.ui.hit(k, top);
            let on_a = self.ui.go(sub(k, 2), if on { 1.0 } else { 0.72 }, SNAP);
            let was = self.ui.pen.alpha;
            self.ui.pen.alpha = was * on_a;
            ai::badge(&mut self.ui, th, m, R::mid(x + 36.0, top.cy(), 36.0, 36.0), th.tr * 0.76);
            self.ui.pen.alpha = was;
            self.ui.pen.text(m.name, x + 68.0, top.cy() - 9.0, 13.5, 600, th.text, Al::L);
            self.ui.pen.text_max(m.note, x + 68.0, top.cy() + 10.0, 11.5, 500, th.dim, Al::L, w - 150.0);
            switch(&mut self.ui, th, sub(k, 3), r.r() - 18.0, top.cy(), on, 1.0, k);
            if self.ui.clicked(k) {
                flip = Some((tile, !on, m));
            }
            if open > 0.02 {
                let line = R::new(r.x, r.y + TALL, r.w, r.h - TALL);
                self.ui.pen.clip(line);
                let ghost = std::mem::replace(&mut self.ui.ghost, open < 0.6);
                self.ui.pen.alpha = was * open.min(1.0);
                self.ai_line(th, i, m, k, R::new(line.x, line.y, line.w, 52.0));
                self.ui.pen.alpha = was;
                self.ui.ghost = ghost;
                self.ui.pen.unclip();
            }
        }
        if let Some((k, on, m)) = flip {
            self.put_tile(&k, on);
            if on && (m.from != ai::From::Key || self.ai[m.id].key) {
                self.check(m);
            }
        }
        let s = "Every service you switch on gets its own tile on the bar. Keys are locked to your Windows account and only ever go to the service they belong to.";
        y + 6.0 + self.ui.pen.para(s, x + 4.0, y + 6.0, (w - 8.0).min(660.0), 12.0, 500, th.dim)
    }

    fn apps(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        const TALL: f32 = 62.0;
        const GAP: f32 = 10.0;
        let own: Vec<String> = self.sh.order.iter().filter(|o| counts::split(o).is_some()).cloned().collect();
        if !own.is_empty() {
            y = head(&self.ui.pen, th, x, y, "On your bar");
            group(&self.ui.pen, th, R::new(x, y, w, row_h() * own.len() as f32), own.len());
            let mut gone = None;
            for (i, key) in own.iter().enumerate() {
                let r = R::new(x, y + row_h() * i as f32, w, row_h());
                let Some((m, name)) = counts::split(key) else { continue };
                ai::plate(&mut self.ui, th, m.logo, R::mid(x + 36.0, r.cy(), 34.0, 34.0), th.tr * 0.72);
                let c = self.counts.get(key).filter(|c| c.at != 0);
                let who = c.map(|c| c.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(if name.is_empty() { m.name } else { name });
                let p = &self.ui.pen;
                p.text_max(who, x + 68.0, r.cy() - 9.0, 13.5, 600, th.text, Al::L, w * 0.45);
                p.text_max(m.name, x + 68.0, r.cy() + 10.0, 11.5, 500, th.dim, Al::L, w * 0.45);
                if let Some(c) = c {
                    let s = format!("{} {}", c.shown(), counts::unit(m, c));
                    p.text_max(s.trim(), r.r() - 138.0, r.cy(), 13.0, 500, th.text, Al::R, w * 0.35);
                }
                if button(&mut self.ui, th, sub(id("num-gone"), id(key)), r, "Remove") {
                    gone = Some(key.clone());
                }
            }
            if let Some(k) = gone {
                self.put_tile(&k, false);
            }
            y += row_h() * own.len() as f32 + 22.0;
        }
        let n = ((w + GAP) / (250.0 + GAP)).floor().max(2.0) as usize;
        let cw = (w - GAP * (n - 1) as f32) / n as f32;
        let mut pick = None;
        for g in counts::ORDER {
            let title = counts::GROUPS[g];
            y = head(&self.ui.pen, th, x, y, title);
            let all: Vec<usize> = (0..counts::KINDS.len()).filter(|i| counts::KINDS[*i].group == g).collect();
            for (l, line) in all.chunks(n).enumerate() {
                for (c, i) in line.iter().enumerate() {
                    let m = &counts::KINDS[*i];
                    let r = R::new(x + c as f32 * (cw + GAP), y, cw, TALL);
                    let k = sub(id("num-kind"), *i as u64);
                    let on = self.num_open && self.num_for == *i;
                    self.card(th, k, r, on);
                    ai::plate(&mut self.ui, th, m.logo, R::mid(r.x + 32.0, r.cy(), 34.0, 34.0), th.tr * 0.72);
                    self.ui.pen.text_max(m.name, r.x + 60.0, r.cy() - 9.0, 13.0, 600, th.text, Al::L, r.w - 72.0);
                    self.ui.pen.text_max(m.what, r.x + 60.0, r.cy() + 9.0, 11.0, 500, th.dim, Al::L, r.w - 72.0);
                    if self.ui.clicked(k) {
                        pick = Some((*i, !on));
                    }
                }
                y += TALL + GAP;
                // the line to add one opens right under the card
                let here = line.contains(&self.num_for);
                let k = sub(id("num-line"), (g * 20 + l) as u64);
                let open = self.ui.go(k, (here && self.num_open) as u32 as f32, SLIDE).clamp(0.0, 1.0);
                // what the key has to be able to do
                let help = if here && !self.num_has { counts::KINDS[self.num_for].help } else { "" };
                let more = if help.is_empty() { 0.0 } else { self.ui.pen.g.lay(help, self.ui.pen.fit(12.0), 500, w - 36.0, true).h + 13.0 };
                let full = self.ui.go(sub(k, 1), 58.0 + more, SLIDE);
                if open > 0.02 {
                    let r = R::new(x, y, w, full * open);
                    group(&self.ui.pen, th, r, 1);
                    if here {
                        let (was, ghost) = (self.ui.pen.alpha, std::mem::replace(&mut self.ui.ghost, open < 0.6));
                        self.ui.pen.clip(r);
                        self.ui.pen.alpha = was * open;
                        self.num_line(th, R::new(x, y, w, 58.0));
                        if !help.is_empty() {
                            self.ui.pen.para(help, x + 18.0, y + 55.0, w - 36.0, 12.0, 500, th.dim);
                        }
                        self.ui.pen.alpha = was;
                        self.ui.pen.unclip();
                        self.ui.ghost = ghost;
                    }
                    y += (full + GAP) * open;
                }
            }
            y += 12.0;
        }
        if let Some((i, on)) = pick {
            (self.num_for, self.num_open) = (i, on);
            self.num_say.clear();
            self.num.set("");
            self.num_key.set("");
            self.num_wait = None;
            let m = &counts::KINDS[i];
            self.num_has = m.key.is_empty() || ai::key_of(&counts::key_id(m)).is_some();
            self.focus = match (on, self.num_has, m.hint.is_empty()) {
                (false, ..) | (_, true, true) => 0,
                (_, true, _) => id("num"),
                _ => id("num-key"),
            };
        }
        let s = "Each one becomes its own tile, and you can add as many as you like. Every service is asked directly, only Minecraft servers go through mcsrvstat.us, coins through Coinbase and currencies through frankfurter.dev. Nothing is ever changed there, only read. Keys are locked to your Windows account.";
        y + self.ui.pen.para(s, x + 4.0, y, (w - 8.0).min(660.0), 12.0, 500, th.dim)
    }

    fn num_line(&mut self, th: &Theme, r: R) {
        let m = &counts::KINDS[self.num_for];
        let (x, cy) = (r.x + 18.0, r.cy());
        let mut right = r.r() - 18.0;
        let ui = &mut self.ui;
        let mut push = |ui: &mut Ui, n: u64, s: &str, strong: f32| {
            let w = panel::pill_w(ui, s);
            right -= w + 8.0;
            panel::pill(ui, th, sub(id("num-do"), n), R::new(right + 8.0, cy - 15.0, w, 30.0), s, strong)
        };
        let (field, hint, icon) = if self.num_has { (id("num"), m.hint, m.logo) } else { (id("num-key"), m.key, KEY) };
        let full = if self.num_has { m.hint.is_empty() || !self.num.s.trim().is_empty() } else { !self.num_key.s.trim().is_empty() };
        let strong = ui.go(id("num-full"), full as u32 as f32, SNAP);
        let done = push(ui, 1, if self.num_has { "Add" } else { "Save" }, strong);
        let drop = self.num_has && !m.key.is_empty() && push(ui, 2, "Remove key", 0.0);
        let mut left = right;
        if !hint.is_empty() {
            self.fields.push(field);
            let w = (r.w * 0.4).clamp(200.0, 320.0);
            left = right - w;
            let on = self.focus == field;
            let b = R::new(left, cy - 15.0, w, 30.0);
            input(ui, th, field, b, if self.num_has { &mut self.num } else { &mut self.num_key }, icon, hint, on);
            if ui.clicked(field) && !on {
                self.focus = field;
            }
        }
        if let Some(t) = self.num_wait {
            panel::waiting(ui, x + 8.0, cy, th.text, t);
        } else if !self.num_has && !self.num_say.is_empty() {
            ui.pen.text_max(&self.num_say, x, cy, 12.5, 500, panel::red(th), Al::L, left - x - 12.0);
        } else if !self.num_has {
            let g = id("num-get");
            let gw = ui.pen.tw("Get a key", 12.5, 500);
            ui.hit(g, R::new(x - 6.0, cy - 14.0, gw + 34.0, 28.0));
            let c = th.dim.mix(th.text, ui.hover(g));
            ui.pen.text("Get a key", x, cy, 12.5, 500, c, Al::L);
            ui.pen.icon_w(OUT, x + gw + 13.0, cy, 12.5, 2.0, c);
            if ui.clicked(g) {
                crate::apps::run(m.keys);
            }
        } else {
            let bad = !self.num_say.is_empty();
            ui.pen.text_max(if bad { &self.num_say } else { m.how }, x, cy, 12.5, 500, if bad { panel::red(th) } else { th.text }, Al::L, left - x - 12.0);
        }
        if drop {
            if !crate::dry(&format!("remove key {}", m.id)) {
                ai::set_key(&counts::key_id(m), "");
            }
            self.num_has = false;
            self.num_say.clear();
        } else if done && full {
            if self.num_has { self.num_add() } else { self.num_save() }
        }
    }

    fn num_save(&mut self) {
        let m = &counts::KINDS[self.num_for];
        let mut s = self.num_key.s.split_whitespace().collect::<Vec<_>>().join(" ");
        if s.is_empty() {
            return;
        }
        // this one is a file, its path or what is in it are both fine
        if m.id == "searchconsole" {
            if !s.starts_with('{') {
                s = std::fs::read_to_string(self.num_key.s.trim().trim_matches('"')).unwrap_or_default();
            }
            if !s.contains("private_key") || !s.contains("client_email") {
                self.num_say = "That is not a key file".into();
                return;
            }
        }
        self.num_say.clear();
        if !crate::dry(&format!("save key {}", m.id)) {
            ai::set_key(&counts::key_id(m), &s);
        }
        self.num_key.set("");
        self.num_has = true;
        self.focus = if m.hint.is_empty() { 0 } else { id("num") };
        if m.hint.is_empty() {
            self.num_add();
        }
    }
    // asks once, so only tiles that work end up on the bar
    fn num_add(&mut self) {
        let m = &counts::KINDS[self.num_for];
        let name = counts::clean(m.id, &self.num.s);
        if self.num_wait.is_some() || name.is_empty() && !m.hint.is_empty() {
            return;
        }
        let key = format!("num:{}:{name}", m.id);
        if crate::testing() {
            let c = counts::demo().remove(&key).unwrap_or(counts::Count { mood: ai::Mood::Missing, ..Default::default() });
            return self.num_done(key, c);
        }
        self.num_say.clear();
        self.num_wait = Some(Instant::now());
        self.ask(move || {
            let key = counts::settle(&key);
            let c = counts::read(&key);
            News::Num(key, c)
        });
    }
    fn num_done(&mut self, key: String, c: counts::Count) {
        self.num_wait = None;
        let Some((m, _)) = counts::split(&key) else { return };
        if c.mood != ai::Mood::Fine {
            self.num_say = counts::why(m, c.mood).into();
        } else if self.sh.order.contains(&key) {
            self.num_say = "Already on your bar".into();
        } else {
            self.counts.insert(key.clone(), c);
            self.put_tile(&key, true);
            self.num.set("");
            self.num_open = false;
            self.focus = 0;
        }
    }

    // the lower half of a service: how it is doing, and its key
    fn ai_line(&mut self, th: &Theme, i: usize, m: &'static ai::Maker, k: u64, r: R) {
        let seen = self.ai.entry(m.id).or_default();
        let (since, has, rep) = (seen.since, seen.key, seen.rep.clone());
        let ask = m.from != ai::From::Key || has;
        if ask && since.is_none() && rep.at == 0 {
            self.check(m);
        }
        let ui = &mut self.ui;
        ui.pen.fill(R::new(r.x + 18.0, r.y, r.w - 36.0, 1.0), 0.0, th.track.a(0.45));
        let (x, cy) = (r.x + 68.0, r.cy());
        let mut right = r.r() - 18.0;
        let mut button = |ui: &mut Ui, n: u64, s: &str, strong: f32| {
            let w = panel::pill_w(ui, s);
            right -= w + 8.0;
            panel::pill(ui, th, sub(k, n), R::new(right + 8.0, cy - 15.0, w, 30.0), s, strong)
        };
        if !ask {
            let full = !self.key.s.trim().is_empty() && self.key_for == i;
            let strong = ui.go(sub(k, 8), full as u32 as f32, SNAP);
            let save = button(ui, 10, "Save", strong);
            let f = sub(k, 9);
            self.fields.push(f);
            let w = (right - x - 104.0).min(280.0);
            let on = self.focus == f;
            let mut none = Field::secret();
            let text = if self.key_for == i { &mut self.key } else { &mut none };
            input(ui, th, f, R::new(right - w, cy - 15.0, w, 30.0), text, KEY, "Paste your key", on);
            // where keys come from
            let g = sub(k, 11);
            let gw = ui.pen.tw("Get a key", 12.5, 500);
            ui.hit(g, R::new(x - 6.0, cy - 14.0, gw + 34.0, 28.0));
            let c = th.dim.mix(th.text, ui.hover(g));
            ui.pen.text("Get a key", x, cy, 12.5, 500, c, Al::L);
            ui.pen.icon_w(OUT, x + gw + 13.0, cy, 12.5, 2.0, c);
            let (page, click) = (ui.clicked(g), ui.clicked(f));
            if page {
                crate::apps::run(m.keys);
            }
            if click && !on {
                if self.key_for != i {
                    self.key.set("");
                }
                (self.focus, self.key_for) = (f, i);
            }
            if save && full {
                self.save_key();
            }
            return;
        }
        let drop = has && button(ui, 12, "Remove key", 0.0);
        let again = button(ui, 13, "Check", 0.0);
        let bad = matches!(rep.mood, ai::Mood::BadKey | ai::Mood::SignIn);
        if let Some(t) = since {
            panel::waiting(ui, x + 8.0, cy, th.text, t);
        } else {
            let s = if rep.mood == ai::Mood::Fine { rep.meters.iter().take(4).map(|m| format!("{} {}", m.name, m.shown())).collect::<Vec<_>>().join("  ·  ") } else { rep.mood.long(m).into() };
            ui.pen.text_max(&s, x, cy, 12.5, 500, if bad { panel::red(th) } else { th.text }, Al::L, right - x - 6.0);
        }
        if drop {
            ai::set_key(m.id, "");
            self.ai.insert(m.id, Seen::default());
        } else if again {
            self.check(m);
        }
    }

    fn about(&mut self, th: &Theme, x: f32, mut y: f32, w: f32) -> f32 {
        let r = R::new(x, y, w, 96.0);
        group(&self.ui.pen, th, r, 1);
        let t = R::new(x + 18.0, y + 18.0, 60.0, 60.0);
        self.ui.pen.fill2(t, th.tr, th.text, th.text.mix(if th.light { C::w(1.0) } else { C::k(1.0) }, 0.22).a(1.0));
        self.ui.pen.icon(LOGO, t.cx(), t.cy(), 32.0, C(th.pop.0, th.pop.1, th.pop.2, 1.0));
        self.ui.pen.text("Edgelume", t.r() + 18.0, y + 38.0, 18.0, 600, th.text, Al::L);
        let bar = unsafe {
            match FindWindowW(w!("EdgelumeBar"), None).map(|h| GetPropW(h, &build_tag()).0 as usize) {
                Ok(0) => "Bar version unverified".into(),
                Ok(scale) => format!("Bar matches at {scale}%"),
                Err(_) => "Bar is off".into(),
            }
        };
        self.ui.pen.text(&format!("Version {}  ·  {bar}", env!("CARGO_PKG_VERSION")), t.r() + 18.0, y + 60.0, 12.0, 500, th.dim, Al::L);
        y += 96.0 + 20.0;

        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 4.0), 4);
        let r = row(&self.ui.pen, th, x, y, w, "Tell me about updates", "Looks on GitHub every 30 minutes for a newer version");
        if toggle(&mut self.ui, th, id("updates"), r, self.sh.cfg.updates, true) {
            self.sh.cfg.updates ^= true;
            self.change();
        }
        y += row_h();
        let r = row(&self.ui.pen, th, x, y, w, "Bring back the Windows taskbar", "Turns Edgelume off and puts everything back");
        if button(&mut self.ui, th, id("back"), r, "Bring back") {
            self.choose(false);
            if taskbar::is_hidden_by_us() && unsafe { FindWindowW(w!("EdgelumeBar"), None).is_err() } {
                taskbar::restore();
            }
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Reset settings", "Default theme, widgets and pinned apps");
        if button(&mut self.ui, th, id("reset"), r, if self.armed { "Click again" } else { "Reset" }) {
            if self.armed {
                self.sh.cfg = Config { enabled: self.sh.cfg.enabled, ..Config::fresh() };
                self.sh.order = self.sh.cfg.items.clone();
                self.sh.import();
                self.change();
            }
            self.armed = !self.armed;
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 2.0, w, "Data folder", "Your settings and notes are saved here");
        if button(&mut self.ui, th, id("folder"), r, "Open") {
            crate::apps::run(&dir().display().to_string());
        }
        y += row_h() * 3.0 + 20.0;
        let s = "Weather comes from open-meteo.com, only the city's position is sent there. The limits of Claude and ChatGPT are read from Claude Code and Codex on this PC, other AI services are asked with your own key. Text is set in Google Sans Flex and Google Sans (SIL Open Font License). The logos come from lobe-icons (MIT License) and Simple Icons (CC0) and belong to their companies. Followers, players and prices are only asked for the tiles you add.";
        y + self.ui.pen.para(s, x + 4.0, y, (w - 8.0).min(660.0), 12.0, 500, th.dim)
    }

    // clickable card, returns how much it is hovered
    fn card(&mut self, th: &Theme, k: u64, r: R, on: bool) -> f32 {
        let ui = &mut self.ui;
        ui.hit(k, r);
        let (v, s) = (ui.hover(k), ui.go(sub(k, 2), on as u32 as f32, SNAP));
        let rad = rad(th);
        ui.pen.fill(r, rad, th.hover.a(0.62 + 0.6 * v));
        if th.bevel {
            bevel(&ui.pen, r, on);
        } else {
            ui.pen.stroke(r, rad, 1.0, th.track.a(0.4));
        }
        if s > 0.01 {
            ui.pen.stroke(r.grow(1.0 - s), rad, 2.0, th.accent.a(s));
        }
        v
    }

    fn radio(&mut self, th: &Theme, k: u64, x: f32, y: f32, on: bool) {
        let t = self.ui.go(k, on as u32 as f32, POP);
        let p = &self.ui.pen;
        p.circle(x, y, 8.5, 1.6, th.faint.mix(th.accent, t.clamp(0.0, 1.0)));
        p.dot(x, y, 4.6 * t.max(0.0), th.accent);
    }
}

fn windows_build() -> u32 {
    use windows::Win32::System::Registry::*;
    let mut b = [0u16; 16];
    let mut n = 32u32;
    unsafe {
        let _ = RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n));
    }
    String::from_utf16_lossy(&b).trim_end_matches('\0').parse().unwrap_or(0)
}

fn secs(v: f32) -> String {
    if (v - 1.0).abs() < 0.01 {
        "1 second".into()
    } else if v.fract() < 0.01 {
        format!("{v:.0} seconds")
    } else {
        format!("{v:.1} seconds")
    }
}

fn row_h() -> f32 {
    ROWS.get()
}

fn look_of(th: &Theme) -> String {
    format!("{}{:?}", th.light, th.accent)
}
fn rad(th: &Theme) -> Rad {
    th.rad(K::WinR)
}

fn head(p: &Pen, th: &Theme, x: f32, y: f32, s: &str) -> f32 {
    p.text(s, x + 4.0, y + 8.0, 12.5, 600, th.dim, Al::L);
    y + 25.0
}

fn group(p: &Pen, th: &Theme, r: R, rows: usize) {
    p.fill(r, rad(th), th.hover.a(0.62));
    if th.bevel {
        bevel(p, r, false);
    } else {
        p.stroke(r, rad(th), 1.0, th.track.a(0.4));
    }
    for i in 1..rows {
        p.fill(R::new(r.x + 18.0, r.y + row_h() * i as f32, r.w - 36.0, 1.0), 0.0, th.track.a(0.45));
    }
}

fn row(p: &Pen, th: &Theme, x: f32, y: f32, w: f32, label: &str, note: &str) -> R {
    row_with(p, th, R::new(x, y, w, row_h()), label, note, 330.0)
}
// room = what the note leaves free on the right
fn row_with(p: &Pen, th: &Theme, r: R, label: &str, note: &str, room: f32) -> R {
    let (x, w) = (r.x, r.w);
    if note.is_empty() {
        p.text(label, x + 18.0, r.cy(), 13.5, 500, th.text, Al::L);
    } else {
        p.text(label, x + 18.0, r.cy() - 9.0, 13.5, 500, th.text, Al::L);
        p.text_max(note, x + 18.0, r.cy() + 10.0, 11.5, 500, th.dim, Al::L, w - room);
    }
    r
}

// a box to type in
#[allow(clippy::too_many_arguments)]
fn input(ui: &mut Ui, th: &Theme, k: u64, b: R, f: &mut Field, icon: &'static str, hint: &str, on: bool) {
    ui.hit(k, b);
    let (h, a) = (ui.hover(k), ui.go(sub(k, 1), on as u32 as f32, SNAP));
    well(&ui.pen, th, b, h);
    ui.pen.stroke(b, th.v(K::WinIn), 1.5, th.accent.a(a));
    ui.pen.icon(icon, b.x + 17.0, b.cy(), 14.0, th.dim);
    f.draw(ui, th, k, R::new(b.x + 32.0, b.y, b.w - 44.0, b.h), 13.0, hint, on);
}

// the sunken base of fields, segments and steppers
fn well(p: &Pen, th: &Theme, r: R, h: f32) {
    p.fill(r, th.v(K::WinIn), th.track.a(0.42 + 0.25 * h));
    if th.bevel {
        bevel(p, r, true);
    }
}

pub fn switch(ui: &mut Ui, th: &Theme, k: u64, right: f32, cy: f32, on: bool, a: f32, over: u64) {
    let b = R::new(right - 42.0, cy - 12.0, 42.0, 24.0);
    let t = ui.go(k, on as u32 as f32, Feel(4.2, 0.82));
    let h = ui.hover(over);
    let c = t.clamp(0.0, 1.0);
    let round = th.v(K::FlipR);
    if h > 0.01 {
        let out = b.grow(3.0 * h);
        ui.pen.fill(out, if round < 1.0 { 0.0 } else { round + 3.0 * h }, th.text.a(0.16 * h * a));
    }
    ui.pen.fill(b, round, th.track.a(1.0 + 0.4 * h).mix(th.accent, c).a(a));
    if th.bevel {
        bevel(&ui.pen, b, true);
    }
    let s = 16.0 + 1.4 * h;
    let q = R::mid(b.x + 12.0 + 18.0 * t, cy, s, s);
    ui.pen.fill(q, if round < 12.0 { round * 0.7 } else { s / 2.0 }, th.text.mix(th.on_accent, c).a(a));
}

fn toggle(ui: &mut Ui, th: &Theme, k: u64, r: R, on: bool, live: bool) -> bool {
    if live {
        ui.hit(k, r);
    }
    let a = ui.go(sub(k, 7), if live { 1.0 } else { 0.4 }, SNAP);
    switch(ui, th, sub(k, 1), r.r() - 18.0, r.cy(), on, a, k);
    ui.clicked(k)
}

fn slider(ui: &mut Ui, th: &Theme, k: u64, r: R, v: f32, range: (f32, f32, f32), label: &str) -> Option<f32> {
    let b = R::new(r.r() - 18.0 - 210.0, r.cy() - 2.5, 210.0, 5.0);
    let out = slide(ui, th, k, b, v, range);
    ui.pen.text(label, b.x - 18.0, r.cy(), 12.5, 600, th.text, Al::R);
    out
}

// the line with its knob
fn slide(ui: &mut Ui, th: &Theme, k: u64, b: R, v: f32, (lo, hi, step): (f32, f32, f32)) -> Option<f32> {
    ui.hit(k, R::new(b.x - 10.0, b.cy() - 16.0, b.w + 20.0, 32.0));
    let h = ui.hover(k).max((ui.active == k) as u32 as f32);
    let mut out = None;
    let mut f = (v - lo) / (hi - lo);
    if ui.active == k {
        f = ((ui.mouse_at().0 - b.x) / b.w).clamp(0.0, 1.0);
        let n = (((lo + f * (hi - lo)) / step).round() * step).clamp(lo, hi);
        if (n - v).abs() > step * 0.4 {
            out = Some(n);
        }
    }
    let f = ui.go(sub(k, 1), f, Feel(9.0, 1.0)).clamp(0.0, 1.0);
    bar(&ui.pen, th, b, f);
    let s = 15.0 + 2.5 * h;
    let q = R::mid(b.x + b.w * f, b.cy(), s, s);
    if th.bevel {
        let q = R::mid(q.cx(), q.cy(), 11.0, 21.0);
        ui.pen.fill(q, 0.0, C::hex(0xc0c0c0));
        bevel(&ui.pen, q, false);
    } else {
        ui.pen.fill(q, s / 2.0 * th.v(K::SlideR), th.accent);
    }
    out
}

fn segment(ui: &mut Ui, th: &Theme, k: u64, r: R, names: &[&str], at: usize) -> Option<usize> {
    let ws: Vec<f32> = names.iter().map(|n| ui.pen.tw(n, 12.0, 600) + 28.0).collect();
    let all = ws.iter().sum::<f32>() + 6.0;
    let b = R::new(r.r() - 18.0 - all, r.cy() - 17.0, all, 34.0);
    well(&ui.pen, th, b, 0.0);
    let x: f32 = ws[..at].iter().sum::<f32>();
    let (sx, sw) = (ui.go(sub(k, 100), x, SLIDE), ui.go(sub(k, 101), ws[at], SLIDE));
    ui.pen.fill(R::new(b.x + 3.0 + sx, b.y + 3.0, sw, 28.0), (th.v(K::WinIn) - 2.0).max(0.0), th.accent);
    let mut out = None;
    let mut x = b.x + 3.0;
    for (i, n) in names.iter().enumerate() {
        let q = R::new(x, b.y, ws[i], b.h);
        let id = sub(k, i as u64);
        ui.hit(id, q);
        let h = ui.hover(id);
        let on = ui.go(sub(id, 3), (i == at) as u32 as f32, SNAP);
        ui.pen.text(n, q.cx(), q.cy(), 12.0, 600, th.dim.mix(th.text, h).mix(th.on_accent, on), Al::M);
        if ui.clicked(id) && i != at {
            out = Some(i);
        }
        x += ws[i];
    }
    out
}

fn stepper(ui: &mut Ui, th: &Theme, k: u64, r: R, s: &str, w: f32) -> i32 {
    let b = R::new(r.r() - 18.0 - w, r.cy() - 17.0, w, 34.0);
    well(&ui.pen, th, b, 0.0);
    ui.pen.text_max(s, b.cx(), b.cy(), 12.5, 600, th.text, Al::M, w - 70.0);
    let l = knob(ui, th, sub(k, 1), LEFT, b.x + 17.0, b.cy(), 28.0, 13.0, th.text);
    let n = knob(ui, th, sub(k, 2), RIGHT, b.r() - 17.0, b.cy(), 28.0, 13.0, th.text);
    n as i32 - l as i32
}

fn button(ui: &mut Ui, th: &Theme, k: u64, r: R, s: &str) -> bool {
    let w = ui.pen.tw(s, 12.5, 600) + 34.0;
    let w = ui.go(sub(k, 1), w, SLIDE);
    let b = R::new(r.r() - 18.0 - w, r.cy() - 17.0, w, 34.0);
    ui.hit(k, b);
    let (h, p) = (ui.hover(k), ui.press(k));
    let q = b.grow(-0.8 * p);
    ui.pen.fill(q, th.v(K::WinIn), th.track.a(0.75 + 0.6 * h));
    if th.bevel {
        bevel(&ui.pen, q, p > 0.5);
    }
    ui.pen.text(s, q.cx(), q.cy(), 12.5, 600, th.text, Al::M);
    ui.clicked(k)
}

// the window drawn in memory, for the test scripts
#[cfg(debug_assertions)]
pub struct Stage(Set);
#[cfg(debug_assertions)]
impl Stage {
    pub fn new(g: std::rc::Rc<Gfx>) -> Result<Stage> {
        let h = crate::window(w!("EdgelumePart"), WS_EX_TOOLWINDOW, RECT { right: 1080, bottom: 740, ..Default::default() });
        Ok(Stage(Set::new(g, h)?))
    }
    pub fn go(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            crate::events();
            self.0.typing();
            self.0.frame();
            std::thread::sleep(Duration::from_millis(6));
            if Instant::now() >= end {
                break;
            }
        }
    }
    pub fn one(&mut self) {
        crate::events();
        self.0.frame();
    }
    pub fn ui(&mut self) -> &mut Ui {
        &mut self.0.ui
    }
    pub fn press(&mut self) {
        self.0.ui.pressed();
        if self.0.ui.hot != self.0.focus {
            self.0.focus = 0;
        }
    }
    pub fn hello(&mut self, n: usize) {
        self.0.hello_at(n);
    }
    pub fn over(&self) -> String {
        let c = &self.0.sh.cfg;
        format!("hello {:?} met {} theme {} size {} wide {} side {} icons {}", self.0.hello, c.met, c.theme, c.size, c.full_width, c.side, c.icons)
    }
    pub fn page(&mut self, n: usize) {
        self.0.go_to(n);
    }
    pub fn tab(&mut self, n: usize) {
        self.0.go_to(TUNE);
        self.0.tune_to(n);
    }
    pub fn wear(&mut self, n: usize) {
        self.0.open_style(n);
    }
    pub fn custom(&mut self) -> &mut Custom {
        &mut self.0.sh.cfg.custom
    }
    pub fn changed(&mut self) {
        self.0.sh.set_theme();
    }
    pub fn wheel(&mut self, n: f32) {
        self.0.to -= n * 96.0;
    }
    pub fn theme(&mut self, t: &str) {
        self.0.sh.cfg.theme = t.into();
        self.0.sh.set_theme();
    }
    pub fn size(&mut self, w: i32, h: i32) {
        unsafe {
            let _ = SetWindowPos(self.0.hwnd, None, 0, 0, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
        }
    }
    pub fn save(&self, f: &std::path::Path) -> Result<()> {
        self.0.surf.save(f)
    }
    // everything that can be clicked
    pub fn spots(&self) -> String {
        self.0.ui.all().iter().map(|(r, i)| format!("hit {} {} {} {} {i}\n", r.x, r.y, r.w, r.h)).collect()
    }
}

// Answers from the web inside the search. It is the real page of Google or Bing, shown by the browser
// engine that is part of Windows. The page is a layer over the panel, so it has the same corners and fades with it
use crate::{apps, bar::Shared, find::{Found, Quick}, geom::*, gfx::*, icons::*, panel::*, pops::*, theme::*, ui::*, widgets::*};
use std::{
    cell::{Cell, RefCell},
    time::Instant,
};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler, CreateCoreWebView2CompositionControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler, CursorChangedEventHandler, DOMContentLoadedEventHandler, GetCookiesCompletedHandler,
    Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::DirectComposition::*,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

// name, who answers, and the address in front of the question
pub const KINDS: &[(&str, &str, &str)] = &[
    ("Off", "", ""),
    ("Google AI", "Google", "https://www.google.com/search?udm=50&q="),
    ("Google", "Google", "https://www.google.com/search?q="),
    ("Bing AI", "Bing", "https://www.bing.com/copilotsearch?q="),
];

// the page without the strip on the left, the logo, the settings and the sign in, none of it is of use here.
// The text gets the room of the strip. If Google or Bing renames something, that part is just there again
const TIDY: &str = r#"
if (top === self && /(^|\.)(google|bing)\./.test(location.hostname)) {
    const s = new CSSStyleSheet();
    s.replaceSync(`
        #gb, #og-te, [data-xid=m3fCN], [jsname=LNItVb], header[jsname=kNXmHc], a[href*="/webhp"]:not(form a) { display: none !important }
        body:has([data-xid=m3fCN], [jsname=LNItVb]) {
            margin-left: -60px !important;
            /* the search field while scrolling */
            & [jsname=P9ya7d].CTOaxb { left: -60px !important; width: calc(100% + 60px) !important }
            & section:has([role=main]) { max-width: none !important }
            /* the question box, and only that: other parts can hold a text field too */
            & [data-xid=m3fCN] ~ div:has([data-xid=aim-mars-input-plate]) {
                left: -60px !important;
                width: calc(100% + 60px) !important;
                & > div { width: 100% !important; max-width: 100% !important; margin-left: 0 !important }
            }
        }

        /* Bing */
        .b_cpsv2_left { display: none !important }
        @media (min-width: 640.91px) { .b_cpsv2_main_content { padding-left: 24px !important } }
        /* in a small panel the strip is a bar at the top, the tabs move up into its place */
        @media (max-width: 640.9px) {
            .b_cpsv2_main_content { padding-top: 48px !important }
            .b_cpsv2_scopebar { top: 0 !important }
        }
    `);
    document.adoptedStyleSheets.push(s);
}
"#;

pub fn encode(q: &str) -> String {
    q.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Off,
    Loading,
    Shown,
    // the engine is missing or does not start
    NoEngine,
    NoNet,
}

// what a panel wants to have shown, in real pixels of its window
pub struct Want {
    pub url: String,
    pub at: (f32, f32),
    pub size: (i32, i32),
    pub scale: f32,
    pub rad: f32,
    pub alpha: f32,
    pub dark: bool,
}

struct Page {
    ctl: ICoreWebView2CompositionController,
    base: ICoreWebView2Controller,
    view: ICoreWebView2,
    out: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
    // the window it is in right now, and the layer of that window
    home: Option<(isize, IDCompositionVisual2)>,
    url: String,
    was: [f32; 6],
    size: (i32, i32, f32),
    dark: Option<bool>,
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
    // the engine starts in the background and leaves the finished page here
    static MADE: RefCell<Option<ICoreWebView2CompositionController>> = const { RefCell::new(None) };
    static STATE: Cell<State> = const { Cell::new(State::Off) };
    static ASKED: Cell<bool> = const { Cell::new(false) };
    // the page may only be opened once TIDY is in place
    static TIDIED: Cell<bool> = const { Cell::new(false) };
    // something changed that has to be drawn
    static NEWS: Cell<bool> = const { Cell::new(false) };
    static ESC: Cell<bool> = const { Cell::new(false) };
    static CURSOR: Cell<HCURSOR> = const { Cell::new(HCURSOR(std::ptr::null_mut())) };
    // the mouse is over the page, a button is held on it, it has the keyboard
    static OVER: Cell<bool> = const { Cell::new(false) };
    static HELD: Cell<bool> = const { Cell::new(false) };
    static KEYS: Cell<bool> = const { Cell::new(false) };
    static UNUSED: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn state() -> State {
    if crate::unseen() { State::Loading } else { STATE.get() }
}
pub fn news() -> bool {
    NEWS.take()
}
fn set(s: State) {
    STATE.set(s);
    NEWS.set(true);
}

// pages the answer itself is made of. Everything else opens in the real browser
fn at_home(url: &str) -> bool {
    let Some(host) = url.strip_prefix("https://").map(|u| u.split(['/', '?', '#', ':']).next().unwrap_or("").to_lowercase()) else { return url == "about:blank" };
    let own = |name: &str| {
        let mut v: Vec<&str> = host.split('.').collect();
        // google.com, google.de, google.co.uk, but not google.somebody.de
        if v.last().is_some_and(|p| p.len() == 2) {
            v.pop();
            if matches!(v.last(), Some(&"com" | &"co")) {
                v.pop();
            }
        } else if v.last() == Some(&"com") {
            v.pop();
        }
        v.last() == Some(&name) && !matches!(v.first(), Some(&"accounts" | &"support" | &"policies" | &"maps" | &"mail" | &"play"))
    };
    own("google") || own("bing")
}

fn outside(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        apps::run(url);
    }
}

fn text_of(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    let _ = f(&mut p);
    if p.is_null() { String::new() } else { take_pwstr(p) }
}

pub fn start(input: HWND) {
    if crate::unseen() || ASKED.replace(true) {
        return;
    }
    set(State::Loading);
    let folder = HSTRING::from(crate::config::dir().join("web").as_os_str());
    let made = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, env| {
        let go = || -> Result<()> {
            r?;
            let env: ICoreWebView2Environment3 = env.ok_or(E_FAIL)?.cast()?;
            let done = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(|r, c| {
                match r.ok().and(c) {
                    Some(c) if ASKED.get() => MADE.set(Some(c)),
                    Some(c) => close(&c),
                    None => set(State::NoEngine),
                }
                NEWS.set(true);
                Ok(())
            }));
            unsafe { env.CreateCoreWebView2CompositionController(input, &done) }
        };
        if go().is_err() {
            set(State::NoEngine);
        }
        Ok(())
    }));
    if unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &made) }.is_err() {
        set(State::NoEngine);
    }
}

fn close(c: &ICoreWebView2CompositionController) {
    if let Ok(b) = c.cast::<ICoreWebView2Controller>() {
        let _ = unsafe { b.Close() };
    }
}

fn set_up(g: &Gfx, ctl: ICoreWebView2CompositionController) -> Result<Page> {
    unsafe {
        let base: ICoreWebView2Controller = ctl.cast()?;
        let view = base.CoreWebView2()?;
        let s = view.Settings()?;
        let _ = s.SetIsStatusBarEnabled(false);
        let _ = s.SetAreDevToolsEnabled(false);
        let _ = s.SetIsBuiltInErrorPageEnabled(false);
        let _ = s.SetAreHostObjectsAllowed(false);
        let _ = s.SetIsWebMessageEnabled(false);
        if let Ok(s) = s.cast::<ICoreWebView2Settings4>() {
            let _ = s.SetAreBrowserAcceleratorKeysEnabled(false);
            let _ = s.SetIsPasswordAutosaveEnabled(false);
            let _ = s.SetIsGeneralAutofillEnabled(false);
        }
        if let Ok(b) = base.cast::<ICoreWebView2Controller3>() {
            let _ = b.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR::default());
            let _ = b.SetShouldDetectMonitorScaleChanges(false);
            let _ = b.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS);
        }

        TIDIED.set(false);
        let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| {
            TIDIED.set(true);
            NEWS.set(true);
            Ok(())
        }));
        if view.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(TIDY), &done).is_err() {
            TIDIED.set(true);
        }

        let mut t = 0;
        view.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, a| {
                let Some(a) = a else { return Ok(()) };
                let url = text_of(|p| a.Uri(p));
                if !at_home(&url) {
                    a.SetCancel(true)?;
                    let mut own = BOOL(0);
                    a.IsUserInitiated(&mut own)?;
                    if own.as_bool() {
                        outside(&url);
                    }
                }
                Ok(())
            })),
            &mut t,
        )?;
        view.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, a| {
                let Some(a) = a else { return Ok(()) };
                a.SetHandled(true)?;
                let mut own = BOOL(0);
                a.IsUserInitiated(&mut own)?;
                if own.as_bool() {
                    outside(&text_of(|p| a.Uri(p)));
                }
                Ok(())
            })),
            &mut t,
        )?;
        view.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(|_, a| {
                let Some(a) = a else { return Ok(()) };
                let (mut ok, mut why) = (BOOL(0), COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN);
                a.IsSuccess(&mut ok)?;
                a.WebErrorStatus(&mut why)?;
                if ok.as_bool() {
                    set(State::Shown);
                } else if !matches!(why, COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED | COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN) {
                    set(State::NoNet);
                }
                Ok(())
            })),
            &mut t,
        )?;
        if let Ok(v) = view.cast::<ICoreWebView2_2>() {
            v.add_DOMContentLoaded(
                &DOMContentLoadedEventHandler::create(Box::new(|_, _| {
                    set(State::Shown);
                    Ok(())
                })),
                &mut t,
            )?;
        }
        view.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, a| {
                let Some(a) = a else { return Ok(()) };
                let mut k = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
                a.PermissionKind(&mut k)?;
                // the microphone asks like in every browser, the rest has no use here
                if k != COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
                    a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                }
                Ok(())
            })),
            &mut t,
        )?;
        view.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(|_, a| {
                let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
                if let Some(a) = a {
                    a.ProcessFailedKind(&mut k)?;
                }
                if matches!(k, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED) {
                    set(State::Off);
                }
                Ok(())
            })),
            &mut t,
        )?;
        base.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(|_, a| {
                let Some(a) = a else { return Ok(()) };
                let (mut kind, mut key) = (COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP, 0);
                a.KeyEventKind(&mut kind)?;
                a.VirtualKey(&mut key)?;
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && key == VK_ESCAPE.0 as u32 {
                    a.SetHandled(true)?;
                    ESC.set(true);
                    NEWS.set(true);
                }
                Ok(())
            })),
            &mut t,
        )?;
        ctl.add_CursorChanged(
            &CursorChangedEventHandler::create(Box::new(|c, _| {
                let mut h = HCURSOR::default();
                if let Some(c) = c {
                    c.Cursor(&mut h)?;
                }
                CURSOR.set(h);
                if OVER.get() {
                    SetCursor(Some(h));
                }
                Ok(())
            })),
            &mut t,
        )?;

        let c = &g.comp;
        let (out, inner, clip) = (c.CreateVisual()?, c.CreateVisual()?, c.CreateRectangleClip()?);
        out.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
        out.AddVisual(&inner, false, None)?;
        out.SetClip(&clip)?;
        ctl.SetRootVisualTarget(&inner)?;
        c.Commit()?;
        Ok(Page { ctl, base, view, out, clip, home: None, url: String::new(), was: [f32::NAN; 6], size: (0, 0, 0.0), dark: None })
    }
}

// Bing does not look at the colours of the app, it keeps its own setting in a cookie: 0 light, 1 dark.
// The other settings in there stay as they are
fn with_theme(prefs: &str, dark: bool) -> String {
    let mut v: Vec<&str> = prefs.split('&').filter(|p| !p.is_empty() && !p.starts_with("WEBTHEME=")).collect();
    v.push(if dark { "WEBTHEME=1" } else { "WEBTHEME=0" });
    v.join("&")
}

fn open(v: ICoreWebView2, url: String, dark: bool) {
    let go = {
        let (v, url) = (v.clone(), HSTRING::from(&url));
        move || {
            let _ = unsafe { v.Navigate(&url) };
        }
    };
    if !url.starts_with("https://www.bing.com/") {
        return go();
    }
    const NAME: &str = "SRCHHPGUSR";
    let r = (|| unsafe {
        let jar = v.cast::<ICoreWebView2_2>()?.CookieManager()?;
        let (j, go) = (jar.clone(), go.clone());
        let done = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
            let _ = (|| -> Result<()> {
                let (mut n, mut old) = (0, None);
                if let Some(l) = &list {
                    l.Count(&mut n)?;
                    old = (0..n).filter_map(|i| l.GetValueAtIndex(i).ok()).find(|c| text_of(|p| c.Name(p)) == NAME);
                }
                let was = old.as_ref().map(|c| text_of(|p| c.Value(p))).unwrap_or_default();
                let new = with_theme(&was, dark);
                if new != was {
                    let c = match old {
                        Some(c) => c,
                        None => j.CreateCookie(&HSTRING::from(NAME), w!(""), w!(".bing.com"), w!("/"))?,
                    };
                    c.SetValue(&HSTRING::from(new))?;
                    c.SetIsSecure(true)?;
                    c.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE)?;
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
                    c.SetExpires(now + 365.0 * 86400.0)?;
                    j.AddOrUpdateCookie(&c)?;
                }
                Ok(())
            })();
            // with the wrong colours is still better than not at all
            go();
            Ok(())
        }));
        jar.GetCookies(w!("https://www.bing.com/"), &done)
    })();
    if r.is_err() {
        go();
    }
}

// called with every frame of a panel that shows a page
pub fn put(s: &Surface, input: HWND, w: Want) {
    if crate::unseen() {
        return;
    }
    UNUSED.set(None);
    if STATE.get() == State::Off && PAGE.with_borrow(|p| p.is_some()) {
        // the engine broke down
        end();
    }
    start(input);
    if let Some(c) = MADE.take() {
        match set_up(&s.g, c) {
            Ok(p) => PAGE.set(Some(p)),
            Err(_) => set(State::NoEngine),
        }
    }
    let Some(root) = s.root() else { return };
    let mut nav = None;
    PAGE.with_borrow_mut(|p| {
        let Some(p) = p else { return };
        let r = (|| -> Result<()> {
            unsafe {
                if p.home.as_ref().map(|h| h.0) != Some(input.0 as isize) {
                    if let Some((_, r)) = p.home.take() {
                        let _ = r.RemoveVisual(&p.out);
                    }
                    p.base.SetParentWindow(input)?;
                    // false and no other layer = on top of everything
                    root.AddVisual(&p.out, false, None)?;
                    p.home = Some((input.0 as isize, root.clone()));
                    p.base.SetIsVisible(true)?;
                    p.was[0] = f32::NAN;
                }
                if p.dark != Some(w.dark) {
                    p.dark = Some(w.dark);
                    if let Ok(v) = p.view.cast::<ICoreWebView2_13>() {
                        v.Profile()?.SetPreferredColorScheme(if w.dark { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK } else { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT })?;
                    }
                }
                let size = (w.size.0, w.size.1, w.scale);
                if p.size != size {
                    p.size = size;
                    // a little smaller than in a browser, so it fits to the text of the panel
                    if let Ok(b) = p.base.cast::<ICoreWebView2Controller3>() {
                        b.SetRasterizationScale(w.scale as f64 * 0.88)?;
                    }
                    p.base.SetBounds(RECT { left: 0, top: 0, right: size.0, bottom: size.1 })?;
                }
                let now = [w.at.0, w.at.1, w.size.0 as f32, w.size.1 as f32, w.rad, w.alpha];
                if now != p.was {
                    p.was = now;
                    p.out.SetOffsetX2(w.at.0)?;
                    p.out.SetOffsetY2(w.at.1)?;
                    p.clip.SetLeft2(0.0)?;
                    p.clip.SetTop2(0.0)?;
                    p.clip.SetRight2(now[2])?;
                    p.clip.SetBottom2(now[3])?;
                    crate::thumbs::round(&p.clip, w.rad);
                    if let Ok(v) = p.out.cast::<IDCompositionVisual3>() {
                        v.SetOpacity2(w.alpha.clamp(0.0, 1.0))?;
                    }
                    s.g.comp.Commit()?;
                }
            }
            Ok(())
        })();
        if r.is_err() {
            STATE.set(State::Off);
        }
        if p.url != w.url && TIDIED.get() {
            p.url = w.url.clone();
            nav = Some(p.view.clone());
        }
    });
    if let Some(v) = nav {
        set(State::Loading);
        open(v, w.url, w.dark);
    }
}

// nothing in this window shows it any more
pub fn hide(s: &Surface, input: HWND) {
    let gone = PAGE.with_borrow_mut(|p| {
        let Some(p) = p.as_mut().filter(|p| p.home.as_ref().is_some_and(|h| h.0 == input.0 as isize)) else { return false };
        unsafe {
            if let Some((_, r)) = p.home.take() {
                let _ = r.RemoveVisual(&p.out);
            }
            let _ = p.base.SetIsVisible(false);
            let _ = s.g.comp.Commit();
        }
        true
    });
    if gone {
        OVER.set(false);
        HELD.set(false);
        if KEYS.replace(false) {
            let _ = unsafe { SetFocus(Some(input)) };
        }
    }
    if ASKED.get() && UNUSED.get().is_none() {
        UNUSED.set(Some(Instant::now()));
    }
}

// the engine needs some memory, so it leaves a minute after the last answer
// true = the engine was let go
pub fn tick() -> bool {
    let old = UNUSED.get().is_some_and(|t| t.elapsed().as_secs() > 60);
    if old {
        end();
    }
    old
}
pub fn end() {
    if let Some(p) = PAGE.take() {
        unsafe {
            if let Some((_, r)) = &p.home {
                let _ = r.RemoveVisual(&p.out);
            }
            let _ = p.base.Close();
        }
    }
    if let Some(c) = MADE.take() {
        close(&c);
    }
    ASKED.set(false);
    UNUSED.set(None);
    for c in [&OVER, &HELD, &KEYS] {
        c.with(|c| c.set(false));
    }
    STATE.set(State::Off);
}

// Hands the mouse on to the page. True = nobody else has to know about it
pub fn event(input: HWND, m: u32, w: WPARAM, x: f32, y: f32) -> bool {
    if !matches!(m, WM_MOUSEFIRST..=WM_MOUSELAST | WM_MOUSELEAVE) {
        return false;
    }
    let Some((ctl, base, at)) = PAGE.with_borrow(|p| {
        let p = p.as_ref().filter(|p| p.home.as_ref().is_some_and(|h| h.0 == input.0 as isize))?;
        (p.was[5] > 0.9).then(|| (p.ctl.clone(), p.base.clone(), p.was))
    }) else {
        return false;
    };
    thread_local!(static LAST: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) });
    let wheel = matches!(m, WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
    // the wheel counts from the corner of the screen
    let (x, y) = if wheel || m == WM_MOUSELEAVE { LAST.get() } else { (x, y) };
    LAST.set((x, y));
    let (px, py) = (x - at[0], y - at[1]);
    let inside = m != WM_MOUSELEAVE && px >= 0.0 && py >= 0.0 && px < at[2] && py < at[3];
    let down = matches!(m, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK);
    let up = matches!(m, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP);
    let was = OVER.replace(inside);
    unsafe {
        let send = |kind: u32, data: u32| {
            let _ = ctl.SendMouseInput(COREWEBVIEW2_MOUSE_EVENT_KIND(kind as i32), COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS((w.0 & 0x7f) as i32), data, POINT { x: px as i32, y: py as i32 });
        };
        if !inside && !HELD.get() {
            if was {
                let _ = ctl.SendMouseInput(COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE, COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_NONE, 0, POINT::default());
            }
            // back to the search field
            if down && KEYS.replace(false) {
                let _ = SetFocus(Some(input));
            }
            return false;
        }
        if down {
            HELD.set(true);
            SetCapture(input);
            KEYS.set(true);
            let _ = base.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
        send(m, if wheel { (w.0 >> 16) as u16 as i16 as i32 as u32 } else { 0 });
        if up && HELD.replace(false) {
            let _ = ReleaseCapture();
        }
        down || up || wheel
    }
}

// a menu or list of the page is under the mouse, it is a window of its own
pub fn menu_of(input: HWND) -> bool {
    if !PAGE.with_borrow(|p| p.is_some()) {
        return false;
    }
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
        GetAncestor(WindowFromPoint(p), GA_ROOTOWNER) == input
    }
}

pub fn cursor() -> Option<HCURSOR> {
    OVER.get().then(|| CURSOR.get()).filter(|c| !c.is_invalid())
}

// ---- what a search panel shows of it

#[derive(Default)]
pub struct Answer {
    // the question on the page, empty = closed
    q: String,
    // stays on the page while that fades out
    last: String,
}

fn clock() -> f32 {
    static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    if crate::unseen() { 0.0 } else { T.get_or_init(Instant::now).elapsed().as_secs_f32() }
}

// A button for the question, below everything else. Nothing is sent before it is pressed
pub fn offer(mut v: Vec<Found>, sh: &Shared, q: &str) -> Vec<Found> {
    if sh.cfg.answers > 0 && !v.is_empty() {
        let q = q.trim().to_string();
        v.push(Found::Do { icon: ASK, label: format!("Ask {}: {q}", who(sh)), hint: "AI answer".into(), act: Quick::Ask(q) });
    }
    v
}
pub fn who(sh: &Shared) -> &'static str {
    KINDS[(sh.cfg.answers as usize).min(KINDS.len() - 1)].0
}
// where the search in the browser is in that list
pub fn browser(v: &[Found]) -> Option<usize> {
    v.iter().position(|f| matches!(f, Found::Do { act: Quick::Web(_), .. }))
}

impl Answer {
    pub fn on(&self) -> bool {
        !self.q.is_empty()
    }
    pub fn ask(&mut self, q: &str) {
        self.q = q.trim().to_string();
        self.last.clone_from(&self.q);
    }
    pub fn close(&mut self) {
        self.q.clear();
    }
    // the text in the search field is another one
    pub fn typed(&mut self, q: &str) {
        if q.trim() != self.q {
            self.close();
        }
    }

    // with every frame
    pub fn tick(&mut self) {
        // Esc was pressed on the page
        if ESC.take() {
            self.close();
        }
    }

    // done = its panel has reached its size
    pub fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R, done: bool) -> Vec<Act> {
        let mut acts = vec![];
        let kind = KINDS[(sh.cfg.answers as usize).clamp(1, KINDS.len() - 1)];
        let y = r.y + 15.0;
        if knob(ui, th, id("ans-back"), LEFT, r.x + 14.0, y, 28.0, 15.0, th.text) {
            self.close();
            return acts;
        }
        ui.pen.text(kind.0, r.x + 36.0, y, 13.0, 600, th.text, Al::L);
        let url = format!("{}{}", kind.2, encode(&self.last));
        if knob(ui, th, id("ans-out"), OUT, r.r() - 14.0, y, 28.0, 15.0, th.text) {
            acts.push(Act::Menu(MenuAct::Run(url.clone())));
        }
        let t = "Open in browser";
        let h = ui.hover(id("ans-out"));
        ui.pen.text(t, r.r() - 34.0, y, 11.5, 500, th.dim.a(h), Al::R);

        let p = R::new(r.x, r.y + 34.0, r.w, r.h - 34.0);
        let rad = soft(th, 1.0);
        ui.pen.fill(p, rad, th.hover.a(0.5));
        let s = state();
        let was = ui.pen.alpha;
        if matches!(s, State::NoEngine | State::NoNet) {
            let (a, b) = if s == State::NoNet { ("No connection", "The answer comes from the internet") } else { ("The browser engine of Windows is missing", "It is called WebView2 and comes with Microsoft Edge") };
            ui.pen.text_max(a, p.cx(), p.cy() - 34.0, 14.0, 600, th.text, Al::M, p.w - 30.0);
            ui.pen.text_max(b, p.cx(), p.cy() - 14.0, 11.5, 500, th.dim, Al::M, p.w - 30.0);
            if pill(ui, th, id("ans-again"), R::mid(p.cx(), p.cy() + 18.0, 120.0, 32.0), "Try again", 1.0) {
                end();
            }
        } else {
            // grey lines where the text will be
            ui.busy |= s != State::Shown;
            let t = clock();
            for (i, w) in [0.55, 0.92, 0.86, 0.9, 0.62, 0.0, 0.4, 0.88, 0.8].iter().enumerate() {
                let q = R::new(p.x + 22.0, p.y + 26.0 + i as f32 * 24.0, (p.w - 44.0) * w, 11.0);
                if *w == 0.0 || q.b() > p.b() - 10.0 {
                    continue;
                }
                let a = 0.55 + 0.45 * (t * 3.4 - i as f32 * 0.45).sin();
                ui.pen.fill(q, if th.bevel { 0.0 } else { 5.5 }, th.track.a(0.35 + 0.45 * a));
            }
        }
        ui.pen.alpha = was;
        // over what is below, so nothing there lights up
        ui.hit(id("ans-page"), p);

        let shown = ui.go(id("ans-in"), (s == State::Shown && done) as u32 as f32, Feel(4.5, 1.0));
        let m = ui.pen.at();
        let k = ui.scale;
        sh.page = Some(Want {
            url,
            at: ((p.x * m.M11 + m.M31).round(), (p.y * m.M22 + m.M32).round()),
            size: ((p.w * k).round() as i32, (p.h * k).round() as i32),
            scale: k,
            rad: if th.bevel { 0.0 } else { rad * k },
            alpha: shown * ui.pen.alpha,
            dark: !th.light,
        });
        acts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bing_theme_keeps_the_rest() {
        assert_eq!(with_theme("", true), "WEBTHEME=1");
        assert_eq!(with_theme("ADLT=STRICT&WEBTHEME=1&PV=10", false), "ADLT=STRICT&PV=10&WEBTHEME=0");
        let x = with_theme("PREFCOL=1", true);
        assert_eq!(with_theme(&x, true), x);
    }
    #[test]
    fn only_a_press_asks() {
        let mut a = Answer::default();
        a.typed("why is the sky blue");
        a.tick();
        assert!(!a.on());
        a.ask("why is the sky blue");
        a.typed("why is the sky blue ");
        assert!(a.on());
        a.typed("why is the sky blu");
        assert!(!a.on());
    }
    #[test]
    fn own_pages() {
        for u in ["https://www.google.com/search?q=a", "https://google.co.uk/x", "https://consent.google.de/m?x", "https://www.bing.com/copilotsearch?q=a", "https://www.google.ca:443/"] {
            assert!(at_home(u), "{u}");
        }
        for u in ["https://accounts.google.com/x", "https://google.evil.example/x", "https://google.evil.de/x", "https://google.xyz/", "https://www.google.com.evil.co/", "https://notgoogle.com", "http://www.google.com/", "https://en.wikipedia.org/wiki/Sky", "file:///c:/x", "ms-settings:about", "https://evil.com/google.com"] {
            assert!(!at_home(u), "{u}");
        }
    }
    #[test]
    fn addresses() {
        assert_eq!(encode("a b&c=ö"), "a%20b%26c%3D%C3%B6");
        assert!(KINDS.iter().skip(1).all(|k| at_home(k.2)));
    }
}

// The networks around, connecting to them, and VPNs
use crate::{bar::*, geom::*, gfx::*, icons::*, live::*, panel::*, pops::*, theme::*, ui::*, widgets::*};
use std::{
    os::windows::process::CommandExt,
    sync::{mpsc::*, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        NetworkManagement::{Rras::*, WiFi::*},
    },
};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Lock {
    #[default]
    Open,
    // needs a password
    Word,
    // signs in with a company account
    Firm,
    // too old to be safe
    Old,
}

#[derive(Clone, Default, PartialEq)]
pub struct Net {
    pub name: String,
    pub signal: u32,
    pub lock: Lock,
    pub auth: &'static str,
    pub cipher: &'static str,
    // name of the saved profile, empty = never been there
    pub saved: String,
    pub on: bool,
    ssid: Vec<u8>,
}
#[derive(Clone, PartialEq)]
pub struct Fail {
    pub name: String,
    pub why: String,
    // a new password may help
    pub word: bool,
    pub at: Instant,
}
#[derive(Clone, Default, PartialEq)]
pub struct State {
    pub ready: bool,
    pub card: bool,
    // Windows hides networks when location is off
    pub hidden: bool,
    pub nets: Vec<Net>,
    pub about: String,
    pub doing: Option<(String, Instant)>,
    pub fail: Option<Fail>,
    pub vpns: Vec<(String, bool)>,
    pub vpn_doing: Option<(String, Instant)>,
    pub vpn_fail: Option<(String, String)>,
}

enum Msg {
    Join(Net, Option<String>),
    Leave,
    Forget(String),
    Vpn(String, bool),
    News(u32, u32),
}

pub static STATE: Mutex<Option<State>> = Mutex::new(None);
static TODO: Mutex<Option<Sender<Msg>>> = Mutex::new(None);
static WATCH: Watch = Watch::new();

fn put(f: impl FnOnce(&mut State)) {
    let mut l = STATE.lock().unwrap();
    let s = l.get_or_insert_with(State::default);
    let old = s.clone();
    f(s);
    let new = *s != old;
    drop(l);
    if new {
        poke();
    }
}
pub fn state() -> State {
    STATE.lock().unwrap().clone().unwrap_or_default()
}

fn tell(m: Msg) {
    let what = match &m {
        Msg::Join(n, w) => format!("wifi join {} {}", n.name, if w.is_some() { "with a password" } else { "" }),
        Msg::Leave => "wifi leave".into(),
        Msg::Forget(p) => format!("wifi forget {p}"),
        Msg::Vpn(n, on) => format!("vpn {n} {on}"),
        Msg::News(..) => String::new(),
    };
    if !what.is_empty() && crate::dry(&what) {
        return;
    }
    if let Some(t) = &*TODO.lock().unwrap() {
        let _ = t.send(m);
    }
}

fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

// the service tells what happens, on a thread of its own
unsafe extern "system" fn news(d: *mut L2_NOTIFICATION_DATA, _: *mut core::ffi::c_void) {
    let d = &*d;
    let why = if matches!(d.NotificationCode, 10 | 11) && d.dwDataSize as usize >= std::mem::size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>() - 4 { (*(d.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA)).wlanReasonCode } else { 0 };
    tell(Msg::News(d.NotificationCode, why));
}

fn work() {
    if crate::testing() {
        return;
    }
    let (tx, rx) = channel();
    *TODO.lock().unwrap() = Some(tx);
    unsafe {
        let (mut h, mut ver) = (HANDLE::default(), 0);
        let ok = WlanOpenHandle(2, None, &mut ver, &mut h) == 0;
        if ok {
            WlanRegisterNotification(h, WLAN_NOTIFICATION_SOURCE_ACM, false, Some(news), None, None, None);
        }
        let mut scan: Option<Instant> = None;
        // the profile that was written for the network we try right now
        let mut made: Option<String> = None;
        loop {
            let doing = state().doing;
            if !WATCH.open() && doing.is_none() {
                break;
            }
            let card = if ok { find_card(h) } else { None };
            if let Some(c) = &card {
                if scan.is_none_or(|s| s.elapsed().as_secs() > 11) && doing.is_none() {
                    scan = Some(Instant::now());
                    WlanScan(h, c, None, None, None);
                }
            }
            let list = card.as_ref().map(|c| nets(h, c));
            let (hidden, list) = match list {
                Some(Err(e)) => (e == ERROR_ACCESS_DENIED.0, vec![]),
                Some(Ok(v)) => (false, v),
                None => (false, vec![]),
            };
            let about = card.as_ref().filter(|_| list.iter().any(|n| n.on)).map(|c| about(h, c)).unwrap_or_default();
            let vpns = vpns();
            let mut late = None;
            put(|s| {
                (s.ready, s.card, s.hidden, s.nets, s.about, s.vpns) = (true, card.is_some(), hidden, list, about, vpns);
                if s.doing.as_ref().is_some_and(|d| d.1.elapsed().as_secs() > 25) {
                    late = s.doing.take();
                }
            });
            if let Some((name, _)) = late {
                give_up(h, card.as_ref(), &mut made, name, "It took too long to answer".into(), false);
            }
            let Ok(m) = rx.recv_timeout(Duration::from_millis(2500)) else { continue };
            for m in std::iter::once(m).chain(rx.try_iter()) {
                let Some(c) = &card else {
                    if let Msg::Vpn(n, on) = m {
                        vpn(n, on);
                    }
                    continue;
                };
                match m {
                    Msg::Join(n, word) => {
                        put(|s| (s.doing, s.fail) = (Some((n.name.clone(), Instant::now())), None));
                        made = (n.saved.is_empty()).then(|| n.name.clone());
                        if let Err(why) = join(h, c, &n, word) {
                            put(|s| s.doing = None);
                            give_up(h, Some(c), &mut made, n.name, why, false);
                        }
                    }
                    Msg::Leave => {
                        WlanDisconnect(h, c, None);
                    }
                    Msg::Forget(p) => {
                        WlanDeleteProfile(h, c, &HSTRING::from(p), None);
                    }
                    Msg::Vpn(n, on) => vpn(n, on),
                    Msg::News(10, 0) => {
                        made = None;
                        put(|s| (s.doing, s.fail) = (None, None));
                    }
                    Msg::News(10 | 11, why) => {
                        let mut was = None;
                        put(|s| was = s.doing.take());
                        if let Some((name, _)) = was {
                            // everything in this range is about the key
                            let word = (WLAN_REASON_CODE_MSMSEC_BASE..=WLAN_REASON_CODE_MSMSEC_MAX).contains(&why);
                            let text = if word { "That password didn't work".into() } else { reason(why) };
                            give_up(h, Some(c), &mut made, name, text, word);
                        }
                    }
                    Msg::News(..) => {}
                }
            }
        }
        if ok {
            WlanCloseHandle(h, None);
        }
    }
    *TODO.lock().unwrap() = None;
}

// a network that never worked should not be remembered
unsafe fn give_up(h: HANDLE, c: Option<&GUID>, made: &mut Option<String>, name: String, why: String, word: bool) {
    if let (Some(p), Some(c)) = (made.take(), c) {
        WlanDeleteProfile(h, c, &HSTRING::from(p), None);
    }
    put(|s| s.fail = Some(Fail { name, why, word, at: Instant::now() }));
}

unsafe fn reason(code: u32) -> String {
    let b = [0u16; 300];
    WlanReasonCodeToString(code, &b, None);
    let s = wide(&b);
    if s.trim().is_empty() { "Couldn't connect".into() } else { s.trim().trim_end_matches('.').into() }
}

// the adapter in use, or the first one
unsafe fn find_card(h: HANDLE) -> Option<GUID> {
    let mut l: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    if WlanEnumInterfaces(h, None, &mut l) != 0 || l.is_null() {
        return None;
    }
    let v = std::slice::from_raw_parts((*l).InterfaceInfo.as_ptr(), (*l).dwNumberOfItems as usize);
    let c = v.iter().find(|i| i.isState == wlan_interface_state_connected).or(v.first()).map(|i| i.InterfaceGuid);
    WlanFreeMemory(l as _);
    c
}

unsafe fn nets(h: HANDLE, c: &GUID) -> std::result::Result<Vec<Net>, u32> {
    let mut l: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
    let e = WlanGetAvailableNetworkList(h, c, 0, None, &mut l);
    if e != 0 || l.is_null() {
        return Err(e);
    }
    let v = std::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize);
    let mut out: Vec<Net> = vec![];
    for n in v {
        let ssid = n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)].to_vec();
        let name = String::from_utf8_lossy(&ssid).trim_matches('\0').to_string();
        if name.is_empty() {
            continue;
        }
        let (lock, auth) = match n.dot11DefaultAuthAlgorithm {
            _ if !n.bSecurityEnabled.as_bool() => (Lock::Open, if n.dot11DefaultAuthAlgorithm == DOT11_AUTH_ALGO_OWE { "OWE" } else { "open" }),
            DOT11_AUTH_ALGO_RSNA_PSK => (Lock::Word, "WPA2PSK"),
            DOT11_AUTH_ALGO_WPA3_SAE => (Lock::Word, "WPA3SAE"),
            DOT11_AUTH_ALGO_WPA_PSK => (Lock::Word, "WPAPSK"),
            DOT11_AUTH_ALGO_OWE => (Lock::Open, "OWE"),
            DOT11_AUTH_ALGO_80211_OPEN | DOT11_AUTH_ALGO_80211_SHARED_KEY => (Lock::Old, ""),
            _ => (Lock::Firm, ""),
        };
        let cipher = match n.dot11DefaultCipherAlgorithm {
            _ if auth == "open" => "none",
            DOT11_CIPHER_ALGO_TKIP => "TKIP",
            DOT11_CIPHER_ALGO_GCMP_256 => "GCMP256",
            _ => "AES",
        };
        let on = n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0;
        let new = Net { name, signal: n.wlanSignalQuality.min(100), lock, auth, cipher, saved: wide(&n.strProfileName), on, ssid };
        // saved networks are listed twice
        match out.iter_mut().find(|o| o.ssid == new.ssid) {
            Some(o) => {
                if o.saved.is_empty() && !new.saved.is_empty() || new.on && !o.on {
                    *o = new;
                }
            }
            None => out.push(new),
        }
    }
    WlanFreeMemory(l as _);
    // steps of ten, or the list would never stand still
    out.sort_by_key(|n| (!n.on, n.saved.is_empty(), 10 - n.signal / 10, n.name.to_lowercase()));
    Ok(out)
}

// band and speed of the connection
unsafe fn about(h: HANDLE, c: &GUID) -> String {
    let (mut n, mut p) = (0, std::ptr::null_mut());
    if WlanQueryInterface(h, c, wlan_intf_opcode_current_connection, None, &mut n, &mut p, None) != 0 || p.is_null() {
        return String::new();
    }
    let a = (*(p as *const WLAN_CONNECTION_ATTRIBUTES)).wlanAssociationAttributes;
    WlanFreeMemory(p);
    let mut out = String::new();
    let mut l: *mut WLAN_BSS_LIST = std::ptr::null_mut();
    if WlanGetNetworkBssList(h, c, Some(&a.dot11Ssid), dot11_BSS_type_infrastructure, true, None, &mut l) == 0 && !l.is_null() {
        let v = std::slice::from_raw_parts((*l).wlanBssEntries.as_ptr(), (*l).dwNumberOfItems as usize);
        if let Some(b) = v.iter().find(|b| b.dot11Bssid == a.dot11Bssid) {
            out = format!("{} · ", band(b.ulChCenterFrequency));
        }
        WlanFreeMemory(l as _);
    }
    out + &format!("{:.0} Mbps", a.ulRxRate as f32 / 1000.0)
}
fn band(khz: u32) -> &'static str {
    match khz {
        0..=3_000_000 => "2.4 GHz",
        3_000_001..=5_924_999 => "5 GHz",
        _ => "6 GHz",
    }
}

unsafe fn join(h: HANDLE, c: &GUID, n: &Net, word: Option<String>) -> std::result::Result<(), String> {
    let mut name = n.saved.clone();
    if word.is_some() || name.is_empty() {
        name = n.name.clone();
        let xml = HSTRING::from(profile(n, word.as_deref()));
        let mut why = 0;
        let set = |flags, why: &mut u32| WlanSetProfile(h, c, flags, &xml, None, true, None, why);
        let mut e = set(0, &mut why);
        if e == ERROR_ACCESS_DENIED.0 {
            e = set(WLAN_PROFILE_USER, &mut why);
        }
        if e != 0 {
            return Err(if why != 0 { reason(why) } else { "Windows didn't accept this network".into() });
        }
    }
    let name = HSTRING::from(name);
    let p = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(name.as_ptr()), dot11BssType: dot11_BSS_type_any, ..std::mem::zeroed() };
    match WlanConnect(h, c, &p, None) {
        0 => Ok(()),
        _ => Err("Windows couldn't start the connection".into()),
    }
}

// how Windows wants to hear about a new network
fn profile(n: &Net, word: Option<&str>) -> String {
    let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;");
    let hex: String = n.ssid.iter().map(|b| format!("{b:02X}")).collect();
    let name = x(&n.name);
    let key = word.map(|w| {
        let kind = if w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit()) { "networkKey" } else { "passPhrase" };
        format!("<sharedKey><keyType>{kind}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", x(w))
    });
    // open networks are not joined on their own, anyone could use the same name
    let mode = if word.is_some() { "auto" } else { "manual" };
    format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{name}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>{mode}</connectionMode><MSM><security><authEncryption><authentication>{}</authentication><encryption>{}</encryption><useOneX>false</useOneX></authEncryption>{}</security></MSM></WLANProfile>",
        n.auth,
        n.cipher,
        key.unwrap_or_default()
    )
}

fn vpns() -> Vec<(String, bool)> {
    unsafe {
        let one = std::mem::size_of::<RASENTRYNAMEW>();
        let mut v = vec![RASENTRYNAMEW { dwSize: one as u32, ..std::mem::zeroed() }; 32];
        let (mut size, mut n) = ((one * v.len()) as u32, 0);
        if RasEnumEntriesW(None, None, Some(v.as_mut_ptr()), &mut size, &mut n) != 0 {
            return vec![];
        }
        let one = std::mem::size_of::<RASCONNW>();
        let mut on = vec![RASCONNW { dwSize: one as u32, ..std::mem::zeroed() }; 16];
        let (mut size, mut m) = ((one * on.len()) as u32, 0);
        if RasEnumConnectionsW(Some(on.as_mut_ptr()), &mut size, &mut m) != 0 {
            m = 0;
        }
        let on: Vec<String> = on[..m as usize].iter().map(|c| wide(&{ c.szEntryName })).collect();
        v[..n as usize].iter().map(|e| wide(&{ e.szEntryName })).map(|e| (on.contains(&e), e)).map(|(o, e)| (e, o)).collect()
    }
}

fn vpn(name: String, on: bool) {
    put(|s| (s.vpn_doing, s.vpn_fail) = (Some((name.clone(), Instant::now())), None));
    std::thread::spawn(move || {
        let mut c = std::process::Command::new("rasdial");
        c.arg(&name).creation_flags(0x08000000);
        if !on {
            c.arg("/disconnect");
        }
        let code = c.output().ok().and_then(|o| o.status.code()).unwrap_or(-1);
        let list = vpns();
        put(|s| {
            s.vpns = list;
            s.vpn_doing = None;
            if code != 0 {
                let why = match code {
                    691 | 703 | 629 | 734 => "It needs your sign-in, open the settings",
                    800 | 809 | 868 | 678 => "The server doesn't answer",
                    _ => "Couldn't connect",
                };
                s.vpn_fail = Some((name, why.into()));
            }
        });
    });
}

// waves for the strength, the missing ones stay faint
pub fn waves(ui: &mut Ui, x: f32, y: f32, size: f32, signal: u32, c: C) {
    let n = match signal {
        0..=34 => 1,
        35..=64 => 2,
        _ => 3,
    };
    for (i, d) in [WIFI1, WIFI2, WIFI3].into_iter().enumerate() {
        ui.pen.icon(d, x, y, size, c.a(if i < n { 1.0 } else { 0.26 }));
    }
}

#[derive(Default)]
pub struct Wifi {
    list: Scroll,
    // the network that is unfolded
    open: String,
    word: Field,
    sheet: Option<Sheet>,
    tall: f32,
}

const LINE: f32 = 44.0;

impl Wifi {
    pub fn new() -> Wifi {
        put(|s| {
            if s.fail.as_ref().is_some_and(|f| f.at.elapsed().as_secs() > 60) {
                s.fail = None;
            }
        });
        Wifi { word: Field::secret(), ..Default::default() }
    }

    fn unfold(&mut self, n: &str) {
        self.open = if self.open == n { String::new() } else { n.into() };
        self.word = Field::secret();
    }

    // how much room the unfolded part takes
    fn extra(&self, n: &Net, s: &State) -> f32 {
        if self.open != n.name || n.on {
            return 0.0;
        }
        let bad = s.fail.as_ref().is_some_and(|f| f.name == n.name) as u32 as f32 * 20.0;
        bad + if self.asks(n, s) { 46.0 } else { 44.0 }
    }
    fn asks(&self, n: &Net, s: &State) -> bool {
        n.lock == Lock::Word && (n.saved.is_empty() || s.fail.as_ref().is_some_and(|f| f.word && f.name == n.name))
    }

    fn row(&mut self, ui: &mut Ui, th: &Theme, s: &State, n: &Net, v: R, y: f32, acts: &mut Vec<Act>) -> f32 {
        let k = id(&format!("net{}", n.name));
        let busy = s.doing.as_ref().filter(|d| d.0 == n.name);
        let bad = s.fail.as_ref().filter(|f| f.name == n.name);
        let more = ui.go(sub(k, 5), self.extra(n, s), SLIDE).max(0.0);
        let q = R::new(v.x, y, v.w, LINE - 2.0 + more);
        let head = R::new(v.x, y, v.w, LINE - 2.0);
        ui.pen.fill(q, soft(th, 0.9), th.track.a(0.4 * (more / 40.0).clamp(0.0, 1.0)));
        ui.hit(k, head);
        let h = ui.hover(k);
        ui.pen.fill(head, soft(th, 0.9), th.hover.a(h * 1.3));
        waves(ui, q.x + 23.0, head.cy(), 19.0, n.signal, th.text);
        let mut x = head.r() - 16.0;
        if let Some(b) = busy {
            waiting(ui, x - 14.0, head.cy(), th.text, b.1);
            x -= 34.0;
        } else {
            if n.lock != Lock::Open {
                ui.pen.icon_w(LOCK, x - 5.0, head.cy(), 12.5, 2.2, th.faint.mix(th.dim, h));
                x -= 22.0;
            }
            if !n.saved.is_empty() {
                x -= ui.pen.text("Saved", x, head.cy(), 11.0, 500, th.dim, Al::R) + 8.0;
            }
        }
        ui.pen.text_max(&n.name, q.x + 46.0, head.cy(), 13.0, 500, th.text, Al::L, x - q.x - 50.0);
        if ui.clicked(k) && busy.is_none() {
            if !n.saved.is_empty() && bad.is_none_or(|f| !f.word) {
                self.open.clear();
                tell(Msg::Join(n.clone(), None));
            } else {
                self.unfold(&n.name);
            }
        }
        if ui.rclick == k {
            ui.rclick = 0;
            let mut m = vec![e(DOC, "Copy name", MenuAct::Copy(n.name.clone()))];
            if !n.saved.is_empty() {
                m.push(e(TRASH, "Forget this network", MenuAct::Forget(n.saved.clone())));
            }
            self.sheet = Some(Sheet::new(ui.mouse_at(), m));
        }
        if more > 4.0 && self.open == n.name {
            ui.pen.clip(q);
            let mut y = head.b() + 2.0;
            let a = (more / 40.0).clamp(0.0, 1.0);
            if let Some(f) = bad {
                ui.pen.text_max(&f.why, q.x + 14.0, y + 6.0, 11.5, 500, red(th).a(a), Al::L, q.w - 28.0);
                y += 20.0;
            }
            let b = R::new(q.r() - 96.0, y, 86.0, 34.0);
            if self.asks(n, s) {
                let f = R::new(q.x + 10.0, y, b.x - q.x - 18.0, 34.0);
                let kf = sub(k, 11);
                ui.hit(kf, f);
                ui.pen.fill(f, soft(th, 0.75), th.track.a(0.55));
                if th.bevel {
                    bevel(&ui.pen, f, true);
                }
                self.word.draw(ui, th, kf, R::new(f.x + 12.0, f.y + 3.0, f.w - 46.0, f.h - 6.0), 13.0, "Password", true);
                let eye = if self.word.secret { EYE } else { EYE_OFF };
                if knob(ui, th, sub(k, 12), eye, f.r() - 18.0, f.cy(), 26.0, 15.0, th.dim) {
                    self.word.secret = !self.word.secret;
                }
                let long = self.word.s.chars().count() >= 8;
                let enter = ui.keys.iter().position(|k| k & 255 == 13).map(|i| ui.keys.remove(i)).is_some();
                let lit = ui.go(sub(k, 13), long as u32 as f32, SNAP);
                if (pill(ui, th, sub(k, 14), b, "Connect", lit) || enter) && long {
                    tell(Msg::Join(n.clone(), Some(self.word.s.clone())));
                    self.unfold("");
                }
            } else {
                let (text, name) = match n.lock {
                    Lock::Firm => ("Needs a company or school account", "Settings"),
                    Lock::Old => ("Old and unsafe protection (WEP)", "Settings"),
                    Lock::Word => ("Try again", "Connect"),
                    Lock::Open => ("Open network, others can listen in", "Connect"),
                };
                ui.pen.text_max(text, q.x + 14.0, b.cy(), 11.5, 500, th.dim, Al::L, b.x - q.x - 22.0);
                if pill(ui, th, sub(k, 14), b, name, 1.0) {
                    if name == "Settings" {
                        acts.push(Act::Open("ms-settings:network-wifi"));
                    } else {
                        tell(Msg::Join(n.clone(), None));
                        self.unfold("");
                    }
                }
            }
            ui.pen.unclip();
        }
        LINE + more
    }
}

impl Panel for Wifi {
    fn kind(&self) -> PopKind {
        PopKind::Wifi
    }
    fn typing(&self) -> bool {
        true
    }
    fn size(&mut self, _: &Ui, sh: &Shared, tall: f32) -> (f32, f32) {
        let s = state();
        let on = sh.live.wifi != Some(false);
        let mut h = 0.0;
        if sh.live.link == Link::Lan {
            h += 60.0;
        }
        if !on || !s.card || s.hidden || s.nets.is_empty() {
            h += if s.hidden && on { 118.0 } else { 84.0 };
        } else {
            for n in &s.nets {
                h += if n.on { 64.0 } else { LINE + self.extra(n, &s) };
            }
            h += if s.nets.iter().any(|n| !n.on) { 28.0 } else { 0.0 };
        }
        if !s.vpns.is_empty() {
            h += 32.0 + s.vpns.len() as f32 * LINE + if s.vpn_fail.is_some() { 20.0 } else { 0.0 };
        }
        self.tall = h;
        (352.0, (54.0 + h + 54.0).min(tall).min(610.0))
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        WATCH.keep(work);
        let mut acts = vec![];
        let s = state();
        let l = &sh.live;
        let (wifi, link_, wire) = (l.wifi, l.link, l.link_name.clone());
        let on = wifi != Some(false);
        if self.sheet.is_none() {
            self.word.feed(ui, 64);
            if let Some(i) = ui.keys.iter().position(|k| k & 255 == 27).filter(|_| !self.open.is_empty()) {
                ui.keys.remove(i);
                self.unfold("");
            }
        }
        title(ui, th, r, "Wi-Fi");
        if let Some(v) = wifi {
            if flip(ui, th, id("wifi-on"), r.r() - 20.0, r.y + 28.0, v, true) {
                acts.push(Act::Do(Cmd::Wifi(!v)));
            }
        }
        let v = R::new(r.x + 8.0, r.y + 52.0, r.w - 16.0, r.h - 52.0 - 50.0);
        let mut y = self.list.begin(ui, v, self.tall);
        let y0 = y;
        // a cable beats everything
        if link_ == Link::Lan {
            let q = R::new(v.x, y, v.w, 56.0);
            ui.pen.fill(q, soft(th, 0.95), th.track.a(0.45));
            ui.pen.icon(LAN, q.x + 24.0, q.cy(), 20.0, th.text);
            ui.pen.text_max(&wire, q.x + 48.0, q.cy() - 8.5, 13.5, 600, th.text, Al::L, q.w - 64.0);
            ui.pen.text("Connected by cable", q.x + 48.0, q.cy() + 10.0, 11.5, 500, th.dim, Al::L);
            y += 60.0;
        }
        let note = if wifi == Some(false) {
            Some((WIFI_OFF, "Wi-Fi is off"))
        } else if s.ready && !s.card {
            Some((WIFI_OFF, "This PC has no Wi-Fi adapter"))
        } else if s.hidden {
            Some((WIFI, "Windows hides networks while location is off"))
        } else if s.nets.is_empty() {
            Some((WIFI, "Looking for networks"))
        } else {
            None
        };
        if let Some((d, t)) = note {
            ui.pen.icon(d, v.cx(), y + 26.0, 26.0, th.faint);
            let w = ui.pen.text_max(t, v.cx(), y + 56.0, 12.5, 500, th.dim, Al::M, v.w - 30.0);
            if t.starts_with("Looking") {
                static BORN: Mutex<Option<Instant>> = Mutex::new(None);
                let at = *BORN.lock().unwrap().get_or_insert_with(Instant::now);
                waiting(ui, v.cx() + w / 2.0 + 16.0, y + 57.0, th.dim, at);
            }
            y += 84.0;
            if s.hidden && on {
                if pill(ui, th, id("wifi-loc"), R::mid(v.cx(), y + 8.0, 190.0, 32.0), "Open location settings", 1.0) {
                    acts.push(Act::Open("ms-settings:privacy-location"));
                }
                y += 34.0;
            }
        } else {
            if let Some(n) = s.nets.iter().find(|n| n.on) {
                let q = R::new(v.x, y, v.w, 58.0);
                ui.pen.fill(q, soft(th, 0.95), th.track.a(0.45));
                ui.hit(id("wifi-now"), q);
                waves(ui, q.x + 25.0, q.cy(), 21.0, n.signal, th.text);
                let b = R::new(q.r() - 104.0, q.cy() - 16.0, 92.0, 32.0);
                ui.pen.text_max(&n.name, q.x + 50.0, q.cy() - 8.5, 13.5, 600, th.text, Al::L, b.x - q.x - 58.0);
                let t = if s.about.is_empty() { "Connected".to_string() } else { s.about.clone() };
                ui.pen.text_max(&t, q.x + 50.0, q.cy() + 10.0, 11.5, 500, th.dim, Al::L, b.x - q.x - 58.0);
                if pill(ui, th, id("wifi-bye"), b, "Disconnect", 0.0) {
                    tell(Msg::Leave);
                }
                if ui.rclick == id("wifi-now") {
                    ui.rclick = 0;
                    let m = vec![e(DOC, "Copy name", MenuAct::Copy(n.name.clone())), e(INFO, "Properties", MenuAct::Run("ms-settings:network-wifi".into())), e(TRASH, "Forget this network", MenuAct::Forget(n.saved.clone()))];
                    self.sheet = Some(Sheet::new(ui.mouse_at(), m));
                }
                y += 64.0;
            }
            if s.nets.iter().any(|n| !n.on) {
                part(ui, th, v.x + 12.0, y + 13.0, "Networks");
                y += 28.0;
            }
            for n in s.nets.iter().filter(|n| !n.on) {
                y += self.row(ui, th, &s, n, v, y, &mut acts);
            }
        }
        if !s.vpns.is_empty() {
            part(ui, th, v.x + 12.0, y + 17.0, "VPN");
            y += 32.0;
            for (n, up) in &s.vpns {
                let k = id(&format!("vpn{n}"));
                let q = R::new(v.x, y, v.w, LINE - 2.0);
                ui.pen.icon(KEY, q.x + 23.0, q.cy(), 17.0, th.text);
                ui.pen.text_max(n, q.x + 46.0, q.cy(), 13.0, 500, th.text, Al::L, q.w - 120.0);
                if let Some(d) = s.vpn_doing.as_ref().filter(|d| d.0 == *n) {
                    waiting(ui, q.r() - 30.0, q.cy(), th.text, d.1);
                } else if flip(ui, th, k, q.r() - 12.0, q.cy(), *up, true) {
                    tell(Msg::Vpn(n.clone(), !up));
                }
                y += LINE;
                if let Some(f) = s.vpn_fail.as_ref().filter(|f| f.0 == *n) {
                    ui.pen.text_max(&f.1, q.x + 46.0, y + 4.0, 11.5, 500, red(th), Al::L, q.w - 60.0);
                    y += 20.0;
                }
            }
        }
        let all = y - y0;
        self.list.end(ui, th, id("wifi-l"), v, all.max(self.tall));
        ui.pen.fill(R::new(r.x + 18.0, r.b() - 47.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
        if link(ui, th, id("wifi-set"), R::new(r.x + 8.0, r.b() - 43.0, r.w - 16.0, 36.0), GEAR, "Network settings") {
            acts.push(Act::Open("ms-settings:network"));
        }
        if let Some(mut m) = self.sheet.take() {
            let (keep, act) = m.draw(ui, th, r);
            match act {
                Some(MenuAct::Forget(p)) => tell(Msg::Forget(p)),
                a => acts.extend(a.map(Act::Menu)),
            }
            if keep {
                self.sheet = Some(m);
            }
        }
        acts
    }
}

#[cfg(debug_assertions)]
pub fn demo() -> State {
    let n = |name: &str, signal, lock, saved: bool, on| Net { name: name.into(), signal, lock, auth: "WPA2PSK", cipher: "AES", saved: if saved { name.into() } else { String::new() }, on, ssid: name.as_bytes().to_vec() };
    State {
        ready: true,
        card: true,
        nets: vec![n("Home", 92, Lock::Word, true, true), n("Studio 5G", 71, Lock::Word, true, false), n("Neighbour upstairs", 64, Lock::Word, false, false), n("Campus", 48, Lock::Firm, false, false), n("Coffee House", 40, Lock::Open, false, false), n("Printer-Direct 2F", 22, Lock::Word, false, false)],
        about: "5 GHz · 866 Mbps".into(),
        vpns: vec![("Work".into(), false)],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles() {
        let mut n = Net { name: "Tom & \"Jerry\"".into(), auth: "WPA2PSK", cipher: "AES", ssid: b"Tom & \"Jerry\"".to_vec(), lock: Lock::Word, ..Default::default() };
        let x = profile(&n, Some("p<a>ss & 'word'"));
        assert!(x.contains("<hex>546F6D20262022"));
        assert!(x.contains("<name>Tom &amp; &quot;Jerry&quot;</name>"));
        assert!(x.contains("<keyMaterial>p&lt;a&gt;ss &amp; &apos;word&apos;</keyMaterial>") && x.contains("passPhrase") && x.contains("<connectionMode>auto<"));
        assert!(profile(&n, Some(&"ab12".repeat(16))).contains("networkKey"));
        (n.auth, n.cipher, n.lock) = ("open", "none", Lock::Open);
        let x = profile(&n, None);
        assert!(!x.contains("sharedKey") && x.contains("<connectionMode>manual<") && x.contains("<encryption>none<"));
    }
    #[test]
    fn bands() {
        assert_eq!((band(2_437_000), band(5_180_000), band(5_955_000)), ("2.4 GHz", "5 GHz", "6 GHz"));
    }
}

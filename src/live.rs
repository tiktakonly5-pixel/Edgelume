use crate::{config::Config, wallpaper::*};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicIsize, Ordering},
        mpsc::*,
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Devices::Radios::*,
    Media::Control::*,
    Networking::Connectivity::NetworkInformation,
    Storage::Streams::DataReader,
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::DEVPROPTYPE},
        Foundation::*,
        Graphics::Imaging::*,
        Media::Audio::{Endpoints::*, *},
        NetworkManagement::{IpHelper::*, Ndis::*},
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{Com::*, Performance::*, Power::*, SystemInformation::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub const WM_LIVE: u32 = WM_APP + 1;

#[derive(Clone, Default)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub pos: f32,
    pub len: f32,
    pub at: Option<Instant>,
    pub art: Option<Arc<Rgba>>,
}

impl Media {
    // seconds into the song at this moment
    pub fn at_now(&self) -> f32 {
        let p = self.pos + if self.playing { self.at.map(|a| a.elapsed().as_secs_f32()).unwrap_or(0.0) } else { 0.0 };
        if self.len > 0.0 { p.clamp(0.0, self.len) } else { p }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Hour {
    pub label: String,
    pub temp: f32,
    pub code: u32,
    pub day: bool,
}
#[derive(Clone, Default, PartialEq)]
pub struct Day {
    pub label: String,
    pub hi: f32,
    pub lo: f32,
    pub code: u32,
}
#[derive(Clone, Default, PartialEq)]
pub struct Weather {
    pub city: String,
    pub temp: f32,
    pub code: u32,
    pub day: bool,
    pub wind: f32,
    pub hum: f32,
    pub rain: f32,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Device {
    pub name: String,
    pub kind: u8, // 0 laptop 1 headphones 2 mouse 3 keyboard 4 gamepad 5 phone 6 other
    pub pct: u8,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Link {
    #[default]
    None,
    Wifi,
    Lan,
}

#[derive(Clone, Default)]
pub struct Live {
    pub media: Option<Media>,
    pub cpu: f32,
    pub gpu: f32,
    pub ram: f32,
    pub ram_used: f32,
    pub ram_all: f32,
    pub disk_free: f32,
    pub disk_all: f32,
    pub cpu_hist: Vec<f32>,
    pub down: f32,
    pub up: f32,
    pub down_hist: Vec<f32>,
    pub link: Link,
    pub link_name: String,
    pub wifi: Option<bool>,
    pub bt: Option<bool>,
    pub vol: f32,
    pub muted: bool,
    pub speaker: String,
    pub weather: Option<Weather>,
    pub weather_err: bool,
    pub ai: BTreeMap<String, crate::ai::Report>,
    pub steam: crate::steam::Steam,
    // key of the tile -> its number
    pub counts: BTreeMap<String, crate::counts::Count>,
    pub devices: Vec<Device>,
    pub charging: bool,
    pub trash: u64,
    pub trash_n: u64,
    // apps that use the microphone or camera now
    pub mic: Vec<String>,
    pub cam: Vec<String>,
    // none = there is no microphone
    pub mic_off: Option<bool>,
    pub awake: bool,
    // still open, the next one first
    pub notes: Vec<String>,
    // number of the first one, how many are done, and how many there are
    pub todo: (u64, usize, usize),
    // what the calendar has next, with the days until then
    pub days: Vec<(String, i64)>,
    // habits done today, and all of them
    pub habits: (usize, usize),
    pub screen: crate::screen::Screen,
    pub shelf: usize,
    // notifications in the list
    pub bell: usize,
    pub demo: bool,
}

#[derive(Debug)]
pub enum Cmd {
    Vol(f32),
    Mute,
    Mic,
    Toggle,
    Next,
    Prev,
    Seek(f32),
    Wifi(bool),
    Bt(bool),
    EmptyTrash,
}

pub static LIVE: Mutex<Option<Live>> = Mutex::new(None);
static HOST: AtomicIsize = AtomicIsize::new(0);
static MEDIA: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();
static SOUND: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();
static RADIO: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();
static WANT: Mutex<Option<Config>> = Mutex::new(None);

pub fn snapshot() -> Live {
    LIVE.lock().unwrap().clone().unwrap_or_default()
}

pub fn put(f: impl FnOnce(&mut Live)) {
    f(LIVE.lock().unwrap().get_or_insert_with(Live::default));
    poke();
}

pub fn poke() {
    poke_with(WM_LIVE);
}
pub fn poke_with(m: u32) {
    poke_key(m, 0)
}
pub fn poke_key(m: u32, w: usize) {
    let h = HOST.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), m, WPARAM(w), LPARAM(0));
        }
    }
}

pub fn send(c: Cmd) {
    if crate::dry(&format!("{c:?}")) {
        return;
    }
    let ch = match c {
        Cmd::Vol(_) | Cmd::Mute | Cmd::Mic => &SOUND,
        Cmd::Wifi(_) | Cmd::Bt(_) | Cmd::EmptyTrash => &RADIO,
        _ => &MEDIA,
    };
    if let Some(c2) = ch.get() {
        let _ = c2.lock().unwrap().send(c);
    }
}

pub fn want(c: &Config) {
    *WANT.lock().unwrap() = Some(c.clone());
}
pub fn wanted(w: &str) -> bool {
    WANT.lock().unwrap().as_ref().is_some_and(|c| c.has(w))
}
pub fn badges() -> bool {
    WANT.lock().unwrap().as_ref().is_some_and(|c| c.badges)
}
pub fn cfg() -> Config {
    WANT.lock().unwrap().clone().unwrap_or_default()
}

fn worker(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        f()
    });
}

// the window that hears about news
pub fn host(h: HWND) {
    HOST.store(h.0 as isize, Ordering::Relaxed);
}

pub fn window() -> HWND {
    HWND(HOST.load(Ordering::Relaxed) as _)
}

pub fn start(h: HWND, c: &Config) {
    host(h);
    want(c);
    let ch = |cell: &'static OnceLock<Mutex<Sender<Cmd>>>| {
        let (tx, rx) = channel();
        let _ = cell.set(Mutex::new(tx));
        rx
    };
    let (m, s, r) = (ch(&MEDIA), ch(&SOUND), ch(&RADIO));
    worker("media", move || media(m));
    worker("sound", move || sound(s));
    worker("radio", move || radio(r));
    worker("stats", stats);
    worker("weather", weather);
    worker("ai", crate::ai::work);
    worker("steam", crate::steam::work);
    worker("counts", crate::counts::work);
    worker("screen", crate::screen::work);
    worker("beat", crate::beat::work);
    worker("update", crate::update::work);
}

fn media(rx: Receiver<Cmd>) {
    let mut art_key = String::new();
    let mut art: Option<Arc<Rgba>> = None;
    let mut last = String::new();
    let mgr = loop {
        match GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|a| a.join()) {
            Ok(m) => break m,
            Err(_) => std::thread::sleep(Duration::from_secs(5)),
        }
    };
    loop {
        let cmd = rx.recv_timeout(Duration::from_millis(700)).ok();
        let s = mgr.GetCurrentSession().ok();
        if let (Some(c), Some(s)) = (&cmd, &s) {
            let _ = match c {
                Cmd::Toggle => s.TryTogglePlayPauseAsync().and_then(|a| a.join()),
                Cmd::Next => s.TrySkipNextAsync().and_then(|a| a.join()),
                Cmd::Prev => s.TrySkipPreviousAsync().and_then(|a| a.join()),
                Cmd::Seek(t) => s.TryChangePlaybackPositionAsync((*t as f64 * 1.0e7) as i64).and_then(|a| a.join()),
                _ => Ok(false),
            };
            std::thread::sleep(Duration::from_millis(120));
        }
        let m = s.and_then(|s| {
            let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
            let title = p.Title().ok()?.to_string();
            if title.is_empty() {
                return None;
            }
            let artist = p.Artist().map(|a| a.to_string()).unwrap_or_default();
            let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|x| x == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing).unwrap_or(false);
            let (mut pos, mut len) = (0.0, 0.0);
            if let Ok(t) = s.GetTimelineProperties() {
                let sec = |x: Result<windows::Foundation::TimeSpan>| x.map(|v| v.Duration as f32 / 1.0e7).unwrap_or(0.0);
                (pos, len) = (sec(t.Position()), sec(t.EndTime()));
                if playing {
                    if let Ok(u) = t.LastUpdatedTime() {
                        let now = unsafe { GetSystemTimeAsFileTime() };
                        let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
                        let ago = (now - u.UniversalTime) as f32 / 1.0e7;
                        if (0.0..36000.0).contains(&ago) {
                            pos = (pos + ago).min(len.max(pos));
                        }
                    }
                }
            }
            let key = format!("{title}|{artist}");
            if key != art_key || art.is_none() {
                art = p.Thumbnail().ok().and_then(thumb);
                art_key = key;
            }
            Some(Media { title, artist, playing, pos, len, at: Some(Instant::now()), art: art.clone() })
        });
        let sig = m.as_ref().map(|m| format!("{}|{}|{}|{}", m.title, m.artist, m.playing, m.art.is_some())).unwrap_or_default();
        if sig != last {
            last = sig;
            put(|l| l.media = m);
        } else if let Some(m) = m {
            // keep the clock right without waking the bar
            LIVE.lock().unwrap().get_or_insert_with(Live::default).media = Some(m);
        }
    }
}

fn thumb(r: windows::Storage::Streams::IRandomAccessStreamReference) -> Option<Arc<Rgba>> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()? as u32;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let d = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    d.LoadAsync(n).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    d.ReadBytes(&mut b).ok()?;
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()? };
    decode_bytes(&wic, &b, 300).ok().map(Arc::new)
}

fn mic() -> Result<IAudioEndpointVolume> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)
    }
}

fn endpoint() -> Result<(IAudioEndpointVolume, String)> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = e.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let name = d
            .OpenPropertyStore(STGM_READ)
            .and_then(|p| p.GetValue(&windows::Win32::Foundation::PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 }))
            .map(|v| v.to_string())
            .unwrap_or_default();
        Ok((d.Activate(CLSCTX_ALL, None)?, name))
    }
}

fn sound(rx: Receiver<Cmd>) {
    let mut ep = endpoint().ok();
    let mut n = 0u32;
    let mut last = (-1.0, false, String::new());
    let mut mic_off = None;
    loop {
        let mut cmd = rx.recv_timeout(Duration::from_millis(220)).ok();
        while let Ok(c) = rx.try_recv() {
            cmd = Some(c);
        }
        n += 1;
        if n % 10 == 1 || matches!(cmd, Some(Cmd::Mic)) {
            let off = mic().ok().and_then(|m| unsafe {
                if matches!(cmd, Some(Cmd::Mic)) {
                    let _ = m.SetMute(!m.GetMute().ok()?.as_bool(), std::ptr::null());
                }
                m.GetMute().ok().map(|b| b.as_bool())
            });
            if off != mic_off {
                mic_off = off;
                put(|l| l.mic_off = off);
            }
        }
        if n % 10 == 0 || ep.is_none() {
            ep = endpoint().ok();
        }
        let Some((v, name)) = &ep else { continue };
        unsafe {
            let done = match cmd {
                Some(Cmd::Vol(x)) => {
                    let _ = v.SetMute(false, std::ptr::null());
                    v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null())
                }
                Some(Cmd::Mute) => v.GetMute().and_then(|m| v.SetMute(!m.as_bool(), std::ptr::null())),
                _ => Ok(()),
            };
            if done.is_err() {
                ep = None;
                continue;
            }
            let now = (v.GetMasterVolumeLevelScalar().unwrap_or(0.0), v.GetMute().map(|m| m.as_bool()).unwrap_or(false), name.clone());
            if now != last {
                last = now.clone();
                put(|l| (l.vol, l.muted, l.speaker) = now);
            }
        }
    }
}

fn radio(rx: Receiver<Cmd>) {
    let _ = Radio::RequestAccessAsync().and_then(|a| a.join());
    let mut first = true;
    loop {
        let cmd = if first { None } else { rx.recv_timeout(Duration::from_secs(4)).ok() };
        first = false;
        if let Some(Cmd::EmptyTrash) = cmd {
            unsafe {
                let _ = SHEmptyRecycleBinW(None, None, 7);
            }
        }
        let (mut wifi, mut bt) = (None, None);
        if let Ok(v) = Radio::GetRadiosAsync().and_then(|a| a.join()) {
            for r in v {
                let on = r.State().map(|s| s == RadioState::On).unwrap_or(false);
                let set = |want: bool| {
                    let _ = r.SetStateAsync(if want { RadioState::On } else { RadioState::Off }).and_then(|a| a.join());
                    want
                };
                match r.Kind() {
                    Ok(RadioKind::WiFi) => wifi = Some(if let Some(Cmd::Wifi(w)) = cmd { set(w) } else { on }),
                    Ok(RadioKind::Bluetooth) => bt = Some(if let Some(Cmd::Bt(w)) = cmd { set(w) } else { on }),
                    _ => {}
                }
            }
        }
        let (mut link, mut name) = (Link::None, String::new());
        if let Ok(p) = NetworkInformation::GetInternetConnectionProfile() {
            link = if p.IsWlanConnectionProfile().unwrap_or(false) { Link::Wifi } else { Link::Lan };
            name = p.ProfileName().map(|n| n.to_string()).unwrap_or_default();
        }
        let mut q = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        if wanted("trash") {
            unsafe {
                let _ = SHQueryRecycleBinW(None, &mut q);
            }
        }
        let new = (link, name, wifi, bt, q.i64Size as u64, q.i64NumItems as u64);
        let l = snapshot();
        if new != (l.link, l.link_name, l.wifi, l.bt, l.trash, l.trash_n) {
            put(|l| (l.link, l.link_name, l.wifi, l.bt, l.trash, l.trash_n) = new);
        }
    }
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

fn stats() {
    unsafe {
        let mut cpu0 = (0u64, 0u64);
        let mut net0: Option<(u64, u64, Instant)> = None;
        let (mut q, mut c) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
        let gpu_ok = PdhOpenQueryW(None, 0, &mut q) == 0 && PdhAddEnglishCounterW(q, w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"), 0, &mut c) == 0;
        let mut n = 0u32;
        let (mut hist, mut nets): (Vec<f32>, Vec<f32>) = (vec![], vec![]);
        let mut peak = 1.0e5f32;
        loop {
            let (mut i, mut k, mut u) = Default::default();
            let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
            let (idle, all) = (ft(i), ft(k) + ft(u));
            let d = (all - cpu0.1).max(1) as f32;
            let cpu = 1.0 - (idle - cpu0.0) as f32 / d;
            cpu0 = (idle, all);

            let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            let _ = GlobalMemoryStatusEx(&mut m);
            let gb = |b: u64| b as f32 / 1073741824.0;

            let mut gpu = 0.0;
            if gpu_ok && (wanted("rings") || wanted("system")) && PdhCollectQueryData(q) == 0 {
                let (mut size, mut count) = (0, 0);
                PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, None);
                if size > 0 {
                    let mut buf = vec![0u64; size as usize / 8 + 1];
                    let p = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                    if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(p)) == 0 {
                        for e in std::slice::from_raw_parts(p, count as usize) {
                            gpu += e.FmtValue.Anonymous.doubleValue as f32 / 100.0;
                        }
                    }
                }
            }

            let (mut rx, mut tx) = (0u64, 0u64);
            let mut t = std::ptr::null_mut();
            if GetIfTable2(&mut t) == NO_ERROR && !t.is_null() {
                for r in std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize) {
                    let hw = r.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
                    if hw && r.OperStatus == IfOperStatusUp {
                        rx += r.InOctets;
                        tx += r.OutOctets;
                    }
                }
                FreeMibTable(t as _);
            }
            let (mut down, mut up) = (0.0, 0.0);
            if let Some((r0, t0, at)) = net0 {
                let s = at.elapsed().as_secs_f32().max(0.1);
                (down, up) = (rx.saturating_sub(r0) as f32 / s, tx.saturating_sub(t0) as f32 / s);
            }
            net0 = Some((rx, tx, Instant::now()));

            if n > 0 {
                hist.push(cpu);
                nets.push(down);
            }
            hist.drain(..hist.len().saturating_sub(40));
            nets.drain(..nets.len().saturating_sub(40));
            peak = nets.iter().cloned().fold((peak * 0.96).max(1.0e5), f32::max);

            let disk = (n % 20 == 0).then(|| {
                let (mut f, mut a) = (0u64, 0u64);
                let _ = GetDiskFreeSpaceExW(w!("C:\\"), Some(&mut f), Some(&mut a), None);
                (gb(f), gb(a))
            });
            // who listens or watches, like the dot on a phone
            let ears = (n % 2 == 0).then(crate::tools::listeners);
            let dev = (n % 45 == 0 && (wanted("devices") || n == 0)).then(devices);
            // no tile shows these numbers: the bar has no reason to paint itself again
            let shown = n < 3 || dev.is_some() || ["rings", "system", "net", "storage", "devices"].iter().any(|w| wanted(w));
            let heard = {
                let mut g = LIVE.lock().unwrap();
                let l = g.get_or_insert_with(Live::default);
                let before = (l.mic.clone(), l.cam.clone());
                l.cpu = cpu.clamp(0.0, 1.0);
                l.gpu = gpu.clamp(0.0, 1.0);
                l.ram = m.dwMemoryLoad as f32 / 100.0;
                l.ram_all = gb(m.ullTotalPhys);
                l.ram_used = gb(m.ullTotalPhys - m.ullAvailPhys);
                (l.down, l.up) = (down, up);
                l.cpu_hist = hist.clone();
                l.down_hist = nets.iter().map(|v| v / peak).collect();
                if let Some(d) = disk {
                    (l.disk_free, l.disk_all) = d;
                }
                if let Some(e) = ears {
                    (l.mic, l.cam) = e;
                }
                if let Some((d, c)) = dev {
                    (l.devices, l.charging) = (d, c);
                }
                before != (l.mic.clone(), l.cam.clone())
            };
            poke_key(WM_LIVE, !(shown || heard) as usize);
            n += 1;
            // on the full second: rings and clock move together, and the bar rests in between
            let ms = crate::widgets::now().wMilliseconds as u64;
            std::thread::sleep(Duration::from_millis(if n == 1 { 400 } else { 1002 - ms.min(999) + if ms > 900 { 1000 } else { 0 } }));
        }
    }
}

fn devices() -> (Vec<Device>, bool) {
    let mut out: Vec<Device> = vec![];
    let mut charging = false;
    unsafe {
        let mut p = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut p).is_ok() && p.BatteryFlag & 128 == 0 && p.BatteryLifePercent <= 100 {
            charging = p.ACLineStatus == 1;
            out.push(Device { name: "This PC".into(), kind: 0, pct: p.BatteryLifePercent });
        }
        let bat = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };
        let name = DEVPROPKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
        if let Ok(set) = SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT) {
            let mut i = 0;
            let mut d = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            while SetupDiEnumDeviceInfo(set, i, &mut d).is_ok() {
                i += 1;
                let mut b = [0u8; 1];
                let mut t = DEVPROPTYPE::default();
                if SetupDiGetDevicePropertyW(set, &d, &bat, &mut t, Some(&mut b), None, 0).is_err() || b[0] > 100 {
                    continue;
                }
                let mut nb = [0u8; 256];
                let _ = SetupDiGetDevicePropertyW(set, &d, &name, &mut t, Some(&mut nb), None, 0);
                let u: Vec<u16> = nb.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                let s = String::from_utf16_lossy(&u).replace(" Hands-Free AG", "").replace(" Hands-Free", "");
                if s.is_empty() || out.iter().any(|o| o.name == s) {
                    continue;
                }
                let kind = kind_of(&s);
                out.push(Device { name: s, kind, pct: b[0] });
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
    }
    out.truncate(4);
    (out, charging)
}

// what a device is, going by its name
pub fn kind_of(name: &str) -> u8 {
    let l = name.to_lowercase();
    let any = |w: &[&str]| w.iter().any(|x| l.contains(x));
    if any(&["mouse", "mx ", "viper", "deathadder", "trackball"]) {
        2
    } else if any(&["keyboard", "keys", "keychron"]) {
        3
    } else if any(&["controller", "gamepad", "xbox", "dualsense", "dualshock"]) {
        4
    } else if any(&["phone", "galaxy s", "pixel", "redmi"]) && !any(&["buds", "headphone", "earphone"]) {
        5
    } else if any(&["buds", "pods", "head", "wh-", "wf-", "ear", "audio", "speaker", "jbl", "airpods"]) {
        1
    } else {
        6
    }
}

pub fn fetch(url: &str) -> Option<serde_json::Value> {
    ask(url, "").ok()
}

// Err(0) = no connection, anything else is what the server said
pub fn ask(url: &str, headers: &str) -> std::result::Result<serde_json::Value, u32> {
    load(url, headers, None).and_then(|b| serde_json::from_slice(&b).map_err(|_| 200))
}
// with a body it is sent as POST
pub fn load(url: &str, headers: &str, body: Option<&str>) -> std::result::Result<Vec<u8>, u32> {
    use windows::Win32::Networking::WinHttp::*;
    let (kind, rest) = url.split_once("://").ok_or(0u32)?;
    let (host, path) = rest.split_once('/').ok_or(0u32)?;
    let safe = kind == "https";
    let (host, port) = host.split_once(':').map(|h| (h.0, h.1.parse().unwrap_or(80))).unwrap_or((host, if safe { 443 } else { 80 }));
    let (host, path) = (HSTRING::from(host), HSTRING::from(format!("/{path}")));
    let head: Vec<u16> = headers.encode_utf16().collect();
    unsafe {
        let s = WinHttpOpen(w!("Edgelume"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        let _ = WinHttpSetTimeouts(s, 8000, if safe { 8000 } else { 1500 }, 8000, 8000);
        let c = WinHttpConnect(s, &host, port, 0);
        let r = WinHttpOpenRequest(c, if body.is_some() { w!("POST") } else { w!("GET") }, &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if safe { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) });
        if !headers.is_empty() || url.contains("access_token=") {
            // a key never travels on to another address
            let _ = WinHttpSetOption(Some(r), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_le_bytes()));
        }
        let mut all = vec![];
        let mut code = 0u32;
        let body = body.unwrap_or("");
        let sent = (!body.is_empty()).then_some(body.as_ptr() as *const core::ffi::c_void);
        if WinHttpSendRequest(r, Some(&head[..]).filter(|h| !h.is_empty()), sent, body.len() as u32, body.len() as u32, 0).is_ok() && WinHttpReceiveResponse(r, std::ptr::null_mut()).is_ok() {
            let mut n = 4u32;
            let _ = WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut u32 as _), &mut n, std::ptr::null_mut());
            let mut buf = [0u8; 8192];
            let mut n = 0;
            while WinHttpReadData(r, buf.as_mut_ptr() as _, buf.len() as u32, &mut n).is_ok() && n > 0 {
                all.extend_from_slice(&buf[..n as usize]);
            }
        }
        for h in [r, c, s] {
            let _ = WinHttpCloseHandle(h);
        }
        if !(200..300).contains(&code) {
            return Err(code);
        }
        Ok(all)
    }
}

pub fn find_city(q: &str) -> Vec<(String, crate::config::City)> {
    let q: String = q.trim().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let Some(v) = fetch(&format!("https://geocoding-api.open-meteo.com/v1/search?name={q}&count=5&language=en&format=json")) else { return vec![] };
    let s = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
    v["results"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| {
                    let place = [s(&r["admin1"]), s(&r["country"])].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
                    (place, crate::config::City { name: s(&r["name"]), lat: r["latitude"].as_f64().unwrap_or(0.0), lon: r["longitude"].as_f64().unwrap_or(0.0) })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn weather() {
    let mut asked = String::new();
    let mut at = Instant::now();
    let mut wait = 0;
    let mut guess: Option<crate::config::City> = None;
    loop {
        let mut c = cfg();
        if c.city.lat == 0.0 && c.city.lon == 0.0 {
            if guess.as_ref().is_none_or(|g| g.name != c.city.name) {
                guess = find_city(&c.city.name).into_iter().next().map(|x| crate::config::City { name: c.city.name.clone(), ..x.1 });
            }
            match &guess {
                Some(g) => c.city = g.clone(),
                None => {
                    put(|l| l.weather_err = true);
                    std::thread::sleep(Duration::from_secs(20));
                    continue;
                }
            }
        }
        let key = format!("{}{}{}", c.city.lat, c.city.lon, c.fahrenheit);
        let on = c.has("weather") || c.has("forecast") || c.has("week");
        if on && (key != asked || at.elapsed().as_secs() > wait) {
            asked = key;
            at = Instant::now();
            let unit = if c.fahrenheit { "&temperature_unit=fahrenheit&wind_speed_unit=mph" } else { "" };
            let u = format!(
                "https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,weather_code,is_day,wind_speed_10m,relative_humidity_2m,precipitation&hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7{unit}",
                c.city.lat, c.city.lon
            );
            match fetch(&u).and_then(|v| parse_weather(&v, &c.city.name)) {
                Some(w) => {
                    wait = 1200;
                    put(|l| {
                        l.weather = Some(w);
                        l.weather_err = false;
                    });
                }
                None => {
                    wait = 60;
                    put(|l| l.weather_err = l.weather.is_none());
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
}

pub const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

pub fn weekday(y: i32, m: u32, d: u32) -> usize {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + t[m as usize - 1] + d as i32) % 7) as usize
}

fn parse_weather(v: &serde_json::Value, city: &str) -> Option<Weather> {
    let c = &v["current"];
    let f = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0) as f32;
    let now = c["time"].as_str()?;
    let h = &v["hourly"];
    let t = h["time"].as_array()?;
    let from = t.iter().position(|x| x.as_str().is_some_and(|s| s[..13] == now[..13])).unwrap_or(0);
    let h24 = cfg().h24;
    let hours = (from..(from + 12).min(t.len()))
        .map(|i| {
            let n: u32 = t[i].as_str().and_then(|s| s[11..13].parse().ok()).unwrap_or(0);
            let label = if i == from {
                "Now".to_string()
            } else if h24 {
                format!("{n:02}")
            } else {
                format!("{}{}", if n % 12 == 0 { 12 } else { n % 12 }, if n < 12 { "AM" } else { "PM" })
            };
            Hour { label, temp: f(&h["temperature_2m"][i]), code: f(&h["weather_code"][i]) as u32, day: f(&h["is_day"][i]) > 0.5 }
        })
        .collect();
    let d = &v["daily"];
    let days = d["time"]
        .as_array()?
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let s = x.as_str().unwrap_or("2000-01-01");
            let n = |a: usize, b: usize| s[a..b].parse::<u32>().unwrap_or(1);
            Day { label: DAYS[weekday(n(0, 4) as i32, n(5, 7), n(8, 10))].into(), hi: f(&d["temperature_2m_max"][i]), lo: f(&d["temperature_2m_min"][i]), code: f(&d["weather_code"][i]) as u32 }
        })
        .collect();
    Some(Weather {
        city: city.into(),
        temp: f(&c["temperature_2m"]),
        code: f(&c["weather_code"]) as u32,
        day: f(&c["is_day"]) > 0.5,
        wind: f(&c["wind_speed_10m"]),
        hum: f(&c["relative_humidity_2m"]),
        rain: f(&c["precipitation"]),
        hours,
        days,
    })
}

pub fn weather_word(code: u32) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61 | 63 | 80 | 81 => "Rain",
        65 | 82 => "Heavy rain",
        66 | 67 => "Icy rain",
        71 | 73 | 77 | 85 => "Snow",
        75 | 86 => "Heavy snow",
        95..=99 => "Storm",
        _ => "Cloudy",
    }
}

// a cover that belongs to nobody: hills in front of an evening sun
fn demo_cover() -> Arc<Rgba> {
    let n = 160usize;
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let mut px = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let mut c = mix([246.0, 178.0, 107.0], [206.0, 84.0, 82.0], v * 1.25);
            let d = ((u - 0.6).powi(2) + (v - 0.42).powi(2)).sqrt();
            c = mix([255.0, 236.0, 190.0], c, (d - 0.17) * 90.0);
            for (i, (h, k, s)) in [(0.60, 0.05, 7.0), (0.72, 0.06, 5.0), (0.85, 0.04, 9.0)].into_iter().enumerate() {
                let top = h + k * (u * s + i as f32 * 2.1).sin();
                c = mix(c, [[140.0, 58.0, 84.0], [84.0, 38.0, 74.0], [40.0, 24.0, 54.0]][i], (v - top) * 110.0);
            }
            px.extend(c.map(|v| v as u8));
            px.push(255);
        }
    }
    Arc::new(Rgba { w: n as u32, h: n as u32, px })
}

// made-up values, only for the previews in settings
pub fn demo() -> Live {
    let day = |l: &str, hi, lo, code| Day { label: l.into(), hi, lo, code };
    let hour = |l: &str, t, code| Hour { label: l.into(), temp: t, code, day: true };
    let wave = |a: f32, b: f32| (0..30).map(|i| 0.45 + 0.28 * (i as f32 * a).sin() + 0.16 * (i as f32 * b).cos()).collect::<Vec<f32>>();
    Live {
        media: Some(Media { title: "Purity".into(), artist: "BigRicePiano".into(), playing: true, pos: 74.0, len: 190.0, at: None, art: Some(demo_cover()) }),
        cpu: 0.34,
        gpu: 0.18,
        ram: 0.58,
        ram_used: 18.4,
        ram_all: 32.0,
        disk_free: 384.0,
        disk_all: 953.0,
        cpu_hist: wave(0.5, 0.21),
        down: 2.4e6,
        up: 1.8e5,
        down_hist: wave(0.42, 0.9),
        link: Link::Wifi,
        link_name: "Home".into(),
        wifi: Some(true),
        bt: Some(true),
        vol: 0.62,
        muted: false,
        speaker: "Speakers".into(),
        weather: Some(Weather {
            city: "Cortina".into(),
            temp: 2.0,
            code: 3,
            day: true,
            wind: 9.0,
            hum: 71.0,
            rain: 0.0,
            hours: vec![hour("Now", 2.0, 3), hour("10AM", 2.0, 3), hour("11AM", 3.0, 3), hour("12PM", 3.0, 2), hour("1PM", 4.0, 3), hour("2PM", 4.0, 1)],
            days: vec![day("Wed", 4.0, -3.0, 3), day("Thu", 1.0, -5.0, 73), day("Fri", 3.0, -4.0, 2), day("Sat", 5.0, -2.0, 0), day("Sun", 4.0, -1.0, 1), day("Mon", 2.0, -2.0, 61), day("Tue", 3.0, -3.0, 3)],
        }),
        weather_err: false,
        ai: crate::ai::demo(),
        steam: crate::steam::demo(),
        counts: crate::counts::demo(),
        devices: vec![Device { name: "This PC".into(), kind: 0, pct: 86 }, Device { name: "Headphones".into(), kind: 1, pct: 70 }, Device { name: "Mouse".into(), kind: 2, pct: 64 }, Device { name: "Keyboard".into(), kind: 3, pct: 100 }],
        charging: false,
        trash: 1 << 28,
        trash_n: 12,
        mic: vec![],
        cam: vec![],
        mic_off: Some(false),
        awake: false,
        notes: vec!["Buy milk".into(), "Call Sam".into(), "Water the plants".into()],
        todo: (0, 4, 7),
        days: vec![("Sam's birthday".into(), 3), ("Dentist".into(), 9)],
        habits: (2, 3),
        screen: crate::screen::demo(),
        shelf: 3,
        bell: 4,
        demo: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn net() {
        std::thread::spawn(|| {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            println!("{:?}", fetch("https://api.open-meteo.com/v1/forecast?latitude=49.88&longitude=-97.15&current=temperature_2m"));
            println!("{:?}", find_city("Winnipeg").len());
        }).join().unwrap();
    }
}

#[cfg(test)]
mod clock {
    use super::*;
    // counts for real for 12 seconds: cargo test counts_time -- --ignored --nocapture
    #[test]
    #[ignore]
    fn counts_time() {
        *WANT.lock().unwrap() = Some(Config { items: vec!["screen".into(), "breaks".into()], ..Default::default() });
        std::thread::spawn(crate::screen::work);
        std::thread::sleep(std::time::Duration::from_millis(12_500));
        println!("seconds counted: {}, without a break: {}", crate::screen::counted().0, crate::screen::counted().1);
    }
}

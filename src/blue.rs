// Bluetooth devices that belong to this PC
use crate::{bar::*, geom::*, gfx::*, icons::*, live::*, panel::*, theme::*, ui::*, widgets::*};
use std::{
    sync::{mpsc::*, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Devices::{Bluetooth::*, Enumeration::DeviceInformation},
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::DEVPROPTYPE},
        Foundation::*,
        Media::{Audio::*, KernelStreaming::*},
        System::{Com::*, Variant::VT_CLSID},
    },
};

#[derive(Clone, Default, PartialEq)]
pub struct Dev {
    pub addr: String,
    pub name: String,
    pub icon: &'static str,
    pub on: bool,
    pub pct: Option<u8>,
    // only things with sound can be called back from here, the rest comes on its own
    pub sound: bool,
    group: GUID,
}
#[derive(Clone, Default, PartialEq)]
pub struct State {
    pub ready: bool,
    pub list: Vec<Dev>,
    // address, when, what it should become
    pub doing: Option<(String, Instant, bool)>,
    pub fail: Option<(String, String)>,
}
pub static STATE: Mutex<Option<State>> = Mutex::new(None);
static TODO: Mutex<Option<Sender<(Dev, bool)>>> = Mutex::new(None);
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

fn work() {
    if crate::testing() {
        return;
    }
    let (tx, rx) = channel();
    *TODO.lock().unwrap() = Some(tx);
    while WATCH.open() {
        let list = look();
        put(|s| {
            s.ready = true;
            if let Some((a, at, want)) = &s.doing {
                if list.iter().any(|d| d.addr == *a && d.on == *want) {
                    s.doing = None;
                } else if at.elapsed().as_secs() > 12 {
                    s.fail = want.then(|| (a.clone(), "No answer. Is it switched on?".to_string()));
                    s.doing = None;
                }
            }
            s.list = list;
        });
        let fast = state().doing.is_some();
        if let Ok((d, on)) = rx.recv_timeout(Duration::from_millis(if fast { 700 } else { 3000 })) {
            put(|s| (s.doing, s.fail) = (Some((d.addr.clone(), Instant::now(), on)), None));
            if !unsafe { call(&d, if on { 0 } else { 1 }) } {
                put(|s| (s.doing, s.fail) = (None, Some((d.addr.clone(), "Windows couldn't reach it".into()))));
            }
        }
    }
    *TODO.lock().unwrap() = None;
}

// every bluetooth part of the device tree: address, group, battery
fn nodes() -> Vec<(String, GUID, Option<u8>)> {
    let mut out = vec![];
    let key = |fmt: u128, pid| DEVPROPKEY { fmtid: GUID::from_u128(fmt), pid };
    let (group, bat) = (key(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c, 2), key(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5, 2));
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES) else { return out };
        let mut d = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        let mut i = 0;
        while SetupDiEnumDeviceInfo(set, i, &mut d).is_ok() {
            i += 1;
            let mut b = [0u16; 300];
            if SetupDiGetDeviceInstanceIdW(set, &d, Some(&mut b), None).is_err() {
                continue;
            }
            let n = b.iter().position(|c| *c == 0).unwrap_or(0);
            let id = String::from_utf16_lossy(&b[..n]).to_lowercase();
            if !id.starts_with("bth") {
                continue;
            }
            let mut t = DEVPROPTYPE::default();
            let (mut g, mut p) = ([0u8; 16], [0u8; 1]);
            if SetupDiGetDevicePropertyW(set, &d, &group, &mut t, Some(&mut g), None, 0).is_err() {
                continue;
            }
            let pct = SetupDiGetDevicePropertyW(set, &d, &bat, &mut t, Some(&mut p), None, 0).is_ok().then_some(p[0]).filter(|p| *p <= 100);
            out.push((id, std::mem::transmute::<[u8; 16], GUID>(g), pct));
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

fn look() -> Vec<Dev> {
    let nodes = nodes();
    let sounds = unsafe { endpoints() }.unwrap_or_default();
    let mut out: Vec<Dev> = vec![];
    let mut add = |addr: u64, name: String, on: bool, icon: &'static str| {
        let addr = format!("{addr:012x}");
        if name.is_empty() {
            return;
        }
        // some things are there twice, as old and as new bluetooth
        if let Some(o) = out.iter_mut().find(|o| o.addr == addr || o.name == name) {
            o.on |= on;
            return;
        }
        let mine: Vec<_> = nodes.iter().filter(|n| n.0.contains(&addr)).collect();
        let group = mine.first().map(|n| n.1).unwrap_or_default();
        let pct = mine.iter().find_map(|n| n.2).or(nodes.iter().filter(|n| n.1 == group && group != GUID::zeroed()).find_map(|n| n.2));
        let sound = group != GUID::zeroed() && sounds.iter().any(|s| s.0 == group);
        out.push(Dev { addr, name, icon, on, pct: pct.filter(|_| on), sound, group });
    };
    let all = |q: Result<HSTRING>| q.and_then(|q| DeviceInformation::FindAllAsyncAqsFilter(&q)).and_then(|a| a.join());
    for d in all(BluetoothDevice::GetDeviceSelectorFromPairingState(true)).into_iter().flatten() {
        let Ok(b) = d.Id().and_then(|i| BluetoothDevice::FromIdAsync(&i)).and_then(|a| a.join()) else { continue };
        let name = b.Name().map(|n| n.to_string()).unwrap_or_default();
        let raw = b.ClassOfDevice().and_then(|c| c.RawValue()).unwrap_or(0);
        let on = b.ConnectionStatus().is_ok_and(|s| s == BluetoothConnectionStatus::Connected);
        add(b.BluetoothAddress().unwrap_or(0), name.clone(), on, kind(raw).unwrap_or_else(|| by_name(&name)));
    }
    for d in all(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)).into_iter().flatten() {
        let Ok(b) = d.Id().and_then(|i| BluetoothLEDevice::FromIdAsync(&i)).and_then(|a| a.join()) else { continue };
        let name = b.Name().map(|n| n.to_string()).unwrap_or_default();
        let look = b.Appearance().map(|a| (a.Category().unwrap_or(0), a.SubCategory().unwrap_or(0))).unwrap_or((0, 0));
        let on = b.ConnectionStatus().is_ok_and(|s| s == BluetoothConnectionStatus::Connected);
        let icon = match look {
            (1, _) => PHONE,
            (2, _) => LAPTOP,
            (3, _) => CLOCK,
            (15, 1) => KEYBOARD,
            (15, 2) => MOUSE,
            (15, 3 | 4) => GAMEPAD,
            (33 | 37, _) => HEADPHONES,
            _ => by_name(&name),
        };
        add(b.BluetoothAddress().unwrap_or(0), name, on, icon);
    }
    out.sort_by_key(|d| (!d.on, d.name.to_lowercase()));
    out
}

// what a device says it is
fn kind(raw: u32) -> Option<&'static str> {
    let minor = raw >> 2 & 63;
    Some(match raw >> 8 & 31 {
        1 => LAPTOP,
        2 => PHONE,
        4 if matches!(minor, 5 | 7 | 8 | 10) => SPEAKER,
        4 => HEADPHONES,
        5 if minor & 16 != 0 => KEYBOARD,
        5 if minor & 32 != 0 => MOUSE,
        5 if matches!(minor, 1 | 2) => GAMEPAD,
        7 => CLOCK,
        _ => return None,
    })
}
fn by_name(n: &str) -> &'static str {
    [LAPTOP, HEADPHONES, MOUSE, KEYBOARD, GAMEPAD, PHONE, BT][kind_of(n) as usize]
}

// sound ends that hang on a bluetooth device, with the group they belong to
unsafe fn endpoints() -> Result<Vec<(GUID, IMMDevice)>> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let all = e.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
    let mut out = vec![];
    for i in 0..all.GetCount()? {
        let d = all.Item(i)?;
        let Ok(v) = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&key)) else { continue };
        let v = &v.Anonymous.Anonymous;
        if v.vt == VT_CLSID && !v.Anonymous.puuid.is_null() {
            out.push((*v.Anonymous.puuid, d));
        }
    }
    Ok(out)
}

// asks the driver behind the sound of a device: 0 = connect, 1 = disconnect
unsafe fn call(d: &Dev, what: u32) -> bool {
    let run = || -> Result<bool> {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let mut done = false;
        let mut seen: Vec<String> = vec![];
        for (_, end) in endpoints()?.into_iter().filter(|x| x.0 == d.group) {
            let Ok(id) = end.Activate::<IDeviceTopology>(CLSCTX_ALL, None).and_then(|t| t.GetConnector(0)).and_then(|c| c.GetDeviceIdConnectedTo()) else { continue };
            let s = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as _));
            if seen.contains(&s) {
                continue;
            }
            if let Ok(k) = e.GetDevice(&HSTRING::from(&s)).and_then(|d| d.Activate::<IKsControl>(CLSCTX_ALL, None)) {
                done |= ask(&k, what, 1);
            }
            seen.push(s);
        }
        Ok(done)
    };
    run().unwrap_or(false)
}
unsafe fn ask(k: &IKsControl, what: u32, flags: u32) -> bool {
    let p = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d), Id: what, Flags: flags } } };
    let mut n = 0;
    k.KsProperty(&p, std::mem::size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n).is_ok()
}

#[derive(Default)]
pub struct Blue {
    list: Scroll,
}
const LINE: f32 = 52.0;

impl Blue {
    pub fn new() -> Blue {
        put(|s| s.fail = None);
        Blue::default()
    }
}

impl Panel for Blue {
    fn kind(&self) -> PopKind {
        PopKind::Blue
    }
    fn size(&mut self, _: &Ui, sh: &Shared, tall: f32) -> (f32, f32) {
        let s = state();
        let n = if sh.live.bt == Some(true) { s.list.len() } else { 0 };
        let add = if sh.live.bt == Some(true) { 46.0 } else { 0.0 };
        (336.0, (54.0 + if n == 0 { 84.0 } else { n as f32 * LINE } + add + 54.0).min(tall).min(560.0))
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        WATCH.keep(work);
        let mut acts = vec![];
        let s = state();
        title(ui, th, r, "Bluetooth");
        if let Some(v) = sh.live.bt {
            if flip(ui, th, id("blue-on"), r.r() - 20.0, r.y + 28.0, v, true) {
                acts.push(Act::Do(Cmd::Bt(!v)));
            }
        }
        let v = R::new(r.x + 8.0, r.y + 52.0, r.w - 16.0, r.h - 52.0 - 50.0);
        let on = sh.live.bt == Some(true);
        let note = match sh.live.bt {
            None => "This PC has no Bluetooth",
            Some(false) => "Bluetooth is off",
            _ if !s.ready => "Looking for your devices",
            _ if s.list.is_empty() => "No devices yet",
            _ => "",
        };
        let n = if note.is_empty() { s.list.len() } else { 0 };
        let tall = if n == 0 { 84.0 } else { n as f32 * LINE } + if on { 46.0 } else { 0.0 };
        let mut y = self.list.begin(ui, v, tall);
        if !note.is_empty() {
            ui.pen.icon(BT, v.cx(), y + 26.0, 26.0, th.faint);
            ui.pen.text(note, v.cx(), y + 56.0, 12.5, 500, th.dim, Al::M);
            y += 84.0;
        } else {
            for d in &s.list {
                let k = id(&format!("blue{}", d.addr));
                let q = R::new(v.x, y, v.w, LINE - 2.0);
                let lit = ui.go(sub(k, 3), d.on as u32 as f32, SNAP);
                ui.hit(k, q);
                let h = ui.hover(k).max(ui.hover(sub(k, 1)));
                ui.pen.fill(q, soft(th, 0.9), th.track.a(0.42 * lit));
                ui.pen.fill(q, soft(th, 0.9), th.hover.a(h * 0.8));
                ui.pen.icon(d.icon, q.x + 24.0, q.cy(), 20.0, th.dim.mix(th.text, lit));
                let busy = s.doing.as_ref().filter(|x| x.0 == d.addr);
                let bad = s.fail.as_ref().filter(|x| x.0 == d.addr);
                let text = match (bad, busy, d.on, d.pct) {
                    (Some(b), ..) => b.1.clone(),
                    (_, Some(b), ..) => if b.2 { "Connecting" } else { "Disconnecting" }.into(),
                    (_, _, true, Some(p)) => format!("Connected · {p}% battery"),
                    (_, _, true, None) => "Connected".into(),
                    _ if d.sound => "Paired".into(),
                    _ => "Paired, connects on its own".into(),
                };
                let side = if d.sound { 104.0 } else { 14.0 };
                let w = q.w - 48.0 - side;
                ui.pen.text_max(&d.name, q.x + 48.0, q.cy() - 8.5, 13.0, 600, th.text, Al::L, w);
                ui.pen.text_max(&text, q.x + 48.0, q.cy() + 9.5, 11.5, 500, if bad.is_some() { red(th) } else { th.dim }, Al::L, w);
                if let Some(b) = busy {
                    waiting(ui, q.r() - 30.0, q.cy(), th.text, b.1);
                } else if d.sound {
                    let b = R::new(q.r() - 100.0, q.cy() - 15.0, 90.0, 30.0);
                    if pill(ui, th, sub(k, 1), b, if d.on { "Disconnect" } else { "Connect" }, 0.0) && !crate::dry(&format!("bluetooth {} {}", d.name, !d.on)) {
                        if let Some(t) = &*TODO.lock().unwrap() {
                            let _ = t.send((d.clone(), !d.on));
                        }
                    }
                }
                y += LINE;
            }
        }
        if on {
            let k = id("blue-add");
            let q = R::new(v.x, y + 2.0, v.w, 40.0);
            glow(ui, th, k, q, soft(th, 0.9));
            ui.pen.icon(PLUS, q.x + 24.0, q.cy(), 17.0, th.text);
            ui.pen.text("Add a device", q.x + 48.0, q.cy(), 13.0, 500, th.text, Al::L);
            if ui.clicked(k) {
                acts.push(Act::Open("DevicePairingWizard.exe"));
            }
        }
        self.list.end(ui, th, id("blue-l"), v, tall);
        ui.pen.fill(R::new(r.x + 18.0, r.b() - 47.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
        if link(ui, th, id("blue-set"), R::new(r.x + 8.0, r.b() - 43.0, r.w - 16.0, 36.0), GEAR, "Bluetooth settings") {
            acts.push(Act::Open("ms-settings:bluetooth"));
        }
        acts
    }
}

#[cfg(debug_assertions)]
pub fn demo() -> State {
    let d = |a: &str, name: &str, icon, on, pct, sound| Dev { addr: a.into(), name: name.into(), icon, on, pct, sound, group: GUID::zeroed() };
    State {
        ready: true,
        list: vec![d("1", "WH-1000XM5", HEADPHONES, true, Some(80), true), d("2", "MX Master 3S", MOUSE, true, Some(64), false), d("3", "Kitchen speaker", SPEAKER, false, None, true), d("4", "Xbox Controller", GAMEPAD, false, None, false)],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds() {
        assert!(kind(0x240404) == Some(HEADPHONES) && kind(0x240414) == Some(SPEAKER));
        assert!(kind(0x002540) == Some(KEYBOARD) && kind(0x002580) == Some(MOUSE) && kind(0x002508) == Some(GAMEPAD));
        assert!(kind(0x5a020c) == Some(PHONE) && kind(0).is_none());
        assert!(by_name("Galaxy Buds2") == HEADPHONES);
    }
}

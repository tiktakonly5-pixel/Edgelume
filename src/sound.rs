// Volume, where the sound goes, and how loud every app is
use crate::{apps, bar::*, geom::*, gfx::*, icons::*, live::*, panel::*, theme::*, ui::*, widgets::*};
use std::{
    sync::{mpsc::*, Mutex},
    time::Duration,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::Com::*,
    },
};

#[derive(Clone, PartialEq)]
pub struct Out {
    pub id: String,
    pub name: String,
    pub by: String,
    pub icon: &'static str,
    pub on: bool,
}
#[derive(Clone, PartialEq)]
pub struct Voice {
    // program, or empty for the sounds of Windows itself
    pub exe: String,
    pub name: String,
    pub vol: f32,
    pub muted: bool,
}
#[derive(Clone, Default, PartialEq)]
pub struct Mixer {
    pub outs: Vec<Out>,
    pub apps: Vec<Voice>,
}
enum Set {
    Out(String),
    Vol(String, f32),
    Mute(String, bool),
}

pub static MIXER: Mutex<Option<Mixer>> = Mutex::new(None);
static TODO: Mutex<Option<Sender<Set>>> = Mutex::new(None);
static WATCH: Watch = Watch::new();

// not in any header, but every volume tool uses it to pick the output
#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a(&self) -> HRESULT;
    fn b(&self) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn d(&self) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn set_default(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

fn work() {
    if crate::testing() {
        return;
    }
    let (tx, rx) = channel();
    *TODO.lock().unwrap() = Some(tx);
    while WATCH.open() {
        let set = rx.recv_timeout(Duration::from_millis(500)).ok();
        let all: Vec<Set> = set.into_iter().chain(rx.try_iter()).collect();
        if let Ok(m) = look(&all) {
            let mut l = MIXER.lock().unwrap();
            if l.as_ref() != Some(&m) {
                *l = Some(m);
                drop(l);
                poke();
            }
        }
    }
    *TODO.lock().unwrap() = None;
}

fn prop(d: &IMMDevice, set: u128, pid: u32) -> Option<windows::Win32::System::Com::StructuredStorage::PROPVARIANT> {
    unsafe { d.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PROPERTYKEY { fmtid: GUID::from_u128(set), pid }).ok() }
}

fn look(todo: &[Set]) -> Result<Mixer> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        for t in todo {
            if let Set::Out(id) = t {
                set_output(id)?;
            }
        }
        let text = |p: PWSTR| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        };
        let now = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let main = text(now.GetId()?);
        let mut m = Mixer::default();
        let all = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..all.GetCount()? {
            let d = all.Item(i)?;
            let id = text(d.GetId()?);
            let s = |set, pid| prop(&d, set, pid).map(|v| v.to_string()).unwrap_or_default();
            let form = prop(&d, 0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 0).and_then(|v| u32::try_from(&v).ok()).unwrap_or(1);
            let icon = match form {
                3 | 5 => HEADPHONES,
                9 => MONITOR,
                _ => SPEAKER,
            };
            m.outs.push(Out { on: id == main, id, name: s(0xa45c254e_df1c_4efd_8020_67d146a850e0, 2), by: s(0xb3f8fa53_0004_438e_9003_51a46e139bfc, 6), icon });
        }
        let list = now.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let Ok(c) = list.GetSession(i).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
            if c.GetState().unwrap_or(AudioSessionStateExpired) == AudioSessionStateExpired {
                continue;
            }
            let own = c.IsSystemSoundsSession() == S_OK;
            let exe = if own { String::new() } else { c.GetProcessId().ok().and_then(apps::of_process).map(|p| p.1).unwrap_or_default() };
            if exe.is_empty() && !own {
                continue;
            }
            let Ok(v) = c.cast::<ISimpleAudioVolume>() else { continue };
            for t in todo {
                let _ = match t {
                    Set::Vol(k, x) if *k == exe => v.SetMasterVolume(*x, std::ptr::null()).and_then(|_| v.SetMute(false, std::ptr::null())),
                    Set::Mute(k, x) if *k == exe => v.SetMute(*x, std::ptr::null()),
                    _ => Ok(()),
                };
            }
            // a browser has many sounds at once, it still is one app
            if m.apps.iter().any(|a| a.exe == exe) {
                continue;
            }
            let name = if own { "System sounds".into() } else { apps::app_name(&exe) };
            m.apps.push(Voice { exe, name, vol: v.GetMasterVolume().unwrap_or(1.0), muted: v.GetMute().is_ok_and(|b| b.as_bool()) });
        }
        m.apps.sort_by_key(|a| (a.exe.is_empty(), a.name.to_lowercase()));
        Ok(m)
    }
}

pub fn set_output(id: &str) -> Result<()> {
    unsafe {
        let p: IPolicyConfig = CoCreateInstance(&GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9), None, CLSCTX_ALL)?;
        let id = HSTRING::from(id);
        for r in [eConsole, eMultimedia, eCommunications] {
            p.set_default(PCWSTR(id.as_ptr()), r).ok()?;
        }
        Ok(())
    }
}

fn set(s: Set) {
    let what = match &s {
        Set::Out(o) => format!("sound output {o}"),
        Set::Vol(a, v) => format!("volume of {a} {v:.2}"),
        Set::Mute(a, m) => format!("mute {a} {m}"),
    };
    // show it right away
    if let Some(m) = MIXER.lock().unwrap().as_mut() {
        match &s {
            Set::Out(o) => m.outs.iter_mut().for_each(|x| x.on = x.id == *o),
            Set::Vol(a, v) => m.apps.iter_mut().filter(|x| x.exe == *a).for_each(|x| (x.vol, x.muted) = (*v, false)),
            Set::Mute(a, v) => m.apps.iter_mut().filter(|x| x.exe == *a).for_each(|x| x.muted = *v),
        }
    }
    if crate::dry(&what) {
        return;
    }
    if let Some(t) = &*TODO.lock().unwrap() {
        let _ = t.send(s);
    }
}

pub struct Sound {
    list: Scroll,
}

const LINE: f32 = 42.0;

impl Sound {
    pub fn new() -> Sound {
        Sound { list: Scroll::default() }
    }
    fn tall(m: &Mixer) -> f32 {
        let part = |n: usize| if n > 0 { 30.0 + n as f32 * LINE + 4.0 } else { 0.0 };
        part(m.outs.len()) + part(m.apps.len())
    }
}

impl Panel for Sound {
    fn kind(&self) -> PopKind {
        PopKind::Sound
    }
    fn size(&mut self, _: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        let m = MIXER.lock().unwrap().clone().unwrap_or_default();
        (336.0, (92.0 + Sound::tall(&m) + 50.0).min(tall).min(560.0))
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        WATCH.keep(work);
        let mut acts = vec![];
        let m = MIXER.lock().unwrap().clone().unwrap_or_default();
        let (vol, muted) = (sh.live.vol, sh.live.muted);
        let v = R::new(r.x + 8.0, r.y + 90.0, r.w - 16.0, r.h - 90.0 - 48.0);
        if ui.wheel != 0.0 && !v.has(ui.mouse_at()) {
            acts.push(Act::Do(Cmd::Vol((vol + std::mem::take(&mut ui.wheel) * 0.02).clamp(0.0, 1.0))));
        }
        title(ui, th, r, "Sound");
        ui.pen.text(&if muted { "Muted".into() } else { format!("{:.0}%", vol * 100.0) }, r.r() - 20.0, r.y + 28.0, 13.0, 600, th.dim, Al::R);
        let y = r.y + 64.0;
        if knob(ui, th, id("mute"), if muted || vol < 0.005 { VOL0 } else if vol < 0.5 { VOL1 } else { VOL2 }, r.x + 30.0, y, 34.0, 19.0, th.text) {
            acts.push(Act::Do(Cmd::Mute));
        }
        if let Some(n) = level(ui, th, id("vol"), R::new(r.x + 62.0, y - 3.0, r.w - 86.0, 6.0), vol, !muted) {
            acts.push(Act::Do(Cmd::Vol(n)));
        }
        if m.outs.is_empty() && m.apps.is_empty() {
            return acts;
        }

        let tall = Sound::tall(&m);
        let mut y = self.list.begin(ui, v, tall);
        if !m.outs.is_empty() {
            part(ui, th, v.x + 12.0, y + 14.0, "Output");
            y += 30.0;
            for (i, o) in m.outs.iter().enumerate() {
                let q = R::new(v.x, y, v.w, LINE - 2.0);
                let k = sub(id("out"), i as u64);
                glow(ui, th, k, q, soft(th, 0.85));
                let on = ui.go(sub(k, 3), o.on as u32 as f32, SNAP);
                ui.pen.fill(q, soft(th, 0.85), th.track.a(0.45 * on));
                ui.pen.icon(o.icon, q.x + 22.0, q.cy(), 18.0, th.dim.mix(th.text, on));
                let w = ui.pen.text_max(&o.name, q.x + 44.0, q.cy(), 12.5, 600, th.text, Al::L, 150.0);
                ui.pen.text_max(&o.by, q.x + 44.0 + w.min(150.0) + 8.0, q.cy(), 11.5, 500, th.dim, Al::L, (q.w - 44.0 - w.min(150.0) - 48.0).max(10.0));
                if on > 0.01 {
                    ui.pen.icon_w(CHECK, q.r() - 20.0, q.cy(), 14.0 * (0.7 + 0.3 * on), 2.6, th.text.a(on));
                }
                if ui.clicked(k) && !o.on {
                    set(Set::Out(o.id.clone()));
                }
                y += LINE;
            }
            y += 4.0;
        }
        if !m.apps.is_empty() {
            part(ui, th, v.x + 12.0, y + 14.0, "Apps");
            y += 30.0;
            for a in &m.apps {
                let k = id(&format!("voice{}", a.exe));
                let c = R::mid(v.x + 22.0, y + LINE / 2.0, 34.0, 34.0);
                ui.hit(k, c);
                let h = ui.hover(k);
                ui.pen.fill(c, soft(th, 0.75), th.hover.a(h * 1.3));
                let dim = ui.go(sub(k, 4), if a.muted { 0.4 } else { 1.0 }, SNAP);
                if a.exe.is_empty() {
                    ui.pen.icon(INFO, c.cx(), c.cy(), 18.0, th.text.a(dim));
                } else {
                    sh.pic(&ui.pen, &format!("find:{}", a.exe), &a.name, &a.exe, R::mid(c.cx(), c.cy(), 22.0, 22.0), dim, 1.0);
                }
                ui.pen.text_max(&a.name, v.x + 44.0, c.cy(), 12.5, 500, th.text.a(0.35 + 0.65 * dim), Al::L, 104.0);
                let b = R::new(v.x + 158.0, c.cy() - 2.5, v.w - 158.0 - 50.0, 5.0);
                if let Some(n) = level(ui, th, sub(k, 9), b, a.vol, !a.muted) {
                    set(Set::Vol(a.exe.clone(), n));
                }
                let t = if a.muted { "Off".into() } else { format!("{:.0}", a.vol * 100.0) };
                ui.pen.text(&t, v.r() - 12.0, c.cy(), 11.5, 500, th.dim, Al::R);
                if ui.clicked(k) {
                    set(Set::Mute(a.exe.clone(), !a.muted));
                }
                y += LINE;
            }
        }
        self.list.end(ui, th, id("snd-l"), v, tall);
        ui.pen.fill(R::new(r.x + 18.0, r.b() - 47.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
        if link(ui, th, id("snd-set"), R::new(r.x + 8.0, r.b() - 43.0, r.w - 16.0, 36.0), GEAR, "Sound settings") {
            acts.push(Act::Open("ms-settings:sound"));
        }
        acts
    }
}

#[cfg(debug_assertions)]
pub fn demo() -> Mixer {
    let o = |n: &str, by: &str, icon, on| Out { id: n.into(), name: n.into(), by: by.into(), icon, on };
    let v = |exe: &str, n: &str, vol, muted| Voice { exe: exe.into(), name: n.into(), vol, muted };
    Mixer {
        outs: vec![o("Speakers", "Realtek Audio", SPEAKER, true), o("Headphones", "Arctis 7", HEADPHONES, false), o("LG Monitor", "NVIDIA High Definition Audio", MONITOR, false)],
        apps: vec![v("C:\\Windows\\explorer.exe", "File Explorer", 0.8, false), v("C:\\Windows\\notepad.exe", "Notepad", 0.45, true), v("", "System sounds", 1.0, false)],
    }
}

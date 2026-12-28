// The toolbox: things to do with the screen, and a few switches Windows hides away
use crate::{apps, bar::*, clips, config, geom::*, gfx::*, grab::Tool, icons::*, live::*, panel::*, theme::*, ui::*, widgets::*};
use std::{sync::Mutex, time::Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Power::*, ProcessStatus::*, Registry::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

const LOOK: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

pub fn dark() -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, LOOK, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) == ERROR_SUCCESS && v == 0 }
}
pub fn set_dark(on: bool) {
    if crate::dry(&format!("dark mode {on}")) {
        return;
    }
    unsafe {
        let v = (!on) as u32;
        for n in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, LOOK, n, REG_DWORD.0, Some(&v as *const _ as _), 4);
        }
        // programs only look again when they are told
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize));
    }
}

// the window that holds the desktop icons
fn desktop() -> Option<HWND> {
    unsafe {
        let own = |p: HWND| FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), None).ok();
        if let Some(d) = FindWindowW(w!("Progman"), None).ok().and_then(own) {
            return Some(d);
        }
        let mut h = HWND::default();
        while let Ok(n) = FindWindowExW(None, Some(h).filter(|h| !h.is_invalid()), w!("WorkerW"), None) {
            if let Some(d) = own(n) {
                return Some(d);
            }
            h = n;
        }
        None
    }
}
fn icons() -> bool {
    desktop().and_then(|d| unsafe { FindWindowExW(Some(d), None, w!("SysListView32"), None).ok() }).is_none_or(|l| unsafe { IsWindowVisible(l).as_bool() })
}
fn flip_icons() {
    if crate::dry("desktop icons") {
        return;
    }
    if let Some(d) = desktop() {
        // the same command as "Show desktop icons" in the desktop's menu
        unsafe {
            let _ = PostMessageW(Some(d), WM_COMMAND, WPARAM(0x7402), LPARAM(0));
        }
    }
}

// has to be called by a thread that stays
pub fn awake(on: bool) {
    put(|l| l.awake = on);
    if crate::dry(&format!("awake {on}")) {
        return;
    }
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }) };
}

// names of the apps that use the microphone and the camera now
pub fn listeners() -> (Vec<String>, Vec<String>) {
    let mut run = None;
    (using("microphone", &mut run), using("webcam", &mut run))
}

fn using(what: &str, run: &mut Option<Vec<String>>) -> Vec<String> {
    let base = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{what}");
    let mut out = vec![];
    for (path, desk) in [(format!("{base}\\NonPackaged"), true), (base, false)] {
        for k in keys(&path) {
            let t = |n: PCWSTR| unsafe {
                let (mut v, mut l) = (0u64, 8u32);
                (RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{path}\\{k}")), n, RRF_RT_REG_QWORD, None, Some(&mut v as *mut _ as _), Some(&mut l)) == ERROR_SUCCESS).then_some(v)
            };
            if t(w!("LastUsedTimeStop")) != Some(0) || t(w!("LastUsedTimeStart")).is_none_or(|v| v == 0) {
                continue;
            }
            // a program that crashed never says that it stopped
            let run = run.get_or_insert_with(running);
            let name = if desk {
                let exe = k.replace('#', "\\");
                let low = exe.to_lowercase();
                run.iter().any(|r| *r == low).then(|| apps::app_name(&exe))
            } else {
                let (full, id) = k.rsplit_once('_').unwrap_or((&k, ""));
                let (a, b) = (format!("\\{}_", full.to_lowercase()), format!("__{}\\", id.to_lowercase()));
                run.iter().any(|r| r.contains(&a) && r.contains(&b)).then(|| full.rsplit('.').next().unwrap_or(full).to_string())
            };
            if let Some(n) = name.filter(|n| !out.contains(n)) {
                out.push(n);
            }
        }
    }
    out
}

fn keys(path: &str) -> Vec<String> {
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut h) != ERROR_SUCCESS {
            return vec![];
        }
        let mut out = vec![];
        for i in 0..500 {
            let mut b = [0u16; 512];
            let mut n = 512;
            if RegEnumKeyExW(h, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(h);
        out.retain(|k| k != "NonPackaged");
        out
    }
}

fn running() -> Vec<String> {
    let mut ids = [0u32; 2048];
    let mut n = 0;
    unsafe {
        let _ = K32EnumProcesses(ids.as_mut_ptr(), std::mem::size_of_val(&ids) as u32, &mut n);
        ids[..n as usize / 4]
            .iter()
            .filter_map(|p| {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, *p).ok()?;
                let mut b = [0u16; 1024];
                let mut l = 1024;
                let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut l).is_ok();
                let _ = CloseHandle(h);
                ok.then(|| String::from_utf16_lossy(&b[..l as usize]).to_lowercase())
            })
            .collect()
    }
}

// colours that were picked, the newest first
static COLOURS: Mutex<Option<Vec<u32>>> = Mutex::new(None);

pub fn colours() -> Vec<u32> {
    COLOURS.lock().unwrap().get_or_insert_with(|| config::read("colours.json")).clone()
}
pub fn add_colour(c: u32) {
    let mut v = colours();
    v.retain(|o| *o != c);
    v.insert(0, c);
    v.truncate(8);
    if !crate::unseen() {
        config::write("colours.json", &v);
    }
    *COLOURS.lock().unwrap() = Some(v);
}
pub fn hex(c: u32) -> String {
    format!("#{c:06X}")
}

pub struct Tools {
    // dark mode and desktop icons as they are now
    look: Option<(Instant, bool, bool)>,
}

impl Tools {
    pub fn new() -> Tools {
        Tools { look: None }
    }
}

const WIDE: f32 = 340.0;
const CARD: f32 = 74.0;
const LINE: f32 = 46.0;

impl Panel for Tools {
    fn kind(&self) -> PopKind {
        PopKind::Tools
    }
    fn size(&mut self, _: &Ui, _: &Shared, _: f32) -> (f32, f32) {
        let c = if colours().is_empty() { 0.0 } else { 42.0 };
        (WIDE, 50.0 + CARD * 2.0 + 8.0 + c + 12.0 + LINE * 4.0 + 10.0)
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let mut acts = vec![];
        title(ui, th, r, "Toolbox");
        let gap = 8.0;
        let w = (r.w - 28.0 - gap * 2.0) / 3.0;
        let l = sh.live.clone();
        let cards = [(SCAN, "Copy text"), (DROPPER, "Pick a colour"), (CROP, "Screenshot"), (CLIP, "Clipboard"), (SHELF, "Shelf"), (NOTE, "To-dos")];
        for (i, (d, s)) in cards.iter().enumerate() {
            let q = R::new(r.x + 14.0 + (i % 3) as f32 * (w + gap), r.y + 50.0 + (i / 3) as f32 * (CARD + gap), w, CARD);
            let k = sub(id("tool"), i as u64);
            ui.hit(k, q);
            let (h, p) = (ui.hover(k), ui.press(k));
            let b = q.grow(-1.0 * p);
            ui.pen.fill(b, soft(th, 0.85), th.track.a(0.45 + 0.55 * h));
            if th.bevel {
                bevel(&ui.pen, b, p > 0.5);
            }
            ui.pen.icon(d, q.cx(), q.y + 28.0 - h * 1.5, 21.0, th.text);
            ui.pen.text(s, q.cx(), q.b() - 17.0, 11.5, 500, th.text.a(0.85 + 0.15 * h), Al::M);
            let n = [0, 0, 0, 0, l.shelf, l.notes.len()][i];
            if n > 0 {
                ui.pen.text(&n.to_string(), q.r() - 10.0, q.y + 14.0, 10.5, 600, th.dim, Al::R);
            }
            if ui.clicked(k) {
                acts.push(match i {
                    0 => Act::Tool(Tool::Text),
                    1 => Act::Tool(Tool::Colour),
                    2 => Act::Tool(Tool::Shot),
                    3 => Act::Pop(PopKind::Clip),
                    4 => Act::Pop(PopKind::Shelf),
                    _ => Act::Pop(PopKind::Notes),
                });
            }
        }
        let mut y = r.y + 50.0 + CARD * 2.0 + gap + 12.0;
        let c = colours();
        if !c.is_empty() {
            let mut tips = Tips::default();
            let step = (r.w - 28.0 + gap) / 8.0;
            for (i, c) in c.iter().enumerate() {
                let k = sub(id("tool-c"), i as u64);
                let q = R::new(r.x + 14.0 + step * i as f32, y, step - gap, 26.0);
                ui.hit(k, q);
                let h = ui.hover(k);
                let b = q.grow(1.5 * h - 1.5 * ui.press(k));
                ui.pen.fill(b, soft(th, 0.5), C::hex(*c));
                ui.pen.stroke(b, soft(th, 0.5), 1.0, th.track.mix(th.text, h * 0.6));
                tips.add(ui, k, q, &format!("Copy {}", hex(*c)));
                if ui.clicked(k) {
                    crate::pops::copy(&hex(*c));
                    acts.push(Act::Say(format!("{} copied", hex(*c))));
                }
            }
            tips.draw(ui, th, r);
            y += 42.0;
        }

        if self.look.is_none_or(|l| l.0.elapsed().as_millis() > 700) {
            self.look = Some((Instant::now(), dark(), icons()));
        }
        let (_, dark, icons) = self.look.unwrap();
        let who = |v: &[String]| match v {
            [] => String::new(),
            [a] => a.clone(),
            [a, ..] => format!("{a} and {} more", v.len() - 1),
        };
        let mic = match (l.mic_off, l.mic.is_empty()) {
            (None, _) => "None connected".to_string(),
            (Some(true), true) => "Nobody can hear you".into(),
            (Some(true), false) => format!("Muted for {}", who(&l.mic)),
            (_, true) => "Nothing is listening".into(),
            (_, false) => format!("{} is listening", who(&l.mic)),
        };
        let rows = [
            (if l.mic_off == Some(true) { MIC_OFF } else { MIC }, "Microphone", mic, l.mic_off == Some(false), l.mic_off.is_some()),
            (CUP, "Stay awake", if l.awake { "The screen won't turn off".into() } else { "Screen and PC may sleep".to_string() }, l.awake, true),
            (MOON, "Dark mode", "For Windows and your apps".into(), dark, true),
            (GRID, "Desktop icons", if icons { "Turn off for a clean desktop".into() } else { "Hidden, nothing is deleted".to_string() }, icons, true),
        ];
        for (i, (d, name, note, on, live)) in rows.into_iter().enumerate() {
            let q = R::new(r.x + 8.0, y, r.w - 16.0, LINE);
            let k = sub(id("tool-r"), i as u64);
            if live {
                ui.hit(k, q);
            }
            let h = ui.hover(k);
            ui.pen.fill(q, soft(th, 0.8), th.hover.a(h * 0.9));
            ui.pen.icon(d, q.x + 23.0, q.cy(), 18.0, th.text);
            if i == 0 {
                let a = ui.go(sub(k, 5), (!l.mic.is_empty() || !l.cam.is_empty()) as u32 as f32, SNAP);
                ui.pen.dot(q.x + 32.0, q.cy() - 8.0, 3.2 * a, lamp(&l));
            }
            ui.pen.text(name, q.x + 46.0, q.cy() - 8.0, 12.5, 600, th.text, Al::L);
            ui.pen.text_max(&note, q.x + 46.0, q.cy() + 9.0, 11.0, 500, th.dim, Al::L, q.w - 112.0);
            let a = ui.go(sub(k, 7), if live { 1.0 } else { 0.4 }, SNAP);
            crate::settings::switch(ui, th, sub(k, 1), q.r() - 12.0, q.cy(), on, a, k);
            if ui.clicked(k) {
                match i {
                    0 => acts.push(Act::Do(Cmd::Mic)),
                    1 => acts.push(Act::Awake),
                    2 => {
                        set_dark(!dark);
                        self.look = Some((Instant::now(), !dark, icons));
                    }
                    _ => {
                        flip_icons();
                        self.look = Some((Instant::now(), dark, !icons));
                    }
                }
            }
            y += LINE;
        }
        acts
    }
}

// what came out of a tool, in words for the user
pub fn done(g: crate::grab::Got) -> Option<String> {
    use crate::grab::Got;
    match g {
        Got::Nothing => None,
        Got::Text(s) if s.trim().is_empty() => Some("No text found there".into()),
        Got::Text(s) => {
            crate::pops::copy(&s);
            let n = s.split_whitespace().count();
            Some(if n == 1 { format!("\"{}\" copied", s.trim()) } else { format!("{n} words copied") })
        }
        Got::Colour(c) => {
            add_colour(c);
            crate::pops::copy(&hex(c));
            Some(format!("{} copied", hex(c)))
        }
        Got::Shot(p) => {
            let copied = clips::copy_picture(&p);
            let saved = crate::grab::save(&p);
            if let Some(f) = &saved {
                crate::shelf::add(&[f.clone()]);
            }
            Some(
                match (copied, saved.is_some()) {
                    (true, true) => "Copied, saved in Pictures and put on the shelf",
                    (true, false) => "Screenshot copied",
                    (false, true) => "Saved in Pictures and put on the shelf",
                    _ => "That didn't work, please try again",
                }
                .into(),
            )
        }
    }
}

#[cfg(debug_assertions)]
pub fn demo() {
    *COLOURS.lock().unwrap() = Some(vec![0x1e90ff, 0xff7a70, 0x34c759, 0xf5d76e, 0x9b59b6]);
}

#[cfg(test)]
mod tests {
    use super::*;
    // only reads: cargo test who_listens -- --ignored --nocapture
    #[test]
    #[ignore]
    fn who_listens() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let t = Instant::now();
        println!("{:?} in {} ms", listeners(), t.elapsed().as_millis());
        println!("dark {} icons {}", dark(), icons());
    }
}

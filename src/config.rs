use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Globalization::*;
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::System::{Registry::*, Time::*};

#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
pub struct Pin {
    pub key: String,
    pub name: String,
    pub path: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct City {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    // the welcome screen is only for the first start
    pub met: bool,
    pub theme: String,
    pub icons: String,
    pub size: f32,
    pub zoom: f32,
    pub blur: f32,
    pub all_screens: bool,
    pub full_width: bool,
    // where the bar and its tiles sit: 0 left, 1 middle, 2 right
    pub side: u8,
    pub fill: bool,
    pub autohide: bool,
    // over full screen programs when the mouse is free: 0 never, 1 in games, 2 always
    pub free: u8,
    pub seconds: bool,
    pub h24: bool,
    pub fahrenheit: bool,
    pub hold: f32,
    pub previews: bool,
    // our own Alt + Tab and notifications
    pub own_tab: bool,
    pub own_notes: bool,
    // red numbers for new messages
    pub badges: bool,
    pub city: City,
    pub timer_min: u32,
    pub focus_min: u32,
    pub break_min: u32,
    pub clocks: Vec<(String, String)>,
    pub items: Vec<String>,
    pub pins: Vec<Pin>,
    pub imported: bool,
    // our own Start panel instead of the one from Windows
    pub own_start: bool,
    pub start_pins: Vec<Pin>,
    pub start_imported: bool,
    // show files that were opened lately
    pub recent: bool,
    // remember what is copied, off until the user wants it
    pub clips: bool,
    // Win + V opens our clipboard
    pub clip_key: bool,
    // who answers questions in the search: number in web::KINDS, 0 = nobody
    pub answers: u8,
    // the song tile moves with the sound
    pub beat: bool,
    // tells about new versions
    pub updates: bool,
    // ms until the same app icon can be clicked again
    pub pause: f32,
    // how windows travel into their icon: 0 not at all, 1 to 3 = warp::KINDS
    pub fly: u8,
    pub fly_ms: f32,
    pub fly_back: bool,
    pub fly_back_ms: f32,
    pub fly_pace: u8,
    pub fly_bend: f32,
    // everything that was changed under Customize, and the looks that were kept
    pub custom: crate::custom::Custom,
    pub looks: Vec<crate::custom::Kept>,
    #[serde(default)]
    pub version: u32,
}

pub const WIDGETS: &[(&str, &str, &str)] = &[
    ("start", "Start", "Your apps, files and power"),
    ("search", "Search", "Apps, files, settings, sums"),
    ("media", "Now playing", "Song and playback buttons"),
    ("weather", "Weather", "Current weather in your city"),
    ("clock", "Clock", "Time and date"),
    ("quick", "Quick controls", "Wi-Fi, Bluetooth, task view"),
    ("tools", "Toolbox", "Text from screen, colours, more"),
    ("clip", "Clipboard", "What you copied lately"),
    ("bell", "Notifications", "What your apps told you"),
    ("shelf", "Shelf", "Drop files now, use them later"),
    ("notes", "To-dos", "Tick off on the bar"),
    ("calendar", "Calendar", "Notes for special days"),
    ("screen", "Screen time", "Today, app by app"),
    ("breaks", "Breaks", "Tells you when to rest"),
    ("habits", "Habits", "Small things for every day"),
    ("rings", "System rings", "CPU, GPU, memory and disk"),
    ("steam", "Steam", "Your games, one click to play"),
    ("lang", "Language", "Keyboard language"),
    ("tray", "Tray", "Icons of background apps"),
    ("volume", "Volume", "Scroll to change, click for more"),
    ("forecast", "Forecast", "Today and the next three days"),
    ("week", "Week", "This week at a glance"),
    ("system", "CPU and memory", "Live bars"),
    ("net", "Network", "Download speed graph"),
    ("storage", "Storage", "Free space on the system disk"),
    ("devices", "Batteries", "Laptop and Bluetooth devices"),
    ("worldclock", "World clocks", "Three cities"),
    ("timer", "Timer", "Scroll to set, click to start"),
    ("focus", "Focus", "Work and break rounds"),
    ("stopwatch", "Stopwatch", "Click to start and stop"),
    ("trash", "Recycle Bin", "Open or empty it"),
];

pub fn locale(what: u32) -> String {
    let mut b = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(None, what, Some(&mut b)) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}

impl Default for Config {
    fn default() -> Self {
        let mut items: Vec<String> = ["start", "search", "weather", "steam", "clock", "tools", "tray"].map(String::from).to_vec();
        if !crate::steam::here() {
            items.retain(|i| i != "steam");
        }
        Config {
            enabled: false,
            met: true,
            theme: "liquid".into(),
            icons: "theme".into(),
            size: 1.0,
            zoom: 1.45,
            blur: 1.0,
            all_screens: true,
            full_width: false,
            side: 1,
            fill: true,
            autohide: false,
            free: 0,
            seconds: true,
            h24: locale(LOCALE_ITIME) == "1",
            fahrenheit: locale(LOCALE_IMEASURE) == "1",
            hold: 1.0,
            previews: true,
            own_tab: true,
            own_notes: true,
            badges: true,
            city: city_from_timezone(),
            timer_min: 5,
            focus_min: 25,
            break_min: 50,
            clocks: vec![("NYC".into(), "Eastern Standard Time".into()), ("LON".into(), "GMT Standard Time".into()), ("TYO".into(), "Tokyo Standard Time".into())],
            items,
            pins: vec![],
            imported: false,
            own_start: true,
            start_pins: vec![],
            start_imported: false,
            recent: true,
            clips: false,
            clip_key: true,
            answers: 1,
            beat: true,
            updates: true,
            pause: 700.0,
            fly: 1,
            fly_ms: 520.0,
            fly_back: true,
            fly_back_ms: 420.0,
            fly_pace: 1,
            fly_bend: 1.0,
            custom: Default::default(),
            looks: vec![],
            version: 3,
        }
    }
}

// %LOCALAPPDATA%\Edgelume. The first versions had a folder next to the program, that one moves over
pub fn dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let near = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("data"))).unwrap_or_default();
        // tests stay in their own folder
        let home = std::env::var_os(if cfg!(any(debug_assertions, test)) { "EDGELUME_HOME" } else { "LOCALAPPDATA" }).filter(|h| !h.is_empty());
        let d = home.map(|h| settle(&near, &PathBuf::from(h).join("Edgelume"))).unwrap_or(near);
        let _ = std::fs::create_dir_all(&d);
        d
    })
    .clone()
}

// where the settings are from now on
fn settle(near: &Path, new: &Path) -> PathBuf {
    let ours = |d: &Path| std::fs::read(d.join("config.json")).ok().and_then(|s| serde_json::from_slice::<serde_json::Value>(&s).ok()).is_some_and(|v| v["theme"].is_string() && v["items"].is_array());
    // the folder could belong to another program
    if new.join("config.json").exists() || !ours(near) {
        return new.into();
    }
    // the bar and the settings can start at the same time
    let one = unsafe { CreateMutexW(None, false, windows::core::w!("EdgelumeMove")) }.ok();
    if let Some(m) = one {
        unsafe { WaitForSingleObject(m, 20_000) };
    }
    let mut at = new.to_path_buf();
    if !new.join("config.json").exists() && ours(near) {
        let _ = new.parent().map(std::fs::create_dir_all);
        // only works when nothing is there yet and it's the same disk
        if std::fs::rename(near, new).is_err() {
            if copy(near, new).is_ok() {
                let _ = std::fs::remove_dir_all(near);
            } else {
                // next time then, the old ones are still complete
                let _ = std::fs::remove_file(new.join("config.json"));
                at = near.into();
            }
        }
    }
    if let Some(m) = one {
        unsafe {
            let _ = ReleaseMutex(m);
            let _ = CloseHandle(m);
        }
    }
    at
}
// config.json goes last: once it's there, all the others are too
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    let mut last = None;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            // what the browser part keeps can be in use, and it makes a new one
            let r = copy(&e.path(), &t);
            if e.file_name() != "web" {
                r?;
            }
        } else if e.file_name() == "config.json" {
            last = Some((e.path(), t));
        } else {
            std::fs::copy(e.path(), t)?;
        }
    }
    if let Some((a, b)) = last {
        // never there half written
        let half = b.with_extension("half");
        std::fs::copy(a, &half)?;
        std::fs::rename(half, b)?;
    }
    Ok(())
}

// small lists the bar keeps for itself, next to the settings
pub fn read<T: DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read(dir().join(name)).ok().and_then(|s| serde_json::from_slice(&s).ok()).unwrap_or_default()
}
pub fn write<T: Serialize>(name: &str, v: &T) {
    let (f, t) = (dir().join(name), dir().join(format!("{name}.tmp")));
    if let Ok(s) = serde_json::to_string_pretty(v) {
        if std::fs::write(&t, s).is_ok() {
            let _ = std::fs::rename(&t, &f);
        }
    }
}

impl Config {
    pub fn load() -> Config {
        std::fs::read_to_string(dir().join("config.json")).ok().and_then(|s| serde_json::from_str::<Config>(&s).ok()).unwrap_or_else(Config::fresh).newer()
    }
    // the first start: the default widgets, and how they look
    pub fn fresh() -> Config {
        let mut c = Config { icons: "color".into(), met: false, ..Config::default() };
        for (k, v) in [("face.search", 1.0), ("face.weather", 2.0), ("face.clock", 1.0), ("coat.steam", 1.0), ("coat.tools", 1.0), ("icon.size", 31.0)] {
            c.custom.n.insert(k.into(), v);
        }
        c
    }
    // settings saved by the first version
    fn newer(mut self) -> Config {
        if self.version < 2 {
            self.version = 2;
            if self.hold == 3.0 {
                self.hold = 1.0;
            }
            self.items.iter_mut().filter(|i| *i == "claude").for_each(|i| *i = "ai:claude".into());
        }
        if self.version < 3 {
            self.version = 3;
            if !self.has("tools") {
                let at = |k: &str| self.items.iter().position(|i| i == k);
                let n = at("quick").map(|i| i + 1).or(at("tray")).unwrap_or(self.items.len());
                self.items.insert(n, "tools".into());
            }
        }
        self
    }

    pub fn save(&self) {
        write("config.json", self);
    }

    pub fn has(&self, w: &str) -> bool {
        self.items.iter().any(|i| i == w)
    }
}

// Windows knows the time zone, and its ICU library knows a city for it.
// Coordinates are looked up later by the weather service.
fn city_from_timezone() -> City {
    unsafe {
        let mut t = DYNAMIC_TIME_ZONE_INFORMATION::default();
        GetDynamicTimeZoneInformation(&mut t);
        let mut region = [0u16; 8];
        GetUserDefaultGeoName(&mut region);
        let r: Vec<u8> = region.iter().take_while(|c| **c != 0).map(|c| *c as u8).chain([0]).collect();
        let mut out = [0u16; 128];
        let mut err = UErrorCode(0);
        let n = ucal_getTimeZoneIDForWindowsID(t.TimeZoneKeyName.as_ptr(), -1, windows::core::PCSTR(r.as_ptr()), out.as_mut_ptr(), 128, &mut err);
        let mut name = String::from_utf16_lossy(&out[..n.clamp(0, 127) as usize]).rsplit('/').next().unwrap_or("").replace('_', " ");
        if name.is_empty() {
            // newer zones: "(UTC-06:00) Winnipeg, ..."
            let k = String::from_utf16_lossy(&t.TimeZoneKeyName);
            let k = windows::core::HSTRING::from(format!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Time Zones\\{}", k.trim_end_matches('\0')));
            let mut b = [0u16; 200];
            let mut len = 400u32;
            let _ = RegGetValueW(HKEY_LOCAL_MACHINE, &k, windows::core::w!("Display"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut len));
            let d = String::from_utf16_lossy(&b);
            name = d.trim_end_matches('\0').split(") ").nth(1).unwrap_or("London").split([',', '(']).next().unwrap_or("London").trim().to_string();
        }
        // some zones are named after a province
        for (p, c) in [("Manitoba", "Winnipeg"), ("Alberta", "Calgary"), ("British Columbia", "Vancouver"), ("Ontario", "Toronto"), ("Quebec", "Montreal")] {
            if name == p {
                name = c.into();
            }
        }
        City { name, lat: 0.0, lon: 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moves_in() {
        let top = std::env::temp_dir().join(format!("edgelume-move-{}", std::process::id()));
        let put = |f: PathBuf, s: &str| {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        let get = |f: PathBuf| std::fs::read_to_string(f).unwrap_or_default();
        let good = r#"{"theme": "moss", "items": []}"#;
        for (n, half) in [("fresh", false), ("half", true)] {
            let (near, new) = (top.join(n).join("data"), top.join(n).join("app").join("Edgelume"));
            put(near.join("config.json"), good);
            put(near.join("notes.json"), "mine");
            put(near.join("web").join("a").join("b.txt"), "deep");
            if half {
                put(new.join("error.txt"), "old");
            }
            assert_eq!(settle(&near, &new), new);
            assert_eq!((get(new.join("config.json")).as_str(), get(new.join("notes.json")).as_str(), get(new.join("web").join("a").join("b.txt")).as_str()), (good, "mine", "deep"));
            assert!(!near.exists());
            // later a second folder next to the program changes nothing
            put(near.join("config.json"), r#"{"theme": "paper", "items": []}"#);
            assert_eq!((settle(&near, &new), get(new.join("config.json"))), (new.clone(), good.to_string()));
            assert!(near.exists());
        }
        // somebody else's folder with the same name stays
        let (near, new) = (top.join("other").join("data"), top.join("other").join("app").join("Edgelume"));
        put(near.join("config.json"), r#"{"name": "a game"}"#);
        assert_eq!(settle(&near, &new), new);
        assert!(near.join("config.json").exists() && !new.exists());
        let _ = std::fs::remove_dir_all(top);
    }

    #[test]
    fn first_start() {
        let c = Config::fresh();
        let want = ["start", "search", "weather", "steam", "clock", "tools", "tray"];
        assert_eq!(c.items, want.into_iter().filter(|w| *w != "steam" || crate::steam::here()).collect::<Vec<_>>());
        assert_eq!((c.theme.as_str(), c.icons.as_str()), ("liquid", "color"));
        // they see the welcome screen, people who have used it for a while don't
        assert!(!c.met && serde_json::from_str::<Config>("{}").unwrap().met);
        // the names have to exist, or they are thrown away
        assert_eq!(c.custom.clone().clean(), c.custom);
    }

    #[test]
    fn old_settings() {
        let c = serde_json::from_str::<Config>(r#"{"hold": 3.0, "zoom": 1.2, "items": ["start", "claude", "tray"]}"#).unwrap().newer();
        assert_eq!((c.hold, c.zoom, c.items.join(" "), c.own_start), (1.0, 1.2, "start ai:claude tools tray".into(), true));
        assert!(c.custom.is_empty() && c.looks.is_empty());
        // three seconds picked on purpose stay
        let c = Config { hold: 3.0, ..c };
        assert_eq!(serde_json::from_str::<Config>(&serde_json::to_string(&c).unwrap()).unwrap().newer().hold, 3.0);
    }
}

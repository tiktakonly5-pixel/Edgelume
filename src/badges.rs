// How many new messages an app has. Windows doesn't tell other programs, so this comes from
// its notifications since it was last in front, and from the number chat apps put in their title
use crate::{apps, live, toast};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use windows::Win32::System::Com::*;

const CHATS: &[&str] = &["discord", "vesktop", "telegram", "whatsapp", "slack", "signal", "messenger", "viber", "teams", "skype", "element"];
const BROWSERS: &[&str] = &["brave.exe", "chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "vivaldi.exe", "waterfox.exe"];
// only in the title of a browser. The number YouTube shows there is not about messages
const SITES: &[&str] = &["whatsapp", "messenger", "discord", "telegram", "slack", "microsoft teams"];

// which app on the bar sent it, looked up once in the background
static KEYS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

fn key_of(aumid: &str) -> Option<String> {
    let mut m = KEYS.lock().unwrap();
    let m = m.get_or_insert_with(HashMap::new);
    if let Some(k) = m.get(aumid) {
        return k.clone();
    }
    m.insert(aumid.into(), None);
    let a = aumid.to_string();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let k = apps::pin_of("", &format!("shell:AppsFolder\\{a}")).key;
        if let Some(m) = KEYS.lock().unwrap().as_mut() {
            m.insert(a, Some(k));
        }
        live::poke();
    });
    None
}

fn number(s: &str) -> Option<u32> {
    s.trim_end_matches('+').parse().ok()
}

// Some(0) = something is new, but nobody knows how much
fn from_title(key: &str, title: &str) -> Option<u32> {
    let file = key.rsplit('\\').next().unwrap_or(key);
    let low = title.to_lowercase();
    if !CHATS.iter().any(|c| file.contains(c)) && !(BROWSERS.contains(&file) && SITES.iter().any(|s| low.contains(s))) {
        return None;
    }
    let t = low.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '(' && c != '•').trim_end();
    if let Some((n, _)) = t.strip_prefix('(').and_then(|r| r.split_once(')')) {
        return number(n).filter(|n| *n > 0);
    }
    // "Telegram (3)"
    if let Some(n) = t.strip_suffix(')').and_then(|r| r.rsplit_once('(')).and_then(|r| number(r.1)) {
        return Some(n).filter(|n| *n > 0);
    }
    // "general - 2 new items - Slack"
    if let Some(n) = t.split(" new item").next().filter(|r| r.len() < t.len()).and_then(|r| number(r.rsplit(' ').next()?)) {
        return Some(n).filter(|n| *n > 0);
    }
    t.starts_with('•').then_some(0)
}

pub struct Badges {
    from: u64,
    seen: HashMap<String, u64>,
    // app and how many, 0 = only a dot
    pub now: HashMap<String, u32>,
}

impl Badges {
    pub fn new() -> Badges {
        Badges { from: unix(), seen: HashMap::new(), now: HashMap::new() }
    }

    // bar = key and name of every app on it. True = something changed
    pub fn count(&mut self, on: bool, wins: &[apps::Win], bar: &[(String, String)], active: isize, flash: &HashSet<String>) -> bool {
        let mut new = HashMap::new();
        if let Some(w) = wins.iter().find(|w| w.hwnd == active) {
            self.seen.insert(w.key.clone(), unix());
        }
        if on {
            for k in flash {
                new.insert(k.clone(), 0);
            }
            let mut told: HashMap<String, u32> = HashMap::new();
            for t in toast::list().iter().filter(|t| t.at > self.from) {
                // some programs send under a name that Start doesn't know
                let k = key_of(&t.aumid).filter(|k| bar.iter().any(|b| b.0 == *k)).or_else(|| bar.iter().find(|b| !t.app.is_empty() && b.1.eq_ignore_ascii_case(&t.app)).map(|b| b.0.clone()));
                if let Some(k) = k.filter(|k| self.seen.get(k).is_none_or(|s| t.at > *s)) {
                    *told.entry(k).or_default() += 1;
                }
            }
            let titles = wins.iter().filter_map(|w| Some((w.key.clone(), from_title(&w.key, &w.title)?)));
            for (k, n) in told.into_iter().chain(titles) {
                let e = new.entry(k).or_insert(0);
                *e = (*e).max(n);
            }
        }
        let c = new != self.now;
        self.now = new;
        c
    }
}

fn unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn titles() {
        let d = "c:\\x\\discord.exe";
        for (k, t, n) in [
            (d, "(3) Discord | #general", Some(3)),
            (d, "Discord | #general", None),
            (d, "• Discord | #general", Some(0)),
            ("c:\\t\\telegram.exe", "Telegram (12)", Some(12)),
            ("c:\\t\\telegram.exe", "Telegram", None),
            ("c:\\s\\slack.exe", "general - Work - 2 new items - Slack", Some(2)),
            ("id:5319275a.whatsappdesktop_cv1g1gvanyjgm!app", "(1) WhatsApp", Some(1)),
            ("c:\\b\\brave.exe", "(5) WhatsApp - Brave", Some(5)),
            ("c:\\b\\brave.exe", "(9) ural mountains - YouTube - Brave", None),
            ("c:\\windows\\explorer.exe", "New folder (2)", None),
            ("c:\\n\\notepad.exe", "(1) Discord.txt", None),
        ] {
            assert_eq!(from_title(k, t), n, "{t}");
        }
    }
    #[test]
    fn a_flash_is_a_dot_until_it_can_be_turned_off() {
        let mut b = Badges::new();
        let f: HashSet<String> = ["steam".to_string()].into();
        assert!(b.count(true, &[], &[], 0, &f) && b.now["steam"] == 0);
        assert!(!b.count(true, &[], &[], 0, &f));
        assert!(b.count(false, &[], &[], 0, &f) && b.now.is_empty());
    }
}

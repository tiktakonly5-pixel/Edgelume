// Looks for a newer version on GitHub: after signing in, every 30 minutes, and when somebody is back at the PC
use crate::{ai::{self, unix}, live, toast::{self, Do}};
use serde_json::Value;
use std::{
    sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex, OnceLock},
    thread::Thread,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::ERROR_SUCCESS, Storage::Packaging::Appx::GetCurrentPackageFamilyName, UI::Shell::*};

const REPO: &str = "tiktakonly5-pixel/Edgelume";
const EVERY: u64 = 30 * 60;
// the same version again when somebody comes back, but not each time
const AGAIN: u64 = 4 * 3600;
// seconds it stays on the screen
pub const STAYS: f32 = 10.0;
// a new version is on GitHub first, the Store checks it for some days
const STORE: i64 = 3 * 86400;

static BACK: AtomicBool = AtomicBool::new(false);
static WHO: OnceLock<Thread> = OnceLock::new();
static PAGE: Mutex<String> = Mutex::new(String::new());

fn test(name: &str) -> Option<String> {
    if cfg!(debug_assertions) { std::env::var(name).ok() } else { None }
}

// the name Windows gave our package. Only there when it was installed from the Store
pub fn store() -> Option<String> {
    let (mut b, mut n) = ([0u16; 256], 256u32);
    let ok = unsafe { GetCurrentPackageFamilyName(&mut n, Some(windows::core::PWSTR(b.as_mut_ptr()))) } == ERROR_SUCCESS;
    ok.then(|| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)])).or_else(|| test("EDGELUME_FAMILY"))
}

// "v1.2.0" is newer than "1.2.0-beta.3", that one is newer than "1.2.0-beta.2"
type Ver = ([u32; 4], bool, u32);
fn version(s: &str) -> Option<Ver> {
    let s = &s[s.find(|c: char| c.is_ascii_digit())?..];
    let end = s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len());
    let mut v = [0; 4];
    for (i, p) in s[..end].split('.').filter(|p| !p.is_empty()).enumerate() {
        *v.get_mut(i)? = p.parse().ok()?;
    }
    let rest = s[end..].split('+').next().unwrap_or("");
    let n = rest.rsplit(|c: char| !c.is_ascii_digit()).find(|p| !p.is_empty()).and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((v, rest.is_empty(), n))
}

// the newest one in the list from GitHub that is newer than ours: its name and page
fn newer(list: &Value, ours: &str, store: bool, now: i64) -> Option<(String, String)> {
    let ours = version(ours)?;
    let r = list.as_array()?.iter().filter(|r| r["draft"] != true);
    let r = r.filter(|r| !store || r["published_at"].as_str().and_then(ai::stamp).is_some_and(|t| now - t >= STORE));
    let (v, r) = r.filter_map(|r| Some((version(r["tag_name"].as_str()?)?, r))).max_by_key(|r| r.0)?;
    let home = format!("https://github.com/{REPO}/");
    let page = r["html_url"].as_str().filter(|u| u.starts_with(&home)).map(String::from).unwrap_or(home + "releases");
    let tag = r["tag_name"].as_str()?;
    (v > ours).then(|| (tag[tag.find(|c: char| c.is_ascii_digit()).unwrap_or(0)..].to_string(), page))
}

// where a click goes: back to where this copy came from
fn place(store: Option<&str>, page: String) -> String {
    store.map(|f| format!("ms-windows-store://pdp/?PFN={f}")).unwrap_or(page)
}

// a game or a film is on the whole screen, or nobody is there
fn busy() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| [QUNS_NOT_PRESENT, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s))
}

pub fn work() {
    let from = test("EDGELUME_UPDATES");
    // tests don't ask GitHub
    if crate::dry_run() && from.is_none() {
        return;
    }
    let _ = WHO.set(std::thread::current());
    let list = from.unwrap_or(format!("https://api.github.com/repos/{REPO}/releases?per_page=10"));
    let wait = |s: u64| std::thread::park_timeout(Duration::from_millis(if crate::dry_run() { s * 10 } else { s * 1000 }));
    let mut said: Option<(String, Instant)> = None;
    let mut miss = 0;
    // the start of the PC comes first
    wait(20);
    loop {
        if BACK.swap(false, Relaxed) {
            // the network needs a moment
            std::thread::sleep(Duration::from_secs(5));
            if said.as_ref().is_some_and(|s| s.1.elapsed().as_secs() >= AGAIN) {
                said = None;
            }
        }
        let mut next = EVERY;
        if live::cfg().updates {
            let store = store();
            match live::ask(&list, "") {
                Ok(v) => {
                    miss = 0;
                    if let Some((name, page)) = newer(&v, env!("CARGO_PKG_VERSION"), store.is_some(), unix()).filter(|n| said.as_ref().is_none_or(|s| s.0 != n.0)) {
                        if busy() && !crate::dry_run() {
                            next = 60;
                        } else {
                            *PAGE.lock().unwrap() = place(store.as_deref(), page);
                            let text = format!("You have {}. Click to get the new one.", env!("CARGO_PKG_VERSION"));
                            toast::say(&format!("Edgelume {name} is here"), &text, &[if store.is_some() { "Open the Store" } else { "Open GitHub" }], "update", false);
                            said = Some((name, Instant::now()));
                        }
                    }
                }
                // no internet yet
                Err(0) if miss < 5 => {
                    miss += 1;
                    next = 60;
                }
                Err(_) => {}
            }
        }
        wait(next);
    }
}

// somebody unlocked the PC
pub fn back() {
    BACK.store(true, Relaxed);
    if let Some(t) = WHO.get() {
        t.unpark();
    }
}

pub fn answered(d: &Do) {
    if matches!(d, Do::Body | Do::Press(..)) {
        crate::apps::run(&PAGE.lock().unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn versions() {
        let order = ["0.9", "v1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.10", "1.0", "1.0.1", "Edgelume 1.2.0", "v1.10.0", "2"];
        for w in order.windows(2) {
            assert!(version(w[0]) < version(w[1]), "{w:?}");
        }
        assert_eq!((version("1.0"), version("beta"), version("1.0.0+5")), (version("v1.0.0"), None, version("1.0.0")));
    }
    #[test]
    fn which_one() {
        let r = |tag: &str, day: &str| json!({ "tag_name": tag, "draft": false, "published_at": format!("2026-12-{day}T10:00:00Z"), "html_url": format!("https://github.com/{REPO}/releases/tag/{tag}") });
        let now = ai::stamp("2026-12-28T10:00:00Z").unwrap();
        let get = |l: Value, store: bool| newer(&l, "1.0.0", store, now).map(|n| n.0);
        assert_eq!(get(json!([]), false), None);
        assert_eq!(get(json!({"message": "Not Found"}), false), None);
        assert_eq!(get(json!([r("v1.0.0", "01"), r("0.9.0", "02"), r("1.0.0-beta.4", "20")]), false), None);
        // the order in the list doesn't matter
        assert_eq!(get(json!([r("v1.0.9", "20"), r("v1.1.0", "10"), r("v1.0.0", "01")]), false).as_deref(), Some("1.1.0"));
        // the Store is behind
        let two = json!([r("v1.2.0", "27"), r("v1.1.0", "10")]);
        assert_eq!((get(two.clone(), false).as_deref(), get(two, true).as_deref()), (Some("1.2.0"), Some("1.1.0")));
        let mut d = r("v3.0.0", "01");
        d["draft"] = json!(true);
        assert_eq!(get(json!([d]), false), None);
        // only ever our own page
        let mut e = r("v2.0.0", "01");
        e["html_url"] = json!("https://github.com.example.com/x");
        assert_eq!(newer(&json!([e]), "1.0.0", false, now).unwrap().1, format!("https://github.com/{REPO}/releases"));
        assert!(store().is_none());
        let (_, page) = newer(&json!([r("v1.1.0", "10")]), "1.0.0", false, now).unwrap();
        assert_eq!(page, format!("https://github.com/{REPO}/releases/tag/v1.1.0"));
        assert_eq!((place(None, page.clone()), place(Some("A.B_c"), page.clone())), (page, "ms-windows-store://pdp/?PFN=A.B_c".into()));
    }
}

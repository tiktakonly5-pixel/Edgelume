// How much of each AI plan is used up.
// Claude and ChatGPT are read from their own tools on this PC, the others are asked with a key of the user
use crate::{config, geom::*, gfx::*, icons::*, live::*, logos::*, panel::*, theme::*, ui::*, widgets::*};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::*,
        Security::Cryptography::*,
        System::{SystemInformation::GetSystemTime, Time::*},
    },
};

#[derive(Clone, Copy, PartialEq)]
pub enum From {
    Claude,
    Codex,
    Key,
    Local,
}
pub struct Maker {
    pub id: &'static str,
    pub name: &'static str,
    pub logo: &'static str,
    pub from: From,
    pub note: &'static str,
    // where its own usage page is, and where keys are made
    pub page: &'static str,
    pub keys: &'static str,
}

pub const MAKERS: &[Maker] = &[
    Maker { id: "claude", name: "Claude", logo: CLAUDE, from: From::Claude, note: "Session and weekly limits, read from Claude Code on this PC", page: "https://claude.ai/settings/usage", keys: "" },
    Maker { id: "chatgpt", name: "ChatGPT", logo: OPENAI, from: From::Codex, note: "5-hour and weekly limits, read from Codex on this PC", page: "https://chatgpt.com/codex/settings/usage", keys: "" },
    Maker { id: "openrouter", name: "OpenRouter", logo: OPENROUTER, from: From::Key, note: "Credit left and what you spent this week", page: "https://openrouter.ai/activity", keys: "https://openrouter.ai/settings/keys" },
    Maker { id: "deepseek", name: "DeepSeek", logo: DEEPSEEK, from: From::Key, note: "Balance of your API account", page: "https://platform.deepseek.com/usage", keys: "https://platform.deepseek.com/api_keys" },
    Maker { id: "elevenlabs", name: "ElevenLabs", logo: ELEVEN, from: From::Key, note: "Credits used this month", page: "https://elevenlabs.io/app/usage", keys: "https://elevenlabs.io/app/settings/api-keys" },
    Maker { id: "kimi", name: "Kimi", logo: MOONSHOT, from: From::Key, note: "Balance of your Moonshot account", page: "https://platform.moonshot.ai/console/account", keys: "https://platform.moonshot.ai/console/api-keys" },
    Maker { id: "openai", name: "OpenAI API", logo: OPENAI, from: From::Key, note: "Spending this month, needs an admin key", page: "https://platform.openai.com/usage", keys: "https://platform.openai.com/settings/organization/admin-keys" },
    Maker { id: "anthropic", name: "Claude API", logo: ANTHROPIC, from: From::Key, note: "Spending this month, needs an admin key", page: "https://console.anthropic.com/usage", keys: "https://console.anthropic.com/settings/admin-keys" },
    Maker { id: "ollama", name: "Ollama", logo: OLLAMA, from: From::Local, note: "Models running on this PC", page: "", keys: "" },
];
pub fn maker(id: &str) -> Option<(usize, &'static Maker)> {
    MAKERS.iter().enumerate().find(|m| m.1.id == id)
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Mood {
    #[default]
    Loading,
    Fine,
    SignIn,
    NoKey,
    BadKey,
    Offline,
    Missing,
    // it answers, but there is nothing to show
    Empty,
}
impl Mood {
    pub fn short(self) -> &'static str {
        match self {
            Mood::Loading => "Loading",
            Mood::Fine => "",
            Mood::SignIn => "Sign in again",
            Mood::NoKey => "Add a key",
            Mood::BadKey => "Key refused",
            Mood::Offline => "No connection",
            Mood::Missing => "Not found",
            Mood::Empty => "Nothing yet",
        }
    }
    pub fn long(self, m: &Maker) -> &'static str {
        match (self, m.from) {
            (Mood::Loading, _) => "Asking for the numbers",
            (Mood::SignIn, _) => "Claude Code is signed out. Open it and sign in, the numbers come back on their own.",
            (Mood::NoKey, _) => "Add your key in the settings to see the numbers here.",
            (Mood::BadKey, _) => "The key was refused. Check it in the settings.",
            (Mood::Offline, From::Local) => "Ollama isn't running.",
            (Mood::Offline, _) => "No answer. Check your internet connection.",
            (Mood::Missing, From::Codex) => "Codex isn't on this PC, or wasn't used yet.",
            (Mood::Missing, _) => "Claude Code isn't on this PC.",
            (_, From::Claude) => "This account has no plan limits.",
            _ => "Nothing to show yet.",
        }
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Meter {
    pub name: String,
    // share of the limit, for things that have one
    pub used: Option<f32>,
    pub value: String,
    // when it starts over, unix time
    pub reset: i64,
}
impl Meter {
    fn bar(name: impl Into<String>, used: f32, reset: i64) -> Meter {
        Meter { name: name.into(), used: Some(used.clamp(0.0, 1.0)), value: String::new(), reset }
    }
    fn text(name: impl Into<String>, value: impl Into<String>) -> Meter {
        Meter { name: name.into(), value: value.into(), ..Default::default() }
    }
    // a limit that has started over in the meantime is empty again
    fn now(&self) -> (Option<f32>, i64) {
        if self.reset != 0 && self.reset <= unix() { (self.used.map(|_| 0.0), 0) } else { (self.used, self.reset) }
    }
    pub fn shown(&self) -> String {
        if !self.value.is_empty() {
            return self.value.clone();
        }
        self.now().0.map(|u| format!("{:.0}%", u * 100.0)).unwrap_or_default()
    }
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Report {
    pub mood: Mood,
    pub meters: Vec<Meter>,
    pub plan: String,
    pub at: i64,
}
impl Report {
    fn mood(mood: Mood) -> Report {
        Report { mood, at: unix(), ..Default::default() }
    }
    fn fine(meters: Vec<Meter>) -> Report {
        Report { mood: if meters.is_empty() { Mood::Empty } else { Mood::Fine }, meters, at: unix(), ..Default::default() }
    }
}

pub fn unix() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

// "2026-12-26T06:20:00+00:00" as unix time
pub fn stamp(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let days = days_since(y, m, d);
    let mut t = days * 86400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    if let Some(i) = s[19..].find(['+', '-']).map(|i| i + 19) {
        let off = n(i + 1, i + 3)? * 3600 + n(i + 4, i + 6).unwrap_or(0) * 60;
        t += if s.as_bytes()[i] == b'+' { -off } else { off };
    }
    Some(t)
}
pub fn days_since(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

pub fn local(t: i64) -> SYSTEMTIME {
    let v = (t + 11_644_473_600) as u64 * 10_000_000;
    let f = FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 };
    let (mut u, mut l) = Default::default();
    unsafe {
        let _ = FileTimeToSystemTime(&f, &mut u);
        let _ = SystemTimeToTzSpecificLocalTime(None, &u, &mut l);
    }
    l
}
fn clock(t: i64, h24: bool, short: bool) -> String {
    let s = local(t);
    let h = (s.wHour + 11) % 12 + 1;
    let half = if s.wHour < 12 { "AM" } else { "PM" };
    match (h24, short && s.wMinute == 0) {
        (true, _) => format!("{:02}:{:02}", s.wHour, s.wMinute),
        (_, true) => format!("{h}{half}"),
        _ if short => format!("{h}:{:02}", s.wMinute),
        _ => format!("{h}:{:02} {half}", s.wMinute),
    }
}
// for the tile: "2h 14m", later than a day: "Fri 1AM"
fn until(t: i64, h24: bool) -> String {
    let left = t - unix();
    match left {
        i64::MIN..=0 => String::new(),
        1..=3599 => format!("{}m", left / 60 + 1),
        3600..=86399 => format!("{}h {:02}m", left / 3600, left / 60 % 60),
        _ => format!("{} {}", DAYS[local(t).wDayOfWeek as usize], clock(t, h24, true)),
    }
}
fn until_long(t: i64, h24: bool) -> String {
    let left = t - unix();
    let at = clock(t, h24, false);
    match left {
        i64::MIN..=0 => String::new(),
        1..=3599 => format!("Starts over in {} min, at {at}", left / 60 + 1),
        3600..=86399 => format!("Starts over in {} h {} min, at {at}", left / 3600, left / 60 % 60),
        _ => format!("Starts over {} at {at}", ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][local(t).wDayOfWeek as usize]),
    }
}
fn money(v: f64, cur: &str) -> String {
    match cur.to_uppercase().as_str() {
        "USD" | "" => format!("${v:.2}"),
        "CNY" => format!("¥{v:.2}"),
        "EUR" => format!("€{v:.2}"),
        c => format!("{v:.2} {c}"),
    }
}
fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}

// keys: only this Windows user can open them

fn keyring() -> PathBuf {
    config::dir().join("ai-keys.json")
}
pub fn keys_at() -> SystemTime {
    when(&keyring())
}
fn ring() -> BTreeMap<String, String> {
    std::fs::read_to_string(keyring()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
pub fn lock(data: &[u8], open: bool) -> Option<Vec<u8>> {
    unsafe {
        let i = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as _ };
        let mut o = CRYPT_INTEGER_BLOB::default();
        if open { CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) } else { CryptProtectData(&i, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) }.ok()?;
        let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(o.pbData as _)));
        Some(v)
    }
}
pub fn key_of(id: &str) -> Option<String> {
    let s = ring().get(id)?.clone();
    let b: Option<Vec<u8>> = (0..s.len() / 2).map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
    String::from_utf8(lock(&b?, true)?).ok().filter(|k| !k.is_empty())
}
pub fn set_key(id: &str, key: &str) {
    let mut r = ring();
    r.remove(id);
    if !key.is_empty() {
        if let Some(b) = lock(key.as_bytes(), false) {
            r.insert(id.into(), b.iter().map(|b| format!("{b:02x}")).collect());
        }
    }
    if let Ok(s) = serde_json::to_string_pretty(&r) {
        let _ = std::fs::write(keyring(), s);
    }
}

// one provider, asked right now
pub fn read(m: &Maker) -> Report {
    match m.from {
        From::Claude => claude(),
        From::Codex => codex(),
        From::Local => ollama(),
        From::Key => match key_of(m.id) {
            None => Report::mood(Mood::NoKey),
            // a line break in a key would end up in the request
            Some(k) if k.chars().any(|c| c.is_control() || !c.is_ascii()) => Report::mood(Mood::BadKey),
            Some(k) => with_key(m.id, &k),
        },
    }
}

fn with_key(id: &str, k: &str) -> Report {
    let get = |url: &str| -> Result<Value, Mood> {
        let head = match id {
            "elevenlabs" => format!("xi-api-key: {k}\r\n"),
            "anthropic" => format!("x-api-key: {k}\r\nanthropic-version: 2023-06-01\r\n"),
            _ => format!("Authorization: Bearer {k}\r\n"),
        };
        ask(url, &head).map_err(|e| match e {
            401 | 403 => Mood::BadKey,
            0 => Mood::Offline,
            429 | 500.. => Mood::Offline,
            _ => Mood::Empty,
        })
    };
    let run = || -> Result<Vec<Meter>, Mood> {
        let t = unsafe { GetSystemTime() };
        let first = days_since(t.wYear as i64, t.wMonth as i64, 1) * 86400;
        Ok(match id {
            "openrouter" => openrouter(&get("https://openrouter.ai/api/v1/key")?, get("https://openrouter.ai/api/v1/credits").ok().as_ref()),
            "deepseek" => deepseek(&get("https://api.deepseek.com/user/balance")?),
            "elevenlabs" => elevenlabs(&get("https://api.elevenlabs.io/v1/user/subscription")?),
            "kimi" => kimi(&get("https://api.moonshot.ai/v1/users/me/balance")?),
            "openai" => openai(&get(&format!("https://api.openai.com/v1/organization/costs?start_time={first}&bucket_width=1d&limit=31"))?, t.wDay as usize),
            _ => anthropic(&get(&format!("https://api.anthropic.com/v1/organizations/cost_report?starting_at={:04}-{:02}-01T00:00:00Z&bucket_width=1d&limit=31", t.wYear, t.wMonth))?, t.wDay as usize),
        })
    };
    match run() {
        Ok(v) => Report::fine(v),
        Err(m) => Report::mood(m),
    }
}

fn openrouter(key: &Value, credits: Option<&Value>) -> Vec<Meter> {
    let k = &key["data"];
    let mut v = vec![];
    let all = credits.and_then(|c| Some((num(&c["data"]["total_credits"])?, num(&c["data"]["total_usage"])?)));
    if let Some((total, used)) = all.filter(|c| c.0 > 0.0) {
        v.push(Meter { value: money(total - used, ""), ..Meter::bar("Credit", (used / total) as f32, 0) });
    } else if let (Some(limit), Some(left)) = (num(&k["limit"]), num(&k["limit_remaining"])) {
        v.push(Meter { value: money(left, ""), ..Meter::bar("Limit", (1.0 - left / limit.max(0.01)) as f32, 0) });
    }
    for (f, n) in [("usage_weekly", "Week"), ("usage_daily", "Today"), ("usage_monthly", "Month")] {
        if let Some(x) = num(&k[f]) {
            v.push(Meter::text(n, money(x, "")));
        }
    }
    v
}
fn deepseek(v: &Value) -> Vec<Meter> {
    v["balance_infos"].as_array().into_iter().flatten().filter_map(|b| Some(Meter::text("Balance", money(num(&b["total_balance"])?, b["currency"].as_str().unwrap_or(""))))).collect()
}
fn elevenlabs(v: &Value) -> Vec<Meter> {
    let (Some(used), Some(all)) = (num(&v["character_count"]), num(&v["character_limit"])) else { return vec![] };
    let n = |x: f64| if x >= 10_000.0 { format!("{:.0}K", x / 1000.0) } else { format!("{x:.0}") };
    vec![Meter::bar("Credits", (used / all.max(1.0)) as f32, v["next_character_count_reset_unix"].as_i64().unwrap_or(0)), Meter::text("Left", format!("{} of {}", n((all - used).max(0.0)), n(all)))]
}
fn kimi(v: &Value) -> Vec<Meter> {
    num(&v["data"]["available_balance"]).map(|b| Meter::text("Balance", money(b, ""))).into_iter().collect()
}
// both answer day by day from the first of the month
fn by_day(days: &Value, day: usize, amount: impl Fn(&Value) -> f64) -> Vec<Meter> {
    let sums: Vec<f64> = days["data"].as_array().into_iter().flatten().map(|d| d["results"].as_array().into_iter().flatten().map(&amount).sum()).collect();
    vec![Meter::text("Month", money(sums.iter().sum(), "")), Meter::text("Today", money(sums.get(day - 1).copied().unwrap_or(0.0), ""))]
}
fn openai(v: &Value, day: usize) -> Vec<Meter> {
    by_day(v, day, |r| num(&r["amount"]["value"]).unwrap_or(0.0))
}
fn anthropic(v: &Value, day: usize) -> Vec<Meter> {
    // cents
    by_day(v, day, |r| num(&r["amount"]).unwrap_or(0.0) / 100.0)
}
fn ollama() -> Report {
    let Ok(v) = ask("http://127.0.0.1:11434/api/ps", "") else { return Report::mood(Mood::Offline) };
    let mut m: Vec<Meter> = v["models"].as_array().into_iter().flatten().map(|x| Meter::text(x["name"].as_str().unwrap_or("model").trim_end_matches(":latest"), format!("{:.1} GB", num(&x["size"]).unwrap_or(0.0) / 1.0e9))).collect();
    if m.is_empty() {
        let n = ask("http://127.0.0.1:11434/api/tags", "").ok().and_then(|t| t["models"].as_array().map(|a| a.len())).unwrap_or(0);
        m.push(Meter::text(if n == 1 { "1 model".into() } else { format!("{n} models") }, "asleep"));
    }
    Report::fine(m)
}

// files that fit a path with * in it
fn glob(p: &str) -> Vec<PathBuf> {
    let mut v = vec![PathBuf::new()];
    for part in p.split('\\') {
        if !part.contains('*') {
            v.iter_mut().for_each(|x| x.push(if part.ends_with(':') { format!("{part}\\") } else { part.into() }));
            continue;
        }
        let head = part.split('*').next().unwrap_or("").to_lowercase();
        v = v.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with(&head)).map(|e| e.path()).collect();
    }
    v.retain(|p| p.is_file());
    v
}
fn when(p: &Path) -> SystemTime {
    p.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn find_claude() -> Option<PathBuf> {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let (home, local, roam) = (env("USERPROFILE"), env("LOCALAPPDATA"), env("APPDATA"));
    let mut v = vec![];
    for p in [
        format!("{home}\\.local\\bin\\claude.exe"),
        format!("{roam}\\Claude\\claude-code\\*\\claude.exe"),
        format!("{local}\\Claude-Data\\*\\claude-code\\*\\*\\claude.exe"),
        format!("{local}\\Claude-Data\\*\\claude-code\\*\\claude.exe"),
        format!("{local}\\Packages\\Claude_*\\LocalCache\\Roaming\\Claude\\claude-code\\*\\claude.exe"),
        format!("{roam}\\npm\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe"),
    ] {
        v.extend(glob(&p));
    }
    v.extend(env("PATH").split(';').map(|d| Path::new(d).join("claude.exe")).filter(|p| p.is_file()));
    v.into_iter().max_by_key(|p| when(p))
}

// Claude Code has a report of its own limits. It costs nothing and no model runs
fn claude() -> Report {
    let Some(exe) = find_claude() else { return Report::mood(Mood::Missing) };
    let mut c = Command::new(exe);
    c.args(["-p", "/usage", "--output-format", "json", "--verbose", "--no-session-persistence", "--strict-mcp-config", "--settings", "{\"disableAllHooks\":true}", "--tools", ""]);
    for (k, _) in std::env::vars().filter(|v| v.0.to_uppercase().starts_with("CLAUDE")) {
        c.env_remove(k);
    }
    // no window, and politely in the background
    c.current_dir(config::dir()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000 | 0x4000);
    let Ok(mut p) = c.spawn() else { return Report::mood(Mood::Missing) };
    let mut out = p.stdout.take().unwrap();
    let r = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut out, &mut s);
        s
    });
    let from = Instant::now();
    while p.try_wait().ok().flatten().is_none() {
        if from.elapsed().as_secs() > 45 {
            let _ = p.kill();
            return Report::mood(Mood::Offline);
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    claude_limits(&serde_json::from_str(&r.join().unwrap_or_default()).unwrap_or(Value::Null))
}

fn dig<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(k).filter(|x| !x.is_null()).or_else(|| m.values().find_map(|x| dig(x, k))),
        Value::Array(a) => a.iter().find_map(|x| dig(x, k)),
        _ => None,
    }
}

fn claude_limits(v: &Value) -> Report {
    let limits = dig(v, "rate_limits").and_then(|r| r["limits"].as_array());
    let Some(limits) = limits.filter(|l| !l.is_empty()) else {
        let said = dig(v, "result").and_then(|r| r.as_str()).unwrap_or("").to_lowercase();
        return Report::mood(if ["log in", "login", "logged in", "authenticat", "expired"].iter().any(|w| said.contains(w)) {
            Mood::SignIn
        } else if v.is_null() {
            Mood::Offline
        } else {
            Mood::Empty
        });
    };
    let name = |k: &str| match k {
        "session" => "Session".to_string(),
        "weekly_all" => "Weekly".into(),
        k => k.split('_').filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" "),
    };
    let m = limits.iter().filter_map(|l| Some(Meter::bar(name(l["kind"].as_str().filter(|k| !k.is_empty() && k.is_ascii())?), num(&l["percent"])? as f32 / 100.0, l["resets_at"].as_str().and_then(stamp).unwrap_or(0))));
    Report::fine(m.collect())
}

// Codex writes the limits of the ChatGPT plan into the log of every chat
fn codex() -> Report {
    let home = std::env::var("CODEX_HOME").unwrap_or_else(|_| std::env::var("USERPROFILE").unwrap_or_default() + "\\.codex");
    let mut v = glob(&format!("{home}\\sessions\\*\\*\\*\\*"));
    v.retain(|p| p.extension().is_some_and(|e| e == "jsonl"));
    v.sort_by_key(|p| std::cmp::Reverse(when(p)));
    for p in v.iter().take(6) {
        if let Some(r) = last_limits(p).as_deref().and_then(codex_limits) {
            return r;
        }
    }
    Report::mood(Mood::Missing)
}
fn last_limits(p: &Path) -> Option<String> {
    use std::io::*;
    let mut f = std::fs::File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    // logs can be huge, the newest numbers are at the end
    for back in [1u64 << 19, 6 << 20] {
        f.seek(SeekFrom::Start(len.saturating_sub(back))).ok()?;
        let mut b = vec![];
        Read::by_ref(&mut f).take(back).read_to_end(&mut b).ok()?;
        let s = String::from_utf8_lossy(&b);
        if let Some(l) = s.lines().rev().find(|l| l.contains("\"rate_limits\":{") && l.starts_with('{')) {
            return Some(l.to_string());
        }
        if back >= len {
            break;
        }
    }
    None
}
fn codex_limits(line: &str) -> Option<Report> {
    let v: Value = serde_json::from_str(line).ok()?;
    let r = dig(&v, "rate_limits")?;
    let at = v["timestamp"].as_str().and_then(stamp).unwrap_or_else(unix);
    let mut m = vec![];
    for k in ["primary", "secondary"] {
        let l = &r[k];
        let Some(used) = num(&l["used_percent"]) else { continue };
        let name = match l["window_minutes"].as_i64().unwrap_or(0) {
            10_000..=10_100 => "Weekly".into(),
            w @ 1..=2879 => format!("{}-hour", (w + 30) / 60),
            w @ 2880.. => format!("{}-day", w / 1440),
            _ => "Limit".into(),
        };
        let reset = l["resets_at"].as_i64().or_else(|| Some(at + l["resets_in_seconds"].as_i64()?)).unwrap_or(0);
        m.push(Meter::bar(name, used as f32 / 100.0, reset));
    }
    let plan = r["plan_type"].as_str().unwrap_or("");
    let plan = plan.chars().next().map(|c| c.to_uppercase().collect::<String>() + &plan[c.len_utf8()..]).unwrap_or_default();
    Some(Report { plan, at, ..Report::fine(m) }).filter(|r| !r.meters.is_empty())
}

static NUDGE: Mutex<Vec<String>> = Mutex::new(vec![]);
static BUSY: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn refresh(id: &str) {
    if !crate::dry(&format!("ask {id} again")) {
        NUDGE.lock().unwrap().push(id.into());
    }
}
pub fn busy(id: &str) -> Option<Instant> {
    BUSY.lock().unwrap().as_ref().filter(|b| b.0 == id).map(|b| b.1)
}

// looks after all tiles that are on the bar
pub fn work() {
    if crate::testing() {
        return;
    }
    let mut due: HashMap<&str, (Instant, u64)> = HashMap::new();
    let mut keys = when(&keyring());
    loop {
        let k = when(&keyring());
        if k != keys {
            keys = k;
            due.retain(|id, _| maker(id).is_some_and(|m| m.1.from != From::Key));
        }
        let now = std::mem::take(&mut *NUDGE.lock().unwrap());
        for m in MAKERS {
            let old = LIVE.lock().unwrap().as_ref().and_then(|l| l.ai.get(m.id).cloned()).unwrap_or_default();
            if !wanted(&format!("ai:{}", m.id)) {
                due.remove(m.id);
                continue;
            }
            let over = old.meters.iter().any(|x| x.reset != 0 && x.reset <= unix() && x.reset > old.at);
            let asked = now.iter().any(|n| n == m.id);
            let wait = due.get(m.id).copied();
            if !asked && wait.is_some_and(|w| w.0 > Instant::now()) && !(over && wait.is_some_and(|w| w.1 > 60)) {
                continue;
            }
            *BUSY.lock().unwrap() = Some((m.id.into(), Instant::now()));
            poke();
            let mut new = read(m);
            *BUSY.lock().unwrap() = None;
            let same = new.meters == old.meters;
            // without a connection the last numbers are better than none
            if new.mood == Mood::Offline && old.mood == Mood::Fine && m.from != From::Local {
                new = old;
            }
            put(|l| drop(l.ai.insert(m.id.into(), new)));
            // the longer nothing changes, the less often it is asked
            let (low, high) = match m.from {
                From::Codex | From::Local => (20, 20),
                From::Claude => (180, 900),
                From::Key => (300, 1800),
            };
            let next = if same && !asked { (wait.map(|w| w.1).unwrap_or(low) * 2).min(high) } else { low };
            due.insert(m.id, (Instant::now() + Duration::from_secs(next), next));
        }
        std::thread::sleep(Duration::from_millis(700));
    }
}

// the light plate with the logo
pub fn badge(ui: &mut Ui, th: &Theme, m: &Maker, q: R, rad: f32) {
    plate(ui, th, m.logo, q, rad);
}
pub fn plate(ui: &mut Ui, th: &Theme, logo: &'static str, q: R, rad: f32) {
    let gray = C::hex(0x808080);
    ui.pen.fill2(q, rad, th.text.mix(gray, 0.35), th.text.mix(gray, 0.62));
    let c = C::hex(if th.light { 0xffffff } else { 0x161617 });
    // line drawings need some thickness
    if logo.starts_with(['#', '%']) { ui.pen.icon(logo, q.cx(), q.cy(), q.w * 0.62, c) } else { ui.pen.icon_w(logo, q.cx(), q.cy(), q.w * 0.6, 2.4, c) }
}

pub fn wide(m: &Maker, r: Option<&Report>) -> f32 {
    let bars = match r.filter(|r| r.mood != Mood::Loading) {
        Some(r) => r.mood == Mood::Fine && r.meters.iter().take(2).any(|m| m.used.is_some()),
        None => matches!(m.from, From::Claude | From::Codex) || m.id == "elevenlabs",
    };
    if bars { 252.0 } else { 172.0 }
}

pub fn tile(ui: &mut Ui, th: &Theme, m: &Maker, rep: Option<&Report>, h24: bool, k: u64, r: R) {
    let q = R::mid(r.x + 26.0, r.cy(), 32.0, 32.0);
    badge(ui, th, m, q, th.tr * 0.68);
    let none = Report::default();
    let rep = rep.unwrap_or(&none);
    let x = q.r() + 10.0;
    let end = r.r() - 13.0;
    let (a, b) = (r.cy() - 9.0, r.cy() + 9.0);
    if rep.mood != Mood::Fine {
        ui.pen.text_max(m.name, x, a, 11.5, 600, th.text, Al::L, end - x);
        ui.pen.text_max(rep.mood.short(), x, b, 11.0, 500, th.dim, Al::L, end - x);
        return;
    }
    let mut two: Vec<Meter> = rep.meters.iter().take(2).cloned().collect();
    if two.len() == 1 {
        two.insert(0, Meter::text(m.name, ""));
    }
    let bx = x + 53.0;
    let mid = end - 43.0;
    // both bars end at the same place, before the longer time
    let times: Vec<String> = two.iter().map(|v| until(v.now().1, h24)).collect();
    let tw = times.iter().map(|t| ui.pen.tw(t, 10.5, 500)).fold(0.0, f32::max);
    let stop = mid - if tw > 0.0 { tw.max(38.0) + 9.0 } else { 0.0 };
    for (i, v) in two.iter().enumerate() {
        let y = if i == 0 { a } else { b };
        let value = v.shown();
        let w = ui.pen.text(&value, end, y, 11.5, 600, th.text, Al::R);
        ui.pen.text_max(&v.name, x, y, 11.5, 600, th.text, Al::L, if v.used.is_some() { 51.0 } else { end - w - 8.0 - x });
        if let (Some(f), _) = v.now() {
            let f = ui.go(sub(k, 40 + i as u64), f, SOFT);
            ui.pen.text(&times[i], mid, y, 10.5, 500, th.dim, Al::R);
            full_bar(ui, th, R::new(bx, y - 1.75, stop.min(end - w - 8.0) - bx, 3.5), f);
        }
    }
}

// turns warm when there is not much left
fn full_bar(ui: &mut Ui, th: &Theme, b: R, f: f32) {
    let mut t = *th;
    if f > 0.88 && !th.bevel {
        t.accent = C::hex(if th.light { 0xe06c00 } else { 0xff9f43 });
    }
    bar(&ui.pen, &t, b, f);
}

pub fn tip(m: &Maker, r: Option<&Report>) -> String {
    match r {
        Some(r) if r.mood == Mood::Fine => format!("{} · {}", m.name, ago((unix() - r.at).max(0) as u64)),
        Some(r) if !r.mood.short().is_empty() => format!("{} · {}", m.name, r.mood.short().to_lowercase()),
        _ => m.name.into(),
    }
}

pub struct Usage {
    n: usize,
}
impl Usage {
    pub fn new(n: u8) -> Usage {
        Usage { n: (n as usize).min(MAKERS.len() - 1) }
    }
    fn tall(m: &Meter) -> f32 {
        match (m.used.is_some(), m.reset != 0) {
            (true, true) => 62.0,
            (true, false) => 46.0,
            _ => 34.0,
        }
    }
}

impl Panel for Usage {
    fn kind(&self) -> PopKind {
        PopKind::Ai(self.n as u8)
    }
    fn size(&mut self, ui: &Ui, sh: &crate::bar::Shared, _: f32) -> (f32, f32) {
        let m = &MAKERS[self.n];
        let r = sh.live.ai.get(m.id).cloned().unwrap_or_default();
        let body: f32 = if r.mood == Mood::Fine { r.meters.iter().map(Usage::tall).sum() } else { ui.pen.para(r.mood.long(m), 0.0, -4000.0, 280.0, 12.5, 500, th_none()) + 14.0 };
        let foot = if m.page.is_empty() && m.from != From::Key { 8.0 } else { 52.0 };
        (328.0, 78.0 + body + foot)
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut crate::bar::Shared, th: &Theme, r: R) -> Vec<Act> {
        let mut acts = vec![];
        let m = &MAKERS[self.n];
        let rep = sh.live.ai.get(m.id).cloned().unwrap_or_default();
        badge(ui, th, m, R::new(r.x + 16.0, r.y + 16.0, 40.0, 40.0), soft(th, 0.62));
        let x = r.x + 68.0;
        let n = ui.pen.text(m.name, x, r.y + 27.0, 15.0, 600, th.text, Al::L);
        if !rep.plan.is_empty() {
            ui.pen.text(&rep.plan, x + n + 7.0, r.y + 27.5, 11.5, 600, th.dim, Al::L);
        }
        let when = if rep.at == 0 { String::new() } else { format!("Updated {}", ago((unix() - rep.at).max(0) as u64)) };
        ui.pen.text(&when, x, r.y + 46.0, 11.5, 500, th.dim, Al::L);
        let c = (r.r() - 32.0, r.y + 36.0);
        if let Some(t) = busy(m.id) {
            waiting(ui, c.0, c.1, th.text, t);
        } else if knob(ui, th, id("ai-new"), RESTART, c.0, c.1, 34.0, 17.0, th.dim) {
            refresh(m.id);
        }
        let mut y = r.y + 74.0;
        let (x0, x1) = (r.x + 20.0, r.r() - 20.0);
        if rep.mood != Mood::Fine {
            ui.pen.para(rep.mood.long(m), x0, y, x1 - x0, 12.5, 500, th.dim);
        } else {
            for (i, v) in rep.meters.iter().enumerate() {
                let line = y + 13.0;
                let w = ui.pen.text(&v.shown(), x1, line, 13.0, 600, th.text, Al::R);
                ui.pen.text_max(&v.name, x0, line, 13.0, if v.used.is_some() { 600 } else { 500 }, if v.used.is_some() { th.text } else { th.dim }, Al::L, x1 - x0 - w - 12.0);
                if let (Some(f), reset) = v.now() {
                    let f = ui.go_from(sub(id("ai-m"), i as u64), 0.0, f, SOFT);
                    full_bar(ui, th, R::new(x0, y + 26.0, x1 - x0, 6.0), f);
                    if v.reset != 0 {
                        let t = if reset == 0 { "Started over".into() } else { until_long(reset, sh.cfg.h24) };
                        ui.pen.text_max(&t, x0, y + 45.0, 11.5, 500, th.dim, Al::L, x1 - x0);
                    }
                }
                y += Usage::tall(v);
            }
        }
        let foot = R::new(r.x + 8.0, r.b() - 43.0, r.w - 16.0, 36.0);
        let setup = matches!(rep.mood, Mood::NoKey | Mood::BadKey);
        if setup || !m.page.is_empty() {
            ui.pen.fill(R::new(r.x + 18.0, r.b() - 47.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
            if link(ui, th, id("ai-page"), foot, if setup { SLIDERS } else { WEB }, if setup { "Open the settings" } else { "Open the usage page" }) {
                acts.push(if setup { Act::Menu(crate::pops::MenuAct::Settings) } else { Act::Open(m.page) });
            }
        }
        acts
    }
}
fn th_none() -> C {
    C(0.0, 0.0, 0.0, 0.0)
}

pub fn demo() -> BTreeMap<String, Report> {
    let t = unix();
    let f = |m| Report { at: t - 70, ..Report::fine(m) };
    let b = |n: &str, u, v: &str| Meter { value: v.into(), ..Meter::bar(n, u, 0) };
    [
        ("claude", f(vec![Meter::bar("Session", 0.34, t + 8050), Meter::bar("Weekly", 0.58, t + 2 * 86400)])),
        ("chatgpt", Report { plan: "Plus".into(), ..f(vec![Meter::bar("5-hour", 0.40, t + 6300), Meter::bar("Weekly", 0.12, t + 4 * 86400)]) }),
        ("openrouter", f(vec![b("Credit", 0.38, "$12.40"), Meter::text("Week", "$3.18"), Meter::text("Today", "$0.42"), Meter::text("Month", "$7.60")])),
        ("deepseek", f(vec![Meter::text("Balance", "$8.21")])),
        ("elevenlabs", f(vec![Meter::bar("Credits", 0.93, t + 9 * 86400), Meter::text("Left", "7000 of 100K")])),
        ("kimi", Report::mood(Mood::NoKey)),
        ("openai", f(vec![Meter::text("Month", "$24.07"), Meter::text("Today", "$1.15")])),
        ("anthropic", Report::mood(Mood::BadKey)),
        ("ollama", f(vec![Meter::text("llama3.2:3b", "3.4 GB")])),
    ]
    .into_iter()
    .map(|(k, r)| (k.to_string(), r))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    // asks the real services on this PC: cargo test real_numbers -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_numbers() {
        for id in ["claude", "chatgpt", "ollama"] {
            let r = read(maker(id).unwrap().1);
            println!("{id}: {:?}", r.mood.short());
            r.meters.iter().for_each(|m| println!("  {} {} {}", m.name, m.shown(), until(m.reset, false)));
        }
    }
    #[test]
    fn times() {
        assert_eq!(stamp("1970-01-02T00:00:01Z"), Some(86401));
        assert_eq!(stamp("2026-12-26T06:20:00+00:00"), Some(1_798_266_000));
        assert_eq!(stamp("2026-12-26T06:20:00.123-05:30"), Some(1_798_266_000 + 19800));
        assert_eq!(stamp("soon"), None);
        let t = unix();
        assert_eq!(until(t + 8051, false), "2h 14m");
        assert_eq!(until(t - 5, false), "");
    }
    #[test]
    fn claude_report() {
        let v = json!([{"type": "system"}, {"type": "assistant", "usage_report": {"rate_limits": {"limits": [
            {"kind": "session", "percent": 41, "resets_at": "2099-12-26T06:20:00+00:00"}, {"kind": "weekly_all", "percent": 22, "resets_at": "2020-01-01T00:00:00+00:00"}, {"kind": "weekly_opus", "percent": 100, "resets_at": null}]}}}]);
        let r = claude_limits(&v);
        assert_eq!(r.mood, Mood::Fine);
        assert_eq!(r.meters.iter().map(|m| format!("{} {}", m.name, m.shown())).collect::<Vec<_>>(), ["Session 41%", "Weekly 0%", "Weekly Opus 100%"]);
        assert_eq!(claude_limits(&json!([{"type": "result", "result": "Please run /login"}])).mood, Mood::SignIn);
        assert_eq!(claude_limits(&json!([{"type": "result", "result": "Total cost: $0"}])).mood, Mood::Empty);
        assert_eq!(claude_limits(&Value::Null).mood, Mood::Offline);
    }
    #[test]
    fn codex_report() {
        let l = r#"{"timestamp":"2026-12-17T10:00:00.000Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":45.0,"window_minutes":300,"resets_at":4100000000},"secondary":{"used_percent":12.5,"window_minutes":10080,"resets_in_seconds":60},"plan_type":"plus"}}}"#;
        let r = codex_limits(l).unwrap();
        assert_eq!((r.plan.as_str(), r.meters[0].name.as_str(), r.meters[1].name.as_str()), ("Plus", "5-hour", "Weekly"));
        assert_eq!((r.meters[0].shown(), r.meters[1].reset), ("45%".into(), r.at + 60));
        assert!(codex_limits(r#"{"payload":{"rate_limits":{"primary":null}}}"#).is_none());
    }
    #[test]
    fn others() {
        let s = |v: Vec<Meter>| v.iter().map(|m| format!("{} {}", m.name, m.shown())).collect::<Vec<_>>().join(", ");
        let k = json!({"data": {"limit": 10, "limit_remaining": 4, "usage_daily": 0.5, "usage_weekly": 2, "usage_monthly": 6}});
        assert_eq!(s(openrouter(&k, None)), "Limit $4.00, Week $2.00, Today $0.50, Month $6.00");
        assert_eq!(s(openrouter(&k, Some(&json!({"data": {"total_credits": 20, "total_usage": 7.5}}))))[..13].to_string(), "Credit $12.50");
        assert_eq!(s(deepseek(&json!({"balance_infos": [{"currency": "CNY", "total_balance": "110.00"}]}))), "Balance ¥110.00");
        assert_eq!(s(elevenlabs(&json!({"character_count": 54120, "character_limit": 100000, "next_character_count_reset_unix": 0}))), "Credits 54%, Left 46K of 100K");
        assert_eq!(s(kimi(&json!({"data": {"available_balance": 49.58894}}))), "Balance $49.59");
        let d = |a: Value, b: Value| json!({"data": [{"results": [{"amount": a}]}, {"results": [{"amount": b}, {"amount": b}]}]});
        assert_eq!(s(openai(&d(json!({"value": 1.5}), json!({"value": 2})), 2)), "Month $5.50, Today $4.00");
        assert_eq!(s(anthropic(&d(json!("150"), json!("200.5")), 1)), "Month $5.51, Today $1.50");
    }
    #[test]
    fn locked_keys() {
        let b = lock(b"sk-secret", false).unwrap();
        assert!(!b.windows(6).any(|w| w == b"secret"));
        assert_eq!(lock(&b, true).unwrap(), b"sk-secret");
    }
}

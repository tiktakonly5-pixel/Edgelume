// Followers, players, prices: one number per tile, asked from the public address of each service.
// A tile is called "num:service:name", for example "num:github:torvalds"
use crate::{
    ai::{self, unix, Mood},
    bar::Shared,
    config,
    geom::*,
    gfx::*,
    icons::*,
    live::*,
    logos::*,
    panel::*,
    pops::MenuAct,
    steam,
    theme::*,
    ui::*,
    widgets::*,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
    time::{Duration, Instant},
};

pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    pub logo: &'static str,
    pub group: usize,
    pub what: &'static str,
    // what to type, empty = nothing, the key already says whose number it is
    pub hint: &'static str,
    pub how: &'static str,
    pub unit: &'static str,
    // what kind of key it needs and where to get one, empty = none
    pub key: &'static str,
    pub keys: &'static str,
    // what the key has to be able to do
    pub help: &'static str,
    pub every: u64,
}

pub const GROUPS: [&str; 4] = ["Followers", "Games", "Servers and money", "Your work"];
// the order they are shown in
pub const ORDER: [usize; 4] = [3, 0, 1, 2];
pub const WORK: usize = 3;

const NONE: Kind = Kind { id: "", name: "", logo: "", group: 0, what: "", hint: "", how: "", unit: "", key: "", keys: "", help: "", every: 600 };

pub const KINDS: &[Kind] = &[
    Kind { id: "youtube", name: "YouTube", logo: YOUTUBE, what: "Subscribers of a channel", hint: "@channel", how: "Name or link of the channel", unit: "subscribers", key: "Paste your YouTube Data API key", keys: "https://console.cloud.google.com/apis/library/youtube.googleapis.com", ..NONE },
    Kind { id: "instagram", name: "Instagram", logo: INSTAGRAM, what: "Followers of your account", how: "Shows the account your token belongs to", unit: "followers", key: "Paste your token", keys: "https://developers.facebook.com/docs/instagram-platform/instagram-api-with-instagram-login/get-started", ..NONE },
    Kind { id: "twitch", name: "Twitch", logo: TWITCH, what: "Live viewers and followers", hint: "channel", how: "Name or link of the channel", unit: "followers", key: "Client ID and secret, space between", keys: "https://dev.twitch.tv/console/apps", every: 120, ..NONE },
    Kind { id: "x", name: "X", logo: X_LOGO, what: "Followers of any account", hint: "@name", how: "Name or link of the account", unit: "followers", key: "Paste your bearer token", keys: "https://console.x.com", every: 3600, ..NONE },
    Kind { id: "threads", name: "Threads", logo: THREADS, what: "Followers of your account", how: "Shows the account your token belongs to", unit: "followers", key: "Paste your token", keys: "https://developers.facebook.com/docs/threads/get-started", ..NONE },
    Kind { id: "bluesky", name: "Bluesky", logo: BLUESKY, what: "Followers of any account", hint: "name.bsky.social", how: "Handle or link of the account", unit: "followers", ..NONE },
    Kind { id: "mastodon", name: "Mastodon", logo: MASTODON, what: "Followers of any account", hint: "name@server", how: "Full handle or link", unit: "followers", ..NONE },
    Kind { id: "github", name: "GitHub followers", logo: GITHUB, what: "Followers or stars", hint: "name or owner/project", how: "A person, or a project for its stars", unit: "followers", every: 900, ..NONE },
    Kind { id: "roblox", name: "Roblox profile", logo: ROBLOX, what: "Followers of a player", hint: "player name", how: "Name or link of the player", unit: "followers", ..NONE },
    Kind { id: "steamgame", name: "Steam game", logo: STEAM, group: 1, what: "Players online right now", hint: "game or store link", how: "Name of the game, or its store link", unit: "playing", every: 300, ..NONE },
    Kind { id: "steam", name: "Steam profile", logo: STEAM, group: 1, what: "Who is online and playing", hint: "name in the profile link", how: "Link of a public profile", every: 120, ..NONE },
    Kind { id: "robloxgame", name: "Roblox game", logo: ROBLOX, group: 1, what: "Players online right now", hint: "link of the game", how: "Paste the link of the game page", unit: "playing", every: 120, ..NONE },
    Kind { id: "minecraft", name: "Minecraft server", logo: CUBE, group: 1, what: "Players on a server", hint: "play.server.net", how: "Address of the server", unit: "playing", every: 300, ..NONE },
    Kind { id: "chess", name: "Chess.com", logo: PAWN, group: 1, what: "Your rating", hint: "player name", how: "Name of the player", unit: "rating", every: 1800, ..NONE },
    Kind { id: "lichess", name: "Lichess", logo: ROOK, group: 1, what: "Your rating", hint: "player name", how: "Name of the player", unit: "rating", every: 1800, ..NONE },
    Kind { id: "discord", name: "Discord server", logo: DISCORD, group: 2, what: "Members online", hint: "discord.gg/invite", how: "An invite link that doesn't run out", unit: "online", every: 300, ..NONE },
    Kind { id: "coin", name: "Coin price", logo: COIN, group: 2, what: "Bitcoin and others", hint: "BTC or ETH-EUR", how: "Short name of the coin", every: 120, ..NONE },
    Kind { id: "money", name: "Currency", logo: SWAP, group: 2, what: "Any one in another", hint: "USD EUR", how: "Two currencies", every: 3600, ..NONE },
    Kind { id: "number", name: "Any number", logo: HASH, group: 2, what: "From any web address", hint: "https://... field.name", how: "Address, a space, then the field", every: 300, ..NONE },
    Kind { id: "ghme", name: "GitHub", logo: GITHUB, group: WORK, what: "Reviews, checks and streak", how: "Shows the account your token belongs to", key: "Paste your token", keys: "https://github.com/settings/tokens/new?description=Edgelume&scopes=notifications,read:user", help: "A token with only \"notifications\" and \"read:user\" is enough. Add \"repo\" if your private projects should count too.", every: 300, ..NONE },
    Kind { id: "stripe", name: "Stripe", logo: STRIPE, group: WORK, what: "Revenue, day by day", how: "Shows the account your key belongs to", key: "Paste the rk_... key", keys: "https://dashboard.stripe.com/apikeys", help: "Make a restricted key and allow only \"Balance: Read\". Then it can look, but never move money.", every: 300, ..NONE },
    Kind { id: "supabase", name: "Supabase", logo: SUPABASE, group: WORK, what: "Users, size and health", hint: "name of the project", how: "Name or link of the project", unit: "users", key: "Paste your token", keys: "https://supabase.com/dashboard/account/tokens", help: "An access token of your account, not a key of the project. It needs to read projects and the database.", ..NONE },
    Kind { id: "searchconsole", name: "Search Console", logo: GOOGLE_SC, group: WORK, what: "Clicks from Google search", hint: "example.com", how: "Address of your website", unit: "clicks", key: "Path of the .json file", keys: "https://console.cloud.google.com/iam-admin/serviceaccounts", help: "Turn on the Search Console API, make a service account with a JSON key, and add its e-mail address as a user of your website in Search Console.", every: 3600, ..NONE },
    Kind { id: "resend", name: "Resend", logo: RESEND, group: WORK, what: "Sent, opened, bounced", how: "Shows the account your key belongs to", unit: "e-mails today", key: "Paste your API key (re_...)", keys: "https://resend.com/api-keys", help: "It has to be a key with full access, the ones for sending can't read anything.", every: 300, ..NONE },
    Kind { id: "leetcode", name: "LeetCode", logo: LEETCODE, group: WORK, what: "Solved, and your streak", hint: "user name", how: "Name or link of the profile", unit: "solved", every: 1800, ..NONE },
    Kind { id: "vercel", name: "Vercel", logo: VERCEL, group: WORK, what: "Is the newest version online", hint: "project or team/project", how: "Name of the project", key: "Paste your token", keys: "https://vercel.com/account/settings/tokens", help: "Any token of your account works. It tells you when a new version fails.", every: 120, ..NONE },
    Kind { id: "site", name: "Website check", logo: PULSE, group: WORK, what: "Tells you when a site is down", hint: "example.com", how: "Address of the website", unit: "ms", every: 180, ..NONE },
    Kind { id: "npm", name: "npm package", logo: NPM, group: WORK, what: "Downloads in the last week", hint: "name of the package", how: "Name or link of the package", unit: "downloads", every: 3600, ..NONE },
];

pub fn split(tile: &str) -> Option<(&'static Kind, &str)> {
    let (k, name) = tile.strip_prefix("num:")?.split_once(':')?;
    Some((KINDS.iter().find(|x| x.id == k)?, name))
}

// a line in the panel
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub name: String,
    pub value: String,
    pub link: String,
    pub bad: bool,
}
// one day in the chart
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar1 {
    pub name: String,
    pub value: f64,
    pub shown: String,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Count {
    pub value: f64,
    // instead of the plain number, for prices and states
    pub text: String,
    pub name: String,
    pub note: String,
    pub unit: String,
    pub link: String,
    // below the number on the tile, when the name says too little
    pub line: String,
    pub rows: Vec<Row>,
    pub bars: Vec<Bar1>,
    pub bars_of: String,
    // when this changes the user hears about it, with these words
    pub mark: String,
    #[serde(skip)]
    pub say: String,
    pub at: i64,
    // time and value, one every half hour
    pub hist: Vec<(i64, f64)>,
    #[serde(skip)]
    pub mood: Mood,
}

pub fn commas(v: f64) -> String {
    let s = format!("{:.0}", v.abs());
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if v <= -0.5 { format!("-{out}") } else { out }
}
pub fn short(v: f64) -> String {
    let a = v.abs();
    let cut = |x: f64, s: &str| {
        // never rounded up to a number that isn't reached yet
        let d = if x.abs() < 10.0 { 100.0 } else if x.abs() < 100.0 { 10.0 } else { 1.0 };
        format!("{}{s}", (x * d).trunc() / d)
    };
    match a {
        a if a < 10_000.0 && a.fract() == 0.0 => commas(v),
        a if a < 100.0 => format!("{v:.2}"),
        a if a < 10_000.0 => commas(v),
        a if a < 1.0e6 => cut(v / 1.0e3, "K"),
        a if a < 1.0e9 => cut(v / 1.0e6, "M"),
        _ => cut(v / 1.0e9, "B"),
    }
}
pub fn price(v: f64, cur: &str) -> String {
    let n = match v.abs() {
        a if a >= 1000.0 => commas(v),
        a if a >= 1.0 => format!("{v:.2}"),
        a if a >= 0.01 => format!("{v:.4}"),
        _ => format!("{v:.8}").trim_end_matches('0').trim_end_matches('.').into(),
    };
    match cur {
        "USD" => format!("${n}"),
        "EUR" => format!("€{n}"),
        "GBP" => format!("£{n}"),
        "JPY" => format!("¥{n}"),
        _ => format!("{n} {cur}"),
    }
}
fn midnight() -> i64 {
    let t = now();
    unix() - (t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64)
}

impl Count {
    pub fn shown(&self) -> String {
        if self.text.is_empty() { short(self.value) } else { self.text.clone() }
    }
    fn full(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        if self.value.fract() == 0.0 { commas(self.value) } else { format!("{:.2}", self.value) }
    }
    // how much it changed since some moment
    fn since(&self, t: i64) -> Option<f64> {
        let base = self.hist.iter().rev().find(|h| h.0 < t).or(self.hist.first())?;
        (base.0 < self.hist.last()?.0).then_some(self.value - base.1)
    }
    fn change(&self, t: i64) -> String {
        match self.since(t) {
            Some(d) if d != 0.0 && self.value != 0.0 && !self.text.is_empty() => {
                let p = d / (self.value - d) * 100.0;
                if p.is_finite() && p.abs() >= 0.01 { format!("{p:+.2}%") } else { String::new() }
            }
            Some(d) if d != 0.0 => format!("{}{}", if d > 0.0 { "+" } else { "" }, short(d)),
            _ => String::new(),
        }
    }
    fn note_down(&mut self) {
        let h = &mut self.hist;
        if h.len() > 1 && h[h.len() - 1].0 - h[h.len() - 2].0 < 1800 {
            h.pop();
        }
        h.push((self.at, self.value));
        // old times need less detail
        if h.len() > 800 {
            let half = h.len() / 2;
            *h = h[..half].iter().step_by(2).chain(&h[half..]).copied().collect();
        }
    }
}

pub fn why(k: &Kind, m: Mood) -> &'static str {
    match (m, k.id) {
        (Mood::Missing, "steamgame") => "Not found. Paste the link of its store page",
        (Mood::Missing, "steam") => "Not found. Is the profile public?",
        (Mood::Missing, "discord") => "This invite doesn't work anymore",
        (Mood::Missing, "searchconsole") => "Not found, or the e-mail address of the key isn't a user there yet",
        (Mood::Missing, "supabase" | "vercel") => "This account has no project with that name",
        (Mood::Missing, "number") => "There is no number in that field",
        (Mood::Missing, _) => "Not found. Check the name",
        (Mood::NoKey, _) => "Add your key first",
        (Mood::BadKey, _) => "The key was refused",
        (Mood::Offline, _) => "No answer. Try again in a moment",
        _ => "Nothing to show yet",
    }
}

// asking

pub fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~@".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

// a link, "@name" or plain name -> only the part that counts
pub fn clean(kind: &str, s: &str) -> String {
    let s = s.trim();
    if kind == "number" {
        return s.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    if kind == "site" {
        let s = s.split('#').next().unwrap_or("").trim_end_matches('/');
        let there = s.starts_with("https://") || s.starts_with("http://");
        return if !s.contains('.') && !s.contains("localhost") || s.contains(char::is_whitespace) { String::new() } else if there { s.into() } else { format!("https://{s}") };
    }
    let s = s.strip_prefix("sc-domain:").unwrap_or(s);
    let s = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
    let s = s.trim_start_matches("www.").split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let p: Vec<&str> = s.split('/').collect();
    let link = p.len() > 1 && p[0].contains('.');
    let after = |w: &str| p.iter().position(|x| x.eq_ignore_ascii_case(w)).and_then(|i| p.get(i + 1)).map(|s| s.to_string());
    let last = p.last().unwrap_or(&"").trim_start_matches('@').to_string();
    let first = p.get(1).unwrap_or(&"").trim_start_matches('@').to_string();
    match kind {
        "searchconsole" => p[0].to_lowercase(),
        "supabase" if link => after("project").unwrap_or_default(),
        "supabase" => s.into(),
        "vercel" if link => p[1..].iter().take(2).copied().collect::<Vec<_>>().join("/"),
        "vercel" => s.into(),
        "npm" if link => after("package").map(|a| if a.starts_with('@') { format!("{a}/{}", after(&a).unwrap_or_default()) } else { a }).unwrap_or_default(),
        "npm" => s.to_lowercase(),
        "leetcode" if link => after("u").unwrap_or(first),
        "github" if link => p[1..].iter().take(2).copied().collect::<Vec<_>>().join("/"),
        "github" => s.into(),
        "mastodon" if link => format!("{first}@{}", p[0]),
        "mastodon" => s.trim_start_matches('@').into(),
        "youtube" if link => after("channel").unwrap_or(first),
        "steamgame" if link => after("app").unwrap_or_default(),
        "steamgame" => s.into(),
        "roblox" if link => after("users").map(|n| format!("user {n}")).unwrap_or_default(),
        "robloxgame" if link => after("games").unwrap_or_default(),
        "bluesky" if link => after("profile").unwrap_or_default(),
        "bluesky" if !last.contains('.') && !last.is_empty() => format!("{last}.bsky.social"),
        "steam" | "discord" | "roblox" | "chess" | "lichess" => last,
        "coin" => {
            let v: Vec<String> = s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_uppercase()).collect();
            match &v[..] {
                [a] => format!("{a}-USD"),
                [a, b, ..] => format!("{a}-{b}"),
                _ => String::new(),
            }
        }
        "money" => {
            let v: Vec<String> = s.split(|c: char| !c.is_alphabetic()).filter(|w| w.len() == 3).map(|w| w.to_uppercase()).collect();
            if v.len() == 2 { v.join("-") } else { String::new() }
        }
        _ if link => first,
        _ => last,
    }
}

// games people ask for most, so nobody has to look up their number
const GAMES: &[(&str, u32)] = &[
    ("counter-strike 2", 730),
    ("cs2", 730),
    ("csgo", 730),
    ("dota 2", 570),
    ("team fortress 2", 440),
    ("tf2", 440),
    ("pubg", 578080),
    ("apex legends", 1172470),
    ("gta v", 271590),
    ("gta 5", 271590),
    ("rust", 252490),
    ("elden ring", 1245620),
    ("baldur's gate 3", 1086940),
    ("stardew valley", 413150),
    ("terraria", 105600),
    ("garry's mod", 4000),
    ("left 4 dead 2", 550),
    ("warframe", 230410),
    ("rainbow six siege", 359550),
    ("cyberpunk 2077", 1091500),
    ("the witcher 3", 292030),
    ("war thunder", 236390),
    ("dead by daylight", 381210),
    ("phasmophobia", 739630),
    ("lethal company", 1966720),
    ("helldivers 2", 553850),
    ("wallpaper engine", 431960),
    ("unturned", 304930),
    ("path of exile", 238960),
    ("dayz", 221100),
    ("arma 3", 107410),
    ("civilization vi", 289070),
    ("marvel rivals", 2767030),
    ("overwatch 2", 2357570),
];

// "cs2" -> "730"
pub fn settle(tile: &str) -> String {
    let Some((k, name)) = split(tile) else { return tile.into() };
    if k.id != "steamgame" || name.parse::<u32>().is_ok() {
        return tile.into();
    }
    let low = name.to_lowercase();
    let n = GAMES.iter().find(|g| g.0 == low).map(|g| g.1).or_else(|| steam::id_of(name)).or_else(|| GAMES.iter().find(|g| low.len() > 3 && g.0.starts_with(&low)).map(|g| g.1));
    n.map(|n| format!("num:steamgame:{n}")).unwrap_or(tile.into())
}

pub fn key_id(k: &Kind) -> String {
    format!("num-{}", k.id)
}

pub fn read(tile: &str) -> Count {
    let Some((k, name)) = split(tile) else { return Count { mood: Mood::Missing, ..Default::default() } };
    let key = if k.key.is_empty() { String::new() } else { ai::key_of(&key_id(k)).unwrap_or_default() };
    if !k.key.is_empty() && key.is_empty() {
        return Count { mood: Mood::NoKey, ..Default::default() };
    }
    let mood = match number(k, name, &key) {
        Ok(c) => return Count { mood: Mood::Fine, at: unix(), ..c },
        // the server is there, but knows nothing about it
        Err(200 | 400 | 404 | 410 | 422) => Mood::Missing,
        Err(401 | 403) if !key.is_empty() => Mood::BadKey,
        Err(_) => Mood::Offline,
    };
    Count { mood, ..Default::default() }
}

pub type Out = std::result::Result<Count, u32>;

pub fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
pub fn num(v: &Value) -> std::result::Result<f64, u32> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).ok_or(200)
}

fn number(k: &Kind, name: &str, key: &str) -> Out {
    let n = enc(name);
    let get = |url: String| ask(&url, "");
    match k.id {
        "youtube" => {
            let who = if name.starts_with("UC") && name.len() == 24 { format!("id={n}") } else { format!("forHandle={n}") };
            youtube(&ask(&format!("https://youtube.googleapis.com/youtube/v3/channels?part=statistics,snippet&{who}"), &format!("X-goog-api-key: {key}"))?, &n)
        }
        "instagram" => instagram(&get(format!("https://graph.instagram.com/v27.0/me?fields=user_id,username,followers_count&access_token={}", enc(key)))?),
        "threads" => {
            let v = get(format!("https://graph.threads.net/v1.0/me/threads_insights?metric=followers_count&access_token={}", enc(key)))?;
            Ok(Count { value: num(&v["data"][0]["total_value"]["value"])?, name: "Threads".into(), link: "https://www.threads.com".into(), ..Default::default() })
        }
        "x" => {
            let v = ask(&format!("https://api.x.com/2/users/by/username/{n}?user.fields=public_metrics"), &format!("Authorization: Bearer {key}"))?;
            Ok(Count { value: num(&v["data"]["public_metrics"]["followers_count"])?, name: text(&v["data"]["name"]), link: format!("https://x.com/{n}"), ..Default::default() })
        }
        "twitch" => twitch(&n, key),
        "bluesky" => {
            let v = get(format!("https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor={n}"))?;
            Ok(Count { value: num(&v["followersCount"])?, name: Some(text(&v["displayName"])).filter(|s| !s.is_empty()).unwrap_or(name.into()), link: format!("https://bsky.app/profile/{n}"), ..Default::default() })
        }
        "mastodon" => {
            let (who, host) = name.split_once('@').ok_or(404u32)?;
            let v = get(format!("https://{}/api/v1/accounts/lookup?acct={}", enc(host), enc(who)))?;
            Ok(Count { value: num(&v["followers_count"])?, name: Some(text(&v["display_name"])).filter(|s| !s.is_empty()).unwrap_or(who.into()), link: format!("https://{}/@{}", enc(host), enc(who)), ..Default::default() })
        }
        "github" => github(&get(match name.split_once('/') {
            Some((a, b)) => format!("https://api.github.com/repos/{}/{}", enc(a), enc(b)),
            None => format!("https://api.github.com/users/{n}"),
        })?),
        "roblox" => {
            let id = match name.strip_prefix("user ") {
                Some(i) => i.parse::<u64>().map_err(|_| 404u32)?,
                None => {
                    let body = serde_json::json!({ "usernames": [name], "excludeBannedUsers": true }).to_string();
                    let b = load("https://users.roblox.com/v1/usernames/users", "Content-Type: application/json", Some(&body))?;
                    serde_json::from_slice::<Value>(&b).map_err(|_| 200u32)?["data"][0]["id"].as_u64().ok_or(404u32)?
                }
            };
            let v = get(format!("https://friends.roblox.com/v1/users/{id}/followers/count"))?;
            Ok(Count { value: num(&v["count"])?, name: if name.starts_with("user ") { "Roblox".into() } else { name.into() }, link: format!("https://www.roblox.com/users/{id}/profile"), ..Default::default() })
        }
        "robloxgame" => {
            let place = name.parse::<u64>().map_err(|_| 404u32)?;
            let u = get(format!("https://apis.roblox.com/universes/v1/places/{place}/universe"))?["universeId"].as_u64().ok_or(404u32)?;
            roblox_game(&get(format!("https://games.roblox.com/v1/games?universeIds={u}"))?, place)
        }
        "steamgame" => {
            let id = name.parse::<u32>().map_err(|_| 404u32)?;
            let v = get(format!("https://api.steampowered.com/ISteamUserStats/GetNumberOfCurrentPlayers/v1/?appid={id}"))?;
            let name = steam::read().games.into_iter().find(|g| g.id == id).map(|g| g.name).or_else(|| GAMES.iter().find(|g| g.1 == id).map(|g| title_case(g.0))).unwrap_or(format!("Game {id}"));
            Ok(Count { value: num(&v["response"]["player_count"])?, name, link: format!("https://store.steampowered.com/app/{id}"), ..Default::default() })
        }
        "steam" => {
            let page = format!("https://steamcommunity.com/{}/{n}", if name.len() == 17 && name.parse::<u64>().is_ok() { "profiles" } else { "id" });
            steam_profile(&String::from_utf8_lossy(&load(&format!("{page}/?xml=1"), "", None)?), page)
        }
        "minecraft" => minecraft(&get(format!("https://api.mcsrvstat.us/3/{}", name.split(':').map(enc).collect::<Vec<_>>().join(":")))?, name),
        "chess" => {
            let v = get(format!("https://api.chess.com/pub/player/{}/stats", n.to_lowercase()))?;
            rating(&[("Rapid", &v["chess_rapid"]["last"]["rating"]), ("Blitz", &v["chess_blitz"]["last"]["rating"]), ("Bullet", &v["chess_bullet"]["last"]["rating"]), ("Daily", &v["chess_daily"]["last"]["rating"])], name, format!("https://www.chess.com/member/{n}"))
        }
        "lichess" => {
            let v = get(format!("https://lichess.org/api/user/{n}"))?;
            let p = &v["perfs"];
            // a rating nobody played for is only a guess
            let of = |k: &str| if p[k]["games"].as_u64().unwrap_or(0) > 0 { p[k]["rating"].clone() } else { Value::Null };
            rating(&[("Rapid", &of("rapid")), ("Blitz", &of("blitz")), ("Bullet", &of("bullet")), ("Classical", &of("classical"))], name, format!("https://lichess.org/@/{n}"))
        }
        "discord" => discord(&get(format!("https://discord.com/api/v10/invites/{n}?with_counts=true"))?, &n),
        "coin" => {
            let v = get(format!("https://api.coinbase.com/v2/prices/{n}/spot"))?;
            let (p, (a, b)) = (num(&v["data"]["amount"])?, name.split_once('-').ok_or(404u32)?);
            Ok(Count { value: p, text: price(p, b), name: a.into(), link: format!("https://www.coinbase.com/converter/{}/{}", enc(&a.to_lowercase()), enc(&b.to_lowercase())), ..Default::default() })
        }
        "money" => {
            let (a, b) = name.split_once('-').ok_or(404u32)?;
            let v = get(format!("https://api.frankfurter.dev/v2/rate/{}/{}", enc(a), enc(b)))?;
            let p = num(&v["rate"])?;
            Ok(Count { value: p, text: price(p, b), name: format!("1 {a}"), link: "https://frankfurter.dev".into(), ..Default::default() })
        }
        "number" => {
            let (url, path) = name.split_once(' ').unwrap_or((name, ""));
            if !url.starts_with("https://") && !url.starts_with("http://") {
                return Err(404);
            }
            // a bare address needs a slash at the end
            let full = if url.matches('/').count() < 3 { format!("{url}/") } else { url.into() };
            let mut c = any(&load(&full, "", None)?, path)?;
            c.link = full;
            Ok(c)
        }
        id => crate::work::ask_one(id, name, key),
    }
}

fn title_case(s: &str) -> String {
    s.split(' ').map(|w| if w.len() <= 4 && ["cs2", "gta", "tf2", "pubg", "dayz", "v", "vi", "csgo"].contains(&w) { w.to_uppercase() } else { w[..1].to_uppercase() + &w[1..] }).collect::<Vec<_>>().join(" ")
}

fn youtube(v: &Value, n: &str) -> Out {
    let c = v["items"].get(0).ok_or(404u32)?;
    let link = if n.starts_with("UC") && n.len() == 24 { format!("https://www.youtube.com/channel/{n}") } else { format!("https://www.youtube.com/@{n}") };
    Ok(Count { value: num(&c["statistics"]["subscriberCount"])?, name: text(&c["snippet"]["title"]), note: num(&c["statistics"]["viewCount"]).map(|v| format!("{} views", short(v))).unwrap_or_default(), link, ..Default::default() })
}
fn instagram(v: &Value) -> Out {
    // the answer comes with or without a list around it
    let v = v["data"].get(0).unwrap_or(v);
    let n = text(&v["username"]);
    Ok(Count { value: num(&v["followers_count"])?, link: format!("https://www.instagram.com/{}", enc(&n)), name: n, ..Default::default() })
}
fn github(v: &Value) -> Out {
    let page = |p: String| format!("https://github.com/{}", p.split('/').map(enc).collect::<Vec<_>>().join("/"));
    if let Ok(s) = num(&v["stargazers_count"]) {
        return Ok(Count { value: s, name: text(&v["name"]), unit: "stars".into(), note: format!("{} forks", short(num(&v["forks_count"]).unwrap_or(0.0))), link: page(text(&v["full_name"])), ..Default::default() });
    }
    Ok(Count { value: num(&v["followers"])?, name: text(&v["login"]), link: page(text(&v["login"])), ..Default::default() })
}
fn roblox_game(v: &Value, place: u64) -> Out {
    let g = v["data"].get(0).ok_or(404u32)?;
    Ok(Count { value: num(&g["playing"])?, name: text(&g["name"]), note: format!("{} visits", short(num(&g["visits"]).unwrap_or(0.0))), link: format!("https://www.roblox.com/games/{place}"), ..Default::default() })
}
fn minecraft(v: &Value, name: &str) -> Out {
    if v["online"] != true {
        return Ok(Count { text: "Offline".into(), name: name.into(), link: "https://mcsrvstat.us".into(), ..Default::default() });
    }
    Ok(Count { value: num(&v["players"]["online"])?, name: name.into(), note: format!("Room for {}", short(num(&v["players"]["max"]).unwrap_or(0.0))), link: format!("https://mcsrvstat.us/server/{}", enc(name)), ..Default::default() })
}
fn discord(v: &Value, n: &str) -> Out {
    Ok(Count { value: num(&v["approximate_presence_count"])?, name: text(&v["guild"]["name"]), note: format!("{} members", short(num(&v["approximate_member_count"]).unwrap_or(0.0))), link: format!("https://discord.gg/{n}"), ..Default::default() })
}
fn rating(all: &[(&str, &Value)], name: &str, link: String) -> Out {
    let v: Vec<(&str, f64)> = all.iter().filter_map(|a| Some((a.0, num(a.1).ok()?))).collect();
    let (a, r) = *v.first().ok_or(200u32)?;
    let note = v[1..].iter().map(|b| format!("{} {:.0}", b.0, b.1)).collect::<Vec<_>>().join(" · ");
    Ok(Count { value: r, name: name.into(), unit: format!("in {}", a.to_lowercase()), note, link, ..Default::default() })
}
fn tag(s: &str, t: &str) -> Option<String> {
    let v = s.split_once(&format!("<{t}>"))?.1.split_once(&format!("</{t}>"))?.0.trim();
    let v = v.strip_prefix("<![CDATA[").and_then(|v| v.strip_suffix("]]>")).unwrap_or(v);
    Some(v.trim().into())
}
fn steam_profile(s: &str, link: String) -> Out {
    let name = tag(s, "steamID").ok_or(404u32)?;
    let state = tag(s, "onlineState").unwrap_or_default();
    let game = tag(s, "gameName").filter(|g| state == "in-game" && !g.is_empty());
    let on = state == "online" || state == "in-game";
    let note = if game.is_some() { "Playing right now" } else { "" };
    Ok(Count { value: on as u32 as f64, text: game.unwrap_or(if on { "Online" } else { "Offline" }.into()), name, note: note.into(), link, ..Default::default() })
}
fn any(b: &[u8], path: &str) -> Out {
    let v: Value = serde_json::from_slice(b).map_err(|_| 200u32)?;
    let mut at = &v;
    for p in path.split('.').filter(|p| !p.is_empty()) {
        at = p.parse::<usize>().ok().and_then(|i| at.get(i)).or_else(|| at.get(p)).ok_or(200u32)?;
    }
    Ok(Count { value: num(at)?, name: path.rsplit('.').next().filter(|p| !p.is_empty()).unwrap_or("Number").into(), ..Default::default() })
}

fn twitch(n: &str, key: &str) -> Out {
    // the pass works for weeks, so it is kept
    static PASS: Mutex<Option<(String, String)>> = Mutex::new(None);
    let (id, secret) = key.split_once(char::is_whitespace).map(|k| (k.0.trim(), k.1.trim())).ok_or(401u32)?;
    let old = PASS.lock().unwrap().clone().filter(|p| p.0 == key).map(|p| p.1);
    let fresh = old.is_none();
    let pass = match old {
        Some(p) => p,
        None => {
            let b = load("https://id.twitch.tv/oauth2/token", "Content-Type: application/x-www-form-urlencoded", Some(&format!("client_id={}&client_secret={}&grant_type=client_credentials", enc(id), enc(secret)))).map_err(|e| if e == 400 { 401 } else { e })?;
            let p = text(&serde_json::from_slice::<Value>(&b).map_err(|_| 401u32)?["access_token"]);
            *PASS.lock().unwrap() = Some((key.into(), p.clone()));
            p
        }
    };
    let get = |p: &str| ask(&format!("https://api.twitch.tv/helix/{p}"), &format!("Authorization: Bearer {pass}\r\nClient-Id: {id}"));
    let u = get(&format!("users?login={n}")).inspect_err(|e| {
        if *e == 401 && !fresh {
            *PASS.lock().unwrap() = None;
        }
    })?;
    let u = u["data"].get(0).ok_or(404u32)?;
    let live = get(&format!("streams?user_login={n}")).ok().and_then(|v| num(&v["data"][0]["viewer_count"]).ok());
    let all = get(&format!("channels/followers?broadcaster_id={}", enc(&text(&u["id"])))).ok().and_then(|v| num(&v["total"]).ok());
    let c = Count { name: text(&u["display_name"]), link: format!("https://www.twitch.tv/{n}"), ..Default::default() };
    Ok(match (live, all) {
        (Some(l), a) => Count { value: l, unit: "watching live".into(), note: a.map(|a| format!("{} followers", short(a))).unwrap_or_default(), ..c },
        (None, Some(a)) => Count { value: a, note: "Not live".into(), ..c },
        _ => Count { text: "Not live".into(), ..c },
    })
}

// tokens from Meta run out after 60 days unless they are renewed in time
fn renew(k: &Kind) {
    let (url, kind) = match k.id {
        "instagram" => ("https://graph.instagram.com/refresh_access_token", "ig_refresh_token"),
        "threads" => ("https://graph.threads.net/refresh_access_token", "th_refresh_token"),
        _ => return,
    };
    let (id, day) = (key_id(k), format!("{}-day", key_id(k)));
    let last: i64 = ai::key_of(&day).and_then(|s| s.parse().ok()).unwrap_or(0);
    if last == 0 {
        return ai::set_key(&day, &unix().to_string());
    }
    if unix() - last < 7 * 86400 {
        return;
    }
    if let Some(old) = ai::key_of(&id) {
        if let Ok(v) = ask(&format!("{url}?grant_type={kind}&access_token={}", enc(&old)), "") {
            let new = text(&v["access_token"]);
            if !new.is_empty() {
                ai::set_key(&id, &new);
                ai::set_key(&day, &unix().to_string());
            }
        }
    }
}

// keeping them fresh

static NUDGE: Mutex<Vec<String>> = Mutex::new(vec![]);
static BUSY: Mutex<Option<(String, Instant)>> = Mutex::new(None);
const FILE: &str = "counts.json";

pub fn saved() -> BTreeMap<String, Count> {
    let mut all: BTreeMap<String, Count> = config::read(FILE);
    all.values_mut().for_each(|c| c.mood = Mood::Fine);
    all
}
fn busy(tile: &str) -> Option<Instant> {
    BUSY.lock().unwrap().as_ref().filter(|b| b.0 == tile).map(|b| b.1)
}

// what is shown after an answer: without a connection the last number is better than none
fn blend(old: Option<&Count>, mut new: Count) -> Count {
    let Some(old) = old else {
        if new.mood == Mood::Fine {
            new.note_down();
        }
        return new;
    };
    match new.mood {
        Mood::Fine => {
            new.hist = old.hist.clone();
            new.note_down();
            new
        }
        Mood::Offline if old.at != 0 => Count { mood: Mood::Fine, ..old.clone() },
        m => Count { mood: m, ..old.clone() },
    }
}

pub fn work() {
    if crate::testing() {
        return;
    }
    let mut all = saved();
    put(|l| l.counts = all.clone());
    let mut due: HashMap<String, Instant> = HashMap::new();
    let mut keys = ai::keys_at();
    loop {
        let k = ai::keys_at();
        if k != keys {
            keys = k;
            due.retain(|t, _| split(t).is_some_and(|s| s.0.key.is_empty()));
        }
        let asked = std::mem::take(&mut *NUDGE.lock().unwrap());
        for t in cfg().items.iter().filter(|i| i.starts_with("num:")) {
            let Some((k, _)) = split(t) else { continue };
            if !asked.contains(t) && due.get(t).is_some_and(|d| *d > Instant::now()) {
                continue;
            }
            *BUSY.lock().unwrap() = Some((t.clone(), Instant::now()));
            poke();
            renew(k);
            let new = read(t);
            *BUSY.lock().unwrap() = None;
            let wait = match new.mood {
                Mood::Fine => k.every,
                Mood::Offline => 60,
                _ => 1800,
            };
            due.insert(t.clone(), Instant::now() + Duration::from_secs(wait));
            let good = new.mood == Mood::Fine;
            let c = blend(all.get(t), new);
            if all.get(t).is_some_and(|o| good && o.at != 0 && !o.mark.is_empty() && o.mark != c.mark && !c.mark.is_empty() && !c.say.is_empty()) {
                crate::toast::say(&c.say, k.name, &[], "news", false);
            }
            all.insert(t.clone(), c.clone());
            put(|l| drop(l.counts.insert(t.clone(), c)));
            if good {
                let keep: BTreeMap<&String, &Count> = all.iter().filter(|a| a.1.at != 0 && a.1.at > unix() - 90 * 86400).collect();
                config::write(FILE, &keep);
            }
        }
        std::thread::sleep(Duration::from_millis(900));
    }
}

// drawing

pub fn tile(ui: &mut Ui, th: &Theme, key: &str, c: Option<&Count>, id: u64, r: R) {
    let Some((k, name)) = split(key) else { return };
    let q = R::mid(r.x + 26.0, r.cy(), 32.0, 32.0);
    ai::plate(ui, th, k.logo, q, th.tr * 0.68);
    let (x, end) = (q.r() + 10.0, r.r() - 12.0);
    let (a, b) = (r.cy() - 8.5, r.cy() + 9.5);
    let Some(c) = c.filter(|c| c.at != 0) else {
        let m = c.map(|c| c.mood).unwrap_or_default();
        ui.pen.text_max(k.name, x, a, 11.5, 600, th.text, Al::L, end - x);
        ui.pen.text_max(m.short(), x, b, 11.0, 500, th.dim, Al::L, end - x);
        return;
    };
    let s = c.shown();
    if s.chars().any(|c| c.is_ascii_digit()) && ui.pen.tw(&s, 14.0, 600) < end - x {
        let w = ui.roll(sub(id, 50), &s, x, a, 14.0, 600, th.text);
        let d = match k.id {
            "ghme" => "waiting".into(),
            "supabase" | "leetcode" | "site" => unit(k, c).to_string(),
            _ => c.change(midnight()),
        };
        if !d.is_empty() && x + w + 7.0 + ui.pen.tw(&d, 10.5, 600) <= end {
            ui.pen.text(&d, x + w + 7.0, a + 0.5, 10.5, 600, th.dim, Al::L);
        }
    } else {
        ui.pen.text_max(&s, x, a, 13.0, 600, th.text, Al::L, end - x);
    }
    let low = if c.mood != Mood::Fine { c.mood.short() } else if !c.line.is_empty() { &c.line } else if c.name.is_empty() { name } else { &c.name };
    ui.pen.text_max(low, x, b, 11.0, 500, th.dim, Al::L, end - x);
}

pub fn unit<'a>(k: &'a Kind, c: &'a Count) -> &'a str {
    if !c.unit.is_empty() { &c.unit } else if c.text.is_empty() { k.unit } else { "" }
}

pub fn tip(key: &str, c: Option<&Count>) -> Option<String> {
    let (k, _) = split(key)?;
    Some(match c.filter(|c| c.at != 0) {
        Some(c) => format!("{} {} · {}", c.full(), unit(k, c), k.name).replace("  ", " "),
        None => k.name.into(),
    })
}

pub struct Card {
    key: String,
}
impl Card {
    pub fn new(key: &str) -> Card {
        Card { key: key.into() }
    }
}
const CHART: f32 = 92.0;
const BARS: f32 = 104.0;
const LINE: f32 = 27.0;

impl Card {
    // how tall the part below the big number is
    fn low(c: &Count) -> f32 {
        if c.rows.is_empty() && c.bars.is_empty() {
            return if c.hist.len() > 1 { CHART } else { 26.0 };
        }
        c.rows.len() as f32 * LINE + 6.0 + if c.bars.is_empty() { 0.0 } else { BARS }
    }
}

impl Panel for Card {
    fn kind(&self) -> PopKind {
        PopKind::Num(id(&self.key))
    }
    fn size(&mut self, _: &Ui, sh: &Shared, _: f32) -> (f32, f32) {
        let c = sh.live.counts.get(&self.key).cloned().unwrap_or_default();
        let body = if c.at == 0 { 34.0 } else { 40.0 + if c.note.is_empty() && c.mood == Mood::Fine { 0.0 } else { 20.0 } + Card::low(&c) };
        (if c.rows.is_empty() { 320.0 } else { 348.0 }, 78.0 + body + 56.0)
    }
    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let mut acts = vec![];
        let Some((k, name)) = split(&self.key) else { return acts };
        let c = sh.live.counts.get(&self.key).cloned().unwrap_or_default();
        ai::plate(ui, th, k.logo, R::new(r.x + 16.0, r.y + 16.0, 40.0, 40.0), soft(th, 0.62));
        let x = r.x + 68.0;
        let who = if c.name.is_empty() { if name.is_empty() { k.name } else { name } } else { &c.name };
        ui.pen.text_max(who, x, r.y + 27.0, 15.0, 600, th.text, Al::L, r.r() - 56.0 - x);
        let when = ago((unix() - c.at).max(0) as u64);
        let when = if c.at == 0 { k.name.to_string() } else if who == k.name { format!("Asked {when}") } else { format!("{} · {when}", k.name) };
        ui.pen.text_max(&when, x, r.y + 46.0, 11.5, 500, th.dim, Al::L, r.r() - 56.0 - x);
        let p = (r.r() - 32.0, r.y + 36.0);
        if let Some(t) = busy(&self.key) {
            waiting(ui, p.0, p.1, th.text, t);
        } else if knob(ui, th, id("num-new"), RESTART, p.0, p.1, 34.0, 17.0, th.dim) {
            NUDGE.lock().unwrap().push(self.key.clone());
        }
        let (x0, x1) = (r.x + 20.0, r.r() - 20.0);
        let mut y = r.y + 78.0;
        if c.at == 0 {
            ui.pen.para(why(k, c.mood), x0, y, x1 - x0, 12.5, 500, th.dim);
        } else {
            let w = ui.pen.text_max(&c.full(), x0, y + 14.0, 27.0, 600, th.text, Al::L, x1 - x0);
            ui.pen.text_max(unit(k, &c), x0 + w + 8.0, y + 18.5, 13.0, 500, th.dim, Al::L, x1 - x0 - w - 8.0);
            y += 40.0;
            if !c.note.is_empty() || c.mood != Mood::Fine {
                let bad = c.mood != Mood::Fine;
                ui.pen.text_max(if bad { why(k, c.mood) } else { &c.note }, x0, y + 5.0, 12.5, 500, if bad { red(th) } else { th.dim }, Al::L, x1 - x0);
                y += 20.0;
            }
            if !c.rows.is_empty() || !c.bars.is_empty() {
                if !c.bars.is_empty() {
                    bars(ui, th, &c.bars, &c.bars_of, R::new(x0, y, x1 - x0, BARS));
                    y += BARS;
                }
                for (i, l) in c.rows.iter().enumerate() {
                    let q = R::new(r.x + 10.0, y + i as f32 * LINE, r.w - 20.0, LINE);
                    let kr = sub(id("num-row"), i as u64);
                    let to = !l.link.is_empty();
                    let h = if to { glow(ui, th, kr, q, soft(th, 0.6)) } else { 0.0 };
                    let ink = if l.bad { red(th) } else { th.text };
                    let vw = ui.pen.tw(&l.value, 12.5, 600).min(q.w * 0.6);
                    ui.pen.text_max(&l.name, x0, q.cy(), 12.5, 500, th.dim.mix(th.text, h), Al::L, x1 - x0 - vw - 14.0);
                    ui.pen.text_max(&l.value, x1, q.cy(), 12.5, 600, ink, Al::R, q.w * 0.6);
                    if to && ui.clicked(kr) {
                        acts.push(Act::Menu(MenuAct::Run(l.link.clone())));
                    }
                }
            } else if c.hist.len() > 1 {
                self.chart(ui, th, &c, R::new(x0, y + 10.0, x1 - x0, CHART - 40.0));
                let day = c.change(midnight());
                let week = c.change(unix() - 7 * 86400);
                let ly = y + CHART - 14.0;
                ui.pen.text(&format!("Today {}", if day.is_empty() { "no change" } else { &day }), x0, ly, 11.5, 500, th.dim, Al::L);
                if unix() - c.hist[0].0 > 86400 && !week.is_empty() {
                    ui.pen.text(&format!("Week {week}"), x1, ly, 11.5, 500, th.dim, Al::R);
                }
            } else {
                ui.pen.text("A chart grows here over the next hours", x0, y + 8.0, 11.5, 500, th.dim, Al::L);
            }
        }
        ui.pen.fill(R::new(r.x + 18.0, r.b() - 47.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
        let foot = R::new(r.x + 8.0, r.b() - 43.0, r.w - 16.0, 36.0);
        let setup = c.link.is_empty() || matches!(c.mood, Mood::NoKey | Mood::BadKey);
        if link(ui, th, id("num-page"), foot, if setup { SLIDERS } else { WEB }, if setup { "Open the settings" } else { "Open the page" }) {
            acts.push(Act::Menu(if setup { MenuAct::Settings } else { MenuAct::Run(c.link.clone()) }));
        }
        acts
    }
}

// a bar for every day. The one under the mouse says what it is
fn bars(ui: &mut Ui, th: &Theme, v: &[Bar1], of: &str, r: R) {
    let most = v.iter().map(|b| b.value).fold(0.0, f64::max).max(1.0e-9);
    let step = r.w / v.len() as f32;
    let b = R::new(r.x, r.y + 24.0, r.w, r.h - 24.0 - 14.0);
    let mut at = None;
    for (i, d) in v.iter().enumerate() {
        let k = sub(id("num-bar"), i as u64);
        ui.hit(k, R::new(b.x + step * i as f32, b.y, step, b.h));
        let h = ui.hover(k);
        if ui.over(k) {
            at = Some(d);
        }
        let grow = ui.go_from(sub(k, 1), 0.0, (d.value.max(0.0) / most) as f32, SOFT);
        let tall = (b.h * grow).max(2.0);
        let w = (step - 2.0).clamp(1.5, 14.0);
        let q = R::new(b.x + step * (i as f32 + 0.5) - w / 2.0, b.b() - tall, w, tall);
        let c = if d.value > 0.0 { th.accent.a(0.72 + 0.28 * h) } else { th.track.a(0.8 + 0.6 * h) };
        ui.pen.fill(q, if th.bevel { 0.0 } else { (w * 0.32).min(tall / 2.0) }, c);
    }
    let (a, s) = match at {
        Some(d) => (d.name.clone(), d.shown.clone()),
        None => (format!("{of}, last {} days", v.len()), String::new()),
    };
    ui.pen.text(&a, r.x, r.y + 8.0, 11.5, 500, th.dim, Al::L);
    ui.pen.text(&s, r.r(), r.y + 8.0, 11.5, 600, th.text, Al::R);
}

// as wide as the tile of this service
pub fn wide(key: &str) -> f32 {
    if split(key).is_some_and(|s| s.0.group == WORK) { 168.0 } else { 148.0 }
}

impl Card {
    fn chart(&self, ui: &mut Ui, th: &Theme, c: &Count, r: R) {
        // evenly spread over time, no matter when it was asked
        let h = &c.hist[c.hist.len().saturating_sub(336)..];
        let (t0, t1) = (h[0].0 as f64, (h[h.len() - 1].0 as f64).max(h[0].0 as f64 + 1.0));
        let n = h.len().clamp(2, 48);
        let mut i = 0;
        let v: Vec<f64> = (0..n)
            .map(|k| {
                let t = t0 + (t1 - t0) * k as f64 / (n - 1) as f64;
                while i + 1 < h.len() && h[i + 1].0 as f64 <= t + 0.5 {
                    i += 1;
                }
                h[i].1
            })
            .collect();
        let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |a, b| (a.0.min(*b), a.1.max(*b)));
        let v: Vec<f32> = v.iter().map(|x| if hi > lo { 0.08 + 0.84 * ((x - lo) / (hi - lo)) as f32 } else { 0.5 }).collect();
        let c = th.accent;
        ui.pen.spark(r, &v, 1.8, c, c.a(0.22));
        ui.pen.dot(r.r(), r.b() - r.h * v[v.len() - 1], 3.0, c);
    }
}

// made-up accounts for tests and previews
pub fn demo() -> BTreeMap<String, Count> {
    let t = unix();
    let c = |value: f64, name: &str, note: &str, step: f64| {
        let hist = (0..60).map(|i| (t - 40 - (59 - i) * 9000, (value - step * (59 - i) as f64 + step * 2.0 * (i as f64 * 0.7).sin()).round())).chain([(t - 40, value)]).collect();
        Count { value, name: name.into(), note: note.into(), at: t - 40, hist, mood: Mood::Fine, link: "https://example.com".into(), ..Default::default() }
    };
    let bad = |mood| Count { mood, ..Default::default() };
    [
        ("num:youtube:example", c(1_243_812.0, "Example Channel", "88.2M views", 410.0)),
        ("num:instagram:", c(12_480.0, "example.photos", "", 9.0)),
        ("num:github:example/tool", Count { unit: "stars".into(), ..c(9_412.0, "tool", "310 forks", 3.0) }),
        ("num:steamgame:730", c(1_104_220.0, "Counter-Strike 2", "", 900.0)),
        ("num:robloxgame:1", c(48_312.0, "Example Obby", "2.1B visits", 150.0)),
        ("num:discord:example", Count { hist: vec![], ..c(1_830.0, "Example Server", "21.4K members", 1.0) }),
        ("num:coin:BTC-USD", Count { text: "$96,412".into(), ..c(96_412.0, "BTC", "", 60.0) }),
        ("num:steam:friend", Count { text: "Portal 2".into(), hist: vec![], ..c(1.0, "a friend", "Playing right now", 0.0) }),
        ("num:x:example", bad(Mood::BadKey)),
        ("num:bluesky:nobody", bad(Mood::Missing)),
    ]
    .into_iter()
    .map(|(k, c)| (k.to_string(), c))
    .chain(crate::work::demo())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn names() {
        for (k, typed, want) in [
            ("youtube", "https://www.youtube.com/@example", "example"),
            ("youtube", "https://youtube.com/channel/UCabc", "UCabc"),
            ("youtube", "@example", "example"),
            ("github", "https://github.com/rust-lang/rust/issues", "rust-lang/rust"),
            ("github", "torvalds", "torvalds"),
            ("mastodon", "https://mastodon.social/@Gargron", "Gargron@mastodon.social"),
            ("mastodon", "@a@b.org", "a@b.org"),
            ("bluesky", "https://bsky.app/profile/bsky.app", "bsky.app"),
            ("bluesky", "@somebody", "somebody.bsky.social"),
            ("steamgame", "https://store.steampowered.com/app/730/CounterStrike_2/", "730"),
            ("steamgame", "Dota 2", "Dota 2"),
            ("steam", "https://steamcommunity.com/id/somebody/", "somebody"),
            ("roblox", "https://www.roblox.com/users/1/profile", "user 1"),
            ("robloxgame", "https://www.roblox.com/games/920587237/Adopt-Me?x=1", "920587237"),
            ("discord", "https://discord.gg/abcDEF", "abcDEF"),
            ("discord", "discord.com/invite/abc", "abc"),
            ("twitch", "https://www.twitch.tv/somebody", "somebody"),
            ("x", "https://x.com/somebody/status/1", "somebody"),
            ("coin", "btc", "BTC-USD"),
            ("coin", "eth/eur", "ETH-EUR"),
            ("money", "usd to eur", "USD-EUR"),
            ("money", "usd", ""),
            ("minecraft", "play.example.net:25565", "play.example.net:25565"),
            ("number", " https://a.b/c.json   x.y ", "https://a.b/c.json x.y"),
            ("searchconsole", "https://www.Example.com/shop", "example.com"),
            ("searchconsole", "sc-domain:example.com", "example.com"),
            ("supabase", "https://supabase.com/dashboard/project/abcdef/auth/users", "abcdef"),
            ("supabase", "My App", "My App"),
            ("vercel", "https://vercel.com/team/app/settings", "team/app"),
            ("vercel", "app", "app"),
            ("npm", "https://www.npmjs.com/package/@types/node", "@types/node"),
            ("npm", "react", "react"),
            ("leetcode", "https://leetcode.com/u/somebody/", "somebody"),
            ("leetcode", "https://leetcode.com/somebody", "somebody"),
            ("site", "example.com/", "https://example.com"),
            ("site", "http://localhost:3000/a", "http://localhost:3000/a"),
            ("site", "hello", ""),
        ] {
            assert_eq!(clean(k, typed), want, "{k} {typed}");
        }
        assert_eq!(settle("num:steamgame:cs2"), "num:steamgame:730");
        assert_eq!(split("num:number:https://a.b/c x").unwrap().1, "https://a.b/c x");
        assert!(split("num:nothing:x").is_none() && split("clock").is_none());
        let mut ids: Vec<_> = KINDS.iter().map(|k| k.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), KINDS.len());
    }
    #[test]
    fn numbers() {
        let s: Vec<String> = [0.0, 999.0, 9999.0, 12_480.0, 999_999.0, 1_249_999.0, 2_100_000_000.0, 0.923, -1500.0].map(short).to_vec();
        assert_eq!(s, ["0", "999", "9,999", "12.4K", "999K", "1.24M", "2.1B", "0.92", "-1,500"]);
        assert_eq!((price(96412.3, "USD"), price(0.9231, "EUR"), price(0.00001234, "USD"), price(3.5, "CHF")), ("$96,412".into(), "€0.9231".into(), "$0.00001234".into(), "3.50 CHF".into()));
        assert_eq!(title_case("gta v"), "GTA V");
    }
    #[test]
    fn answers() {
        let y = youtube(&json!({"items": [{"snippet": {"title": "T"}, "statistics": {"subscriberCount": "1200", "viewCount": "5000000"}}]}), "t").unwrap();
        assert_eq!((y.value, y.name.as_str(), y.note.as_str(), y.link.as_str()), (1200.0, "T", "5M views", "https://www.youtube.com/@t"));
        assert_eq!(youtube(&json!({"pageInfo": {}}), "t").unwrap_err(), 404);
        assert_eq!(instagram(&json!({"data": [{"username": "a", "followers_count": 5}]})).unwrap().value, 5.0);
        assert_eq!(instagram(&json!({"username": "a", "followers_count": 6})).unwrap().value, 6.0);
        assert_eq!(github(&json!({"name": "r", "full_name": "o/r", "stargazers_count": 7, "forks_count": 1})).unwrap().link, "https://github.com/o/r");
        assert_eq!(minecraft(&json!({"online": false}), "a").unwrap().text, "Offline");
        assert_eq!(rating(&[("Rapid", &Value::Null), ("Blitz", &json!(1500)), ("Bullet", &json!(1400))], "a", String::new()).unwrap().note, "Bullet 1400");
        let p = steam_profile("<profile><steamID><![CDATA[Somebody]]></steamID><onlineState>in-game</onlineState><inGameInfo><gameName><![CDATA[Portal 2]]></gameName></inGameInfo></profile>", String::new()).unwrap();
        assert_eq!((p.name.as_str(), p.text.as_str(), p.value), ("Somebody", "Portal 2", 1.0));
        assert!(steam_profile("<response><error>no</error></response>", String::new()).is_err());
        assert_eq!(any(br#"{"a": [{"b": "4.5"}]}"#, "a.0.b").unwrap().value, 4.5);
        assert_eq!(any(b"42", "").unwrap().value, 42.0);
        assert!(any(b"{}", "a").is_err() && any(b"<html>", "").is_err());
    }
    #[test]
    fn history() {
        let mut c = Count { mood: Mood::Fine, ..Default::default() };
        // every five minutes for three days
        for i in 0..864i64 {
            (c.at, c.value) = (1_000_000 + i * 300, i as f64);
            c.note_down();
        }
        assert!(c.hist.windows(2).all(|w| w[0].0 < w[1].0) && (140..150).contains(&c.hist.len()), "{}", c.hist.len());
        assert_eq!(*c.hist.last().unwrap(), (1_000_000 + 863 * 300, 863.0));
        assert_eq!(c.since(1_000_000 + 863 * 300 - 86400), Some(863.0 - c.hist.iter().rev().find(|h| h.0 < 1_000_000 + 863 * 300 - 86400).unwrap().1));
        let off = blend(Some(&c), Count { mood: Mood::Offline, ..Default::default() });
        assert_eq!((off.mood, off.value), (Mood::Fine, 863.0));
        assert_eq!(blend(Some(&c), Count { mood: Mood::Missing, ..Default::default() }).mood, Mood::Missing);
        for i in 864..60_000i64 {
            (c.at, c.value) = (1_000_000 + i * 300, i as f64);
            c.note_down();
        }
        assert!(c.hist.len() <= 800);
    }
    // asks the services that need no key: cargo test open_services -- --ignored --nocapture
    #[test]
    #[ignore]
    fn open_services() {
        for t in ["num:github:rust-lang/rust", "num:github:torvalds", "num:bluesky:bsky.app", "num:mastodon:Mastodon@mastodon.social", "num:steamgame:730", "num:steam:gabelogannewell", "num:roblox:Roblox", "num:robloxgame:920587237", "num:minecraft:mc.hypixel.net", "num:chess:hikaru", "num:lichess:thibault", "num:discord:minecraft", "num:coin:BTC-USD", "num:money:USD-EUR", "num:number:https://api.coinbase.com/v2/prices/ETH-USD/spot data.amount", "num:github:this-name-is-not-there-0", "num:steamgame:4294967295"] {
            let c = read(t);
            println!("{t}: {:?} {} {} | {} | {}", c.mood, c.full(), unit(split(t).unwrap().0, &c), c.name, c.note);
        }
    }
}

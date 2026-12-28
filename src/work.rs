// The services people build and earn with: GitHub, Stripe, Supabase and others.
// They are tiles like the ones in counts.rs, with more lines in their panel. Everything is only read
use crate::{
    ai::{days_since, local, stamp, unix},
    counts::*,
    live::*,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{core::*, Win32::Security::Cryptography::*};

type Web = std::result::Result<Value, u32>;

pub fn ask_one(id: &str, name: &str, key: &str) -> Out {
    match id {
        "ghme" => github(key),
        "stripe" => stripe(key),
        "supabase" => supabase(name, key),
        "searchconsole" => console(name, key),
        "resend" => resend(key),
        "vercel" => vercel(name, key),
        "leetcode" => leetcode(name),
        "npm" => npm(name),
        "site" => site(name),
        _ => Err(404),
    }
}

fn bearer(k: &str) -> String {
    format!("Authorization: Bearer {k}")
}
fn post(url: &str, head: &str, body: &Value) -> Web {
    let b = load(url, &format!("Content-Type: application/json\r\n{head}"), Some(&body.to_string()))?;
    serde_json::from_slice(&b).map_err(|_| 200)
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}
fn many(n: f64, one: &str, more: &str) -> String {
    format!("{} {}", commas(n), if n == 1.0 { one } else { more })
}
fn row(name: &str, value: impl Into<String>) -> Row {
    Row { name: name.into(), value: value.into(), ..Default::default() }
}
fn row_to(name: &str, value: impl Into<String>, link: &str) -> Row {
    Row { link: link.into(), ..row(name, value) }
}

// days since 1970, here and not in Greenwich
pub fn day_of(t: i64) -> i64 {
    let s = local(t);
    days_since(s.wYear as i64, s.wMonth as i64, s.wDay as i64)
}
// "Thu 24 Dec"
pub fn day_name(d: i64) -> String {
    let (_, m, n) = date_of(d);
    format!("{} {n} {}", DAYS[(d + 4).rem_euclid(7) as usize], &MONTHS[m as usize - 1][..3])
}
pub fn date_of(d: i64) -> (i32, u32, u32) {
    let z = d + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + (m <= 2) as i64) as i32, m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
fn iso(d: i64) -> String {
    let (y, m, n) = date_of(d);
    format!("{y:04}-{m:02}-{n:02}")
}
fn day_in(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    Some(days_since(n(0, 4)?, n(5, 7)?, n(8, 10)?))
}
// one bar for each of the last days, also for the ones where nothing happened
fn bars(v: &BTreeMap<i64, f64>, last: i64, n: i64, say: impl Fn(f64) -> String) -> Vec<Bar1> {
    (last - n + 1..=last).map(|d| { let x = v.get(&d).copied().unwrap_or(0.0); Bar1 { name: day_name(d), value: x, shown: say(x) } }).collect()
}
fn sum(v: &BTreeMap<i64, f64>, from: i64, to: i64) -> f64 {
    v.range(from..=to).map(|x| x.1).sum()
}
fn percent(new: f64, old: f64) -> String {
    if old <= 0.0 { String::new() } else { format!("{:+.0}%", (new / old - 1.0) * 100.0) }
}

// ---- GitHub: what waits for you, and how your own work is doing ----

const GITHUB_ASK: &str = "query{viewer{login contributionsCollection{contributionCalendar{totalContributions weeks{contributionDays{contributionCount date}}}} pullRequests(states:[OPEN],first:30,orderBy:{field:UPDATED_AT,direction:DESC}){totalCount nodes{title url reviewDecision commits(last:1){nodes{commit{statusCheckRollup{state}}}}}} repositories(ownerAffiliations:[OWNER],first:100,orderBy:{field:STARGAZERS,direction:DESC}){nodes{stargazerCount}}} reviews:search(query:\"is:open is:pr review-requested:@me archived:false\",type:ISSUE,first:1){issueCount} issues:search(query:\"is:open is:issue assignee:@me archived:false\",type:ISSUE,first:1){issueCount}}";

fn github(key: &str) -> Out {
    let v = post("https://api.github.com/graphql", &bearer(key), &json!({ "query": GITHUB_ASK }))?;
    // the newer kind of token can't see these
    let bell = ask("https://api.github.com/notifications?per_page=50", &bearer(key)).ok().map(|v| list(&v).len());
    github_of(&v["data"], bell)
}
fn github_of(v: &Value, bell: Option<usize>) -> Out {
    let me = &v["viewer"];
    let login = me["login"].as_str().ok_or(401u32)?;
    let cal = &me["contributionsCollection"]["contributionCalendar"];
    let days: Vec<(i64, f64)> = list(&cal["weeks"]).iter().flat_map(|w| list(&w["contributionDays"])).filter_map(|d| Some((day_in(d["date"].as_str()?)?, num(&d["contributionCount"]).ok()?))).collect();
    let all: BTreeMap<i64, f64> = days.iter().copied().collect();
    let last = days.last().map(|d| d.0).unwrap_or(0);
    let today = days.last().map(|d| d.1).unwrap_or(0.0);
    // today still has time, so it can't end the streak yet
    let streak = days.iter().rev().skip((today == 0.0) as usize).take_while(|d| d.1 > 0.0).count();
    let pulls = list(&me["pullRequests"]["nodes"]);
    let state = |p: &Value| p["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"].as_str().unwrap_or("").to_string();
    let broken: Vec<&Value> = pulls.iter().filter(|p| matches!(state(p).as_str(), "FAILURE" | "ERROR")).collect();
    let ready = pulls.iter().filter(|p| p["reviewDecision"] == "APPROVED").count();
    let n = |k: &str| num(&v[k]["issueCount"]).unwrap_or(0.0);
    let (reviews, issues) = (n("reviews"), n("issues"));
    let open = num(&me["pullRequests"]["totalCount"]).unwrap_or(0.0);
    let stars: f64 = list(&me["repositories"]["nodes"]).iter().filter_map(|r| num(&r["stargazerCount"]).ok()).sum();
    let waits = reviews + broken.len() as f64 + bell.unwrap_or(0) as f64;
    let mut rows = vec![
        row_to("Reviews you were asked for", commas(reviews), "https://github.com/pulls/review-requested"),
        row_to("Your open pull requests", if ready > 0 { format!("{}, {ready} approved", commas(open)) } else { commas(open) }, "https://github.com/pulls"),
        Row { bad: !broken.is_empty(), ..row_to("With failing checks", broken.len().to_string(), broken.first().and_then(|p| p["url"].as_str()).unwrap_or("https://github.com/pulls")) },
        row_to("Issues assigned to you", commas(issues), "https://github.com/issues/assigned"),
    ];
    if let Some(b) = bell {
        rows.push(row_to("Unread notifications", if b >= 50 { "50+".into() } else { b.to_string() }, "https://github.com/notifications"));
    }
    rows.push(row("Streak", many(streak as f64, "day", "days")));
    rows.push(row("This year", many(num(&cal["totalContributions"]).unwrap_or(0.0), "contribution", "contributions")));
    rows.push(row_to("Stars on your projects", commas(stars), &format!("https://github.com/{login}?tab=repositories&sort=stargazers")));
    Ok(Count {
        value: waits,
        text: if waits == 0.0 { "All clear".into() } else { String::new() },
        name: login.into(),
        unit: if waits == 1.0 { "thing waits for you" } else { "things wait for you" }.into(),
        line: format!("{} · {today:.0} today", if open == 1.0 { "1 PR".into() } else { format!("{open:.0} PRs") }),
        link: format!("https://github.com/{login}"),
        rows,
        bars: bars(&all, last, 30, |v| many(v, "contribution", "contributions")),
        bars_of: "Contributions".into(),
        ..Default::default()
    })
}

// ---- Stripe: what came in ----

// these have no cents, and these have a thousand of them
fn whole(cur: &str) -> f64 {
    match cur {
        "bif" | "clp" | "djf" | "gnf" | "jpy" | "kmf" | "krw" | "mga" | "pyg" | "rwf" | "vnd" | "vuv" | "xaf" | "xof" | "xpf" => 1.0,
        "bhd" | "jod" | "kwd" | "omr" | "tnd" => 1000.0,
        _ => 100.0,
    }
}
fn cash(v: f64, cur: &str) -> String {
    let s = price(v.abs(), &cur.to_uppercase());
    let s = if v == 0.0 { s.replace("0.00000000", "0").replace(".00", "") } else { s };
    if v < 0.0 { format!("-{s}") } else { s }
}

fn stripe(key: &str) -> Out {
    let today = day_of(unix());
    let get = |p: &str| ask(&format!("https://api.stripe.com/v1/{p}"), &bearer(key));
    let (mut all, mut after, mut cut) = (vec![], String::new(), true);
    // a day more, because days begin somewhere else in Greenwich
    let from = (today - 31) * 86400;
    for _ in 0..20 {
        let v = get(&format!("balance_transactions?limit=100&created%5Bgte%5D={from}{after}"))?;
        let d = list(&v["data"]);
        all.extend_from_slice(d);
        match d.last().and_then(|l| l["id"].as_str()) {
            Some(l) if v["has_more"] == true => after = format!("&starting_after={}", enc(l)),
            _ => {
                cut = false;
                break;
            }
        }
    }
    stripe_of(&all, get("balance").ok().as_ref(), today, day_of, cut)
}
fn stripe_of(all: &[Value], balance: Option<&Value>, today: i64, day: impl Fn(i64) -> i64, cut: bool) -> Out {
    let mut cur: BTreeMap<String, usize> = BTreeMap::new();
    let kind = |v: &Value| match (v["type"].as_str().unwrap_or(""), v["reporting_category"].as_str().unwrap_or("")) {
        ("charge" | "payment", _) => 1,
        ("refund" | "payment_refund" | "refund_failure" | "payment_failure_refund" | "payment_reversal", _) | (_, "dispute" | "dispute_reversal") => 2,
        _ => 0,
    };
    for v in all.iter().filter(|v| kind(v) > 0) {
        *cur.entry(v["currency"].as_str().unwrap_or("usd").into()).or_default() += 1;
    }
    let money = |b: &Value| list(b).first().and_then(|b| Some((num(&b["amount"]).ok()?, b["currency"].as_str()?.to_string())));
    // the one with the most payments is shown
    let main = cur.iter().max_by_key(|c| c.1).map(|c| c.0.clone()).or(balance.and_then(|b| money(&b["available"])).map(|m| m.1)).unwrap_or("usd".into());
    let (mut days, mut back, mut n) = (BTreeMap::new(), 0.0, 0);
    for v in all.iter().filter(|v| v["currency"] == main.as_str()) {
        let (k, Ok(a), Some(t)) = (kind(v), num(&v["amount"]), v["created"].as_i64()) else { continue };
        let d = day(t);
        if k == 0 {
            continue;
        }
        *days.entry(d).or_insert(0.0) += a / whole(&main);
        n += (k == 1 && d == today) as usize;
        back += if k == 2 && d > today - 30 { a / whole(&main) } else { 0.0 };
    }
    let first = today - date_of(today).2 as i64 + 1;
    let (now, month) = (sum(&days, today, today), sum(&days, first, today));
    let (week, before) = (sum(&days, today - 6, today), sum(&days, today - 13, today - 7));
    let say = |v: f64| cash(v, &main);
    let mut rows = vec![
        row("Payments today", n.to_string()),
        row("Yesterday", say(sum(&days, today - 1, today - 1))),
        row("Last 7 days", [say(week), percent(week, before)].join("  ").trim().to_string()),
        row("This month", say(month)),
        row("Last 30 days", say(sum(&days, today - 29, today))),
    ];
    if back != 0.0 {
        rows.push(row("Refunds in 30 days", say(back)));
    }
    if let Some(b) = balance {
        let find = |k: &str| list(&b[k]).iter().find(|x| x["currency"] == main.as_str()).and_then(|x| num(&x["amount"]).ok()).map(|a| say(a / whole(&main)));
        if let Some(a) = find("available") {
            rows.push(row_to("Ready to pay out", a, "https://dashboard.stripe.com/balance"));
        }
        if let Some(a) = find("pending") {
            rows.push(row("On its way", a));
        }
    }
    let other = cur.len().saturating_sub(1);
    let note = if cut { "Only the last 2,000 movements are counted" } else if other > 0 { "Payments in other currencies are not in here" } else { "" };
    Ok(Count {
        value: now,
        text: say(now),
        name: "Stripe".into(),
        unit: "today".into(),
        line: format!("{} this month", if month >= 10_000.0 { say(month).replace(&commas(month), &short(month.round())) } else { say(month.round()).replace(".00", "") }),
        note: note.into(),
        link: "https://dashboard.stripe.com".into(),
        rows,
        bars: bars(&days, today, 30, say),
        bars_of: "Revenue".into(),
        ..Default::default()
    })
}

// ---- Supabase: users, size and health of a project ----

const SUPABASE_ASK: &str = "select (select count(*) from auth.users) as users, (select count(*) from auth.users where created_at > now() - interval '24 hours') as fresh, (select count(*) from auth.users where last_sign_in_at > now() - interval '24 hours') as active, pg_catalog.pg_database_size(pg_catalog.current_database()) as size, (select count(*) from pg_catalog.pg_stat_activity) as links, (select json_agg(json_build_array(d, n)) from (select created_at::date as d, count(*) as n from auth.users where created_at > now() - interval '31 days' group by 1) x) as days";

fn supabase(name: &str, key: &str) -> Out {
    let all = ask("https://api.supabase.com/v1/projects", &bearer(key))?;
    let low = name.to_lowercase();
    let p = list(&all).iter().find(|p| p["ref"] == low.as_str() || p["name"].as_str().is_some_and(|n| n.to_lowercase() == low)).ok_or(404u32)?;
    let id = p["ref"].as_str().ok_or(200u32)?;
    let up = p["status"] == "ACTIVE_HEALTHY";
    let at = format!("https://api.supabase.com/v1/projects/{}", enc(id));
    let db = up.then(|| post(&format!("{at}/database/query/read-only"), &bearer(key), &json!({ "query": SUPABASE_ASK })).ok()).flatten();
    let parts = up.then(|| ask(&format!("{at}/health?services=auth,db,rest,storage,realtime"), &bearer(key)).ok()).flatten();
    supabase_of(p, db.as_ref(), parts.as_ref(), unix().div_euclid(86400))
}
fn supabase_of(p: &Value, db: Option<&Value>, parts: Option<&Value>, today: i64) -> Out {
    let state = match p["status"].as_str().unwrap_or("") {
        "ACTIVE_HEALTHY" => "Healthy",
        "ACTIVE_UNHEALTHY" => "Unhealthy",
        "INACTIVE" => "Paused",
        "PAUSING" | "GOING_DOWN" => "Pausing",
        "COMING_UP" | "RESTARTING" | "RESTORING" => "Starting",
        "UPGRADING" | "RESIZING" => "Upgrading",
        "REMOVED" => "Removed",
        s if s.ends_with("FAILED") => "Failed",
        _ => "Unknown",
    };
    let page = format!("https://supabase.com/dashboard/project/{}", enc(p["ref"].as_str().unwrap_or("")));
    let ill: Vec<&str> = parts.map(|v| list(v).iter().filter(|s| s["status"] == "UNHEALTHY").filter_map(|s| s["name"].as_str()).collect()).unwrap_or_default();
    let health = if ill.is_empty() { state.to_string() } else { format!("Trouble with {}", ill.join(", ")) };
    let bad = !ill.is_empty() || state != "Healthy";
    let mut c = Count { name: text(&p["name"]), link: page.clone(), rows: vec![Row { bad, ..row("Health", health) }], mark: if bad { "ill" } else { "fine" }.into(), ..Default::default() };
    c.say = if bad { format!("{} has a problem", c.name) } else { format!("{} is healthy again", c.name) };
    // the answer is a list with one line
    let Some(d) = db.map(|v| v.get(0).unwrap_or(v)).filter(|d| num(&d["users"]).is_ok()) else {
        c.text = state.into();
        c.line = c.name.clone();
        return Ok(c);
    };
    let n = |k: &str| num(&d[k]).unwrap_or(0.0);
    c.value = n("users");
    c.unit = if c.value == 1.0 { "user" } else { "users" }.into();
    c.line = if bad { "Has a problem".into() } else if n("fresh") > 0.0 { format!("+{} · {}", commas(n("fresh")), c.name) } else { c.name.clone() };
    c.rows.push(row_to("New in 24 hours", commas(n("fresh")), &format!("{page}/auth/users")));
    c.rows.push(row("Signed in, 24 hours", commas(n("active"))));
    c.rows.push(row_to("Database size", bytes(n("size")), &format!("{page}/reports/database")));
    c.rows.push(row("Open connections", commas(n("links"))));
    let days = list(&d["days"]).iter().filter_map(|x| Some((day_in(x[0].as_str()?)?, num(&x[1]).ok()?))).collect();
    c.bars = bars(&days, today, 30, |v| many(v, "new user", "new users"));
    c.bars_of = "New users".into();
    Ok(c)
}
fn bytes(v: f64) -> String {
    if v >= 1.0e9 { format!("{:.2} GB", v / 1.0e9) } else { format!("{:.0} MB", (v / 1.0e6).max(1.0)) }
}

// ---- Google Search Console: clicks from the search ----

fn console(name: &str, key: &str) -> Out {
    let pass = google(key)?;
    // Google counts in the time of California, and today is never complete
    let today = (unix() - 8 * 3600).div_euclid(86400);
    let mut last = 404;
    for site in [format!("sc-domain:{name}"), format!("https://{name}/"), format!("https://www.{name}/")] {
        let get = |body: Value| post(&format!("https://www.googleapis.com/webmasters/v3/sites/{}/searchAnalytics/query", site.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()), &bearer(&pass), &body);
        match get(json!({ "startDate": iso(today - 58), "endDate": iso(today), "dimensions": ["date"], "dataState": "all", "rowLimit": 100 })) {
            Ok(v) => {
                let top = get(json!({ "startDate": iso(today - 27), "endDate": iso(today), "dimensions": ["query"], "dataState": "all", "rowLimit": 3 })).unwrap_or(Value::Null);
                return Ok(console_of(&v, &top, name, &site));
            }
            // not this one, or nobody let us in
            Err(e @ (400 | 403 | 404)) => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(if last == 403 { 404 } else { last })
}
fn console_of(v: &Value, top: &Value, name: &str, site: &str) -> Count {
    let all: Vec<(i64, f64, f64, f64)> = list(&v["rows"]).iter().filter_map(|r| Some((day_in(r["keys"][0].as_str()?)?, num(&r["clicks"]).ok()?, num(&r["impressions"]).ok()?, num(&r["position"]).ok()?))).collect();
    // the newest day there is a number for
    let last = all.last().map(|a| a.0).unwrap_or((unix() - 8 * 3600).div_euclid(86400));
    let clicks: BTreeMap<i64, f64> = all.iter().map(|a| (a.0, a.1)).collect();
    let seen: BTreeMap<i64, f64> = all.iter().map(|a| (a.0, a.2)).collect();
    let (week, before) = (sum(&clicks, last - 6, last), sum(&clicks, last - 13, last - 7));
    let (month, views) = (sum(&clicks, last - 27, last), sum(&seen, last - 27, last));
    let place: f64 = all.iter().filter(|a| a.0 > last - 28).map(|a| a.3 * a.2).sum::<f64>() / views.max(1.0);
    let change = percent(week, before);
    let page = format!("https://search.google.com/search-console/performance/search-analytics?resource_id={}", enc(site));
    let mut rows = vec![row("Week before", many(before, "click", "clicks")), row("Clicks in 28 days", commas(month)), row("Times seen in 28 days", commas(views))];
    if views > 0.0 {
        rows.push(row("Clicked when seen", format!("{:.1}%", month / views * 100.0)));
        rows.push(row("Average place", format!("{place:.1}")));
    }
    for r in list(&top["rows"]) {
        if let (Some(q), Ok(n)) = (r["keys"][0].as_str(), num(&r["clicks"])) {
            rows.push(row(&format!("\u{201c}{q}\u{201d}"), many(n, "click", "clicks")));
        }
    }
    Count {
        value: week,
        name: name.into(),
        unit: if week == 1.0 { "click in 7 days" } else { "clicks in 7 days" }.into(),
        line: if change.is_empty() { "clicks this week".into() } else { format!("clicks, {change}") },
        note: if all.is_empty() { "Google has no numbers yet".into() } else { format!("Up to {}", day_name(last)) },
        link: page,
        rows,
        bars: bars(&clicks, last, 28, |v| many(v, "click", "clicks")),
        bars_of: "Clicks".into(),
        ..Default::default()
    }
}

// the key is the file Google makes for a service account. With it we sign who we are, and get a pass for an hour
fn google(key: &str) -> std::result::Result<String, u32> {
    static PASS: Mutex<Option<(String, String, Instant)>> = Mutex::new(None);
    if let Some(p) = PASS.lock().unwrap().as_ref().filter(|p| p.0 == key && p.2.elapsed().as_secs() < 3000) {
        return Ok(p.1.clone());
    }
    let k: Value = serde_json::from_str(key).map_err(|_| 401u32)?;
    let now = unix();
    let claims = json!({ "iss": k["client_email"], "scope": "https://www.googleapis.com/auth/webmasters.readonly", "aud": "https://oauth2.googleapis.com/token", "iat": now, "exp": now + 3600 });
    let jwt = jwt(&claims, k["private_key"].as_str().unwrap_or("")).ok_or(401u32)?;
    let b = load("https://oauth2.googleapis.com/token", "Content-Type: application/x-www-form-urlencoded", Some(&format!("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={jwt}"))).map_err(|e| if e == 400 { 401 } else { e })?;
    let v: Value = serde_json::from_slice(&b).map_err(|_| 200u32)?;
    let p = v["access_token"].as_str().ok_or(401u32)?.to_string();
    *PASS.lock().unwrap() = Some((key.into(), p.clone(), Instant::now()));
    Ok(p)
}
fn jwt(claims: &Value, pem: &str) -> Option<String> {
    let s = format!("{}.{}", b64(json!({ "alg": "RS256", "typ": "JWT" }).to_string().as_bytes()), b64(claims.to_string().as_bytes()));
    Some(format!("{s}.{}", b64(&sign(pem, s.as_bytes())?)))
}
const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
fn b64(d: &[u8]) -> String {
    let mut o = String::new();
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..=c.len()).for_each(|i| o.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    o
}
fn un64(s: &str) -> Vec<u8> {
    let (mut o, mut n, mut have) = (vec![], 0u32, 0);
    for c in s.bytes().map(|c| match c { b'+' => b'-', b'/' => b'_', c => c }) {
        let Some(v) = ABC.iter().position(|a| *a == c) else { continue };
        n = n << 6 | v as u32;
        have += 6;
        if have >= 8 {
            have -= 8;
            o.push((n >> have) as u8);
            n &= (1 << have) - 1;
        }
    }
    o
}
// RSA with SHA-256, done by Windows
fn sign(pem: &str, data: &[u8]) -> Option<Vec<u8>> {
    let der = un64(pem.split("-----").nth(2)?);
    unsafe fn open(what: PCSTR, d: &[u8]) -> Option<Vec<u8>> {
        let (mut p, mut n) = (std::ptr::null_mut::<u8>(), 0u32);
        CryptDecodeObjectEx(X509_ASN_ENCODING | PKCS_7_ASN_ENCODING, what, d, CRYPT_DECODE_ALLOC_FLAG, None, Some(&mut p as *mut _ as _), &mut n).ok()?;
        // the lists inside point into the same piece of memory, so only whole blobs are copied here
        let v = if what.0 == PKCS_PRIVATE_KEY_INFO.0 {
            let i = &*(p as *const CRYPT_PRIVATE_KEY_INFO);
            std::slice::from_raw_parts(i.PrivateKey.pbData, i.PrivateKey.cbData as usize).to_vec()
        } else {
            std::slice::from_raw_parts(p, n as usize).to_vec()
        };
        let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(p as _)));
        Some(v)
    }
    unsafe {
        let blob = open(CNG_RSA_PRIVATE_KEY_BLOB, &open(PKCS_PRIVATE_KEY_INFO, &der)?)?;
        let mut k = BCRYPT_KEY_HANDLE::default();
        BCryptImportKeyPair(BCRYPT_RSA_ALG_HANDLE, None, BCRYPT_RSAPRIVATE_BLOB, &mut k, &blob, 0).ok().ok()?;
        let mut hash = [0u8; 32];
        let ok = BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash).is_ok();
        let pad = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
        let (mut out, mut n) = (vec![0u8; 1024], 0u32);
        let ok = ok && BCryptSignHash(k, Some(&pad as *const _ as _), &hash, Some(&mut out), &mut n, BCRYPT_PAD_PKCS1).is_ok();
        let _ = BCryptDestroyKey(k);
        out.truncate(n as usize);
        ok.then_some(out)
    }
}

// ---- Resend: did the mail arrive ----

fn resend(key: &str) -> Out {
    let (mut all, mut after, mut cut) = (vec![], String::new(), true);
    for _ in 0..5 {
        let v = ask(&format!("https://api.resend.com/emails?limit=100{after}"), &bearer(key)).map_err(|e| if e == 400 { 401 } else { e })?;
        let d = list(&v["data"]);
        all.extend_from_slice(d);
        let old = d.last().and_then(|l| stamp(l["created_at"].as_str()?)).is_some_and(|t| t < unix() - 15 * 86400);
        match d.last().and_then(|l| l["id"].as_str()) {
            Some(l) if v["has_more"] == true && !old => after = format!("&after={}", enc(l)),
            _ => {
                cut = false;
                break;
            }
        }
        // ten questions a second are allowed
        std::thread::sleep(Duration::from_millis(150));
    }
    let dom = ask("https://api.resend.com/domains?limit=100", &bearer(key)).unwrap_or(Value::Null);
    Ok(resend_of(&all, &dom, day_of(unix()), day_of, cut))
}
fn resend_of(all: &[Value], dom: &Value, today: i64, day: impl Fn(i64) -> i64, cut: bool) -> Count {
    let v: Vec<(i64, &str)> = all.iter().filter_map(|e| Some((day(stamp(e["created_at"].as_str()?)?), e["last_event"].as_str().unwrap_or("")))).filter(|e| e.0 > today - 14).collect();
    let mut days = BTreeMap::new();
    v.iter().for_each(|e| *days.entry(e.0).or_insert(0.0) += 1.0);
    let n = |k: &[&str]| v.iter().filter(|e| k.contains(&e.1)).count() as f64;
    let (sent, back, spam) = (v.len() as f64, n(&["bounced", "failed", "suppressed"]), n(&["complained"]));
    let there = n(&["delivered", "opened", "clicked", "complained"]);
    let now = sum(&days, today, today);
    let part = |x: f64| if sent > 0.0 { format!("{}  {:.0}%", commas(x), x / sent * 100.0) } else { "0".into() };
    let mut rows = vec![
        row("Sent in 14 days", commas(sent)),
        row("Delivered", part(there)),
        row("Opened", part(n(&["opened", "clicked"]))),
        Row { bad: back > 0.0, ..row("Bounced", part(back)) },
    ];
    if spam > 0.0 {
        rows.push(Row { bad: true, ..row("Marked as spam", part(spam)) });
    }
    for d in list(&dom["data"]).iter().take(4) {
        let s = d["status"].as_str().unwrap_or("");
        rows.push(Row { bad: s.contains("fail"), ..row_to(d["name"].as_str().unwrap_or("Domain"), if s == "verified" { "Verified".into() } else { s.replace('_', " ") }, "https://resend.com/domains") });
    }
    Count {
        value: now,
        name: "Resend".into(),
        unit: if now == 1.0 { "e-mail today" } else { "e-mails today" }.into(),
        line: if back > 0.0 { format!("sent, {back:.0} bounced") } else { "sent today".into() },
        note: if cut { "Only the last 500 e-mails are counted".into() } else { String::new() },
        link: "https://resend.com/emails".into(),
        rows,
        bars: bars(&days, today, 14, |v| many(v, "e-mail", "e-mails")),
        bars_of: "E-mails".into(),
        ..Default::default()
    }
}

// ---- Vercel: is the newest version online ----

fn vercel(name: &str, key: &str) -> Out {
    let (team, name) = name.split_once('/').map(|n| (format!("&slug={}", enc(n.0)), n.1)).unwrap_or((String::new(), name));
    let v = ask(&format!("https://api.vercel.com/v7/deployments?limit=100{team}"), &bearer(key))?;
    vercel_of(&v, name, unix())
}
fn vercel_of(v: &Value, name: &str, now: i64) -> Out {
    let mine: Vec<&Value> = list(&v["deployments"]).iter().filter(|d| d["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))).collect();
    let d = *mine.first().ok_or(404u32)?;
    let state = |d: &Value| d["readyState"].as_str().or(d["state"].as_str()).unwrap_or("").to_string();
    let word = |s: &str| match s { "READY" => "Online", "ERROR" => "Failed", "BUILDING" | "INITIALIZING" => "Building", "QUEUED" => "Waiting", "CANCELED" => "Canceled", "BLOCKED" => "Blocked", _ => "Unknown" };
    let at = |d: &Value| d["created"].as_i64().or(d["createdAt"].as_i64()).unwrap_or(0) / 1000;
    let ago = |d: &Value| crate::panel::ago((now - at(d)).max(0) as u64);
    let week: Vec<&&Value> = mine.iter().filter(|d| at(d) > now - 7 * 86400).collect();
    let bad = week.iter().filter(|d| state(d) == "ERROR").count();
    let s = state(d);
    let mut rows = vec![row_to("Newest", format!("{}, {}", word(&s), ago(d)), d["inspectorUrl"].as_str().unwrap_or(""))];
    if let Some(p) = mine.iter().find(|d| d["target"] == "production") {
        rows.push(Row { bad: state(p) == "ERROR", ..row_to("Production", format!("{}, {}", word(&state(p)), ago(p)), &p["url"].as_str().map(|u| format!("https://{u}")).unwrap_or_default()) });
    }
    rows.push(row("In the last 7 days", commas(week.len() as f64)));
    rows.push(Row { bad: bad > 0, ..row("Of these failed", bad.to_string()) });
    let id = d["uid"].as_str().or(d["id"].as_str()).unwrap_or("");
    Ok(Count {
        text: word(&s).into(),
        name: name.into(),
        line: name.into(),
        link: d["inspectorUrl"].as_str().unwrap_or("https://vercel.com/dashboard").into(),
        rows,
        mark: match s.as_str() { "ERROR" => format!("bad {id}"), "READY" => "ready".into(), _ => String::new() },
        say: if s == "ERROR" { format!("The newest version of {name} failed") } else { String::new() },
        ..Default::default()
    })
}

// ---- LeetCode ----

fn leetcode(name: &str) -> Out {
    let q = "query($u:String!){matchedUser(username:$u){username profile{ranking} submitStatsGlobal{acSubmissionNum{difficulty count}} userCalendar{streak submissionCalendar}} activeDailyCodingChallengeQuestion{link question{title difficulty}} allQuestionsCount{difficulty count}}";
    leetcode_of(&post("https://leetcode.com/graphql", "Referer: https://leetcode.com", &json!({ "query": q, "variables": { "u": name } }))?["data"], unix().div_euclid(86400))
}
fn leetcode_of(v: &Value, today: i64) -> Out {
    let me = &v["matchedUser"];
    let name = me["username"].as_str().ok_or(404u32)?;
    let of = |l: &Value, k: &str| list(l).iter().find(|x| x["difficulty"] == k).and_then(|x| num(&x["count"]).ok()).unwrap_or(0.0);
    let (mine, all) = (&me["submitStatsGlobal"]["acSubmissionNum"], &v["allQuestionsCount"]);
    let cal: BTreeMap<String, f64> = me["userCalendar"]["submissionCalendar"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
    let days: BTreeMap<i64, f64> = cal.iter().filter_map(|c| Some((c.0.parse::<i64>().ok()?.div_euclid(86400), *c.1))).collect();
    // the number they send is the best one of the year, this is the one that still runs
    let from = if days.contains_key(&today) { today } else { today - 1 };
    let streak = (0..).take_while(|i| days.contains_key(&(from - i))).count();
    let day = &v["activeDailyCodingChallengeQuestion"];
    let mut rows = vec![];
    if let Some(t) = day["question"]["title"].as_str() {
        rows.push(row_to(&format!("Today: {t}"), day["question"]["difficulty"].as_str().unwrap_or("Today"), &format!("https://leetcode.com{}", day["link"].as_str().unwrap_or("/problemset/"))));
    }
    for k in ["Easy", "Medium", "Hard"] {
        rows.push(row(k, format!("{} of {}", commas(of(mine, k)), commas(of(all, k)))));
    }
    rows.push(row("Streak", many(streak as f64, "day", "days")));
    if let Ok(r) = num(&me["profile"]["ranking"]) {
        rows.push(row("Rank in the world", commas(r)));
    }
    Ok(Count {
        value: of(mine, "All"),
        name: name.into(),
        unit: "solved".into(),
        line: if streak > 0 { format!("{streak} day streak") } else { name.into() },
        link: format!("https://leetcode.com/u/{}/", enc(name)),
        rows,
        bars: bars(&days, today, 30, |v| many(v, "attempt", "attempts")),
        bars_of: "Attempts".into(),
        ..Default::default()
    })
}

// ---- npm and any website ----

fn npm(name: &str) -> Out {
    let v = ask(&format!("https://api.npmjs.org/downloads/range/last-month/{}", name.split('/').map(enc).collect::<Vec<_>>().join("/")), "")?;
    let days: BTreeMap<i64, f64> = list(&v["downloads"]).iter().filter_map(|d| Some((day_in(d["day"].as_str()?)?, num(&d["downloads"]).ok()?))).collect();
    let last = *days.keys().last().ok_or(404u32)?;
    let (week, before) = (sum(&days, last - 6, last), sum(&days, last - 13, last - 7));
    let change = percent(week, before);
    Ok(Count {
        value: week,
        name: name.into(),
        unit: "downloads in 7 days".into(),
        line: if change.is_empty() { name.into() } else { format!("{change} · {name}") },
        link: format!("https://www.npmjs.com/package/{name}"),
        rows: vec![row("Week before", commas(before)), row("Last 30 days", commas(sum(&days, last - 29, last))), row("Newest day", commas(days[&last]))],
        bars: bars(&days, last, 28, |v| many(v, "download", "downloads")),
        bars_of: "Downloads".into(),
        ..Default::default()
    })
}

fn site(url: &str) -> Out {
    let full = if url.matches('/').count() < 3 { format!("{url}/") } else { url.into() };
    let go = || {
        let t = Instant::now();
        (load(&full, "", None).err().unwrap_or(200), t.elapsed().as_millis() as f64)
    };
    // below 500 the server itself answers
    let bad = |c: u32| c == 0 || c >= 500;
    let mut r = go();
    if bad(r.0) {
        std::thread::sleep(Duration::from_secs(3));
        r = go();
    }
    // Windows asks this page too when it wants to know if there is a connection
    if r.0 == 0 && load("http://www.msftconnecttest.com/connecttest.txt", "", None).is_err() {
        return Err(0);
    }
    Ok(site_of(url, r.0, r.1, bad(r.0)))
}
fn site_of(url: &str, code: u32, ms: f64, down: bool) -> Count {
    let name = url.split("://").last().unwrap_or(url).trim_end_matches('/').to_string();
    let why = match code { 0 => "No answer at all".into(), 200..=299 => "Everything fine".into(), c => format!("Answers with {c}") };
    Count {
        value: if down { 0.0 } else { ms },
        text: if down { "Down".into() } else { String::new() },
        unit: if down { "" } else { "ms" }.into(),
        line: name.clone(),
        note: why,
        say: if down { format!("{name} is down") } else { format!("{name} is back") },
        name,
        link: url.into(),
        mark: if down { "down" } else { "up" }.into(),
        ..Default::default()
    }
}

// made-up numbers for previews and tests
pub fn demo() -> Vec<(String, Count)> {
    let t = 20_813;
    let wave = |a: f64, k: f64| (0..31).map(|i| (t - i, ((a + a * 0.7 * (i as f64 * 0.9).sin() + a * 0.4 * (i as f64 * 2.3).cos()) * k).round().max(0.0))).collect::<BTreeMap<i64, f64>>();
    let at = |c: Count| Count { at: unix() - 40, mood: crate::ai::Mood::Fine, ..c };
    let gh = json!({ "viewer": { "login": "example", "contributionsCollection": { "contributionCalendar": { "totalContributions": 1284, "weeks": [{ "contributionDays": wave(7.0, 1.0).iter().map(|d| json!({ "date": iso(*d.0), "contributionCount": d.1 })).collect::<Vec<_>>() }] } },
        "pullRequests": { "totalCount": 3, "nodes": [{ "url": "https://example.com", "reviewDecision": "APPROVED", "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": "SUCCESS" } } }] } }, { "url": "https://example.com", "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": "FAILURE" } } }] } }] }, "repositories": { "nodes": [{ "stargazerCount": 412 }] } }, "reviews": { "issueCount": 2 }, "issues": { "issueCount": 5 } });
    let pay: Vec<Value> = wave(240.0, 1.0).iter().map(|d| json!({ "type": "charge", "currency": "usd", "amount": d.1 * 100.0, "created": d.0 * 86400 })).collect();
    let bal = json!({ "available": [{ "amount": 184_250, "currency": "usd" }], "pending": [{ "amount": 61_900, "currency": "usd" }] });
    let users = json!([{ "users": 1846, "fresh": 23, "active": 311, "size": 84_000_000, "links": 14, "days": wave(18.0, 1.0).iter().map(|d| json!([iso(*d.0), d.1])).collect::<Vec<_>>() }]);
    let gsc = json!({ "rows": wave(60.0, 1.0).iter().map(|d| json!({ "keys": [iso(*d.0)], "clicks": d.1, "impressions": d.1 * 21.0, "position": 8.4 })).collect::<Vec<_>>() });
    let top = json!({ "rows": [{ "keys": ["example app"], "clicks": 210 }, { "keys": ["how to example"], "clicks": 94 }] });
    let mail: Vec<Value> = (0..180).map(|i| json!({ "created_at": format!("{} 10:00:00.0+00", iso(t - (i * i % 14))), "last_event": if i % 60 == 0 { "bounced" } else if i % 3 == 0 { "opened" } else { "delivered" } })).collect();
    let lc = json!({ "matchedUser": { "username": "example", "profile": { "ranking": 184_220 }, "submitStatsGlobal": { "acSubmissionNum": [{ "difficulty": "All", "count": 312 }, { "difficulty": "Easy", "count": 140 }, { "difficulty": "Medium", "count": 150 }, { "difficulty": "Hard", "count": 22 }] },
        "userCalendar": { "submissionCalendar": Value::Object(wave(3.0, 1.0).iter().filter(|d| d.1 > &0.0).map(|d| ((d.0 * 86400).to_string(), json!(d.1))).collect()).to_string() } }, "activeDailyCodingChallengeQuestion": { "link": "/", "question": { "title": "Two Sum", "difficulty": "Easy" } }, "allQuestionsCount": [{ "difficulty": "Easy", "count": 900 }, { "difficulty": "Medium", "count": 1900 }, { "difficulty": "Hard", "count": 850 }] });
    let ship = json!({ "deployments": [{ "name": "example-web", "readyState": "READY", "target": "production", "created": (unix() - 1500) * 1000, "uid": "a", "url": "example.com" }] });
    let own = json!({ "name": "example-app", "ref": "example", "status": "ACTIVE_HEALTHY" });
    let v = [
        ("num:ghme:", github_of(&gh, Some(4))),
        ("num:stripe:", stripe_of(&pay, Some(&bal), t, |t| t.div_euclid(86400), false)),
        ("num:supabase:example-app", supabase_of(&own, Some(&users), None, t)),
        ("num:searchconsole:example.com", Ok(console_of(&gsc, &top, "example.com", "sc-domain:example.com"))),
        ("num:resend:", Ok(resend_of(&mail, &json!({ "data": [{ "name": "example.com", "status": "verified" }] }), t, |t| t.div_euclid(86400), false))),
        ("num:leetcode:example", leetcode_of(&lc, t)),
        ("num:vercel:example-web", vercel_of(&ship, "example-web", unix())),
        ("num:site:https://example.com", Ok(site_of("https://example.com", 200, 184.0, false))),
    ];
    v.into_iter().map(|(k, c)| (k.to_string(), at(c.unwrap_or_default()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all() -> BTreeMap<String, Count> {
        demo().into_iter().collect()
    }
    fn get(c: &Count, n: &str) -> String {
        c.rows.iter().find(|r| r.name == n).map(|r| r.value.clone()).unwrap_or("none".into())
    }
    #[test]
    fn dates() {
        for d in [-1, 0, 59, 60, 11016, 19782, 20813, 47541] {
            let (y, m, n) = date_of(d);
            assert_eq!(days_since(y as i64, m as i64, n as i64), d);
        }
        assert_eq!((iso(20813), day_name(20813).as_str(), day_in("2024-02-29")), ("2026-12-26".into(), "Sat 26 Dec", Some(19782)));
    }
    #[test]
    fn github_counts() {
        let c = &all()["num:ghme:"];
        // two reviews, one broken check, four notifications
        assert_eq!((c.value, get(c, "With failing checks"), get(c, "Your open pull requests")), (7.0, "1".into(), "3, 1 approved".into()));
        assert_eq!((c.bars.len(), get(c, "Unread notifications").as_str()), (30, "4"));
        assert_eq!(github_of(&json!({ "viewer": null }), None).unwrap_err(), 401);
        let day = |n: &[u32]| json!({ "viewer": { "login": "a", "contributionsCollection": { "contributionCalendar": { "weeks": [{ "contributionDays": n.iter().enumerate().map(|(i, n)| json!({ "date": iso(100 + i as i64), "contributionCount": n })).collect::<Vec<_>>() }] } } } });
        assert_eq!(get(&github_of(&day(&[1, 0, 2, 3, 0]), None).unwrap(), "Streak"), "2 days");
        assert_eq!(get(&github_of(&day(&[1, 0, 2, 3, 4]), None).unwrap(), "Streak"), "3 days");
        assert_eq!(github_of(&day(&[0, 0]), None).unwrap().text, "All clear");
    }
    #[test]
    fn stripe_adds_up() {
        let t = 20_813;
        let x = |k: &str, cat: &str, cur: &str, a: i64, d: i64| json!({ "type": k, "reporting_category": cat, "currency": cur, "amount": a, "created": d * 86400 + 5 });
        let v = [x("charge", "charge", "usd", 5000, t), x("payment", "charge", "usd", 2550, t), x("payout", "payout", "usd", -99999, t), x("stripe_fee", "fee", "usd", -10, t), x("refund", "refund", "usd", -1000, t - 1), x("adjustment", "dispute", "usd", -500, t - 2), x("charge", "charge", "eur", 700, t)];
        let c = stripe_of(&v, None, t, |t| t.div_euclid(86400), false).unwrap();
        assert_eq!((c.text.as_str(), get(&c, "Payments today"), get(&c, "Yesterday"), get(&c, "Refunds in 30 days")), ("$75.50", "2".into(), "-$10.00".into(), "-$15.00".into()));
        assert!(c.note.contains("other currencies"));
        assert_eq!(get(&c, "Last 7 days"), "$60.50");
        let y = stripe_of(&[x("charge", "charge", "jpy", 5000, t)], None, t, |t| t.div_euclid(86400), false).unwrap();
        assert_eq!(y.text, "¥5,000");
        let none = stripe_of(&[], Some(&json!({ "available": [{ "amount": 0, "currency": "gbp" }] })), t, |t| t, false).unwrap();
        assert_eq!((none.text.as_str(), none.line.as_str()), ("£0", "£0 this month"));
    }
    #[test]
    fn others() {
        let a = all();
        let s = &a["num:supabase:example-app"];
        assert_eq!((s.value, get(s, "Database size"), s.line.as_str()), (1846.0, "84 MB".into(), "+23 · example-app"));
        let off = supabase_of(&json!({ "name": "x", "ref": "y", "status": "INACTIVE" }), None, None, 1).unwrap();
        assert_eq!((off.text.as_str(), off.mark.as_str()), ("Paused", "ill"));
        let r = &a["num:resend:"];
        assert_eq!((get(r, "Sent in 14 days"), get(r, "example.com"), get(r, "Bounced")), ("180".into(), "Verified".into(), "3  2%".into()));
        assert_eq!(a["num:leetcode:example"].value, 312.0);
        assert_eq!(leetcode_of(&json!({ "matchedUser": null }), 1).unwrap_err(), 404);
        assert_eq!((a["num:vercel:example-web"].text.as_str(), vercel_of(&json!({ "deployments": [] }), "a", 1).unwrap_err()), ("Online", 404));
        assert_eq!(site_of("https://a.b", 503, 9.0, true).text, "Down");
        assert!(console_of(&json!({}), &json!({}), "a.b", "sc-domain:a.b").note.contains("no numbers"));
    }
    #[test]
    fn base64() {
        for s in ["", "a", "ab", "abc", "abcd\u{ff}\u{0}"] {
            assert_eq!(un64(&b64(s.as_bytes())), s.as_bytes());
        }
        assert_eq!(b64(b"\xfb\xff"), "-_8");
        assert_eq!(un64("+/8="), b"\xfb\xff");
        assert!(sign("nothing", b"a").is_none() && sign("-----A-----MIIB-----B-----", b"a").is_none());
    }
    // makes a signature another program can check: EDGELUME_PEM=key.pem EDGELUME_OUT=sig cargo test signs -- --ignored
    #[test]
    #[ignore]
    fn signs() {
        let pem = std::fs::read_to_string(std::env::var("EDGELUME_PEM").unwrap()).unwrap();
        std::fs::write(std::env::var("EDGELUME_OUT").unwrap(), sign(&pem, b"hello").unwrap()).unwrap();
    }
    // asks the ones that need no key: cargo test open_work -- --ignored --nocapture
    #[test]
    #[ignore]
    fn open_work() {
        for t in ["num:leetcode:lee215", "num:leetcode:this-name-is-not-there-0", "num:npm:react", "num:npm:@types/node", "num:site:https://example.com", "num:site:https://no-such-host.invalid"] {
            let c = read(t);
            println!("{t}: {:?} {} {} | {} | {} | {:?}", c.mood, c.shown(), c.unit, c.line, c.note, c.rows.iter().map(|r| format!("{}={}", r.name, r.value)).collect::<Vec<_>>());
        }
        // a wrong key must be told apart from everything else
        for (id, n) in [("ghme", ""), ("stripe", ""), ("supabase", "a"), ("resend", ""), ("vercel", "a"), ("searchconsole", "a.b")] {
            println!("{id} with a wrong key: {:?}", ask_one(id, n, "wrong").err());
        }
    }
}

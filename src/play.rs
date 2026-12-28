// Only in debug builds: plays a script on a bar that is drawn in memory and saves pictures of it.
use crate::{cal, habits, screen, ai, apps, bar::*, blue, clips, config::*, custom::*, faces, geom::*, gfx::*, grab, live, notes, settings, shelf, sound, start, theme, tools, warp, widgets::*, wifi};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
};

// "set bar.r 30", "all bar.r 30" for four corners, "hue bar ff0000", "font Arial", "style 3", "plain"
fn tune(c: &mut Custom, cmd: &str, a: &[&str]) -> bool {
    let v = a.get(1).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let k = KNOBS.iter().position(|k| Some(&k.key) == a.first());
    match (cmd, k) {
        ("set", Some(k)) => c.set(ALL[k], v),
        ("all", Some(k)) => (0..4).for_each(|i| c.set(ALL[k + i], v)),
        ("set" | "all", None) => panic!("no knob {a:?}"),
        ("hue", _) => c.paint(HUES.iter().find(|h| h.1 == a[0]).expect("no such colour").0, hex(a[1])),
        ("font", _) => c.font = a.join(" "),
        ("style", _) => *c = styles().swap_remove(a[0].parse().unwrap()).2,
        ("seed", _) => *c = surprise(a[0].parse().unwrap()),
        ("corners", _) => corners(a[0].parse().unwrap()).into_iter().for_each(|(k, v)| c.set(k, v)),
        ("plain", _) => *c = Custom::default(),
        // "face clock Flip", "coat clock Night", "kit 3"; names with _ instead of a space
        ("face", _) => {
            let i = faces::slot(a[0]).unwrap();
            c.set_face(i, faces::FACES[i].1.iter().position(|n| n.replace(' ', "_") == a[1]).expect("no such face"));
        }
        ("coat", _) => c.set_coat(faces::slot(a[0]).unwrap(), faces::COATS.iter().position(|n| n.name.replace(' ', "_") == a[1]).expect("no such coat")),
        ("see", _) => c.set_see(faces::slot(a[0]).unwrap(), a[1].parse().unwrap()),
        ("kit", _) => faces::KITS[a[0].parse::<usize>().unwrap()].put_on(c),
        _ => return false,
    }
    true
}

// pulls a slider from one end to the other and back, and says how long the frames took
fn sweep(from: f32, to: f32, mut f: impl FnMut(f32)) -> String {
    let mut t: Vec<f32> = (0..160)
        .map(|i| {
            let x = (i as f32 / 80.0 - 1.0).abs();
            let s = Instant::now();
            f(from + (to - from) * (1.0 - x));
            let t = s.elapsed().as_secs_f32() * 1000.0;
            std::thread::sleep(Duration::from_millis(4));
            t
        })
        .collect();
    t.sort_by(f32::total_cmp);
    format!("middle {:.1} ms, 95% {:.1} ms, slowest {:.1} ms", t[80], t[152], t[159])
}

pub fn run(script: &str, out: &str) -> Result<()> {
    let out = Path::new(out);
    let _ = std::fs::create_dir_all(out);
    let text = std::fs::read_to_string(script).unwrap_or_default();
    let g = Gfx::new()?;
    if text.starts_with("settings") {
        return stage(g, &text, out);
    }
    if text.starts_with("grab") {
        return pick(g, &text, out);
    }
    if text.starts_with("note") {
        return cards(g, &text, out);
    }
    if text.starts_with("switch") {
        return list(g, &text, out);
    }
    if text.starts_with("warp") {
        return warps(g, &text, out);
    }
    let mut cfg = Config { enabled: true, imported: true, pins: apps::windows_pins(), h24: false, ..if text.lines().any(|l| l == "fresh") { Config::fresh() } else { Config::default() } };
    let at = cfg.items.iter().position(|i| i == "start").map(|i| i + 1).unwrap_or(0);
    for (i, p) in cfg.pins.iter().enumerate() {
        cfg.items.insert(at + i, format!("app:{}", p.key));
    }
    if let Some(l) = text.lines().find_map(|l| l.strip_prefix("items ")) {
        cfg.items = l.split_whitespace().map(String::from).collect();
    }
    apps::start();
    apps::scan();
    *live::LIVE.lock().unwrap() = Some(live::demo());
    *sound::MIXER.lock().unwrap() = Some(sound::demo());
    *wifi::STATE.lock().unwrap() = Some(wifi::demo());
    *blue::STATE.lock().unwrap() = Some(blue::demo());
    if !text.contains("empty lists") {
        clips::demo();
        shelf::demo();
        notes::demo();
        cal::demo();
        habits::demo();
        screen::demo_book();
        crate::toast::demo();
        tools::demo();
    }
    cfg.clips = !text.contains("clips off");
    if !text.contains("real start") {
        *start::HOME.lock().unwrap() = Some(start::demo());
    }
    let mut sh = Shared::new(g.clone(), cfg);
    sh.quiet = true;
    sh.lang = "EN".into();
    // "mon" = where a screen would be, so a real bar can sit above the one that is in use
    let v: Vec<i32> = text.lines().find_map(|l| l.strip_prefix("mon ")).unwrap_or("0 0 2560 1440").split_whitespace().filter_map(|v| v.parse().ok()).collect();
    let mon = RECT { left: v[0], top: v[1], right: v[2], bottom: v[3] };
    let mut b = Bar::new(&sh, mon, unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) })?;
    let mut carry = crate::Carry::default();
    let (lazy, mut sec) = (std::cell::Cell::new(false), 99);
    let mut go = |b: &mut Bar, sh: &mut Shared, ms: u64| {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut n = 0;
        while Instant::now() < end || n == 0 {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() } {
                unsafe { DispatchMessageW(&m) };
            }
            crate::events();
            if n % 12 == 0 {
                sh.refresh();
            }
            n += 1;
            sh.tick_theme(0.012);
            crate::paste(std::slice::from_ref(b), sh);
            carry.step(std::slice::from_mut(b), sh);
            if let Some((t, _)) = sh.tool.take() {
                crate::dry(&format!("tool {t:?}"));
            }
            if !sh.out.is_empty() {
                crate::dry(&format!("drag out {:?}", std::mem::take(&mut sh.out)));
                b.ui.left();
            }
            b.dirty |= !lazy.get();
            if lazy.get() && now().wSecond != sec {
                sec = now().wSecond;
                b.second();
            }
            if b.wants() {
                b.frame(sh);
            }
            std::thread::sleep(Duration::from_millis(6));
        }
    };
    for line in text.lines() {
        let mut w = line.split_whitespace();
        let Some(cmd) = w.next() else { continue };
        let a: Vec<&str> = w.collect();
        // paints only what moves, like the real one
        if cmd == "lazy" {
            lazy.set(a[0] == "1");
            continue;
        }
        let n = |i: usize| a.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let k = b.ui.scale;
        if tune(&mut sh.cfg.custom, cmd, &a) {
            sh.set_theme();
            continue;
        }
        if cmd == "sweep" {
            let k = KNOBS.iter().position(|k| k.key == a[0]).expect("no such knob");
            let t = sweep(n(1), n(2), |v| {
                sh.cfg.custom.set(ALL[k], v);
                sh.set_theme();
                sh.tick_theme(0.007);
                b.dirty = true;
                b.frame(&mut sh);
            });
            crate::dry(&format!("bar {} {t}", a[0]));
            continue;
        }
        // the mouse and the keys make the real one paint too
        b.dirty |= !matches!(cmd, "wait" | "shot");
        match cmd {
            "wait" => go(&mut b, &mut sh, n(0) as u64),
            // mouse: middle of a tile, a spot in the open panel, or a spot on the surface
            "tile" => {
                let r = b.tiles.iter().find(|t| t.key.starts_with(a[0]) || t.key.starts_with("app:") && t.key.contains(a[0])).map(|t| t.r).unwrap_or_default();
                b.ui.moved((r.cx() + n(1)) * k, (r.cy() + n(2)) * k);
            }
            "pop" => {
                let r = b.pop.as_ref().map(|p| p.rect()).unwrap_or_default();
                b.ui.moved((r.x + n(0)) * k, (r.y + n(1)) * k);
            }
            // the same from its lower right corner
            "popb" => {
                let r = b.pop.as_ref().map(|p| p.rect()).unwrap_or_default();
                b.ui.moved((r.r() - n(0)) * k, (r.b() - n(1)) * k);
            }
            "at" => b.ui.moved(n(0) * k, n(1) * k),
            "leave" => b.ui.left(),
            "open" => {
                let k = match a[0] {
                    "start" => PopKind::Start,
                    "search" => PopKind::Search,
                    "tray" => PopKind::Tray,
                    "volume" => PopKind::Sound,
                    "wifi" => PopKind::Wifi,
                    "blue" => PopKind::Blue,
                    "weather" => PopKind::Weather,
                    "clock" => PopKind::Calendar,
                    "media" => PopKind::Media,
                    "tools" => PopKind::Tools,
                    "clip" => PopKind::Clip,
                    "shelf" => PopKind::Shelf,
                    "bell" => PopKind::Bell,
                    "notes" => PopKind::Notes,
                    "calendar" => PopKind::Calendar,
                    "habits" => PopKind::Habits,
                    "screen" => PopKind::Screen,
                    "steam" => PopKind::Steam,
                    n if n.starts_with("num:") => PopKind::Num(crate::ui::id(n)),
                    m => PopKind::Ai(ai::maker(m).map(|m| m.0).unwrap_or(0) as u8),
                };
                b.toggle(&sh, k, a.get(1).unwrap_or(&a[0]));
            }
            // the script outside takes a picture of the screen now
            "look" => {
                let _ = std::fs::write(out.join(format!("{}.now", a[0])), format!("{} {}", b.ui.mouse.0, b.ui.mouse.1));
                go(&mut b, &mut sh, 500);
            }
            "close" => b.close_pop(),
            "say" => b.open(crate::pops::Body::Toast(a[1..].join(" "), 5.0), a[0]),
            // somebody listens or watches
            "mic" => live::put(|l| l.mic = a.iter().map(|s| s.to_string()).collect()),
            "cam" => live::put(|l| l.cam = a.iter().map(|s| s.to_string()).collect()),
            "micoff" => live::put(|l| l.mic_off = Some(true)),
            "awake" => live::put(|l| l.awake = true),
            // files are dragged over a tile or a spot on the surface, dropped, or taken away again
            "carry" | "drop" => {
                let r = b.tiles.iter().find(|t| t.key.starts_with(a[0])).map(|t| (t.r.cx(), t.r.cy())).unwrap_or((n(0), n(1)));
                let mut p = POINT { x: (r.0 * k) as i32, y: (r.1 * k) as i32 };
                let _ = unsafe { ClientToScreen(b.input, &mut p) };
                shelf::fake(Some(shelf::Over { hwnd: b.input.0 as isize, at: (p.x, p.y), files: vec!["C:\\Windows\\write.exe".into()], dropped: cmd == "drop" }));
            }
            "carryoff" => shelf::fake(None),
            // "badge brave 3": red numbers, 0 is a dot
            "badge" => {
                if let Some(t) = b.tiles.iter().find(|t| t.key.starts_with("app:") && t.key.contains(a[0])) {
                    sh.badges.now.insert(t.key[4..].into(), n(1) as u32);
                }
            }
            "badgeoff" => sh.badges.now.clear(),
            "note" => {
                crate::dry(&format!("== {} | pop {:?} shelf {} notes {:?}", a.join(" "), b.pop.as_ref().and_then(|p| p.kind()), live::snapshot().shelf, live::snapshot().notes));
            }
            "off" => (live::LIVE.lock().unwrap().as_mut().unwrap().wifi, live::LIVE.lock().unwrap().as_mut().unwrap().bt) = (Some(false), Some(false)),
            "down" => b.press(),
            "up" => b.release(&mut sh),
            "click" => {
                go(&mut b, &mut sh, 30);
                b.press();
                b.dirty = true;
                go(&mut b, &mut sh, 30);
                b.release(&mut sh);
                b.dirty = true;
                go(&mut b, &mut sh, 30);
            }
            "rclick" => b.ui.rclick = b.ui.hot.max(1),
            "wheel" => b.ui.wheel += n(0),
            "type" => b.ui.text += &a.join(" "),
            "key" => b.ui.keys.push(n(0) as u16),
            "theme" => {
                sh.cfg.theme = theme::find(a[0]).id.into();
                sh.set_theme();
            }
            "icons" => {
                sh.cfg.icons = a[0].into();
                sh.set_theme();
            }
            "size" => {
                sh.cfg.size = n(0);
                b.dirty = true;
            }
            "snug" => b.force(n(0) > 0.5),
            "wide" => sh.cfg.full_width = n(0) > 0.5,
            "blur" => sh.cfg.blur = n(0),
            "side" => sh.cfg.side = n(0) as u8,
            "live" => live::start(crate::window(w!("EdgelumeHost"), WS_EX_TOOLWINDOW, RECT::default()), &sh.cfg),
            "timer" => sh.cw.timer_go(),
            // "sky 61 1 -12 1": weather code, day or night, degrees, the sun is low
            "sky" => live::put(|l| {
                if let Some(w) = &mut l.weather {
                    (w.code, w.day, w.temp) = (n(0) as u32, n(1) > 0.5, n(2));
                    let day = w.day != (n(3) > 0.5);
                    w.hours.iter_mut().for_each(|h| h.day = day);
                }
            }),
            "h24" => sh.cfg.h24 = n(0) > 0.5,
            "seconds" => sh.cfg.seconds = n(0) > 0.5,
            "shot" => {
                go(&mut b, &mut sh, 20);
                b.surf.save(&out.join(format!("{}.raw", a[0])))?;
                let p = b.pop.as_ref().map(|p| p.rect()).unwrap_or_default();
                let mut s = format!("pop {} {} {} {}\nbar {} {} {} {}\n", p.x * k, p.y * k, p.w * k, p.h * k, b.body.x * k, b.body.y * k, b.body.w * k, b.body.h * k);
                for t in &b.tiles {
                    s += &format!("tile {} {} {} {} {}\n", t.r.x * k, t.r.y * k, t.r.w * k, t.r.h * k, t.key.replace(' ', "_"));
                }
                let _ = std::fs::write(out.join(format!("{}.txt", a[0])), s);
            }
            _ => {}
        }
    }
    let _ = now();
    Ok(())
}

// "note some.xml" shows a notification as a program would send it
fn cards(g: std::rc::Rc<Gfx>, text: &str, out: &Path) -> Result<()> {
    use crate::toast;
    apps::start();
    let mut sh = Shared::new(g, Config { imported: true, ..Default::default() });
    let mut b = crate::banner::Banner::new(&sh)?;
    let mut num = 0;
    for line in text.lines() {
        let mut w = line.split_whitespace();
        let Some(cmd) = w.next() else { continue };
        let a: Vec<&str> = w.collect();
        let n = |i: usize| a.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let go = |b: &mut crate::banner::Banner, sh: &mut Shared, ms: u64| {
            let end = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < end {
                sh.refresh();
                sh.tick_theme(0.012);
                b.f.dirty = true;
                b.frame(sh);
                std::thread::sleep(Duration::from_millis(6));
            }
        };
        if tune(&mut sh.cfg.custom, cmd, &a) {
            sh.set_theme();
            continue;
        }
        match cmd {
            // "own day:1 1 Title|text|button|button": one of our own
            "own" => {
                let l = a[2..].join(" ");
                let v: Vec<&str> = l.split('|').collect();
                toast::say(v[0], v[1], &v[2..], a[0], a[1] == "1");
                b.news();
                go(&mut b, &mut sh, 50);
            }
            "note" | "again" => {
                let s = std::fs::read_to_string(a[0]).unwrap_or_default();
                let mut t = toast::parse(&s).unwrap_or_default();
                num += (cmd == "note") as u64;
                (t.app, t.aumid) = (a.get(1).unwrap_or(&"Chat").replace('_', " "), a.get(2).unwrap_or(&"Microsoft.WindowsCalculator_8wekyb3d8bbwe!App").to_string());
                t.at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
                toast::put(Some(toast::Shown { n: num, rev: (cmd == "again") as u32, t: std::sync::Arc::new(t) }), None);
            }
            "gone" => toast::put(None, None),
            "wait" => go(&mut b, &mut sh, n(0) as u64),
            // counted from the left upper corner of the card
            "at" => b.f.ui.moved(36.0 + n(0), 36.0 + n(1)),
            "low" => b.f.ui.moved(36.0 + n(0), b.f.surf.h as f32 - 36.0 - n(1)),
            "leave" => b.f.ui.left(),
            "click" => {
                go(&mut b, &mut sh, 40);
                b.f.ui.pressed();
                go(&mut b, &mut sh, 40);
                b.f.ui.released();
                go(&mut b, &mut sh, 40);
            }
            "type" => b.f.ui.text += &a.join(" "),
            "key" => b.f.ui.keys.push(n(0) as u16),
            "theme" => {
                sh.cfg.theme = theme::find(a[0]).id.into();
                sh.set_theme();
            }
            "shot" => {
                go(&mut b, &mut sh, 20);
                b.f.surf.save(&out.join(format!("{}.raw", a[0])))?;
            }
            _ => {}
        }
    }
    Ok(())
}

// "switch 12" shows the window switcher with that many made-up windows
fn list(g: std::rc::Rc<Gfx>, text: &str, out: &Path) -> Result<()> {
    apps::start();
    let mut sh = Shared::new(g, Config { imported: true, pins: apps::windows_pins(), ..Default::default() });
    sh.refresh();
    let mut s = crate::switch::Switch::new(&sh)?;
    let names = ["Inbox", "Main.rs - Edgelume - Visual Studio Code", "Friends - Discord", "Some very long page title that never seems to end - YouTube - Brave", "Untitled", "Music"];
    for line in text.lines() {
        let mut w = line.split_whitespace();
        let Some(cmd) = w.next() else { continue };
        let a: Vec<&str> = w.collect();
        let n = |i: usize| a.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let go = |s: &mut crate::switch::Switch, sh: &mut Shared, ms: u64| {
            let end = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < end {
                sh.refresh();
                sh.tick_theme(0.012);
                s.frame(sh);
                std::thread::sleep(Duration::from_millis(6));
            }
        };
        if tune(&mut sh.cfg.custom, cmd, &a) {
            sh.set_theme();
            continue;
        }
        match cmd {
            "switch" => {
                let pins = sh.cfg.pins.clone();
                let v = (0..n(0) as usize).map(|i| apps::Win { hwnd: 7000 + i as isize, key: pins[i % pins.len()].key.clone(), title: names[i % names.len()].into() }).collect();
                s.start(&mut sh, v, HWND(7000 as _), false);
            }
            "wait" => go(&mut s, &mut sh, n(0) as u64),
            "tab" => s.tab(&mut sh, false),
            "key" => s.nav(&mut sh, windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(n(0) as u16)),
            "at" => s.f.ui.moved(n(0), n(1)),
            "theme" => {
                sh.cfg.theme = theme::find(a[0]).id.into();
                sh.set_theme();
            }
            "shot" => {
                go(&mut s, &mut sh, 20);
                s.f.surf.save(&out.join(format!("{}.raw", a[0])))?;
            }
            _ => {}
        }
    }
    Ok(())
}

// "grab text picture.png", then what the mouse does
fn pick(g: std::rc::Rc<Gfx>, text: &str, out: &Path) -> Result<()> {
    let first = text.lines().next().unwrap_or("");
    let mut w = first.splitn(3, ' ').skip(1);
    let mut s = grab::stage(&g, w.next().unwrap_or(""), w.next().unwrap_or(""))?;
    let mut log = String::new();
    for line in text.lines().skip(1) {
        let mut w = line.split_whitespace();
        let Some(cmd) = w.next() else { continue };
        let a: Vec<&str> = w.collect();
        let n = |i: usize| a.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        match cmd {
            "wait" => s.play(n(0) as u64),
            "at" => s.ui.moved(n(0), n(1)),
            "down" => s.press(),
            "up" => s.release(),
            "key" => s.key(n(0) as u16),
            "again" => s.got = None,
            "result" => log += &format!("{}\n", s.result()),
            "shot" => {
                s.play(20);
                s.surf.save(&out.join(format!("{}.raw", a[0])))?;
                let _ = std::fs::write(out.join(format!("{}.txt", a[0])), "");
            }
            _ => {}
        }
    }
    let _ = std::fs::write(out.join("result.txt"), log);
    Ok(())
}

// the same for the settings window
fn stage(g: std::rc::Rc<Gfx>, text: &str, out: &Path) -> Result<()> {
    apps::start();
    let mut s = settings::Stage::new(g)?;
    for line in text.lines() {
        let mut w = line.split_whitespace();
        let Some(cmd) = w.next() else { continue };
        let a: Vec<&str> = w.collect();
        let n = |i: usize| a.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        if tune(s.custom(), cmd, &a) {
            s.changed();
            continue;
        }
        if cmd == "sweep" {
            let k = KNOBS.iter().position(|k| k.key == a[0]).expect("no such knob");
            let t = sweep(n(1), n(2), |v| {
                s.custom().set(ALL[k], v);
                s.changed();
                s.one();
            });
            crate::dry(&format!("settings {} {t}", a[0]));
            continue;
        }
        match cmd {
            "tab" => s.tab(n(0) as usize),
            // the styles of one widget
            "wear" => s.wear(faces::slot(a[0]).unwrap()),
            "wait" => s.go(n(0) as u64),
            "page" => s.page(n(0) as usize),
            "hello" => s.hello(n(0) as usize),
            "over" => {
                crate::dry(&s.over());
            }
            "at" => s.ui().moved(n(0), n(1)),
            "leave" => s.ui().left(),
            "click" => {
                s.go(30);
                s.press();
                s.go(30);
                s.ui().released();
                s.go(30);
            }
            "down" => {
                s.go(30);
                s.press();
                s.go(30);
            }
            "up" => {
                s.ui().released();
                s.go(30);
            }
            "wheel" => s.wheel(n(0)),
            "log" => crate::dry(&format!("{} {:?}", a.join(" "), s.custom())).then_some(()).unwrap_or(()),
            "type" => s.ui().text += &a.join(" "),
            "key" => s.ui().keys.push(n(0) as u16),
            "theme" => s.theme(a[0]),
            "win" => s.size(n(0) as i32, n(1) as i32),
            "shot" => {
                s.go(20);
                s.save(&out.join(format!("{}.raw", a[0])))?;
                let _ = std::fs::write(out.join(format!("{}.txt", a[0])), s.spots());
            }
            _ => {}
        }
    }
    Ok(())
}

// n = window, kind, 1 for a click on the minimize button instead of the bar
fn flight(n: &[i32], out: &str, say: &dyn Fn(String)) {
    use windows::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    let h = windows::Win32::Foundation::HWND(n[0] as isize as _);
    let g = Gfx::new().unwrap();
    let mut c = Config { fly: n[1] as u8, ..Default::default() };
    (c.fly_ms, c.fly_back_ms) = (900.0, 900.0);
    let sh = Shared::new(g, c);
    let mut fly = crate::fly::Fly::default();
    fly.set(&sh.cfg);
    fly.front(&sh, h.0 as isize);
    let mut r = Default::default();
    unsafe { GetWindowRect(h, &mut r).unwrap() };
    let spot = R::mid((r.left + r.right) as f32 / 2.0 + 90.0, r.bottom as f32 + 190.0, 50.0, 50.0);
    let (w, t) = (r.right - r.left + 40, r.bottom - r.top + 250);
    let shot = |name: String| unsafe {
        let s = GetDC(None);
        let dc = CreateCompatibleDC(Some(s));
        let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -t, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = std::ptr::null_mut();
        let b = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut px, None, 0).unwrap();
        SelectObject(dc, b.into());
        let _ = BitBlt(dc, 0, 0, w, t, Some(s), r.left - 20, r.top - 20, SRCCOPY);
        let mut v: Vec<u8> = [w as u32, t as u32].iter().flat_map(|v| v.to_le_bytes()).collect();
        v.extend_from_slice(std::slice::from_raw_parts(px as *const u8, (w * t * 4) as usize));
        v[8..].chunks_exact_mut(4).for_each(|p| p[3] = 255);
        let _ = std::fs::write(name, v);
        let _ = (DeleteObject(b.into()), DeleteDC(dc), ReleaseDC(None, s));
    };
    for (leg, away) in [("a", true), ("b", false)] {
        if away && n[2] == 3 {
            // a tap: the mouse was on the button for a moment, then it is gone at once
            crate::fly::pretend_hover(n[0] as isize);
            let t = std::time::Instant::now();
            while t.elapsed().as_millis() < 450 {
                let mut m = MSG::default();
                while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                    unsafe { DispatchMessageW(&m) };
                }
                fly.step(&sh, &[], &|_, _| spot);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            say(format!("ready before: {}", fly.on()));
            crate::fly::pretend_hover(0);
            unsafe {
                let _ = PostMessageW(Some(h), WM_SYSCOMMAND, windows::Win32::Foundation::WPARAM(SC_MINIMIZE as usize), Default::default());
            }
        } else if away && n[2] == 2 {
            // the script outside tells that the button is down
            let mut t = std::time::Instant::now();
            while t.elapsed().as_millis() < if fly.on() { 120 } else { 2000 } {
                let was = fly.on();
                let mut m = MSG::default();
                while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                    unsafe { DispatchMessageW(&m) };
                }
                fly.step(&sh, &[], &|_, _| spot);
                if fly.on() && !was {
                    t = std::time::Instant::now();
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            say(format!("waits behind it: {}", fly.on()));
            unsafe {
                let _ = PostMessageW(Some(h), WM_SYSCOMMAND, windows::Win32::Foundation::WPARAM(SC_MINIMIZE as usize), Default::default());
            }
        } else if away && n[2] == 1 {
            let _ = unsafe { PostMessageW(Some(h), WM_SYSCOMMAND, windows::Win32::Foundation::WPARAM(SC_MINIMIZE as usize), Default::default()) };
        } else if away {
            apps::minimize(h.0 as isize);
        } else {
            apps::activate(h.0 as isize);
        }
        let start = std::time::Instant::now();
        let (mut next, mut frames, mut seen, mut slow) = (0, 0, false, 0.0f32);
        while start.elapsed().as_millis() < 1500 {
            crate::events();
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&m) };
            }
            let was = std::time::Instant::now();
            fly.step(&sh, &[], &|_, _| spot);
            slow = slow.max(was.elapsed().as_secs_f32() * 1000.0);
            if fly.on() && !seen {
                say(format!("{leg} layer after {:?}, that step {:?}", start.elapsed(), was.elapsed()));
            }
            if seen && !fly.on() {
                say(format!("{leg} over after {:?}, minimized {}", start.elapsed(), unsafe { IsIconic(h) }.as_bool()));
            }
            (seen, frames) = (fly.on(), frames + fly.on() as u32);
            let ms = start.elapsed().as_millis() as i32;
            // 2 = it is called back half way
            if away && n.get(3) == Some(&2) && ms > 450 && next < 9000 {
                next = 9000;
                apps::activate(h.0 as isize);
            }
            if n.get(3).is_none_or(|v| *v == 0) && ms >= next {
                shot(format!("{out}_{leg}_{ms:04}.raw"));
                next = ms + if ms < 90 { 1 } else { 85 };
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        say(format!("{leg} steps {frames}, slowest {slow:.1} ms"));
        unsafe {
            let mut q = Default::default();
            let _ = GetWindowRect(h, &mut q);
            say(format!("{leg} exists {} shown {} iconic {} at {q:?}, in front {}", IsWindow(Some(h)).as_bool(), IsWindowVisible(h).as_bool(), IsIconic(h).as_bool(), GetForegroundWindow() == h));
        }
        shot(format!("{out}_{leg}_9999.raw"));
    }
    fly.close();
}

// the window animations step by step. One line: kind, bend, x y w h of the window, x y of the icon
fn warps(g: std::rc::Rc<Gfx>, text: &str, out: &Path) -> Result<()> {
    let mut s = Surface::new(&g, Default::default(), 1500, 900)?;
    let _ = s.resize(1500, 900);
    let p = warp::sample(&g, 1100, 700, false, C::hex(0x4c8dff)).expect("window");
    for (n, l) in text.lines().skip(1).enumerate() {
        let v: Vec<f32> = l.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        let pen = Pen::new(&g, &s.dc);
        let start = std::time::Instant::now();
        for i in [0, 8, 18, 28, 38, 48, 58, 68, 78, 88, 95, 98] {
            s.begin();
            let to = R::mid(v[6], v[7], 38.0, 38.0);
            pen.stroke(to, 9.0, 1.0, C::w(0.5));
            warp::draw(&pen, &p, v[0] as u8, R::new(v[2], v[3], v[4], v[5]), to, i as f32 / 100.0, v[1]);
            s.end(0);
            s.save(&out.join(format!("w{n}_{i:02}.raw")))?;
        }
        let _ = std::fs::write(out.join(format!("w{n}.ms")), format!("{:?}", start.elapsed() / 12));
    }
    Ok(())
}

// parts that need the real screen, one at a time. What happened goes into a file
pub fn attempt(what: &str, out: &str) {
    use std::io::Write;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let say = |s: String| {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(out) {
            let _ = writeln!(f, "{s}");
        }
    };
    let (kind, spot) = what.split_once(':').unwrap_or((what, ""));
    let n: Vec<i32> = spot.split(',').filter_map(|v| v.parse().ok()).collect();
    if let "text" | "colour" | "shot" = kind {
        let tool = [grab::Tool::Text, grab::Tool::Colour, grab::Tool::Shot][["text", "colour", "shot"].iter().position(|k| *k == kind).unwrap()];
        let got = grab::go(&Gfx::new().unwrap(), tool);
        if let grab::Got::Shot(p) = &got {
            let _ = std::fs::write(format!("{out}.png"), crate::pics::png(p).unwrap());
        }
        return say(match got {
            grab::Got::Nothing => "nothing".into(),
            grab::Got::Text(s) => format!("text {s:?}"),
            grab::Got::Colour(c) => format!("colour {}", tools::hex(c)),
            grab::Got::Shot(p) => format!("picture {}x{}", p.w, p.h),
        });
    }
    // a real window of another program goes into a spot on the screen and comes back. Pictures of the screen show how
    if kind == "fly" {
        return flight(&n, out, &say);
    }
    // sends a silent notification and writes down what comes back from it
    if kind == "fire" {
        use windows::{core::Interface, Data::Xml::Dom::XmlDocument, Foundation::{IPropertyValue, TypedEventHandler}, UI::Notifications::*};
        let x = XmlDocument::new().unwrap();
        x.LoadXml(&HSTRING::from(std::fs::read_to_string(std::env::var("EDGELUME_XML").unwrap()).unwrap())).unwrap();
        let t = ToastNotification::CreateToastNotification(&x).unwrap();
        t.SetTag(&HSTRING::from(std::env::var("EDGELUME_TAG").unwrap_or("wl".into()))).unwrap();
        t.SetGroup(h!("edgelume")).unwrap();
        let log = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let l = log.clone();
        let _ = t.Activated(&TypedEventHandler::<ToastNotification, windows::core::IInspectable>::new(move |_, a| {
            let a: ToastActivatedEventArgs = a.ok()?.cast()?;
            let mut s = format!("activated {:?}", a.Arguments()?.to_string());
            for p in a.UserInput()? {
                s += &format!(" | {} = {:?}", p.Key()?, p.Value()?.cast::<IPropertyValue>()?.GetString()?.to_string());
            }
            l.lock().unwrap().push_str(&(s + "\n"));
            Ok(())
        }));
        let l = log.clone();
        let _ = t.Dismissed(&TypedEventHandler::<ToastNotification, ToastDismissedEventArgs>::new(move |_, a| {
            l.lock().unwrap().push_str(&format!("dismissed {:?}\n", a.ok()?.Reason()?.0));
            Ok(())
        }));
        let id = h!("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe");
        ToastNotificationManager::CreateToastNotifierWithId(id).unwrap().Show(&t).unwrap();
        let from = Instant::now();
        while from.elapsed().as_secs_f32() < n[0] as f32 && log.lock().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(40));
        }
        std::thread::sleep(Duration::from_millis(150));
        let s = log.lock().unwrap().clone();
        return say(format!("{:.1} s: {}", from.elapsed().as_secs_f32(), if s.is_empty() { "nothing came back".into() } else { s }));
    }
    // the real windows of this PC in the switcher, for some seconds
    if kind == "switch" {
        apps::start();
        apps::scan();
        std::thread::sleep(Duration::from_millis(500));
        let mut sh = Shared::new(Gfx::new().unwrap(), Config { imported: true, ..Config::load() });
        sh.refresh();
        let mut s = crate::switch::Switch::new(&sh).unwrap();
        s.tab(&mut sh, false);
        let from = Instant::now();
        let (mut frames, mut slow) = (0, 0.0f32);
        while from.elapsed().as_secs_f32() < n[0] as f32 {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() } {
                unsafe { DispatchMessageW(&m) };
            }
            crate::events().iter().for_each(|e| s.event(e));
            if s.wants() {
                let t = Instant::now();
                s.frame(&mut sh);
                frames += 1;
                slow = slow.max(t.elapsed().as_secs_f32() * 1000.0);
            }
            sh.refresh();
            std::thread::sleep(Duration::from_millis(4));
        }
        s.cancel();
        s.f.close();
        return say(format!("frames {frames}, slowest {slow:.1} ms"));
    }
    // panels of glass in all kinds of corners: x y seconds. The last one keeps growing and shrinking
    if kind == "glass" {
        use crate::{geom::*, gfx::CORNER};
        let mut sh = Shared::new(Gfx::new().unwrap(), Config { imported: true, ..Default::default() });
        sh.cfg.theme = theme::find("clear").id.into();
        sh.set_theme();
        let from = Instant::now();
        while from.elapsed().as_millis() < 900 {
            sh.tick_theme(0.02);
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut all: Vec<_> = (0..5).map(|_| crate::float::Float::new(&sh).unwrap()).collect();
        let from = Instant::now();
        while from.elapsed().as_secs_f32() < n[2] as f32 {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() } {
                unsafe { DispatchMessageW(&m) };
            }
            for (i, f) in all.iter_mut().enumerate() {
                f.choose(unsafe { windows::Win32::Graphics::Gdi::MonitorFromPoint(POINT { x: n[0], y: n[1] }, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST) });
                let k = f.ui.scale;
                f.place((n[0] - f.mon.left) as f32 / k + i as f32 * 240.0, (n[1] - f.mon.top) as f32 / k, 230.0, 160.0);
                let grow = if i == 4 { (from.elapsed().as_secs_f32() * 5.0).sin() * 30.0 } else { 0.0 };
                let r = R::mid(115.0, 80.0, 170.0 + grow, 90.0 + grow);
                CORNER.set([0, 1, 2, 0, 0][i]);
                let rad = if i == 3 { Rad([0.0, 40.0, 8.0, 24.0]) } else { Rad([26.0; 4]) };
                f.begin();
                let th = sh.th;
                f.glass(&th, true, r, r, rad, 1.0);
                f.end();
                f.show(true);
            }
            std::thread::sleep(Duration::from_millis(7));
        }
        all.iter_mut().for_each(|f| f.close());
        return say("done".into());
    }
    // a small window to drag files out of, or to drop them on
    let r = RECT { left: n[0], top: n[1], right: n[0] + 120, bottom: n[1] + 120 };
    let h = crate::window(w!("EdgelumeTry"), WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, r);
    unsafe {
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    if kind == "in" {
        shelf::accept(h);
    }
    let from = Instant::now();
    let mut last = String::new();
    while from.elapsed().as_secs() < 12 {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() } {
            unsafe { DispatchMessageW(&m) };
        }
        let down = crate::events().iter().any(|e| e.msg == WM_LBUTTONDOWN);
        if kind == "out" && down {
            let v: Vec<String> = ["win.ini", "System32\\notepad.exe"].iter().map(|f| format!("C:\\Windows\\{f}")).collect();
            let mut n = 0;
            let took = shelf::drag_out(&v, &mut || n += 1);
            let held = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
            say(format!("taken {took}, kept alive {}, button still down {held}", n > 5));
            break;
        }
        let o = shelf::over().map(|o| format!("{} files, dropped {}", o.files.len(), o.dropped)).unwrap_or("nothing over it".into());
        if kind == "in" && o != last {
            say(o.clone());
            last = o;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

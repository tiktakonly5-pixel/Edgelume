// The Steam games on this PC, read from the lists Steam keeps next to them
use crate::{bar::Shared, geom::*, gfx::*, icons::*, live::*, logos::STEAM, panel::*, pics, pops::MenuAct, theme::*, ui::*, widgets::*};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{Foundation::*, System::Registry::*},
};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Game {
    pub id: u32,
    pub name: String,
    // unix time
    pub last: i64,
    pub cover: Option<String>,
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Steam {
    pub there: bool,
    // played last comes first
    pub games: Vec<Game>,
    pub running: u32,
}
impl Steam {
    fn now(&self) -> Option<&Game> {
        self.games.iter().find(|g| g.id == self.running)
    }
}

const KEY: PCWSTR = w!("Software\\Valve\\Steam");

fn home() -> Option<PathBuf> {
    let (mut b, mut n) = ([0u16; 520], 1040u32);
    let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, w!("SteamPath"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) } == ERROR_SUCCESS;
    ok.then(|| PathBuf::from(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))).filter(|p| p.is_dir())
}
pub fn here() -> bool {
    home().is_some()
}
fn running() -> u32 {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, KEY, w!("RunningAppID"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as _), Some(&mut n));
    }
    v
}

// all "key" "value" lines of Steam's own format
fn pairs(s: &str) -> impl Iterator<Item = (String, String)> + '_ {
    s.lines().filter_map(|l| {
        let mut p = l.trim().strip_prefix('"')?.splitn(2, '"');
        let (k, rest) = (p.next()?, p.next()?.trim());
        let v = rest.strip_prefix('"')?.strip_suffix('"')?;
        Some((k.to_lowercase(), v.replace("\\\\", "\\")))
    })
}
fn game(manifest: &str) -> Option<Game> {
    let mut g = Game::default();
    let mut ready = false;
    for (k, v) in pairs(manifest) {
        match k.as_str() {
            "appid" if g.id == 0 => g.id = v.parse().ok()?,
            "name" if g.name.is_empty() => g.name = v,
            "lastplayed" => g.last = v.parse().unwrap_or(0),
            "stateflags" => ready = v.parse::<u32>().unwrap_or(0) & 4 != 0,
            _ => {}
        }
    }
    // helpers of Steam itself are not games
    let tool = g.id == 228980 || ["Proton", "Steam Linux Runtime", "Steamworks"].iter().any(|t| g.name.starts_with(t));
    (g.id != 0 && !g.name.is_empty() && ready && !tool).then_some(g)
}

// the tall picture from Steam's own store of pictures
fn cover(home: &Path, id: u32) -> Option<String> {
    let d = home.join("appcache/librarycache").join(id.to_string());
    let names = ["library_600x900.jpg", "library_capsule.jpg"];
    let find = |d: &Path| names.iter().map(|n| d.join(n)).find(|p| p.is_file());
    let p = find(&d).or_else(|| std::fs::read_dir(&d).ok()?.flatten().find_map(|e| find(&e.path())))?;
    Some(p.display().to_string().replace('/', "\\"))
}

pub fn read() -> Steam {
    let Some(h) = home() else { return Steam::default() };
    let mut dirs = vec![h.clone()];
    if let Ok(s) = std::fs::read_to_string(h.join("steamapps/libraryfolders.vdf")) {
        dirs.extend(pairs(&s).filter(|p| p.0 == "path").map(|p| PathBuf::from(p.1)));
    }
    let mut games: Vec<Game> = vec![];
    for d in dirs {
        let Ok(l) = std::fs::read_dir(d.join("steamapps")) else { continue };
        for f in l.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "acf")) {
            if let Some(mut g) = std::fs::read_to_string(&f).ok().and_then(|s| game(&s)) {
                if !games.iter().any(|o| o.id == g.id) {
                    g.cover = cover(&h, g.id);
                    games.push(g);
                }
            }
        }
    }
    games.sort_by(|a, b| b.last.cmp(&a.last).then(a.name.cmp(&b.name)));
    Steam { there: true, games, running: running() }
}

pub fn work() {
    if crate::testing() {
        return;
    }
    let mut full: Option<Instant> = None;
    let mut old = Steam::default();
    loop {
        if wanted("steam") {
            let mut new = old.clone();
            new.running = running();
            if new.running != old.running || full.is_none_or(|t| t.elapsed().as_secs() > 60) {
                full = Some(Instant::now());
                new = read();
            }
            if new != old {
                put(|l| l.steam = new.clone());
                old = new;
            }
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

pub fn tile(ui: &mut Ui, th: &Theme, s: &Steam, r: R) {
    let q = R::mid(r.x + 26.0, r.cy(), 32.0, 32.0);
    crate::ai::plate(ui, th, STEAM, q, th.tr * 0.68);
    let (x, w) = (q.r() + 10.0, r.r() - 13.0 - q.r() - 10.0);
    let (a, b) = match (s.now(), s.games.first()) {
        (Some(g), _) => ("Playing now".into(), g.name.clone()),
        (_, Some(g)) if g.last > 0 => ("Play again".into(), g.name.clone()),
        (_, Some(_)) => ("Steam".into(), format!("{} games", s.games.len())),
        _ => ("Steam".to_string(), if s.there { "No games yet" } else { "Not installed" }.into()),
    };
    ui.pen.text_max(&a, x, r.cy() - 9.0, 11.5, 600, th.text, Al::L, w);
    ui.pen.text_max(&b, x, r.cy() + 9.0, 11.0, 500, th.dim, Al::L, w);
}

const STEP: (f32, f32) = (98.0, 168.0);

#[derive(Default)]
pub struct Library {
    list: Scroll,
    pics: pics::Wholes,
}
impl Panel for Library {
    fn kind(&self) -> PopKind {
        PopKind::Steam
    }
    fn size(&mut self, _: &Ui, sh: &Shared, tall: f32) -> (f32, f32) {
        let n = sh.live.steam.games.len();
        let rows = n.div_ceil(4).max(1) as f32;
        (4.0 * STEP.0 + 24.0, if n == 0 { 150.0 } else { (52.0 + rows * STEP.1 + 54.0).min(tall).min(52.0 + STEP.1 * 2.5 + 54.0) })
    }
    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let mut acts = vec![];
        let s = sh.live.steam.clone();
        title(ui, th, r, "Steam");
        let foot = R::new(r.x + 8.0, r.b() - 43.0, r.w - 16.0, 36.0);
        if s.games.is_empty() {
            let t = if s.there { "Games you install show up here, ready to play." } else { "Steam isn't on this PC." };
            ui.pen.para(t, r.x + 20.0, r.y + 56.0, r.w - 40.0, 12.5, 500, th.dim);
        } else {
            let n = s.games.len();
            ui.pen.text(&if n == 1 { "1 game".into() } else { format!("{n} games") }, r.r() - 20.0, r.y + 28.0, 12.0, 500, th.dim, Al::R);
            let v = R::new(r.x + 12.0, r.y + 48.0, r.w - 24.0, r.h - 48.0 - 54.0);
            let tall = n.div_ceil(4) as f32 * STEP.1;
            let top = self.list.begin(ui, v, tall);
            for (i, g) in s.games.iter().enumerate() {
                let q = R::new(v.x + (i % 4) as f32 * STEP.0 + 2.0, top + (i / 4) as f32 * STEP.1, STEP.0 - 4.0, STEP.1 - 4.0);
                if q.b() < v.y || q.y > v.b() {
                    continue;
                }
                let k = sub(id("steam-game"), g.id as u64);
                glow(ui, th, k, q, soft(th, 0.8));
                let c = R::new(q.x + 6.0, q.y + 6.0, q.w - 12.0, (q.w - 12.0) * 1.5).grow(-1.5 * ui.press(k));
                let rad = soft(th, 0.5);
                let pic = match &g.cover {
                    Some(p) => pics::thumb(p),
                    None => pics::web(&format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{}/library_600x900.jpg", g.id)),
                };
                match pic {
                    Some(p) => self.pics.draw(&ui.pen, &p, c, rad),
                    None => {
                        ui.pen.fill(c, rad, th.track.a(0.6));
                        ui.pen.icon(GAMEPAD, c.cx(), c.cy(), 24.0, th.dim);
                    }
                }
                let on = g.id == s.running;
                ui.pen.text_max(&g.name, q.cx(), q.b() - 13.0, 11.0, if on { 600 } else { 500 }, if on { th.accent.mix(th.text, 0.35) } else { th.text }, Al::M, q.w - 8.0);
                if ui.clicked(k) {
                    acts.push(run(g));
                }
            }
            self.list.end(ui, th, id("steam-bar"), v, tall);
        }
        ui.pen.fill(R::new(r.x + 18.0, r.b() - 47.0, r.w - 36.0, 1.0), 0.0, th.track.a(0.5));
        let (t, to) = if s.there { ("Open Steam", "steam://open/main") } else { ("Get Steam", "https://store.steampowered.com/about/") };
        if link(ui, th, id("steam-open"), foot, OUT, t) {
            acts.push(Act::Open(to));
        }
        acts
    }
}

fn run(g: &Game) -> Act {
    Act::Menu(MenuAct::Run(format!("steam://rungameid/{}", g.id)))
}

pub fn tip(s: &Steam) -> String {
    match s.now() {
        Some(g) => format!("Playing {}", g.name),
        None => "Steam games".into(),
    }
}

// a name somebody typed -> number of a game on this PC
pub fn id_of(name: &str) -> Option<u32> {
    let low = name.to_lowercase();
    let g = read().games;
    g.iter().find(|g| g.name.to_lowercase() == low).or_else(|| g.iter().find(|g| g.name.to_lowercase().starts_with(&low))).map(|g| g.id)
}

pub fn demo() -> Steam {
    let g = |id, name: &str, last| Game { id, name: name.into(), last, cover: None };
    Steam { there: true, games: vec![g(730, "Counter-Strike 2", 9), g(105600, "Terraria", 8), g(413150, "Stardew Valley", 7), g(620, "Portal 2", 6), g(570, "Dota 2", 5), g(1, "A game with quite a long name", 4)], running: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifests() {
        let m = |id: &str, name: &str, f: u32| format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{f}\"\n\t\"LastPlayed\"\t\t\"1791739432\"\n}}");
        assert_eq!(game(&m("10", "Counter-Strike", 4)).unwrap(), Game { id: 10, name: "Counter-Strike".into(), last: 1791739432, cover: None });
        assert!(game(&m("228980", "Steamworks Common Redistributables", 4)).is_none());
        assert!(game(&m("10", "Half installed", 1026)).is_none());
        let p: Vec<_> = pairs("\"0\"\n{\n\t\"path\"\t\t\"D:\\\\Games\\\\Steam\"\n}").collect();
        assert_eq!(p, vec![("path".to_string(), "D:\\Games\\Steam".to_string())]);
    }
    // the games of this PC: only counts, no names
    #[test]
    #[ignore]
    fn real_games() {
        let s = read();
        println!("steam {} games {} with a cover {} in order {}", s.there, s.games.len(), s.games.iter().filter(|g| g.cover.is_some()).count(), s.games.is_sorted_by(|a, b| a.last >= b.last));
    }
}

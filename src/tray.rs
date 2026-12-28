// Icons of the programs that run in the background
use crate::{art::*, bar::*, geom::*, gfx::*, icons::*, live::*, panel::*, taskbar::*, theme::*, ui::*, wallpaper::Rgba, widgets::*};
use std::{
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Instant,
};

const STEP: f32 = 44.0;
static LIST: Mutex<Vec<TrayIcon>> = Mutex::new(vec![]);
static LOOK: Watch = Watch::new();

// asks Explorer for its icons, away from the drawing
pub fn look() {
    LOOK.keep(|| {
        let mut new = tray_icons();
        let mut l = LIST.lock().unwrap();
        for t in &mut new {
            // the same picture stays the same object
            if let Some(o) = l.iter().find(|o| (o.hwnd, o.id) == (t.hwnd, t.id)) {
                if o.img.as_ref().map(|i| &i.px) == t.img.as_ref().map(|i| &i.px) {
                    t.img = o.img.clone();
                }
            }
        }
        *l = new;
        drop(l);
        poke();
    });
}

#[derive(Default)]
pub struct Tray {
    at: Option<Instant>,
    // keeps the picture too, so its address stays its own
    arts: HashMap<usize, (Arc<Rgba>, Rc<Art>)>,
    look: Option<Icons>,
    name: String,
}

impl Tray {
    fn words(t: &TrayIcon, l: &Live) -> String {
        match t.own {
            Own::Net if l.link == Link::None => "Offline".into(),
            Own::Net => l.link_name.clone(),
            Own::Sound if l.muted => format!("Muted · {}", l.speaker),
            Own::Sound => format!("{:.0}% · {}", l.vol * 100.0, l.speaker),
            Own::Blue => "Bluetooth".into(),
            Own::Safe => "Windows Security".into(),
            _ => {
                let s = t.tip.lines().next().unwrap_or("").trim();
                if s.is_empty() && !t.exe.is_empty() { crate::apps::app_name(&t.exe) } else { s.into() }
            }
        }
    }
}

impl Panel for Tray {
    fn kind(&self) -> PopKind {
        PopKind::Tray
    }
    fn size(&mut self, _: &Ui, _: &Shared, _: f32) -> (f32, f32) {
        let n = LIST.lock().unwrap().len();
        let c = n.clamp(4, 6);
        (c as f32 * STEP + 20.0, n.div_ceil(c).max(1) as f32 * STEP + 48.0)
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        let mut acts = vec![];
        if self.at.is_none_or(|a| a.elapsed().as_secs_f32() > 1.0) {
            self.at = Some(Instant::now());
            look();
        }
        let list = LIST.lock().unwrap().clone();
        let ink = sh.look.1;
        if self.look != Some(ink) || self.arts.len() > 200 {
            self.look = Some(ink);
            self.arts.clear();
        }
        let cols = list.len().clamp(4, 6);
        let mut name = None;
        for (i, t) in list.iter().enumerate() {
            let c = R::mid(r.x + 10.0 + STEP * ((i % cols) as f32 + 0.5), r.y + 10.0 + STEP * ((i / cols) as f32 + 0.5), 40.0, 40.0);
            let k = sub(id("tray-i"), i as u64);
            let h = glow(ui, th, k, c, soft(th, 0.85));
            let s = 1.0 + 0.07 * h - 0.09 * ui.press(k);
            let l = &sh.live;
            let own = match t.own {
                Own::Net if l.link == Link::Lan => LAN,
                Own::Net if l.link == Link::None && l.wifi != Some(true) => WIFI_OFF,
                Own::Net => WIFI,
                Own::Sound if l.muted || l.vol < 0.005 => VOL0,
                Own::Sound if l.vol < 0.5 => VOL1,
                Own::Sound => VOL2,
                Own::Blue => BT,
                Own::Safe => SHIELD,
                Own::Power => BATTERY,
                Own::Eject => EJECT,
                Own::Meet => CAMERA,
                Own::No => "",
            };
            let calm = if h * (1.0 - h) < 0.01 { 1.0 } else { 0.0 };
            if !own.is_empty() {
                ui.pen.icon(own, c.cx(), c.cy(), 20.0 * s, th.text);
            } else if !t.exe.is_empty() {
                sh.pic(&ui.pen, &format!("find:{}", t.exe), &t.tip, &t.exe, R::mid(c.cx(), c.cy(), 23.0 * s, 23.0 * s), 1.0, calm);
            } else if let Some(m) = &t.img {
                // small pictures only grow in whole steps, anything between would be blurry
                let px = m.w.max(1) as f32;
                let side = px * (22.0 * ui.scale / px).floor().max(1.0) / ui.scale;
                let (_, a) = self.arts.entry(Arc::as_ptr(m) as usize).or_insert_with(|| {
                    let mut px = recolor(&m.px, ink);
                    round_square(&mut px, m.w as usize);
                    (m.clone(), Art::new(px, m.w))
                });
                ui.pen.art_in(a, R::mid(c.cx(), c.cy(), side, side), 1.0, ui.scale);
            } else {
                ui.pen.icon(WINDOW, c.cx(), c.cy(), 19.0 * s, th.dim);
            }
            if ui.over(k) {
                name = Some(Tray::words(t, &sh.live));
            }
            let (l, m) = (ui.clicked(k), ui.rclick == k);
            if l || m {
                ui.rclick = 0;
                acts.push(match t.own {
                    Own::Net => Act::Pop(PopKind::Wifi),
                    Own::Sound => Act::Pop(PopKind::Sound),
                    Own::Blue => Act::Pop(PopKind::Blue),
                    Own::Power => Act::Open("ms-settings:batterysaver"),
                    _ => {
                        tray_click(t, m, false);
                        if m && t.path.is_empty() { Act::TrayMenu } else { Act::Open("") }
                    }
                });
            }
        }
        // what the mouse is on, in words
        let on = ui.go(id("tray-cap"), name.is_some() as u32 as f32, SNAP);
        if let Some(n) = name {
            self.name = n;
        }
        let y = r.b() - 21.0;
        ui.pen.text(if list.is_empty() { "No background apps" } else { "Background apps" }, r.cx(), y, 11.5, 500, th.faint.a((1.0 - on * 1.6).max(0.0)), Al::M);
        ui.pen.text_max(&self.name, r.cx(), y, 11.5, 500, th.text.a((on * 1.6 - 0.6).max(0.0)), Al::M, r.w - 28.0);
        acts
    }
}

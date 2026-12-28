// The list of notifications that came while nobody looked
use crate::{banner::inner, bar::*, float::*, geom::*, gfx::*, icons::*, panel::*, pics::Wholes, theme::*, toast, toast::*, ui::*, widgets::*};
use std::collections::HashMap;

const WIDE: f32 = 380.0;

#[derive(Default)]
pub struct Inbox {
    list: Scroll,
    pics: Wholes,
    // how tall each one is, by its number
    tall: HashMap<u32, f32>,
    tips: Tips,
}

fn look(size: f32, weight: u16, dim: bool, most: usize) -> Look {
    Look { size, weight, dim, most, ..Default::default() }
}

impl Inbox {
    // Without draw it only says how tall it is
    fn item(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, t: &Toast, r: R, k: u64, draw: bool) -> f32 {
        let pic = 36.0;
        let (x, w) = (r.x + 12.0 + pic + 12.0, r.w - 12.0 * 2.0 - pic - 12.0);
        let mut y = r.y + 11.0;
        if draw {
            let q = ui.pen.snap(R::new(r.x + 12.0, r.y + 13.0, pic, pic));
            let path = format!("shell:AppsFolder\\{}", t.aumid);
            let key = format!("note:{}", t.aumid);
            let own = crate::toast::picture(&t.logo);
            // the picture of the person with the app in its corner
            match &own {
                Some(p) => self.pics.draw(&ui.pen, p, q, if t.round { pic / 2.0 } else { inner(th) }),
                None => match crate::toast::picture(&t.icon) {
                    Some(p) => self.pics.draw(&ui.pen, &p, R::mid(q.cx(), q.cy(), 32.0, 32.0), 7.0),
                    None => {
                        sh.pic(&ui.pen, &key, &t.app, &path, R::mid(q.cx(), q.cy(), 32.0, 32.0), 1.0, 1.0);
                    }
                },
            }
            if own.is_some() {
                sh.pic(&ui.pen, &key, &t.app, &path, ui.pen.snap(R::mid(q.r() - 3.0, q.b() - 3.0, 16.0, 16.0)), 1.0, 1.0);
            }
            let old = crate::banner::ago_of(t.at);
            let nw = ui.pen.text_max(&t.app, x, y + 7.0, 11.0, 600, th.dim, Al::L, w - 90.0);
            ui.pen.text(&old, x + nw + 7.0, y + 7.0, 11.0, 500, th.faint, Al::L);
            let near = ui.hover(k).max(ui.hover(sub(k, 1)));
            if near > 0.01 && cross(ui, th, sub(k, 1), r.r() - 7.0 - CROSS / 2.0, r.y + 7.0 + CROSS / 2.0, 0.95 * near) {
                toast::remove(vec![t.id]);
            }
        }
        y += 17.0;
        for (i, s) in t.words().iter().take(3).enumerate() {
            let l = if i == 0 { look(13.0, 600, false, 2) } else { look(12.0, 500, true, 3) };
            y += crate::banner::text(&ui.pen, th, s, &l, x, y, w, draw) + 2.0;
        }
        (y + 10.0 - r.y).max(62.0).round()
    }
}

impl Panel for Inbox {
    fn kind(&self) -> PopKind {
        PopKind::Bell
    }
    fn size(&mut self, _: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        let v = toast::list();
        let all: f32 = v.iter().map(|t| self.tall.get(&t.id).copied().unwrap_or(74.0) + 6.0).sum();
        (WIDE, if v.is_empty() { 190.0 } else { (52.0 + all + 14.0).max(150.0).min(tall).min(560.0) })
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        toast::looking();
        let mut acts = vec![];
        let v = toast::list();
        title(ui, th, r, "Notifications");
        let k = id("inbox-set");
        let q = ui.pen.snap(R::mid(r.r() - 31.0, r.y + 28.0, 30.0, 30.0));
        glow(ui, th, k, q, soft(th, 0.7));
        ui.pen.icon_w(GEAR, q.cx(), q.cy(), 16.0, 1.9, th.text.a(0.75));
        self.tips.add(ui, k, q, "Notification settings");
        if ui.clicked(k) {
            acts.push(Act::Open("ms-settings:notifications"));
        }
        if v.is_empty() {
            let cy = r.y + 46.0 + (r.h - 46.0) / 2.0;
            ui.pen.icon(BELL, r.cx(), cy - 30.0, 26.0, th.faint);
            ui.pen.text("Nothing new", r.cx(), cy + 2.0, 13.0, 600, th.text, Al::M);
            ui.pen.text("What your apps send you is kept here", r.cx(), cy + 22.0, 11.5, 500, th.dim, Al::M);
            std::mem::take(&mut self.tips).draw(ui, th, r);
            return acts;
        }
        let w = pill_w(ui, "Clear all");
        if pill(ui, th, id("inbox-clear"), R::new(q.x - 8.0 - w, q.cy() - 15.0, w, 30.0), "Clear all", 0.0) {
            toast::remove(v.iter().map(|t| t.id).collect());
        }

        let area = R::new(r.x + 12.0, r.y + 54.0, r.w - 24.0, r.h - 54.0 - 12.0);
        for t in v.iter() {
            if !self.tall.contains_key(&t.id) {
                let h = self.item(ui, sh, th, t, R::new(0.0, 0.0, area.w, 0.0), 0, false);
                self.tall.insert(t.id, h);
                ui.busy = true;
            }
        }
        let all: f32 = v.iter().map(|t| self.tall[&t.id] + 6.0).sum::<f32>() - 6.0;
        let mut y = self.list.begin(ui, area, all);
        let from = area.y - y;
        for t in v.iter() {
            let h = self.tall[&t.id];
            let k = sub(id("inbox"), t.id as u64);
            // the ones below move up when one goes
            let at = ui.go_from(sub(k, 9), y + from, y + from, SLIDE) - from;
            let q = R::new(area.x, at, area.w, h);
            y += h + 6.0;
            if q.b() < area.y || q.y > area.b() {
                continue;
            }
            ui.hit(k, q);
            let o = ui.hover(k).max(ui.hover(sub(k, 1)));
            ui.pen.fill(q, inner(th) * 1.3, th.track.a(0.42 + 0.4 * o));
            if th.bevel {
                bevel(&ui.pen, q, false);
            }
            self.item(ui, sh, th, t, q, k, true);
            if ui.clicked(k) {
                toast::open(t);
                acts.push(Act::Open(""));
            }
        }
        self.list.end(ui, th, id("inbox-l"), area, all);
        std::mem::take(&mut self.tips).draw(ui, th, r);
        acts
    }
}

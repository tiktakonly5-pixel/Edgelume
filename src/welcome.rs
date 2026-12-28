// The first start: hello, then three steps to pick how the bar looks
use super::*;
use crate::faces::KITS;

const STEPS: [(&str, &str); 3] = [("Pick a style", "The colours of the bar and everything that opens from it"), ("Pick your widgets", "How the clock, weather and the others look"), ("Place and size", "Where the bar sits and how big it is")];
const STYLES: [&str; 8] = ["liquid", "clear", "frost", "obsidian", "paper", "cobalt", "moss", "classic"];
// "" = the ones we come with
const SETS: [&str; 8] = ["", "Colour", "Flip", "Watch", "Dots", "Pastel", "Paper", "Quiet"];

fn push(ui: &mut Ui, th: &Theme, k: u64, r: R, s: &str, main: bool) -> bool {
    ui.hit(k, r);
    let (h, p) = (ui.hover(k), ui.press(k));
    let q = r.grow(-0.8 * p);
    ui.pen.fill(q, th.v(K::WinIn), if main { th.accent.mix(th.text, 0.12 * h) } else { th.track.a(0.75 + 0.6 * h) });
    if th.bevel {
        bevel(&ui.pen, q, p > 0.5);
    }
    ui.pen.text(s, q.cx(), q.cy(), 13.5, 600, if main { th.on_accent } else { th.text }, Al::M);
    ui.clicked(k)
}

impl Set {
    pub fn hello_at(&mut self, n: usize) {
        self.hello = Some(n);
        self.enter = Spring::at(0.0);
        self.dirty = true;
    }

    // all done, or skipped: the settings are there
    fn hello_over(&mut self, skip: bool) {
        if skip {
            let f = Config::fresh();
            let c = &mut self.sh.cfg;
            (c.theme, c.icons, c.custom, c.size, c.full_width, c.side) = (f.theme, f.icons, f.custom, f.size, f.full_width, f.side);
        }
        self.sh.cfg.met = true;
        self.hello = None;
        self.enter = Spring::at(0.0);
        self.change();
        self.flush();
    }

    pub fn hello_keys(&mut self, at: usize) {
        self.ui.text.clear();
        for k in std::mem::take(&mut self.ui.keys) {
            match VIRTUAL_KEY(k & 255) {
                VK_RETURN if at < 3 => return self.hello_at(at + 1),
                VK_RETURN => return self.hello_over(false),
                VK_ESCAPE if at > 0 => return self.hello_at(at - 1),
                _ => {}
            }
        }
    }

    // the bar as it will be, on a piece of the wallpaper
    fn hello_bar(&mut self, th: &Theme, r: R) {
        self.ui.pen.clip_round(r, rad(th));
        let src = self.scene(r, 1.0);
        let (t, look) = (self.sh.th, self.sh.look.1);
        let mut apps = 0;
        let mut items = self.sh.order.clone();
        items.retain(|i| {
            apps += i.starts_with("app:") as usize;
            !i.starts_with("app:") || apps <= 4
        });
        let c = &self.sh.cfg;
        let (size, full, side) = (c.size, c.full_width, c.side);
        let bar = &t.on(Area::Bar);
        let (tall, away, total) = (bar_h(bar), t.v(K::BarAway), self.mini_width(bar, &items));
        let fit = ((r.w - 50.0) / total).min((r.h - 26.0) / (tall + away)).min(1.7);
        let seed = id("hello-bar");
        let k = self.ui.go(sub(seed, 1), fit * (0.72 + 0.28 * (size - 0.7) / 0.8).min(1.0), SLIDE);
        let fill = self.ui.go(sub(seed, 2), full as u32 as f32, SLIDE).clamp(0.0, 1.0);
        let side = self.ui.go(sub(seed, 3), side.min(2) as f32 / 2.0, SLIDE);
        let edge = 14.0;
        let left = r.x + edge + (r.w - edge * 2.0 - total * k) * side;
        let low = r.b() - (away + 3.0) * k * (1.0 - fill);
        let (x0, x1) = (lerp(left, r.x - 4.0, fill), lerp(left + total * k, r.r() + 4.0, fill));
        let body = R::new(left + (x0 - left) / k, low - tall, (x1 - x0) / k, tall + 3.0 * fill);
        self.mini_in(&t, look, &items, (left, low), k, body, left, bar.rad(K::BarR).times(1.0 - fill), r, src, seed);
        self.ui.pen.unclip_round();
        self.ui.pen.stroke(r, rad(th), 1.0, th.track.a(0.4));
    }

    // two rows of four pictures to choose from
    fn hello_cards(&mut self, th: &Theme, a: R, step: usize) {
        let gap = 12.0;
        let (cw, ch) = ((a.w - gap * 3.0) / 4.0, (a.h - gap) / 2.0);
        let note = ch > 116.0;
        let ih = ch - if note { 48.0 } else { 32.0 };
        let (now, base) = (self.sh.cfg.custom.clone(), *find(&self.sh.cfg.theme));
        let items: Vec<String> = if step == 1 { self.sample(2, &["weather", "clock"]) } else { ["start", "weather", "clock"].map(String::from).to_vec() };
        let mut pick = None;
        for i in 0..8 {
            let r = R::new(a.x + (i % 4) as f32 * (cw + gap), a.y + (i / 4) as f32 * (ch + gap), cw, ch);
            let k = sub(id("hello-card"), (step * 10 + i) as u64);
            let (name, say, on, t, look, c);
            if step == 1 {
                let s = find(STYLES[i]);
                (name, say, on, c) = (s.name, s.note, self.sh.cfg.theme == s.id, now.clone());
                t = dress(s, &c);
                look = t.look(&self.sh.cfg.icons);
            } else {
                let mut d = now.clone();
                (name, say) = match KITS.iter().find(|k| k.name == SETS[i]) {
                    Some(k) => {
                        k.put_on(&mut d);
                        (k.name, if i == 1 { "The sky, covers and rings" } else { k.note })
                    }
                    None => {
                        d.undress();
                        let f = Config::fresh().custom.only_dress();
                        d.n.extend(f.n);
                        d.c.extend(f.c);
                        ("Edgelume", "As it comes")
                    }
                };
                on = d.only_dress() == now.only_dress();
                t = dress(&base, &d);
                look = self.sh.look.1;
                c = d;
            }
            let v = self.card(th, k, r, on);
            let q = R::new(r.x + 5.0, r.y + 5.0, r.w - 10.0, ih - 5.0);
            self.ui.pen.clip_round(q, rad(th).more(-4.0));
            let src = self.scene(q, 1.0 + 0.04 * v);
            let s = ((q.w - 20.0) / self.mini_width(&t, &items)).min((q.h - 12.0) / bar_h(&t)).min(1.0);
            self.mini(&t, look, &items, (q.cx(), q.cy() + bar_h(&t) * s / 2.0), s, q, src, k);
            self.ui.pen.unclip_round();
            self.ui.pen.text_max(name, r.x + 14.0, r.y + ih + 15.0, 13.0, 600, th.text, Al::L, r.w - 28.0);
            if note {
                self.ui.pen.text_max(say, r.x + 14.0, r.y + ih + 32.0, 11.0, 500, th.dim, Al::L, r.w - 28.0);
            }
            if self.ui.clicked(k) && !on {
                pick = Some((i, c));
            }
        }
        if let Some((i, c)) = pick {
            if step == 1 {
                self.sh.cfg.theme = STYLES[i].into();
            }
            self.sh.cfg.custom = c;
            self.change();
        }
    }

    fn hello_rows(&mut self, th: &Theme, a: R) {
        let (x, y, w) = (a.x, a.y, a.w);
        group(&self.ui.pen, th, R::new(x, y, w, row_h() * 4.0), 4);
        let r = row(&self.ui.pen, th, x, y, w, "Shape", "A bar that floats, or one from edge to edge");
        if let Some(i) = segment(&mut self.ui, th, id("hello-wide"), r, &["Floating", "Full width"], self.sh.cfg.full_width as usize) {
            self.sh.cfg.full_width = i == 1;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h(), w, "Position", "Which side everything sits on");
        if let Some(i) = segment(&mut self.ui, th, id("hello-side"), r, &["Left", "Middle", "Right"], self.sh.cfg.side.min(2) as usize) {
            self.sh.cfg.side = i as u8;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 2.0, w, "Size", "Everything on the bar grows together");
        let v = self.sh.cfg.size;
        if let Some(v) = slider(&mut self.ui, th, id("hello-size"), r, v, (0.7, 1.5, 0.05), &format!("{:.0}%", v * 100.0)) {
            self.sh.cfg.size = v;
            self.change();
        }
        let r = row(&self.ui.pen, th, x, y + row_h() * 3.0, w, "Icon colours", "Icons can be redrawn to match the bar");
        let ids = ["color", "theme", "mono", "tint"];
        let at = ids.iter().position(|i| *i == self.sh.cfg.icons).unwrap_or(0);
        if let Some(i) = segment(&mut self.ui, th, id("hello-icons"), r, &["Original", "Theme", "Grey", "Accent"], at) {
            self.sh.cfg.icons = ids[i].into();
            self.change();
        }
    }

    pub fn welcome(&mut self, th: &Theme, w: f32, h: f32, step: usize) {
        self.ui.pen.icon2(LOGO, 25.0, TOP / 2.0, 17.0, th.text, th.text.mix(if th.light { C::w(1.0) } else { C::k(1.0) }, 0.25).a(1.0));
        self.ui.pen.text("Edgelume", 41.0, TOP / 2.0, 13.0, 600, th.text, Al::L);
        let cw = (w - 72.0).min(1120.0);
        let x = (w - cw) / 2.0;
        self.ui.pen.alpha = self.enter.x.clamp(0.0, 1.0);
        let up = (1.0 - self.enter.x) * 14.0;
        if step == 0 {
            let r = R::new(x, TOP + 6.0, cw, (h - TOP - 236.0).clamp(180.0, 520.0));
            self.hello_bar(th, r);
            let y = r.b() + (h - r.b()) / 2.0 + up;
            self.ui.pen.text("Welcome to Edgelume", w / 2.0, y - 66.0, 32.0, 600, th.text, Al::M);
            self.ui.pen.text("Pick how your new taskbar looks in three short steps, or skip and use the standard look.", w / 2.0, y - 26.0, 13.5, 500, th.dim, Al::M);
            let b = R::new(w / 2.0 - 156.0, y + 6.0, 150.0, 42.0);
            let skip = push(&mut self.ui, th, id("hello-skip"), b, "Skip", false);
            let go = push(&mut self.ui, th, id("hello-go"), b.shift(162.0, 0.0), "Continue", true);
            self.ui.pen.text("You can change everything later, or go back to the Windows taskbar, in the settings.", w / 2.0, y + 76.0, 12.0, 500, th.dim, Al::M);
            self.ui.pen.alpha = 1.0;
            if skip {
                self.hello_over(true);
            } else if go {
                self.hello_at(1);
            }
            return;
        }

        let (name, note) = STEPS[step - 1];
        self.ui.pen.text(name, x + 2.0, TOP + 22.0 + up, 25.0, 600, th.text, Al::L);
        self.ui.pen.text(note, x + 2.0, TOP + 48.0 + up, 12.5, 500, th.dim, Al::L);
        self.ui.pen.text(&format!("Step {step} of 3"), x + cw - 2.0, TOP + 22.0, 12.5, 600, th.dim, Al::R);
        for i in 0..3 {
            let on = self.ui.go(sub(id("hello-dot"), i), (i < step as u64) as u32 as f32, SNAP);
            self.ui.pen.fill(R::new(x + cw - 122.0 + i as f32 * 42.0, TOP + 40.0, 36.0, 4.0), if th.bevel { 0.0 } else { 2.0 }, th.track.mix(th.accent, on));
        }
        let (top, low) = (TOP + 66.0, h - 66.0);
        let need = if step == 3 { row_h() * 4.0 } else { ((low - top) * 0.60).min(360.0) };
        let r = R::new(x, top, cw, (low - top - need - 14.0).max(70.0));
        self.hello_bar(th, r);
        let a = R::new(x, r.b() + 14.0 + up, cw, need);
        if step == 3 { self.hello_rows(th, a) } else { self.hello_cards(th, a, step) }

        let b = R::new(x, h - 52.0, 120.0, 38.0);
        let back = push(&mut self.ui, th, id("hello-back"), b, "Back", false);
        if step < 3 {
            self.ui.pen.text(["More styles are in the settings", "More widgets and looks are in the settings"][step - 1], w / 2.0, b.cy(), 12.0, 500, th.dim, Al::M);
        }
        let go = push(&mut self.ui, th, id("hello-go"), R::new(x + cw - 150.0, b.y, 150.0, b.h), if step == 3 { "Finish" } else { "Continue" }, true);
        self.ui.pen.alpha = 1.0;
        if back {
            self.hello_at(step - 1);
        } else if go && step == 3 {
            self.hello_over(false);
        } else if go {
            self.hello_at(step + 1);
        }
    }
}

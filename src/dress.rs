// The tab "Widgets" on the Customize page: ready sets, then faces and colours for each one
use super::*;
use crate::faces::{slot, COATS, FACES, KITS, SLOTS};

// name of the widget in this slot
fn name_of(i: usize) -> &'static str {
    match FACES[i].0 {
        "num" => "Apps and services",
        "ai" => "AI usage",
        w => WIDGETS.iter().find(|x| x.0 == w).map(|x| x.1).unwrap_or(w),
    }
}

impl Set {
    // the tile that stands for this slot: one of the user's own if there is one
    fn tile_of(&self, i: usize) -> String {
        let w = FACES[i].0;
        if !matches!(w, "num" | "ai") {
            return w.into();
        }
        let own = self.sh.order.iter().find(|o| slot(o) == Some(i) && (w == "ai" || self.demo.counts.contains_key(*o))).cloned();
        own.or_else(|| self.demo.counts.keys().next().filter(|_| w == "num").cloned()).unwrap_or("ai:claude".into())
    }

    pub fn dress_stage(&mut self, t: &Theme, b: R, src: R, look: Icons, seed: u64) {
        let mut items: Vec<String> = ["start", "media", "weather", "clock"].map(String::from).to_vec();
        let own = self.tile_of(self.tune.at);
        if !items.contains(&own) {
            items.push(own);
        }
        let away = t.v(K::BarAway);
        let k = ((b.w - 60.0) / self.mini_width(t, &items)).min((b.h - 34.0) / (bar_h(t) + away)).min(1.7);
        self.mini(t, look, &items, (b.cx(), b.b() - away * k), k, b, src, seed);
    }

    pub fn dress_page(&mut self, th: &Theme, x: f32, y: f32, w: f32) -> f32 {
        self.tune.top = y + self.scroll.x;
        let y = head(&self.ui.pen, th, x, y, "Ready for all widgets");
        let y = self.kits(th, x, y, w);
        if std::mem::take(&mut self.jump) {
            // y already has the scroll in it
            self.to = (self.to + y - self.tune.top - 6.0).max(0.0);
        }
        let y = head(&self.ui.pen, th, x, y, "Or one by one");
        let y = self.which(th, x, y, w);
        let y = self.see_through(th, x, y, w);
        let y = self.all_faces(th, x, y, w);
        self.all_coats(th, x, y, w)
    }

    // how much of the wallpaper goes through its background
    fn see_through(&mut self, th: &Theme, x: f32, y: f32, w: f32) -> f32 {
        let i = self.tune.at;
        let top = y;
        let y = head(&self.ui.pen, th, x, y, "Background");
        group(&self.ui.pen, th, R::new(x, y, w, row_h()), 1);
        let r = row(&self.ui.pen, th, x, y, w, "Transparency", "100% leaves only the letters and icons");
        let v = self.sh.cfg.custom.see(i);
        let k = sub(id("see"), i as u64);
        if let Some(v) = slider(&mut self.ui, th, k, r, v as f32, (0.0, 100.0, 5.0), &format!("{v}%")) {
            self.custom(k, |c| c.set_see(i, v as u8));
        }
        if self.for_all(th, id("see-all"), x + w, top) {
            self.custom(id("see-all"), |c| (0..SLOTS).for_each(|i| c.set_see(i, v)));
        }
        y + row_h() + 14.0
    }
    fn for_all(&mut self, th: &Theme, k: u64, right: f32, top: f32) -> bool {
        let s = "Use for all widgets";
        let bw = self.ui.pen.tw(s, 12.0, 600) + 28.0;
        small_button(&mut self.ui, th, k, R::new(right - bw, top - 7.0, bw, 28.0), s)
    }

    fn seen(&self, r: R) -> bool {
        r.b() > TOP && r.y < self.surf.h as f32 / self.ui.scale
    }

    fn kits(&mut self, th: &Theme, x: f32, y: f32, w: f32) -> f32 {
        let gap = 14.0;
        let n = ((w + gap) / (250.0 + gap)).floor().max(2.0);
        let cw = (w - gap * (n - 1.0)) / n;
        let ih = (cw * 0.34).round();
        let ch = ih + 50.0;
        let items: Vec<String> = ["weather", "clock", "volume"].map(String::from).to_vec();
        let (base, now) = (*find(&self.sh.cfg.theme), self.sh.cfg.custom.only_dress());
        let look = self.sh.look.1;
        let mut pick = None;
        for (i, kit) in KITS.iter().enumerate() {
            let r = R::new(x + (i as f32 % n) * (cw + gap), y + (i as f32 / n).floor() * (ch + gap), cw, ch);
            if !self.seen(r) {
                continue;
            }
            let mut c = self.sh.cfg.custom.clone();
            kit.put_on(&mut c);
            let k = sub(id("kit"), i as u64);
            let v = self.card(th, k, r, c.only_dress() == now);
            let q = R::new(r.x + 5.0, r.y + 5.0, r.w - 10.0, ih - 5.0);
            self.ui.pen.clip_round(q, rad(th).more(-4.0));
            let src = self.scene(q, 1.0 + 0.04 * v);
            let t = &dress(&base, &c);
            let s = ((q.w - 22.0) / self.mini_width(t, &items)).min((q.h - 14.0) / bar_h(t)).min(1.0);
            self.mini(t, look, &items, (q.cx(), q.cy() + bar_h(t) * s / 2.0), s, q, src, k);
            self.ui.pen.unclip_round();
            self.ui.pen.text_max(kit.name, r.x + 14.0, r.y + ih + 16.0, 13.0, 600, th.text, Al::L, r.w - 28.0);
            self.ui.pen.text_max(kit.note, r.x + 14.0, r.y + ih + 33.0, 11.0, 500, th.dim, Al::L, r.w - 28.0);
            if self.ui.clicked(k) {
                pick = Some(i);
            }
        }
        if let Some(i) = pick {
            self.custom(sub(id("kits"), i as u64), |c| KITS[i].put_on(c));
        }
        y + (KITS.len() as f32 / n).ceil() * (ch + gap) + 8.0
    }

    // names of all widgets, one of them is picked
    fn which(&mut self, th: &Theme, x: f32, y: f32, w: f32) -> f32 {
        let (mut cx, mut cy) = (x, y);
        let mut to = None;
        for i in 0..SLOTS {
            let s = name_of(i);
            let wide = self.ui.pen.tw(s, 12.0, 600) + 22.0;
            if cx + wide > x + w + 1.0 {
                (cx, cy) = (x, cy + 34.0);
            }
            let r = R::new(cx, cy, wide, 30.0);
            let k = sub(id("dress-w"), i as u64);
            self.ui.hit(k, r);
            let h = self.ui.hover(k);
            let on = self.ui.go(sub(k, 1), (i == self.tune.at) as u32 as f32, SNAP);
            let p = &self.ui.pen;
            p.fill(r, th.v(K::WinIn), th.hover.a(0.7 + 0.9 * h).mix(th.accent, on));
            p.text(s, r.cx(), r.cy(), 12.0, 600, th.dim.mix(th.text, h).mix(th.on_accent, on), Al::M);
            if self.ui.clicked(k) {
                to = Some(i);
            }
            cx += wide + 5.0;
        }
        if let Some(i) = to {
            self.dress_at(i);
        }
        cy + 30.0 + 18.0
    }
    pub fn dress_at(&mut self, i: usize) {
        self.tune.at = i.min(SLOTS - 1);
        (self.tune.hue, self.focus) = (None, 0);
    }

    fn all_faces(&mut self, th: &Theme, x: f32, y: f32, w: f32) -> f32 {
        let i = self.tune.at;
        let names = FACES[i].1;
        if names.len() < 2 {
            return y;
        }
        let y = head(&self.ui.pen, th, x, y, "Face");
        let key = self.tile_of(i);
        let bar = self.sh.th.on(Area::Bar);
        let gap = 12.0;
        // as many beside each other as the widest one allows
        let mut all = vec![];
        for f in 0..names.len() {
            let mut t = bar;
            t.faces[i] = f as u8;
            all.push((t, width(&t, &key, &self.demo, &self.sh.cfg)));
        }
        let most = all.iter().map(|a| a.1).fold(0.0, f32::max).min(216.0);
        let n = ((w + gap) / (most + 36.0 + gap)).floor().clamp(2.0, 6.0);
        let cw = (w - gap * (n - 1.0)) / n;
        let ch = H + 28.0 + 26.0;
        let mut pick = None;
        for (f, (t, ww)) in all.into_iter().enumerate() {
            let r = R::new(x + (f as f32 % n) * (cw + gap), y + (f as f32 / n).floor() * (ch + gap), cw, ch);
            if !self.seen(r) {
                continue;
            }
            let k = sub(id("face"), (i * 100 + f) as u64);
            self.card(th, k, r, bar.faces[i] as usize == f);
            let t = t.worn(&key);
            let s = ((r.w - 24.0) / ww).min(1.0);
            self.tile(&t, &key, R::mid(r.cx(), r.y + 14.0 + H / 2.0, ww, H), s, sub(k, 9));
            self.ui.pen.text_max(names[f], r.cx(), r.b() - 17.0, 12.0, 600, th.text, Al::M, r.w - 16.0);
            if self.ui.clicked(k) {
                pick = Some(f);
            }
        }
        if let Some(f) = pick {
            self.custom(sub(id("faces"), (i * 100 + f) as u64), |c| c.set_face(i, f));
        }
        y + (names.len() as f32 / n).ceil() * (ch + gap) + 8.0
    }

    // one tile as it looks on the bar, s times as large
    pub fn tile(&mut self, t: &Theme, key: &str, r: R, s: f32, k: u64) {
        let ghost = std::mem::replace(&mut self.ui.ghost, true);
        self.ui.pen.push(s, r.cx(), r.cy(), 0.0, 0.0);
        let rad = t.rad(K::TileR).times(H / t.v(K::BarH));
        // what lies behind it on the bar
        self.ui.pen.fill(r, rad, C(t.bar.1 .0, t.bar.1 .1, t.bar.1 .2, 0.55));
        tile_box(&self.ui.pen, t, r, rad, 0.0);
        self.ui.pen.stroke(r, rad, 1.0, t.track.a(0.7));
        // the bar can be taller, the tile here is not
        let mut t = *t;
        for i in 0..4 {
            t.k[K::TileR as usize + i] = rad.0[i];
        }
        (t.k[K::BarH as usize], t.k[K::Inner as usize]) = (H, 1.0);
        let mut cx = Ctx { th: &t, l: &self.demo, cfg: &self.sh.cfg, cw: &mut self.sh.cw, lang: "EN", acts: vec![] };
        draw(&mut self.ui, &mut cx, key, k, r);
        self.ui.pen.pop();
        self.ui.ghost = ghost;
    }

    fn all_coats(&mut self, th: &Theme, x: f32, y: f32, w: f32) -> f32 {
        let i = self.tune.at;
        let bar = self.sh.th.on(Area::Bar);
        let top = y;
        let y = head(&self.ui.pen, th, x, y, "Colours");
        let gap = 10.0;
        let n = ((w + gap) / (118.0 + gap)).floor().clamp(4.0, 9.0);
        let cw = (w - gap * (n - 1.0)) / n;
        let ch = 70.0;
        let own = self.tune.hue == Some(Spot::Coat(i));
        let mut pick = None;
        // the last one is a colour of the user's own
        for c in 0..=COATS.len() {
            let r = R::new(x + (c as f32 % n) * (cw + gap), y + (c as f32 / n).floor() * (ch + gap), cw, ch);
            if !self.seen(r) {
                continue;
            }
            let last = c == COATS.len();
            let k = sub(id("coat"), c as u64);
            let on = if bar.tints[i] != 0 { last } else { bar.coats[i] as usize == c && !last };
            self.card(th, k, r, on);
            let mut t = bar;
            if !last {
                (t.coats[i], t.tints[i]) = (c as u8, 0);
            }
            let q = R::mid(r.cx(), r.y + 27.0, 58.0, 32.0);
            if last && bar.tints[i] == 0 {
                self.ui.pen.stroke(q, 9.0f32.min(bar.tr), 1.4, th.faint);
                self.ui.pen.icon(DROPPER, q.cx(), q.cy(), 16.0, th.text);
            } else {
                let t = t.worn(FACES[i].0);
                let rad = 9.0f32.min(bar.tr);
                self.ui.pen.fill(q, rad, C(bar.bar.1 .0, bar.bar.1 .1, bar.bar.1 .2, 0.55));
                tile_box(&self.ui.pen, &t, q, rad, 0.0);
                self.ui.pen.stroke(q, rad, 1.0, th.track.a(0.7));
                self.ui.pen.text("Aa", q.cx() - 7.0, q.cy(), 14.0, 600, t.text, Al::M);
                self.ui.pen.dot(q.cx() + 14.0, q.cy(), 4.0, t.accent);
            }
            self.ui.pen.text_max(if last { "Your own" } else { COATS[c].name }, r.cx(), r.b() - 13.0, 11.0, 600, th.dim.mix(th.text, if on { 1.0 } else { 0.4 }), Al::M, r.w - 10.0);
            if self.ui.clicked(k) {
                pick = Some(c);
            }
        }
        // the same colours for all the others
        if self.for_all(th, id("coat-all"), x + w, top) {
            let (n, tint) = (bar.coats[i] as usize, bar.tints[i]);
            self.custom(id("coat-all"), |c| (0..SLOTS).for_each(|i| {
                c.set_coat(i, n);
                if tint != 0 {
                    c.tint(i, C::hex(tint & 0xffffff));
                }
            }));
        }
        if let Some(c) = pick {
            if c < COATS.len() {
                self.tune.hue = None;
                self.custom(sub(id("coats"), (i * 100 + c) as u64), |x| x.set_coat(i, c));
            } else if own {
                self.tune.hue = None;
            } else {
                self.tune.hue = Some(Spot::Coat(i));
                if bar.tints[i] == 0 {
                    // starts with what the tile wears now
                    let t = bar.worn(FACES[i].0);
                    let now = if bar.coats[i] > 1 { t.tile.0.mix(t.tile.1, 0.5) } else { C::hex(0x4a6fa5) };
                    self.custom(sub(id("coats"), (i * 100 + c) as u64), |x| x.tint(i, C(now.0, now.1, now.2, 1.0)));
                }
                self.show_hue();
            }
            self.focus = 0;
        }
        let mut y = y + ((COATS.len() + 1) as f32 / n).ceil() * (ch + gap);
        let open = self.tune.hue == Some(Spot::Coat(i));
        let v = self.ui.go(id("coat-open"), open as u32 as f32 * 216.0, SLIDE);
        if v > 1.0 {
            let a = R::new(x, y, w, v);
            if open && v < 215.0 {
                self.reveal(a.b());
            }
            group(&self.ui.pen, th, R { h: (v - 4.0).max(0.0), ..a }, 1);
            self.ui.pen.clip(a);
            let was = self.ui.clip.replace(clipped(&self.ui, a));
            let ghost = std::mem::replace(&mut self.ui.ghost, !open);
            self.picker(th, Spot::Coat(i), R::new(a.x + 18.0, a.b() - 200.0, a.w - 36.0, 184.0), sub(id("picker"), 500), open);
            self.ui.ghost = ghost;
            self.ui.clip = was;
            self.ui.pen.unclip();
            y += v;
        }
        y + 14.0
    }
}

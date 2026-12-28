// Drop files on the bar, take them out somewhere else later. The files stay where they are
use crate::{apps, bar::*, config, geom::*, gfx::*, icons::*, live, panel::*, pics::*, pops::*, theme::*, ui::*, widgets::*};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    sync::Mutex,
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Ole::*, SystemServices::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

static LIST: Mutex<Option<Vec<String>>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Vec<String>) -> T) -> T {
    f(LIST.lock().unwrap().get_or_insert_with(|| config::read("shelf.json")))
}
fn changed() {
    let n = with(|v| v.len());
    if !crate::unseen() {
        with(|v| config::write("shelf.json", v));
    }
    live::put(|l| l.shelf = n);
}
// files that were moved or deleted since are gone from here too
pub fn tidy() {
    let old = with(|v| v.len());
    with(|v| v.retain(|f| Path::new(f).exists()));
    if with(|v| v.len()) != old || live::snapshot().shelf != old {
        changed();
    }
}

pub fn add(files: &[String]) {
    with(|v| {
        for f in files.iter().rev() {
            v.retain(|o| !o.eq_ignore_ascii_case(f));
            v.insert(0, f.clone());
        }
        v.truncate(60);
    });
    changed();
}
fn remove(files: &[String]) {
    with(|v| v.retain(|o| !files.contains(o)));
    changed();
}

// what is being dragged over the bar now
#[derive(Clone)]
pub struct Over {
    pub hwnd: isize,
    pub at: (i32, i32),
    pub files: Vec<String>,
    pub dropped: bool,
}

thread_local! {
    static OVER: RefCell<Option<Over>> = const { RefCell::new(None) };
    // our own files are on their way out
    static OUT: Cell<bool> = const { Cell::new(false) };
    static TICK: Cell<Option<*mut (dyn FnMut() + 'static)>> = const { Cell::new(None) };
}

pub fn over() -> Option<Over> {
    OVER.with_borrow_mut(|o| if o.as_ref().is_some_and(|o| o.dropped) { o.take() } else { o.clone() })
}

#[implement(IDropTarget)]
struct Target {
    hwnd: isize,
    // shows the picture of the dragged files
    help: Option<IDropTargetHelper>,
}

impl Target_Impl {
    fn set(&self, files: Option<Vec<String>>, pt: &POINTL, dropped: bool, how: *mut DROPEFFECT) -> DROPEFFECT {
        OVER.with_borrow_mut(|o| {
            let files = files.or(o.take().map(|o| o.files)).unwrap_or_default();
            let ok = !files.is_empty() && !OUT.get();
            // offer what the source allows, a link is the most honest one
            let can = unsafe { *how };
            let e = if !ok { DROPEFFECT_NONE } else if can.contains(DROPEFFECT_LINK) { DROPEFFECT_LINK } else { can & DROPEFFECT_COPY };
            unsafe { *how = e };
            if ok {
                *o = Some(Over { hwnd: self.hwnd, at: (pt.x, pt.y), files, dropped });
            }
            e
        })
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, how: *mut DROPEFFECT) -> Result<()> {
        let files = d.as_ref().map(files_of).unwrap_or_default();
        let e = self.set(Some(files), pt, false, how);
        if let (Some(h), Some(d)) = (&self.help, d.as_ref()) {
            let _ = unsafe { h.DragEnter(HWND(self.hwnd as _), d, &POINT { x: pt.x, y: pt.y }, e) };
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, how: *mut DROPEFFECT) -> Result<()> {
        let e = self.set(None, pt, false, how);
        if let Some(h) = &self.help {
            let _ = unsafe { h.DragOver(&POINT { x: pt.x, y: pt.y }, e) };
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        OVER.set(None);
        if let Some(h) = &self.help {
            let _ = unsafe { h.DragLeave() };
        }
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, how: *mut DROPEFFECT) -> Result<()> {
        let files = d.as_ref().map(files_of).unwrap_or_default();
        let e = self.set(Some(files), pt, true, how);
        if let (Some(h), Some(d)) = (&self.help, d.as_ref()) {
            let _ = unsafe { h.Drop(d, &POINT { x: pt.x, y: pt.y }, e) };
        }
        Ok(())
    }
}

pub fn accept(h: HWND) {
    if crate::testing() {
        return;
    }
    unsafe {
        let _ = OleInitialize(None);
        let t: IDropTarget = Target { hwnd: h.0 as isize, help: CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok() }.into();
        let _ = RegisterDragDrop(h, &t);
    }
}
pub fn refuse(h: HWND) {
    unsafe {
        let _ = RevokeDragDrop(h);
    }
}

fn files_of(d: &IDataObject) -> Vec<String> {
    unsafe {
        let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let Ok(mut m) = d.GetData(&f) else { return vec![] };
        let h = HDROP(m.u.hGlobal.0);
        let n = DragQueryFileW(h, u32::MAX, None);
        let v = (0..n)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
                let l = DragQueryFileW(h, i, Some(&mut b)) as usize;
                String::from_utf16_lossy(&b[..l])
            })
            .filter(|s| !s.is_empty())
            .collect();
        ReleaseStgMedium(&mut m);
        v
    }
}

fn object(files: &[String]) -> Result<IDataObject> {
    unsafe {
        let mut ids: Vec<*const Common::ITEMIDLIST> = vec![];
        for f in files {
            let mut p = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(f), None, &mut p, 0, None).is_ok() {
                ids.push(p);
            }
        }
        let r = if ids.is_empty() { Err(Error::from_hresult(E_FAIL)) } else { SHCreateShellItemArrayFromIDLists(&ids).and_then(|a| a.BindToHandler(None, &BHID_DataObject)) };
        ids.iter().for_each(|p| CoTaskMemFree(Some(*p as _)));
        r
    }
}

// Runs until the user lets go. tick keeps the bar moving meanwhile. True = somebody took the files
pub fn drag_out(files: &[String], tick: &mut dyn FnMut()) -> bool {
    if crate::dry(&format!("drag out {files:?}")) {
        return false;
    }
    let Ok(d) = object(files) else { return false };
    unsafe extern "system" fn beat(_: HWND, _: u32, _: usize, _: u32) {
        if let Some(t) = TICK.take() {
            (*t)();
            TICK.set(Some(t));
        }
    }
    unsafe {
        let _ = OleInitialize(None);
        // only used while this function runs
        TICK.set(Some(std::mem::transmute::<*mut dyn FnMut(), *mut (dyn FnMut() + 'static)>(tick as *mut _)));
        OUT.set(true);
        let t = SetTimer(None, 0, 15, Some(beat));
        let r = SHDoDragDrop(None, &d, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
        let _ = KillTimer(None, t);
        OUT.set(false);
        TICK.set(None);
        let took = r.is_ok_and(|e| e != DROPEFFECT_NONE);
        if took {
            remove(files);
        }
        tidy();
        took
    }
}

#[derive(Default)]
pub struct Shelf {
    list: Scroll,
    press: Option<(u64, (f32, f32))>,
    menu: Option<Sheet>,
    pics: Squares,
    look: Option<Instant>,
}

const STEP: (f32, f32) = (80.0, 88.0);

impl Panel for Shelf {
    fn kind(&self) -> PopKind {
        PopKind::Shelf
    }
    fn size(&mut self, _: &Ui, _: &Shared, tall: f32) -> (f32, f32) {
        let n = with(|v| v.len());
        let rows = n.div_ceil(4).max(1) as f32;
        (4.0 * STEP.0 + 24.0, if n == 0 { 196.0 } else { (52.0 + rows * STEP.1 + 54.0).max(196.0).min(tall).min(460.0) })
    }

    fn draw(&mut self, ui: &mut Ui, sh: &mut Shared, th: &Theme, r: R) -> Vec<Act> {
        if !crate::unseen() && self.look.is_none_or(|t| t.elapsed().as_secs() >= 2) {
            self.look = Some(Instant::now());
            // a folder on the network can take its time
            std::thread::spawn(tidy);
        }
        let mut acts = vec![];
        let v = with(|v| v.clone());
        title(ui, th, r, "Shelf");
        let near = OVER.with_borrow(|o| o.is_some());
        let glow_in = ui.go(id("shelf-in"), near as u32 as f32, SNAP);
        if v.is_empty() {
            let b = R::new(r.x + 14.0, r.y + 50.0, r.w - 28.0, r.h - 64.0);
            ui.pen.fill(b, soft(th, 0.9), th.track.a(0.35 + 0.5 * glow_in));
            ui.pen.stroke(b, soft(th, 0.9), 1.0 + 0.6 * glow_in, th.track.mix(th.accent, glow_in));
            ui.pen.icon(SHELF, b.cx(), b.y + 38.0 - 3.0 * glow_in, 24.0, th.dim.mix(th.text, glow_in));
            ui.pen.text(if near { "Let go to keep them here" } else { "Drop files here" }, b.cx(), b.y + 70.0, 13.0, 600, th.text, Al::M);
            ui.pen.text("Drag them out again wherever you need them", b.cx(), b.y + 90.0, 11.5, 500, th.dim, Al::M);
            return acts;
        }
        ui.pen.text(&if v.len() == 1 { "1 file".into() } else { format!("{} files", v.len()) }, r.r() - 20.0, r.y + 28.0, 12.0, 500, th.dim, Al::R);
        if glow_in > 0.01 {
            ui.pen.stroke(r.grow(-3.0), (th.r - 3.0).max(0.0), 1.6, th.accent.a(glow_in));
        }
        let area = R::new(r.x + 12.0, r.y + 48.0, r.w - 24.0, r.h - 48.0 - 54.0);
        let tall = v.len().div_ceil(4) as f32 * STEP.1;
        let top = self.list.begin(ui, area, tall);
        let mut gone = None;
        for (i, f) in v.iter().enumerate() {
            let q = R::new(area.x + (i % 4) as f32 * STEP.0 + 2.0, top + (i / 4) as f32 * STEP.1, STEP.0 - 4.0, STEP.1 - 4.0);
            if q.b() < area.y || q.y > area.b() {
                continue;
            }
            let k = sub(id("shelf"), id(f));
            let h = glow(ui, th, k, q, soft(th, 0.8));
            let ic = R::mid(q.cx(), q.y + 32.0, 42.0, 42.0);
            let s = 1.0 - 0.08 * ui.press(k);
            match if icon_key(f).ends_with(f.as_str()) && Path::new(f).extension().is_none() { None } else { thumb(f) } {
                Some(p) => {
                    let a = self.pics.get(&p);
                    let c = R::mid(ic.cx(), ic.cy(), 44.0 * s, 44.0 * s);
                    ui.pen.clip_round(c, soft(th, 0.5));
                    ui.pen.art_in(&a, c, 1.0, ui.scale);
                    ui.pen.unclip_round();
                }
                None => {
                    sh.pic(&ui.pen, &icon_key(f), f, f, R::mid(ic.cx(), ic.cy(), 38.0 * s, 38.0 * s), 1.0, 1.0);
                }
            }
            let name = Path::new(f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(f.clone());
            ui.pen.text_max(&name, q.cx(), q.b() - 14.0, 11.0, 500, th.text, Al::M, q.w - 2.0);
            let kx = sub(k, 1);
            let x = R::mid(q.r() - 13.0, q.y + 13.0, 24.0, 24.0);
            let hx = ui.hover(kx);
            let a = h.max(hx);
            if a > 0.01 && self.press.is_none() {
                ui.hit(kx, x);
                float(ui, th, x.grow(-1.0 + hx), crate::float::edge(th, x.h));
                crate::float::x_mark(&mut ui.pen, th, x, th.text.a(a));
            }
            if ui.active == k {
                let m = ui.mouse_at();
                let from = self.press.filter(|p| p.0 == k).map(|p| p.1).unwrap_or(m);
                self.press = Some((k, from));
                if (m.0 - from.0).hypot(m.1 - from.1) > 6.0 {
                    self.press = None;
                    ui.active = 0;
                    sh.out = vec![f.clone()];
                }
            } else if self.press.is_some_and(|p| p.0 == k) {
                self.press = None;
            }
            if ui.clicked(kx) {
                gone = Some(f.clone());
            } else if ui.clicked(k) {
                acts.push(Act::Menu(MenuAct::Run(f.clone())));
            }
            if ui.rclick == k {
                ui.rclick = 0;
                self.menu = Some(Sheet::new(ui.mouse_at(), vec![
                    e(crate::icons::OUT, "Open", MenuAct::Run(f.clone())),
                    e(FOLDER, "Show in folder", MenuAct::Where(f.clone())),
                    e(COPY, "Copy path", MenuAct::Copy(f.clone())),
                ]));
            }
        }
        self.list.end(ui, th, id("shelf-l"), area, tall);
        if let Some(f) = gone {
            remove(&[f]);
        }

        // one handle for all of them
        let f = R::new(r.x + 14.0, r.b() - 46.0, r.w - 28.0, 34.0);
        let w = pill_w(ui, "Clear");
        let k = id("shelf-all");
        let b = R::new(f.x, f.y, f.w - w - 8.0, f.h);
        ui.hit(k, b);
        let h = ui.hover(k);
        ui.pen.fill(b, soft(th, 0.8), th.track.a(0.7 + 0.5 * h));
        if th.bevel {
            bevel(&ui.pen, b, false);
        }
        ui.pen.icon_w(COPY, b.x + 20.0, b.cy(), 15.0, 2.0, th.text);
        ui.pen.text_max("Drag all from here", b.x + 38.0, b.cy(), 12.0, 600, th.text, Al::L, b.w - 46.0);
        if ui.active == k {
            let m = ui.mouse_at();
            let from = self.press.filter(|p| p.0 == k).map(|p| p.1).unwrap_or(m);
            self.press = Some((k, from));
            if (m.0 - from.0).hypot(m.1 - from.1) > 6.0 {
                self.press = None;
                ui.active = 0;
                sh.out = v.clone();
            }
        } else if self.press.is_some_and(|p| p.0 == k) {
            self.press = None;
        }
        if pill(ui, th, id("shelf-clear"), R::new(f.r() - w, f.y, w, f.h), "Clear", 0.0) {
            remove(&v);
        }
        if let Some(m) = &mut self.menu {
            let (stay, act) = m.draw(ui, th, r);
            acts.extend(act.map(Act::Menu));
            if !stay {
                self.menu = None;
            }
        }
        acts
    }
}

// a file dropped on an app opens with it
pub fn open_with(app: &str, files: &[String]) -> bool {
    let app = apps::real(app);
    if !app.to_lowercase().ends_with(".exe") && !app.to_lowercase().ends_with(".lnk") {
        return false;
    }
    if crate::dry(&format!("open {files:?} with {app}")) {
        return true;
    }
    let args = files.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(" ");
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(app), &HSTRING::from(args), None, SW_SHOWNORMAL) };
    true
}

#[cfg(debug_assertions)]
pub fn demo() {
    let w = |n: &str| format!("C:\\Windows\\{n}");
    *LIST.lock().unwrap() = Some(vec![w("Web\\Wallpaper\\Windows\\img0.jpg"), w("win.ini"), w("Media"), w("notepad.exe"), w("Web\\Screen\\img100.jpg")]);
    changed();
}
#[cfg(debug_assertions)]
pub fn fake(o: Option<Over>) {
    OVER.set(o);
}

#[cfg(test)]
mod tests {
    use super::*;
    // the same calls Explorer makes when something is dragged over the bar
    #[test]
    fn dropping() {
        unsafe {
            OleInitialize(None).unwrap();
            let dir = std::env::var("WINDIR").unwrap();
            // from two different folders
            let v = vec![format!("{dir}\\win.ini"), format!("{dir}\\System32\\notepad.exe")];
            let d = object(&v).unwrap();
            let v: Vec<String> = files_of(&d);
            assert!(v.len() == 2 && v[1].to_lowercase().ends_with("\\system32\\notepad.exe"), "{v:?}");
            let t: IDropTarget = Target { hwnd: 7, help: None }.into();
            let key = MODIFIERKEYS_FLAGS(0);
            let mut how = DROPEFFECT_COPY | DROPEFFECT_LINK | DROPEFFECT_MOVE;
            t.DragEnter(&d, key, POINTL { x: 1, y: 2 }, &mut how).unwrap();
            assert_eq!(how, DROPEFFECT_LINK);
            assert!(over().is_some_and(|o| o.files == v && !o.dropped && o.at == (1, 2)));
            how = DROPEFFECT_COPY;
            t.DragOver(key, POINTL { x: 5, y: 6 }, &mut how).unwrap();
            assert_eq!(how, DROPEFFECT_COPY);
            assert!(over().is_some_and(|o| o.at == (5, 6) && o.hwnd == 7 && o.files.len() == 2));
            t.DragLeave().unwrap();
            assert!(over().is_none());
            how = DROPEFFECT_LINK;
            t.Drop(&d, key, POINTL { x: 9, y: 9 }, &mut how).unwrap();
            // told once, then forgotten
            assert!(over().is_some_and(|o| o.dropped && o.files == v));
            assert!(over().is_none());
        }
    }
}

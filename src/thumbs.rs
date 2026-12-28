// Live pictures of other windows, with round corners
use crate::{geom::*, gfx::*};
use std::{ffi::c_void, sync::OnceLock};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{DirectComposition::*, Dwm::*, Gdi::*},
        System::LibraryLoader::*,
        UI::WindowsAndMessaging::*,
    },
};

// Windows can hand out the picture as a layer, its own Alt + Tab is made with this
type Make = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

// without this one it refuses every change
const AS_LAYER: u32 = 0x4000000;

fn maker() -> Option<Make> {
    static F: OnceLock<Option<Make>> = OnceLock::new();
    *F.get_or_init(|| unsafe {
        let m = GetModuleHandleW(w!("dwmapi.dll")).ok()?;
        GetProcAddress(m, PCSTR(147 as _)).map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Make>(f))
    })
}

struct Layer {
    // offset, corners and opacity are on the outer one
    out: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
}

struct One {
    src: isize,
    id: isize,
    layer: Option<Layer>,
    was: [f32; 10],
    seen: bool,
}

#[derive(Default)]
pub struct Thumbs(Vec<One>);

// The part of a window people see: left, top, right, bottom inside of it, also while it is minimized.
// Around it is an invisible edge to grab the window by
fn part(h: HWND) -> RECT {
    let (mut w, mut e) = (RECT::default(), RECT::default());
    unsafe {
        let _ = GetWindowRect(h, &mut w);
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut e as *mut _ as _, 16).is_err() {
            e = w;
        }
        let edge = (e.left - w.left).max(0);
        if !IsIconic(h).as_bool() {
            return RECT { left: edge, top: (e.top - w.top).max(0), right: e.right - w.left, bottom: e.bottom - w.top };
        }
        let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let _ = GetWindowPlacement(h, &mut p);
        let r = p.rcNormalPosition;
        if p.flags.contains(WPF_RESTORETOMAXIMIZED) {
            let mut m = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut m);
            let out = if edge > 0 { edge + 1 } else { 0 };
            return RECT { left: out, top: out, right: out + m.rcWork.right - m.rcWork.left, bottom: out + m.rcWork.bottom - m.rcWork.top };
        }
        RECT { left: edge, top: 0, right: r.right - r.left - edge, bottom: r.bottom - r.top - edge }
    }
}

pub fn shape(h: isize) -> (f32, f32) {
    if crate::unseen() {
        return [(1920.0, 1080.0), (1300.0, 1000.0), (1600.0, 900.0), (700.0, 900.0)][h as usize % 4];
    }
    let r = part(HWND(h as _));
    ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32)
}

impl Thumbs {
    fn new_one(s: &Surface, dest: HWND, src: isize) -> Option<One> {
        let from = HWND(src as _);
        let one = |id, layer| One { src, id, layer, was: [f32::NAN; 10], seen: true };
        unsafe {
            let made = (|| -> Option<One> {
                let (root, f) = (s.root()?, maker()?);
                let c = &s.g.comp;
                let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | AS_LAYER, rcDestination: RECT { left: 0, top: 0, right: 16, bottom: 9 }, opacity: 255, fVisible: true.into(), ..Default::default() };
                let (mut v, mut id) = (std::ptr::null_mut(), 0);
                f(dest, from, 2, &p, c.as_raw(), &mut v, &mut id).ok().ok()?;
                let inner = IDCompositionVisual2::from_raw(v);
                let (out, clip) = (c.CreateVisual().ok()?, c.CreateRectangleClip().ok()?);
                out.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT).ok()?;
                out.AddVisual(&inner, false, None).ok()?;
                out.SetClip(&clip).ok()?;
                // false and no other layer = on top of everything
                root.AddVisual(&out, false, None).ok()?;
                Some(one(id, Some(Layer { out, clip })))
            })();
            made.or_else(|| Some(one(DwmRegisterThumbnail(dest, from).ok()?, None)))
        }
    }

    // area = where it goes, view = nothing outside of it is seen, both in real pixels
    #[allow(clippy::too_many_arguments)]
    pub fn put(&mut self, s: &Surface, dest: HWND, src: isize, area: R, view: R, rad: f32, alpha: f32) {
        if crate::unseen() {
            return;
        }
        let i = match self.0.iter().position(|t| t.src == src) {
            Some(i) => i,
            None => {
                let Some(t) = Thumbs::new_one(s, dest, src) else { return };
                self.0.push(t);
                self.0.len() - 1
            }
        };
        let t = &mut self.0[i];
        t.seen = true;
        unsafe {
            let from = part(HWND(src as _));
            let (x, y) = (area.x.round(), area.y.round());
            let (w, h) = ((area.r().round() - x).max(1.0), (area.b().round() - y).max(1.0));
            // what is left of it inside the view: left, top, right, bottom
            let cut = [view.x.max(x) - x, view.y.max(y) - y, view.r().min(x + w) - x, view.b().min(y + h) - y];
            let now = [x, y, w, h, cut[0] + cut[2] * 3.0, cut[1] + cut[3] * 3.0, alpha, rad, from.right as f32, from.bottom as f32];
            if now == t.was {
                return;
            }
            t.was = now;
            let dest = if t.layer.is_some() { RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 } } else { RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 } };
            let _ = DwmUpdateThumbnailProperties(
                t.id,
                &DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY | if t.layer.is_some() { AS_LAYER | DWM_TNP_RECTSOURCE } else { 0 },
                    rcDestination: dest,
                    rcSource: from,
                    opacity: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
                    fVisible: true.into(),
                    fSourceClientAreaOnly: false.into(),
                },
            );
            if let Some(l) = &t.layer {
                let _ = l.out.SetOffsetX2(x);
                let _ = l.out.SetOffsetY2(y);
                let _ = l.clip.SetLeft2(cut[0]);
                let _ = l.clip.SetTop2(cut[1]);
                let _ = l.clip.SetRight2(cut[2].max(cut[0]));
                let _ = l.clip.SetBottom2(cut[3].max(cut[1]));
                round(&l.clip, rad);
            }
        }
    }

    // Keep the crop from before the window minimized.
    pub fn keep(&mut self, src: isize) {
        if let Some(t) = self.0.iter_mut().find(|t| t.src == src) {
            t.seen = true;
        }
    }

    // after every frame: pictures that were not drawn go away
    pub fn end(&mut self, s: &Surface) {
        if self.0.is_empty() {
            return;
        }
        self.0.retain_mut(|t| {
            let keep = std::mem::take(&mut t.seen);
            if !keep {
                drop_one(s, t);
            }
            keep
        });
        unsafe {
            let _ = s.g.comp.Commit();
        }
    }
    pub fn clear(&mut self, s: &Surface) {
        self.0.iter_mut().for_each(|t| t.seen = false);
        self.end(s);
    }
}

// all corners of a layer
pub fn round(c: &IDCompositionRectangleClip, rad: f32) {
    for f in [
        IDCompositionRectangleClip::SetTopLeftRadiusX2,
        IDCompositionRectangleClip::SetTopLeftRadiusY2,
        IDCompositionRectangleClip::SetTopRightRadiusX2,
        IDCompositionRectangleClip::SetTopRightRadiusY2,
        IDCompositionRectangleClip::SetBottomLeftRadiusX2,
        IDCompositionRectangleClip::SetBottomLeftRadiusY2,
        IDCompositionRectangleClip::SetBottomRightRadiusX2,
        IDCompositionRectangleClip::SetBottomRightRadiusY2,
    ] {
        let _ = unsafe { f(c, rad) };
    }
}

fn drop_one(s: &Surface, t: &One) {
    unsafe {
        if let (Some(r), Some(l)) = (s.root(), &t.layer) {
            let _ = r.RemoveVisual(&l.out);
        }
        let _ = DwmUnregisterThumbnail(t.id);
    }
}

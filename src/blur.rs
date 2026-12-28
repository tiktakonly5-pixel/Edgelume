// The blur behind the glass. Windows makes it, we give it the exact shape of the panel
use crate::geom::*;
use crate::gfx::*;
use std::rc::Rc;
use windows::{
    core::*,
    Graphics::{IGeometrySource2D, IGeometrySource2D_Impl},
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::*, Dwm::*},
        System::WinRT::{Composition::*, Graphics::Direct2D::*, *},
        UI::WindowsAndMessaging::*,
    },
    UI::{Composition::Desktop::*, Composition::*, ViewManagement::UISettings},
};
use windows_numerics::*;

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Shape(ID2D1Geometry);
impl IGeometrySource2D_Impl for Shape_Impl {}
impl IGeometrySource2DInterop_Impl for Shape_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

thread_local! {
    // one per thread, it stays until the program ends
    static MAKER: Option<&'static Compositor> = make().ok();
}

fn make() -> Result<&'static Compositor> {
    // somebody switched off see-through things in Windows
    if !UISettings::new()?.AdvancedEffectsEnabled()? {
        return Err(E_FAIL.into());
    }
    let o = DispatcherQueueOptions { dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
    std::mem::forget(unsafe { CreateDispatcherQueueController(o)? });
    Ok(Box::leak(Box::new(Compositor::new()?)))
}

struct Glass {
    c: &'static Compositor,
    v: SpriteVisual,
    round: CompositionRoundedRectangleGeometry,
    clip: CompositionGeometricClip,
    _to: DesktopWindowTarget,
}

impl Glass {
    fn new(hwnd: HWND) -> Option<Glass> {
        let c = MAKER.with(|m| *m)?;
        let go = || -> Result<Glass> {
            let on = BOOL(1);
            // Windows 11 asks for this, 10 doesn't know it
            let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4) };
            accent(hwnd, 5);
            let to = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(&c.CreateHostBackdropBrush()?)?;
            let round = c.CreateRoundedRectangleGeometry()?;
            let clip = c.CreateGeometricClipWithGeometry(&round)?;
            v.SetClip(&clip)?;
            v.SetIsVisible(false)?;
            to.SetRoot(&v)?;
            Ok(Glass { c, v, round, clip, _to: to })
        };
        go().ok()
    }
    // r = inside of the window
    fn shape(&self, g: &Gfx, r: R, rad: Rad) -> Result<()> {
        let size = Vector2 { X: r.w, Y: r.h };
        self.v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        self.v.SetSize(size)?;
        match if Pen::odd(rad) { g.odd_box(r.w, r.h, rad, CORNER.get()) } else { None } {
            Some(p) => {
                let s: IGeometrySource2D = Shape(p.cast()?).into();
                self.clip.SetGeometry(&self.c.CreatePathGeometryWithPath(&CompositionPath::Create(&s)?)?)?;
            }
            None => {
                self.round.SetSize(size)?;
                self.round.SetCornerRadius(Vector2 { X: rad.0[0], Y: rad.0[0] })?;
                self.clip.SetGeometry(&self.round)?;
            }
        }
        self.v.SetIsVisible(true)
    }
}

type Key = ([i32; 10], [i32; 4], bool);

pub struct Blur {
    pub hwnd: HWND,
    // the window has this size all the time, only the shape in it moves. It never reaches into the next screen
    pub room: RECT,
    g: Rc<Gfx>,
    glass: Option<Glass>,
    // Windows always blurs a lot. Less than 1 lets some of the sharp picture through, 0 all of it
    pub thick: f32,
    last: Key,
}

impl Blur {
    pub fn new(g: &Rc<Gfx>, room: RECT) -> Blur {
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if !crate::unseen() {
            let hwnd = crate::window(w!("EdgelumePart"), ex | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_LAYERED, RECT::default());
            if let Some(b) = Glass::new(hwnd) {
                return Blur { hwnd, room, g: g.clone(), glass: Some(b), thick: 1.0, last: Default::default() };
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        // the old way, it can only do whole rectangles
        let hwnd = crate::window(w!("EdgelumePart"), ex, RECT::default());
        accent(hwnd, 3);
        Blur { hwnd, room, g: g.clone(), glass: None, thick: 1.0, last: Default::default() }
    }

    pub fn shown(&self) -> bool {
        self.last.2
    }

    // r = real pixels on the desktop
    pub fn place(&mut self, r: R, rad: impl Into<Rad>, show: bool) {
        if !show && !self.last.2 || crate::unseen() {
            return;
        }
        let m = self.room;
        let (r, rad) = (r.grow(-0.5), rad.into().more(-0.5).fit(r.w - 1.0, r.h - 1.0));
        let show = show && r.w > 1.0 && r.h > 1.0 && self.thick > if self.glass.is_some() { 0.01 } else { 0.5 };
        let q = if self.glass.is_some() { m } else { inner(r, rad, m) };
        let k = |v: f32| (v * 32.0).round() as i32;
        let key: Key = if show { ([k(r.x), k(r.y), k(r.w), k(r.h), k(rad.0[0]), k(rad.0[1]), k(rad.0[2]), k(rad.0[3]), CORNER.get() as i32, k(self.thick)], [q.left, q.top, q.right, q.bottom], true) } else { Default::default() };
        if key == self.last {
            return;
        }
        let same = show && self.last.2 && key.1 == self.last.1;
        self.last = key;
        if let Some(b) = &self.glass {
            let _ = b.v.SetOpacity(self.thick.clamp(0.0, 1.0));
            let _ = if show { b.shape(&self.g, r.shift(-m.left as f32, -m.top as f32), rad) } else { b.v.SetIsVisible(false) };
        }
        if same {
            return;
        }
        unsafe {
            let f = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
            let _ = if show { SetWindowPos(self.hwnd, None, q.left, q.top, (q.right - q.left).max(1), (q.bottom - q.top).max(1), f | SWP_SHOWWINDOW) } else { SetWindowPos(self.hwnd, None, 0, 0, 0, 0, f | SWP_NOMOVE | SWP_NOSIZE | SWP_HIDEWINDOW) };
        }
    }
}

// the largest rectangle that stays inside the round corners
fn inner(r: R, rad: Rad, m: RECT) -> RECT {
    let [a, b, c, d] = rad.0;
    let part = [0.293, 0.36, 0.5][CORNER.get().min(2) as usize];
    let far = |a: f32, b: f32| (a.max(b) * part).ceil();
    let p = |v: f32| v.round() as i32;
    RECT { left: p(r.x + far(a, d)).max(m.left), top: p(r.y + far(a, b)).max(m.top), right: p(r.r() - far(b, c)).min(m.right), bottom: p(r.b() - far(c, d)).min(m.bottom) }
}

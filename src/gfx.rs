use crate::geom::*;
use std::{cell::Cell, cell::RefCell, collections::HashMap, mem::ManuallyDrop, rc::Rc};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
        System::LibraryLoader::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq)]
pub enum Al {
    L,
    M,
    R,
}

#[derive(Clone)]
pub struct Laid {
    pub layout: IDWriteTextLayout,
    pub w: f32,
    pub h: f32,
    pub base: f32,
}

#[derive(Hash, PartialEq, Eq)]
struct TextKey(String, u32, u16, u32, bool);

pub struct Gfx {
    pub d3d: ID3D11Device,
    pub dxgi: IDXGIFactory2,
    pub d2d: ID2D1Factory1,
    pub dev: ID2D1Device,
    pub dw: IDWriteFactory6,
    pub comp: IDCompositionDesktopDevice,
    pub res: ID2D1DeviceContext,
    type_: Option<Type>,
    texts: RefCell<HashMap<TextKey, Laid>>,
    paths: RefCell<HashMap<(usize, u32, u32), ID2D1PathGeometry1>>,
    grads: RefCell<HashMap<[u32; 8], ID2D1LinearGradientBrush>>,
    boxes: RefCell<HashMap<[i32; 7], ID2D1PathGeometry1>>,
    // what the user picked: a font of the PC (empty = ours), its capitals, how big and how bold
    font: RefCell<(Vec<u16>, f32)>,
    text: Cell<(f32, i32)>,
    caps: RefCell<HashMap<String, f32>>,
    pub round: ID2D1StrokeStyle1,
    pub flat: ID2D1StrokeStyle1,
    // ends in a point, for the digits of an alarm clock
    pub sharp: ID2D1StrokeStyle1,
    covers: RefCell<Vec<(std::sync::Arc<crate::wallpaper::Rgba>, ID2D1Bitmap1)>>,
    pub lost: Cell<bool>,
    crisp: Option<IDWriteRenderingParams>,
}

pub fn px(r: R) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.r(), bottom: r.b() }
}
pub fn col(c: C) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}
pub fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn rr(r: R, rad: f32) -> D2D1_ROUNDED_RECT {
    let k = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT { rect: px(r), radiusX: k, radiusY: k }
}

thread_local! {
    // how corners are drawn: 0 round, 1 smooth like on a phone, 2 cut off
    pub static CORNER: Cell<u8> = const { Cell::new(0) };
    // every box of the last picture, for checking that corners fit into each other
    #[cfg(debug_assertions)]
    static SEEN: RefCell<Vec<(char, R, Rad, f32)>> = const { RefCell::new(vec![]) };
}

// one colour, or two from top to bottom
#[derive(Clone, Copy)]
enum Ink {
    One(C),
    Two(C, C),
}

impl Gfx {
    pub fn new() -> Result<Rc<Gfx>> {
        unsafe {
            let mut d3d = None;
            let soft = cfg!(debug_assertions) && std::env::var_os("EDGELUME_SOFT").is_some();
            for kind in [if soft { D3D_DRIVER_TYPE_WARP } else { D3D_DRIVER_TYPE_HARDWARE }, D3D_DRIVER_TYPE_WARP] {
                let r = D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None);
                if r.is_ok() {
                    break;
                }
            }
            let d3d: ID3D11Device = d3d.ok_or_else(|| Error::from(E_FAIL))?;
            let dxdev: IDXGIDevice = d3d.cast()?;
            let dxgi: IDXGIFactory2 = dxdev.GetAdapter()?.GetParent()?;
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dev = d2d.CreateDevice(&dxdev)?;
            let res = dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dw: IDWriteFactory6 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let cap = |c, join| D2D1_STROKE_STYLE_PROPERTIES1 { startCap: c, endCap: c, dashCap: c, lineJoin: join, miterLimit: 10.0, ..Default::default() };
            let round = d2d.CreateStrokeStyle(&cap(D2D1_CAP_STYLE_ROUND, D2D1_LINE_JOIN_ROUND), None)?;
            let flat = d2d.CreateStrokeStyle(&cap(D2D1_CAP_STYLE_FLAT, D2D1_LINE_JOIN_MITER), None)?;
            let sharp = d2d.CreateStrokeStyle(&cap(D2D1_CAP_STYLE_TRIANGLE, D2D1_LINE_JOIN_MITER), None)?;
            let type_ = load_type(&dw).ok();
            let crisp = crisp(&dw).ok();
            Ok(Rc::new(Gfx {
                d3d,
                dxgi,
                d2d,
                dev,
                dw,
                comp: DCompositionCreateDevice3(&dxdev)?,
                res,
                type_,
                texts: Default::default(),
                paths: Default::default(),
                grads: Default::default(),
                boxes: Default::default(),
                font: Default::default(),
                text: Cell::new((1.0, 0)),
                caps: Default::default(),
                round,
                flat,
                sharp,
                covers: Default::default(),
                lost: Cell::new(false),
                crisp,
            }))
        }
    }

    pub fn lay(&self, s: &str, size: f32, weight: u16, maxw: f32, wrap: bool) -> Laid {
        let key = TextKey(s.to_string(), size.to_bits(), weight, maxw.to_bits(), wrap);
        if let Some(l) = self.texts.borrow().get(&key) {
            return l.clone();
        }
        let l = self.lay_new(s, size, weight, maxw, wrap).expect("text layout");
        let mut t = self.texts.borrow_mut();
        if t.len() > 900 {
            t.clear();
        }
        t.insert(key, l.clone());
        l
    }

    // the same in another font, and how tall its capitals are
    fn lay_in(&self, font: &str, s: &str, size: f32, maxw: f32) -> (Laid, f32) {
        let name: Vec<u16> = if font.is_empty() { vec![] } else { font.encode_utf16().chain([0]).collect() };
        if name == self.font.borrow().0 {
            return (self.lay(s, size, 500, maxw, false), self.cap());
        }
        let key = TextKey(format!("{s}\0{font}"), size.to_bits(), 500, maxw.to_bits(), false);
        let old = self.texts.borrow().get(&key).cloned();
        let cap = if name.is_empty() { 0.7 } else { *self.caps.borrow_mut().entry(font.into()).or_insert_with(|| self.cap_of(&name).unwrap_or(0.7)) };
        if let Some(l) = old {
            return (l, cap);
        }
        let mine = self.font.replace((name, cap));
        let l = self.lay_new(s, size, 500, maxw, false).expect("text layout");
        self.font.replace(mine);
        self.texts.borrow_mut().insert(key, l.clone());
        (l, cap)
    }

    fn lay_new(&self, s: &str, size: f32, weight: u16, maxw: f32, wrap: bool) -> Result<Laid> {
        unsafe {
            let own = self.type_.as_ref();
            let font = self.font.borrow();
            let (name, coll) = match own {
                _ if !font.0.is_empty() => (PCWSTR(font.0.as_ptr()), None),
                Some(t) => (PCWSTR(t.name.as_ptr()), Some(&t.main)),
                None => (w!("Segoe UI"), None),
            };
            let weight = (weight as i32 + self.text.get().1).clamp(100, 900);
            let f: IDWriteFactory = self.dw.cast()?;
            let fmt = f.CreateTextFormat(name, coll, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?;
            // small text gets the sturdier letter shapes
            if let Ok(f3) = fmt.cast::<IDWriteTextFormat3>() {
                let _ = f3.SetAutomaticFontAxes(DWRITE_AUTOMATIC_FONT_AXES_OPTICAL_SIZE);
            }
            if !wrap {
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            }
            if maxw < 1.0e4 {
                let sign = f.CreateEllipsisTrimmingSign(&fmt)?;
                fmt.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign)?;
            }
            let u: Vec<u16> = s.encode_utf16().collect();
            let layout = f.CreateTextLayout(&u, &fmt, maxw.max(1.0), 2000.0)?;
            if let Some(t) = own {
                layout.cast::<IDWriteTextLayout2>()?.SetFontFallback(&t.rest)?;
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let mut lines = [DWRITE_LINE_METRICS::default(); 8];
            let mut n = 0;
            let _ = layout.GetLineMetrics(Some(&mut lines), &mut n);
            Ok(Laid { layout, w: m.widthIncludingTrailingWhitespace, h: m.height, base: lines[0].baseline })
        }
    }

    pub fn path(&self, d: &'static str, size: Option<(f32, f32)>) -> ID2D1PathGeometry1 {
        let (a, b) = size.unwrap_or_default();
        let k = (d.as_ptr() as usize, a.to_bits(), b.to_bits());
        if let Some(p) = self.paths.borrow().get(&k) {
            return p.clone();
        }
        let p = crate::icons::build(&self.d2d, d, size).expect("icon path");
        self.paths.borrow_mut().insert(k, p.clone());
        p
    }

    // how far the lines of an icon sit from the middle of its 24x24 box
    fn off(&self, d: &'static str) -> (f32, f32) {
        match unsafe { self.path(d, None).GetWidenedBounds(1.9, &self.round, None, 0.1) } {
            Ok(b) if b.left < b.right && b.right.is_finite() => ((b.left + b.right) / 2.0 - 12.0, (b.top + b.bottom) / 2.0 - 12.0),
            _ => (0.0, 0.0),
        }
    }

    // height of the capitals, as a part of the font size
    fn cap(&self) -> f32 {
        let own = self.font.borrow().1;
        if own > 0.0 {
            return own;
        }
        self.type_.as_ref().map(|t| t.cap).unwrap_or(0.7)
    }

    // another font, size or weight for all text
    pub fn set_text(&self, font: &str, size: f32, bold: i32) {
        let name: Vec<u16> = if font.is_empty() { vec![] } else { font.encode_utf16().chain([0]).collect() };
        let new = name != self.font.borrow().0;
        if !new && self.text.get() == (size, bold) {
            return;
        }
        if new {
            let cap = if name.is_empty() { None } else { self.cap_of(&name) };
            *self.font.borrow_mut() = if let Some(c) = cap { (name, c) } else { Default::default() };
        }
        self.text.set((size, bold));
        self.texts.borrow_mut().clear();
    }
    fn cap_of(&self, name: &[u16]) -> Option<f32> {
        unsafe {
            let mut c = None;
            self.dw.cast::<IDWriteFactory>().ok()?.GetSystemFontCollection(&mut c, false).ok()?;
            let (c, mut at, mut there) = (c?, 0, BOOL(0));
            c.FindFamilyName(PCWSTR(name.as_ptr()), &mut at, &mut there).ok()?;
            if !there.as_bool() {
                return None;
            }
            let mut m = DWRITE_FONT_METRICS::default();
            c.GetFontFamily(at).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?.GetMetrics(&mut m);
            Some((m.capHeight as f32 / m.designUnitsPerEm.max(1) as f32).clamp(0.4, 1.0))
        }
    }
    // all fonts on this PC that have letters
    pub fn fonts(&self) -> Vec<String> {
        let mut v = vec![];
        unsafe {
            let mut c = None;
            if let Ok(d) = self.dw.cast::<IDWriteFactory>() {
                let _ = d.GetSystemFontCollection(&mut c, false);
            }
            let Some(c) = c else { return v };
            for i in 0..c.GetFontFamilyCount() {
                let name = (|| -> Result<String> {
                    let f = c.GetFontFamily(i)?;
                    let one = f.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?;
                    if one.IsSymbolFont().as_bool() || !one.HasCharacter('g' as u32)?.as_bool() {
                        return Err(E_FAIL.into());
                    }
                    let n = f.GetFamilyNames()?;
                    let (mut at, mut there) = (0, BOOL(0));
                    n.FindLocaleName(w!("en-us"), &mut at, &mut there)?;
                    let mut b = [0u16; 120];
                    n.GetString(if there.as_bool() { at } else { 0 }, &mut b)?;
                    Ok(String::from_utf16_lossy(&b).trim_end_matches('\0').to_string())
                })();
                v.extend(name.ok().filter(|n| !n.is_empty() && !n.starts_with('@')));
            }
        }
        v.sort();
        v.dedup();
        v
    }

    // a box whose corners are not all the same or not round, with its left upper corner at 0, 0
    pub fn odd_box(&self, w: f32, h: f32, rad: Rad, style: u8) -> Option<ID2D1PathGeometry1> {
        let q = rad.fit(w, h).0;
        let k = |v: f32| (v * 32.0).round() as i32;
        let key = [k(w), k(h), k(q[0]), k(q[1]), k(q[2]), k(q[3]), style as i32];
        if let Some(g) = self.boxes.borrow().get(&key) {
            return Some(g.clone());
        }
        let made = unsafe {
            (|| -> Result<ID2D1PathGeometry1> {
                let p = self.d2d.CreatePathGeometry()?;
                let s = p.Open()?;
                // smooth corners begin earlier, as far as there is room
                let room = (w / 2.0).min(h / 2.0);
                let c = q.map(|r| match style {
                    1 if r > 0.1 => (r * 1.5).min(room.max(r)),
                    // a circle becomes an octagon and not a diamond
                    2 => r.min(room * 0.6),
                    _ => r,
                });
                s.BeginFigure(v2(c[0], 0.0), D2D1_FIGURE_BEGIN_FILLED);
                // the corner itself, the way into it and the way out
                for (i, (cx, cy, inx, iny, ox, oy)) in [(w, 0.0, -1.0, 0.0, 0.0, 1.0), (w, h, 0.0, -1.0, -1.0, 0.0), (0.0, h, 1.0, 0.0, 0.0, -1.0), (0.0, 0.0, 0.0, 1.0, 1.0, 0.0)].into_iter().enumerate() {
                    let r = c[(i + 1) % 4];
                    s.AddLine(v2(cx + inx * r, cy + iny * r));
                    if r < 0.05 {
                        continue;
                    }
                    let end = v2(cx + ox * r, cy + oy * r);
                    match style {
                        2 => s.AddLine(end),
                        _ => {
                            let t = if style == 1 { 0.30 } else { 0.4477 };
                            s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(cx + inx * r * t, cy + iny * r * t), point2: v2(cx + ox * r * t, cy + oy * r * t), point3: end });
                        }
                    }
                }
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
                s.Close()?;
                Ok(p)
            })()
            .ok()?
        };
        let mut b = self.boxes.borrow_mut();
        if b.len() > 700 {
            b.clear();
        }
        b.insert(key, made.clone());
        Some(made)
    }

    fn grad(&self, dc: &ID2D1DeviceContext, a: C, b: C) -> ID2D1LinearGradientBrush {
        let k = [a.0, a.1, a.2, a.3, b.0, b.1, b.2, b.3].map(|v| (v * 1000.0) as u32);
        if let Some(g) = self.grads.borrow().get(&k) {
            return g.clone();
        }
        unsafe {
            let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: col(a) }, D2D1_GRADIENT_STOP { position: 1.0, color: col(b) }];
            let sc = dc
                .CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_16BPC_FLOAT, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)
                .expect("gradient");
            let g = dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default(), None, &sc).expect("gradient");
            let mut m = self.grads.borrow_mut();
            if m.len() > 1500 {
                m.clear();
            }
            m.insert(k, g.clone());
            g
        }
    }

    // forgets everything that can be made again, here and on the graphics card
    pub fn trim(&self) {
        self.texts.take();
        self.paths.take();
        self.grads.take();
        self.boxes.take();
        self.covers.take();
        unsafe {
            self.dev.ClearResources(0);
            if let Ok(d) = self.d3d.cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }

    // rgba, premultiplied
    pub fn bitmap(&self, data: &[u8], w: u32, h: u32) -> Option<ID2D1Bitmap1> {
        self.bitmap_in(data, w, h, DXGI_FORMAT_R8G8B8A8_UNORM)
    }
    // Windows itself has blue first
    pub fn bitmap_bgr(&self, data: &[u8], w: u32, h: u32) -> Option<ID2D1Bitmap1> {
        self.bitmap_in(data, w, h, DXGI_FORMAT_B8G8R8A8_UNORM)
    }
    // made by another thread with `texture`
    pub fn bitmap_of(&self, t: &ID3D11Texture2D) -> Option<ID2D1Bitmap1> {
        let p = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        unsafe { self.res.CreateBitmapFromDxgiSurface(&t.cast::<IDXGISurface>().ok()?, Some(&p)).ok() }
    }
    fn bitmap_in(&self, data: &[u8], w: u32, h: u32, format: DXGI_FORMAT) -> Option<ID2D1Bitmap1> {
        if w == 0 || h == 0 || data.len() < (w * h * 4) as usize {
            return None;
        }
        unsafe {
            let p = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: ManuallyDrop::new(None),
            };
            self.res.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(data.as_ptr() as _), w * 4, &p).ok()
        }
    }
}

// Any thread may do this. A big picture takes many milliseconds to get to the graphics card
pub fn texture(d: &ID3D11Device, data: &[u8], w: u32, h: u32) -> Option<ID3D11Texture2D> {
    if w == 0 || h == 0 || data.len() < (w * h * 4) as usize {
        return None;
    }
    let p = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let v = D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr() as _, SysMemPitch: w * 4, SysMemSlicePitch: 0 };
    let mut t = None;
    unsafe { d.CreateTexture2D(&p, Some(&v), Some(&mut t)).ok()? };
    t
}

// a little more contrast than Windows uses, light letters on dark look sharper with it
fn crisp(dw: &IDWriteFactory6) -> Result<IDWriteRenderingParams> {
    unsafe {
        let f: IDWriteFactory3 = dw.cast()?;
        f.CreateCustomRenderingParams(1.8, 0.5, 1.0, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC, DWRITE_GRID_FIT_MODE_DISABLED)?.cast()
    }
}

// Google Sans Flex, with Google Sans for the letters it does not have
const FLEX: &[u8] = include_bytes!("../assets/flex-latin.woff2");
const MORE: &[(&[u8], &[(u32, u32)])] = &[
    (include_bytes!("../assets/flex-latin-ext.woff2"), &[(0x0100, 0x02BA), (0x20A0, 0x20AB), (0x20AD, 0x20C0)]),
    (include_bytes!("../assets/flex-vietnamese.woff2"), &[(0x1EA0, 0x1EF9)]),
    (include_bytes!("../assets/flex-symbols.woff2"), &[(0x2190, 0x2190), (0x2192, 0x2192), (0x2194, 0x2199)]),
    (include_bytes!("../assets/sans-greek.woff2"), &[(0x0370, 0x03FF)]),
    (include_bytes!("../assets/sans-cyrillic.woff2"), &[(0x0400, 0x045F), (0x0490, 0x0491), (0x04B0, 0x04B1), (0x2116, 0x2116)]),
    (include_bytes!("../assets/sans-cyrillic-ext.woff2"), &[(0x0460, 0x048F), (0x0492, 0x04AF), (0x04B2, 0x052F), (0x20B4, 0x20B4)]),
];

struct Type {
    main: IDWriteFontCollection,
    name: Vec<u16>,
    rest: IDWriteFontFallback,
    cap: f32,
}

fn load_type(dw: &IDWriteFactory6) -> Result<Type> {
    unsafe {
        let loader = dw.CreateInMemoryFontFileLoader()?;
        dw.RegisterFontFileLoader(&loader)?;
        let load = |data: &[u8]| -> Result<IDWriteFontCollection> {
            let stream = dw.UnpackFontFile(DWRITE_CONTAINER_TYPE_WOFF2, data.as_ptr() as _, data.len() as u32)?;
            let size = stream.GetFileSize()?;
            let (mut p, mut ctx) = (std::ptr::null_mut(), std::ptr::null_mut());
            stream.ReadFileFragment(&mut p, 0, size, &mut ctx)?;
            let file = loader.CreateInMemoryFontFileReference(dw, p, size as u32, None)?;
            stream.ReleaseFileFragment(ctx);
            let sb: IDWriteFontSetBuilder1 = dw.cast::<IDWriteFactory5>()?.CreateFontSetBuilder()?;
            sb.AddFontFile(&file)?;
            let set = sb.CreateFontSet()?;
            dw.CreateFontCollectionFromFontSet(&set, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)?.cast()
        };
        // family name and height of the capitals, straight from the file
        let about = |c: &IDWriteFontCollection| -> Result<(Vec<u16>, f32)> {
            let f = c.GetFontFamily(0)?;
            let mut n = [0u16; 100];
            f.GetFamilyNames()?.GetString(0, &mut n)?;
            let mut m = DWRITE_FONT_METRICS::default();
            f.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?.GetMetrics(&mut m);
            Ok((n.iter().take_while(|c| **c != 0).copied().chain([0]).collect(), m.capHeight as f32 / m.designUnitsPerEm as f32))
        };
        let main = load(FLEX)?;
        let (name, cap) = about(&main)?;
        let fb = dw.cast::<IDWriteFactory2>()?.CreateFontFallbackBuilder()?;
        let add = |r: &[(u32, u32)], n: &[u16], c: &IDWriteFontCollection| {
            let r: Vec<_> = r.iter().map(|x| DWRITE_UNICODE_RANGE { first: x.0, last: x.1 }).collect();
            fb.AddMapping(&r, &[n.as_ptr()], c, None, None, 1.0)
        };
        add(&[(0x0020, 0x00FF), (0x2000, 0x206F), (0x20AC, 0x20AC), (0x2122, 0x2122), (0x2191, 0x2191), (0x2193, 0x2193), (0x2212, 0x2212)], &name, &main)?;
        for (data, ranges) in MORE {
            let c = load(data)?;
            add(ranges, &about(&c)?.0, &c)?;
        }
        let sys = dw.cast::<IDWriteFactory2>()?.GetSystemFontFallback()?;
        fb.AddMappings(&sys)?;
        Ok(Type { main, name, rest: fb.CreateFontFallback()?, cap })
    }
}

pub fn accent(hwnd: HWND, state: u32) {
    #[repr(C)]
    struct Policy(u32, u32, u32, u32);
    #[repr(C)]
    struct Data(u32, *mut Policy, usize);
    unsafe {
        if let Ok(m) = GetModuleHandleW(w!("user32.dll")) {
            if let Some(f) = GetProcAddress(m, s!("SetWindowCompositionAttribute")) {
                let f: extern "system" fn(HWND, *mut Data) -> i32 = std::mem::transmute(f);
                let mut p = Policy(state, 0, 0, 0);
                let mut d = Data(19, &mut p, std::mem::size_of::<Policy>());
                f(hwnd, &mut d);
            }
        }
    }
}

// A picture strip seen through curved glass. Coordinates are real pixels.
pub struct Lens {
    // the picture, its last rows go on outside of it: a bent rim at the edge of the screen looks past the end
    strip: ID2D1Effect,
    origin: (f32, f32),
    // left and right half: how it bends, what is known about that, and where the right one goes
    warp: [(ID2D1Effect, ID2D1Effect, ID2D1Effect); 2],
    key: Cell<[i32; 7]>,
}

impl Lens {
    // strip = blurred picture, origin = where its top left corner sits on the surface
    pub fn new(g: &Gfx, strip: ID2D1Bitmap1, origin: (f32, f32)) -> Option<Lens> {
        unsafe {
            let half = || -> Result<_> {
                let (warp, ends, at) = (g.res.CreateEffect(&CLSID_D2D1DisplacementMap)?, g.res.CreateEffect(&CLSID_D2D1Border)?, g.res.CreateEffect(&CLSID_D2D12DAffineTransform)?);
                for e in [&ends, &at] {
                    e.SetValue(D2D1_PROPERTY_PRECISION.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &D2D1_BUFFER_PRECISION_16BPC_UNORM.0.to_ne_bytes())?;
                }
                at.SetValue(D2D1_2DAFFINETRANSFORM_PROP_INTERPOLATION_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &D2D1_2DAFFINETRANSFORM_INTERPOLATION_MODE_NEAREST_NEIGHBOR.0.to_ne_bytes())?;
                at.SetInput(0, &ends.GetOutput()?, true);
                warp.SetInput(1, &at.GetOutput()?, true);
                warp.SetValue(D2D1_DISPLACEMENTMAP_PROP_SCALE.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &56f32.to_ne_bytes())?;
                warp.SetValue(D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &0u32.to_ne_bytes())?;
                warp.SetValue(D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &1u32.to_ne_bytes())?;
                Ok((warp, ends, at))
            };
            let on = g.res.CreateEffect(&CLSID_D2D1Border).ok()?;
            on.SetInput(0, &strip, true);
            Some(Lens { strip: on, origin, warp: [half().ok()?, half().ok()?], key: Cell::new([0; 7]) })
        }
    }

    // Height field of a rounded slab: flat in the middle, steep at the rim.
    // All columns between the two ends are the same, so only the ends are made and their last column goes on.
    // Gives the left end, the right one, and how wide they are
    fn map(&self, g: &Gfx, w: usize, h: usize, rad: Rad, bend: f32) -> Option<(ID2D1Bitmap1, ID2D1Bitmap1, usize)> {
        let rim = (h as f32 * 0.42).min(26.0);
        let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
        let corner = rad.fit(w as f32, h as f32).0;
        let edge = (rad.fit(w as f32, h as f32).most().max(rim).ceil() as usize + 1).min(w / 2);
        let calc = |x: usize, y: usize| -> [u16; 4] {
            let (px, py) = (x as f32 + 0.5 - hw, y as f32 + 0.5 - hh);
            let r = corner[match (px > 0.0, py > 0.0) {
                (false, false) => 0,
                (true, false) => 1,
                (true, true) => 2,
                _ => 3,
            }];
            let (qx, qy) = (px.abs() - (hw - r), py.abs() - (hh - r));
            let (d, nx, ny) = if qx > 0.0 && qy > 0.0 {
                let l = (qx * qx + qy * qy).sqrt().max(0.001);
                (r - l, qx / l, qy / l)
            } else if qx > qy {
                (r - qx, 1.0, 0.0)
            } else {
                (r - qy, 0.0, 1.0)
            };
            let t = (1.0 - d / rim).clamp(0.0, 1.0);
            let k = t * t * t * bend;
            let q = |n: f32, s: f32| ((0.5 + 0.5 * n * s.signum() * k).clamp(0.0, 1.0) * 65535.0) as u16;
            [q(nx, px), q(ny, py), 32768, 65535]
        };
        let wide = (edge + 1).min(w);
        let part = |from: usize| unsafe {
            let mut v = Vec::with_capacity(wide * h * 4);
            for y in 0..h {
                let mid = calc(w / 2, y);
                for x in from..from + wide {
                    v.extend(if x < edge || x + edge >= w { calc(x, y) } else { mid });
                }
            }
            let p = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: ManuallyDrop::new(None),
            };
            g.res.CreateBitmap(D2D_SIZE_U { width: wide as u32, height: h as u32 }, Some(v.as_ptr() as _), wide as u32 * 8, &p).ok()
        };
        Some((part(0)?, part(w - wide)?, wide))
    }

    pub fn draw(&self, pen: &Pen, r: R, rad: Rad, bend: f32, alpha: f32) {
        if alpha < 0.004 {
            return;
        }
        let (x, y) = (r.x.floor(), r.y.floor());
        let (w, h) = ((r.r().ceil() - x) as i32, (r.b().ceil() - y) as i32);
        if w < 8 || h < 8 {
            return;
        }
        unsafe {
            let c = rad.0.map(|v| (v * 10.0) as i32);
            let key = [w, h, c[0], c[1], c[2], c[3], (bend * 100.0) as i32];
            let flat = key[6] == 0;
            if !flat && self.key.get() != key {
                if let Some((a, b, n)) = self.map(&pen.g, w as usize, h as usize, rad, bend.min(1.0)) {
                    for (i, (_, ends, at)) in self.warp.iter().enumerate() {
                        ends.SetInput(0, if i == 0 { &a } else { &b }, true);
                        let m = Matrix3x2::translation(if i == 0 { 0.0 } else { (w - n as i32) as f32 }, 0.0);
                        let _ = at.SetValue(D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_3X2, std::slice::from_raw_parts(&m as *const _ as *const u8, 24));
                    }
                    self.key.set(key);
                }
            }
            // move the strip under the map, warp, then put it back in place
            let Ok(shift) = pen.dc.CreateEffect(&CLSID_D2D12DAffineTransform) else { return };
            let Ok(strip) = self.strip.GetOutput() else { return };
            shift.SetInput(0, &strip, true);
            let m = Matrix3x2::translation(self.origin.0 - x, self.origin.1 - y);
            let bytes = std::slice::from_raw_parts(&m as *const _ as *const u8, 24);
            let _ = shift.SetValue(D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_3X2, bytes);
            let Ok(under) = shift.GetOutput() else { return };
            let odd = if Pen::odd(rad) { pen.g.odd_box(r.w, r.h, rad, CORNER.get()) } else { None };
            let odd = odd.and_then(|g| pen.g.d2d.CreateTransformedGeometry(&g, &Matrix3x2::translation(r.x, r.y)).ok());
            let old = pen.now;
            pen.dc.SetTransform(&Matrix3x2::identity());
            let half = x + (w / 2) as f32;
            for (i, (warp, _, _)) in self.warp.iter().enumerate() {
                if flat && i > 0 {
                    break;
                }
                if !flat {
                    warp.SetInput(0, &under, true);
                }
                let Ok(out) = (if flat { Ok(under.clone()) } else { warp.GetOutput() }) else { continue };
                let Ok(brush) = pen.dc.CreateImageBrush(
                    &out,
                    &D2D1_IMAGE_BRUSH_PROPERTIES {
                        sourceRectangle: D2D_RECT_F { left: 0.0, top: 0.0, right: w as f32, bottom: h as f32 },
                        extendModeX: D2D1_EXTEND_MODE_CLAMP,
                        extendModeY: D2D1_EXTEND_MODE_CLAMP,
                        interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
                    },
                    Some(&D2D1_BRUSH_PROPERTIES { opacity: alpha * pen.alpha, transform: Matrix3x2::translation(x, y) }),
                ) else {
                    continue;
                };
                let (a, b) = if flat { (x - 1.0, x + w as f32 + 1.0) } else if i == 0 { (x - 1.0, half) } else { (half, x + w as f32 + 1.0) };
                pen.dc.PushAxisAlignedClip(&D2D_RECT_F { left: a, top: y - 1.0, right: b, bottom: y + h as f32 + 1.0 }, D2D1_ANTIALIAS_MODE_ALIASED);
                match &odd {
                    Some(g) => pen.dc.FillGeometry(g, &brush, None),
                    None => pen.dc.FillRoundedRectangle(&rr(r, rad.0[0]), &brush),
                }
                pen.dc.PopAxisAlignedClip();
            }
            pen.dc.SetTransform(&old);
        }
    }
}

pub struct Surface {
    pub g: Rc<Gfx>,
    pub dc: ID2D1DeviceContext,
    // none = drawn in memory only, for tests
    swap: Option<IDXGISwapChain2>,
    pub wait: HANDLE,
    pub w: u32,
    pub h: u32,
    // the layers of the window: what we draw is the lowest one
    tree: Option<(IDCompositionTarget, IDCompositionVisual2)>,
}

impl Surface {
    pub fn new(g: &Rc<Gfx>, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            if crate::unseen() {
                let dc = g.dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
                let wait = windows::Win32::System::Threading::CreateEventW(None, true, true, None)?;
                let mut s = Surface { g: g.clone(), dc, swap: None, wait, w: w.max(8), h: h.max(8), tree: None };
                s.bind()?;
                return Ok(s);
            }
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(8),
                Height: h.max(8),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
                ..Default::default()
            };
            let swap: IDXGISwapChain2 = g.dxgi.CreateSwapChainForComposition(&g.d3d, &desc, None)?.cast()?;
            swap.SetMaximumFrameLatency(1)?;
            let wait = swap.GetFrameLatencyWaitableObject();
            let target = g.comp.CreateTargetForHwnd(hwnd, true)?;
            let (root, visual) = (g.comp.CreateVisual()?, g.comp.CreateVisual()?);
            visual.SetContent(&swap)?;
            root.AddVisual(&visual, false, None)?;
            target.SetRoot(&root)?;
            g.comp.Commit()?;
            let dc = g.dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let mut s = Surface { g: g.clone(), dc, swap: Some(swap), wait, w: w.max(8), h: h.max(8), tree: Some((target, root)) };
            s.bind()?;
            Ok(s)
        }
    }

    pub fn root(&self) -> Option<&IDCompositionVisual2> {
        self.tree.as_ref().map(|t| &t.1)
    }

    fn bind(&mut self) -> Result<()> {
        unsafe {
            let mut p = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let bmp = match &self.swap {
                Some(s) => self.dc.CreateBitmapFromDxgiSurface(&s.GetBuffer::<IDXGISurface>(0)?, Some(&p))?,
                None => {
                    p.bitmapOptions = D2D1_BITMAP_OPTIONS_TARGET;
                    self.dc.CreateBitmap(D2D_SIZE_U { width: self.w, height: self.h }, None, 0, &p)?
                }
            };
            self.dc.SetTarget(&bmp);
            self.dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            if let Some(t) = &self.g.crisp {
                self.dc.SetTextRenderingParams(t);
            }
            Ok(())
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) -> Result<()> {
        if w == self.w && h == self.h || w < 8 || h < 8 {
            return Ok(());
        }
        unsafe {
            self.dc.SetTarget(None);
            if let Some(s) = &self.swap {
                s.ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT)?;
            }
        }
        self.w = w;
        self.h = h;
        self.bind()
    }

    // the pen has set its scale already, so it stays as it is
    pub fn begin(&self) {
        self.begin_in(None);
    }
    // only = the part that gets painted anew (real pixels), the rest stays from before
    pub fn begin_in(&self, only: Option<RECT>) {
        unsafe {
            self.dc.BeginDraw();
            #[cfg(debug_assertions)]
            SEEN.with_borrow_mut(|v| v.clear());
            if let Some(r) = only {
                let mut m = Matrix3x2::identity();
                self.dc.GetTransform(&mut m);
                self.dc.SetTransform(&Matrix3x2::identity());
                self.dc.PushAxisAlignedClip(&D2D_RECT_F { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 }, D2D1_ANTIALIAS_MODE_ALIASED);
                self.dc.SetTransform(&m);
            }
            self.dc.Clear(Some(&D2D1_COLOR_F::default()));
        }
    }
    // after begin_in with a part. new = what looks different now
    pub fn end_in(&self, every: u32, mut new: RECT) {
        unsafe {
            self.dc.PopAxisAlignedClip();
            let a = self.dc.EndDraw(None, None);
            let p = DXGI_PRESENT_PARAMETERS { DirtyRectsCount: 1, pDirtyRects: &mut new, ..Default::default() };
            let mut b = self.swap.as_ref().map(|s| s.Present1(every, DXGI_PRESENT(0), &p)).unwrap_or(S_OK);
            if let Some(s) = self.swap.as_ref().filter(|_| b == DXGI_ERROR_INVALID_CALL) {
                b = s.Present(every, DXGI_PRESENT(0));
            }
            if a.is_err() || b.is_err() {
                self.g.lost.set(true);
            }
        }
    }

    // every = 1 for full speed, 2-4 shows only each second to fourth screen refresh
    pub fn end(&self, every: u32) {
        unsafe {
            let a = self.dc.EndDraw(None, None);
            let b = self.swap.as_ref().map(|s| s.Present(every, DXGI_PRESENT(0))).unwrap_or(S_OK);
            if a.is_err() || b.is_err() {
                self.g.lost.set(true);
            }
        }
    }

    // waits until the graphics card is done, to time it
    #[cfg(debug_assertions)]
    pub fn finish(&self) {
        unsafe {
            let p = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let Ok(one) = self.dc.CreateBitmap(D2D_SIZE_U { width: 1, height: 1 }, None, 0, &p) else { return };
            let Some(all) = self.dc.GetTarget().ok().and_then(|t| t.cast::<ID2D1Bitmap1>().ok()) else { return };
            let _ = one.CopyFromBitmap(None, &all, Some(&D2D_RECT_U { left: 0, top: 0, right: 1, bottom: 1 }));
            if one.Map(D2D1_MAP_OPTIONS_READ).is_ok() {
                let _ = one.Unmap();
            }
        }
    }

    // width, height and raw pixels of what was drawn last
    #[cfg(debug_assertions)]
    pub fn save(&self, file: &std::path::Path) -> Result<()> {
        let l = |v: &[f32]| v.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(" ");
        let boxes: Vec<String> = SEEN.with_borrow(|v| v.iter().map(|b| format!("{} {} {} {:.3}", b.0, l(&[b.1.x, b.1.y, b.1.w, b.1.h]), l(&b.2 .0), b.3)).collect());
        let _ = std::fs::write(file.with_extension("box"), boxes.join("\n"));
        unsafe {
            let p = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let copy = self.dc.CreateBitmap(D2D_SIZE_U { width: self.w, height: self.h }, None, 0, &p)?;
            copy.CopyFromBitmap(None, &self.dc.GetTarget()?.cast::<ID2D1Bitmap1>()?, None)?;
            let m = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out: Vec<u8> = [self.w, self.h].iter().flat_map(|v| v.to_le_bytes()).collect();
            for y in 0..self.h as usize {
                out.extend_from_slice(std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), self.w as usize * 4));
            }
            copy.Unmap()?;
            let _ = std::fs::write(file, out);
            Ok(())
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.wait);
        }
    }
}

pub struct Pen {
    pub g: Rc<Gfx>,
    pub dc: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    pub alpha: f32,
    stack: Vec<Matrix3x2>,
    now: Matrix3x2,
    base: f32,
    // which of the open round clips are only plain ones
    plain: RefCell<Vec<bool>>,
    // the box everything sits in right now, see nest
    frame: Vec<(R, Rad)>,
}

impl Pen {
    pub fn new(g: &Rc<Gfx>, dc: &ID2D1DeviceContext) -> Pen {
        let brush = unsafe { dc.CreateSolidColorBrush(&col(C::w(1.0)), None).expect("brush") };
        Pen { g: g.clone(), dc: dc.clone(), brush, alpha: 1.0, stack: vec![], now: Matrix3x2::identity(), base: 1.0, frame: vec![], plain: RefCell::new(vec![]) }
    }

    // a picture of what is painted there right now, in real pixels
    pub fn copy(&self, r: RECT) -> Option<ID2D1Bitmap1> {
        let p = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let q = D2D_RECT_U { left: r.left as u32, top: r.top as u32, right: r.right as u32, bottom: r.bottom as u32 };
        unsafe {
            let b = self.dc.CreateBitmap(D2D_SIZE_U { width: q.right - q.left, height: q.bottom - q.top }, None, 0, &p).ok()?;
            b.CopyFromRenderTarget(None, &self.dc, Some(&q)).ok()?;
            Some(b)
        }
    }
    pub fn paste(&self, b: &ID2D1Bitmap1, r: RECT) {
        let to = D2D_RECT_F { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 };
        unsafe {
            self.dc.SetTransform(&Matrix3x2::identity());
            self.dc.DrawBitmap(b, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            self.dc.SetTransform(&self.now);
        }
    }

    fn b(&self, c: C) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&col(c.a(self.alpha))) };
        &self.brush
    }

    fn gb(&self, r: R, a: C, b: C) -> ID2D1LinearGradientBrush {
        let g = self.g.grad(&self.dc, a, b);
        unsafe {
            g.SetStartPoint(v2(r.x, r.y));
            g.SetEndPoint(v2(r.x, r.b()));
            g.SetOpacity(self.alpha);
        }
        g
    }

    pub fn reset(&mut self, scale: f32) {
        self.stack.clear();
        self.alpha = 1.0;
        self.base = scale;
        self.now = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: 0.0, M32: 0.0 };
        unsafe { self.dc.SetTransform(&self.now) };
    }

    // scale s around (ox, oy), then move
    pub fn push(&mut self, s: f32, ox: f32, oy: f32, dx: f32, dy: f32) {
        self.stack.push(self.now);
        let m = Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: ox - ox * s + dx, M32: oy - oy * s + dy };
        self.now = m * self.now;
        unsafe { self.dc.SetTransform(&self.now) };
    }
    pub fn pop(&mut self) {
        if let Some(m) = self.stack.pop() {
            self.now = m;
            unsafe { self.dc.SetTransform(&self.now) };
        }
    }

    fn push_m(&mut self, m: Matrix3x2) {
        self.stack.push(self.now);
        self.now = m * self.now;
        unsafe { self.dc.SetTransform(&self.now) };
    }
    // turned around a point, a = 1 is once around
    pub fn turn(&mut self, a: f32, x: f32, y: f32) {
        let (s, c) = (a * std::f32::consts::TAU).sin_cos();
        self.push_m(Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: x - x * c + y * s, M32: y - x * s - y * c });
    }
    // flatter or taller, the line at y stays where it is
    pub fn squash(&mut self, k: f32, y: f32) {
        self.push_m(Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: y - y * k });
    }

    pub fn at(&self) -> Matrix3x2 {
        self.now
    }
    // the same box with its left upper corner on a whole pixel
    pub fn snap(&self, r: R) -> R {
        let m = self.now;
        R { x: ((r.x * m.M11 + m.M31).round() - m.M31) / m.M11, y: ((r.y * m.M22 + m.M32).round() - m.M32) / m.M22, ..r }
    }

    pub fn clip(&self, r: R) {
        unsafe { self.dc.PushAxisAlignedClip(&px(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    }
    pub fn unclip(&self) {
        unsafe { self.dc.PopAxisAlignedClip() };
    }
    pub fn clip_round(&self, r: R, rad: impl Into<Rad>) {
        let rad = rad.into();
        // straight corners need no layer, which is slow on small graphics cards
        let plain = rad.most() < 0.01 && self.now.M12 == 0.0;
        self.plain.borrow_mut().push(plain);
        if plain {
            return self.clip(r);
        }
        self.seen('c', r, rad, 1.0);
        let odd = if Pen::odd(rad) { self.g.odd_box(r.w, r.h, rad, CORNER.get()) } else { None };
        unsafe {
            let (geo, at): (Option<ID2D1Geometry>, _) = match odd {
                Some(g) => (g.cast().ok(), Matrix3x2::translation(r.x, r.y)),
                None => (self.g.d2d.CreateRoundedRectangleGeometry(&rr(r, rad.0[0])).and_then(|g| g.cast()).ok(), Matrix3x2::identity()),
            };
            let mut p = D2D1_LAYER_PARAMETERS1 {
                contentBounds: px(r),
                geometricMask: ManuallyDrop::new(geo),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: at,
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&p, None);
            ManuallyDrop::drop(&mut p.geometricMask);
        }
    }
    // up and low = how much the two ends fade away, over len pixels
    pub fn clip_soft(&self, r: R, up: f32, low: f32, len: f32) {
        if up + low < 0.01 {
            return self.clip_round(r, 0.0);
        }
        self.plain.borrow_mut().push(false);
        unsafe {
            let t = (len / r.h.max(1.0)).min(0.5);
            let stop = |p: f32, a: f32| D2D1_GRADIENT_STOP { position: p, color: col(C::k(a)) };
            let stops = [stop(0.0, 1.0 - up), stop(t, 1.0), stop(1.0 - t, 1.0), stop(1.0, 1.0 - low)];
            let brush = self
                .dc
                .CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)
                .and_then(|c| self.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(0.0, r.y), endPoint: v2(0.0, r.b()) }, None, &c))
                .and_then(|b| b.cast::<ID2D1Brush>());
            let mut p = D2D1_LAYER_PARAMETERS1 {
                contentBounds: px(r),
                geometricMask: ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(brush.ok()),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&p, None);
            ManuallyDrop::drop(&mut p.opacityBrush);
        }
    }
    pub fn unclip_round(&self) {
        if self.plain.borrow_mut().pop() == Some(true) {
            return self.unclip();
        }
        unsafe { self.dc.PopLayer() };
    }

    pub fn odd(rad: Rad) -> bool {
        !rad.even() || CORNER.get() != 0 && rad.0[0] > 0.3
    }
    // w = width of the line, 0 = filled
    fn paint(&self, r: R, rad: Rad, w: f32, ink: Ink) {
        let geo = if Pen::odd(rad) { self.g.odd_box(r.w, r.h, rad, CORNER.get()) } else { None };
        let at = if geo.is_some() { r.shift(-r.x, -r.y) } else { r };
        let brush: ID2D1Brush = match ink {
            Ink::One(c) => self.b(c).cast().unwrap(),
            Ink::Two(a, b) => self.gb(at, a, b).cast().unwrap(),
        };
        unsafe {
            match geo {
                Some(g) => {
                    self.dc.SetTransform(&(Matrix3x2::translation(r.x, r.y) * self.now));
                    if w > 0.0 {
                        self.dc.DrawGeometry(&g, &brush, w, None);
                    } else {
                        self.dc.FillGeometry(&g, &brush, None);
                    }
                    self.dc.SetTransform(&self.now);
                }
                None if w > 0.0 => self.dc.DrawRoundedRectangle(&rr(r, rad.0[0]), &brush, w, None),
                None if rad.0[0] <= 0.01 && matches!(ink, Ink::One(_)) => self.dc.FillRectangle(&px(r), &brush),
                None => self.dc.FillRoundedRectangle(&rr(r, rad.0[0]), &brush),
            }
        }
    }

    // where a box really is, without the scale and the move of right now
    fn real(&self, r: R) -> R {
        let m = &self.now;
        R::new(r.x * m.M11 + m.M31, r.y * m.M22 + m.M32, r.w * m.M11, r.h * m.M22)
    }
    // everything painted until unframe sits in this box
    pub fn frame(&mut self, r: R, rad: impl Into<Rad>) {
        self.frame.push((self.real(r), rad.into().times(self.now.M11)));
    }
    pub fn unframe(&mut self) {
        self.frame.pop();
    }
    // a button close to a round corner gets the same curve, so the gap around it stays even
    fn nest(&self, r: R, rad: Rad) -> Rad {
        let Some((f, out)) = self.frame.last().filter(|_| r.w >= 40.0 && r.h >= 20.0) else { return rad };
        let (k, q) = (self.now.M11.max(0.01), self.real(r));
        let (l, t, rt, b) = (q.x - f.x, q.y - f.y, f.r() - q.r(), f.b() - q.b());
        let gap = [l.max(t), rt.max(t), rt.max(b), l.max(b)];
        if l.min(t).min(rt).min(b) < -0.5 {
            return rad;
        }
        let mut v = rad.0;
        // cut corners stay parallel with a little more
        let part = if CORNER.get() == 2 { 0.586 } else { 1.0 };
        for i in 0..4 {
            v[i] = v[i].max((out.0[i] - gap[i] * part) / k);
        }
        // a whole button looks calmer with four equal corners. Strips along the edge only follow it there
        if out.even() && rad.even() && gap.iter().all(|g| *g > 2.0) && r.h < 90.0 {
            v = [v.iter().copied().fold(0.0, f32::max); 4];
        }
        Rad(v.map(|c| c.min(r.h / 2.0).min(r.w / 2.0).max(0.0)))
    }
    fn seen(&self, _kind: char, _r: R, _rad: Rad, _a: f32) {
        #[cfg(debug_assertions)]
        if crate::unseen() && _r.w > 8.0 && _r.h > 8.0 {
            let (k, m) = (self.now.M11, &self.now);
            SEEN.with_borrow_mut(|v| v.push((_kind, R::new(_r.x * k + m.M31, _r.y * m.M22 + m.M32, _r.w * k, _r.h * m.M22), _rad.times(k), _a)));
        }
    }
    pub fn fill(&self, r: R, rad: impl Into<Rad>, c: C) {
        let rad = self.nest(r, rad.into());
        self.seen('f', r, rad, c.3);
        if c.3 > 0.001 {
            self.paint(r, rad, 0.0, Ink::One(c));
        }
    }
    pub fn fill2(&self, r: R, rad: impl Into<Rad>, top: C, bot: C) {
        if top == bot {
            return self.fill(r, rad, top);
        }
        let rad = self.nest(r, rad.into());
        self.seen('f', r, rad, top.3.max(bot.3));
        self.paint(r, rad, 0.0, Ink::Two(top, bot));
    }
    // from left to right
    pub fn fill_side(&self, r: R, left: C, right: C) {
        let g = self.gb(r, left, right);
        unsafe {
            g.SetEndPoint(v2(r.r(), r.y));
            self.dc.FillRectangle(&px(r), &g);
        }
    }
    // stroke sits fully inside r
    pub fn stroke(&self, r: R, rad: impl Into<Rad>, w: f32, c: C) {
        if c.3 > 0.001 && w > 0.01 {
            self.paint(r.grow(-w / 2.0), self.nest(r, rad.into()).more(-w / 2.0), w, Ink::One(c));
        }
    }
    pub fn stroke2(&self, r: R, rad: impl Into<Rad>, w: f32, top: C, bot: C) {
        if w > 0.01 {
            self.paint(r.grow(-w / 2.0), self.nest(r, rad.into()).more(-w / 2.0), w, Ink::Two(top, bot));
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: C) {
        unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: r, radiusY: r }, self.b(c)) };
    }
    pub fn circle(&self, x: f32, y: f32, r: f32, w: f32, c: C) {
        unsafe { self.dc.DrawEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: r, radiusY: r }, self.b(c), w, None) };
    }
    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: C) {
        unsafe { self.dc.DrawLine(v2(x0, y0), v2(x1, y1), self.b(c), w, &self.g.round) };
    }
    pub fn line_flat(&self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: C) {
        unsafe { self.dc.DrawLine(v2(x0, y0), v2(x1, y1), self.b(c), w, &self.g.flat) };
    }

    pub fn line_sharp(&self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: C) {
        unsafe { self.dc.DrawLine(v2(x0, y0), v2(x1, y1), self.b(c), w, &self.g.sharp) };
    }

    // part of a ring, from a to b. 0 is the top, 0.25 the right side
    #[allow(clippy::too_many_arguments)]
    pub fn arc_part(&self, x: f32, y: f32, r: f32, w: f32, a: f32, b: f32, flat: bool, c: C) {
        let f = b - a;
        if f <= 0.002 {
            return;
        }
        if f >= 0.998 {
            return self.circle(x, y, r, w, c);
        }
        let at = |t: f32| {
            let (s, c) = (t * std::f32::consts::TAU).sin_cos();
            v2(x + r * s, y - r * c)
        };
        unsafe {
            let Ok(p) = self.g.d2d.CreatePathGeometry() else { return };
            let Ok(s) = p.Open() else { return };
            s.BeginFigure(at(a), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT { point: at(b), size: D2D_SIZE_F { width: r, height: r }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: if f > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = s.Close();
            self.dc.DrawGeometry(&p, self.b(c), w, if flat { &self.g.flat } else { &self.g.round });
        }
    }

    // clockwise from the top, f = 0..1
    pub fn arc(&self, x: f32, y: f32, r: f32, w: f32, f: f32, c: C) {
        if f <= 0.002 {
            return;
        }
        if f >= 0.998 {
            return self.circle(x, y, r, w, c);
        }
        unsafe {
            let Ok(p) = self.g.d2d.CreatePathGeometry() else { return };
            let Ok(s) = p.Open() else { return };
            let a = f * std::f32::consts::TAU;
            s.BeginFigure(v2(x, y - r), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT {
                point: v2(x + r * a.sin(), y - r * a.cos()),
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if f > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = s.Close();
            self.dc.DrawGeometry(&p, self.b(c), w, &self.g.round);
        }
    }

    // smooth line through values 0..1 with a soft fill under it
    pub fn spark(&self, r: R, v: &[f32], w: f32, c: C, fill: C) {
        if v.len() < 2 {
            return;
        }
        let n = v.len();
        let at = |i: usize| (r.x + r.w * i as f32 / (n - 1) as f32, r.b() - r.h * v[i].clamp(0.0, 1.0));
        unsafe {
            let build = |close: bool| -> Result<ID2D1PathGeometry1> {
                let p = self.g.d2d.CreatePathGeometry()?;
                let s = p.Open()?;
                let a = at(0);
                s.BeginFigure(v2(a.0, a.1), if close { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                for i in 0..n - 1 {
                    let (p0, p1) = (at(i), at(i + 1));
                    let mx = (p0.0 + p1.0) / 2.0;
                    s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(mx, p0.1), point2: v2(mx, p1.1), point3: v2(p1.0, p1.1) });
                }
                if close {
                    s.AddLine(v2(r.r(), r.b() + 8.0));
                    s.AddLine(v2(r.x, r.b() + 8.0));
                }
                s.EndFigure(if close { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                s.Close()?;
                Ok(p)
            };
            if fill.3 > 0.0 {
                if let Ok(p) = build(true) {
                    self.dc.FillGeometry(&p, &self.gb(R::new(r.x, r.y, r.w, r.h + 8.0), fill, fill.a(0.0)), None);
                }
            }
            if let Ok(p) = build(false) {
                self.dc.DrawGeometry(&p, self.b(c), w, &self.g.round);
            }
        }
    }

    // 24x24 path icon centred on (cx, cy)
    pub fn icon(&mut self, d: &'static str, cx: f32, cy: f32, size: f32, c: C) {
        self.icon_w(d, cx, cy, size, 1.9, c)
    }
    pub fn icon_w(&mut self, d: &'static str, cx: f32, cy: f32, size: f32, w: f32, c: C) {
        self.shape(d, cx, cy, size, w, |p, _| p.b(c).cast().unwrap());
    }
    pub fn icon2(&mut self, d: &'static str, cx: f32, cy: f32, size: f32, top: C, bot: C) {
        self.shape(d, cx, cy, size, 0.0, |p, r| p.gb(r, top, bot).cast().unwrap());
    }

    // for an icon alone on a tile: what you see is in the middle, not its box
    pub fn icon_mid(&mut self, d: &'static str, cx: f32, cy: f32, size: f32, c: C) {
        let (x, y) = self.g.off(d);
        self.icon(d, cx - x * size / 24.0, cy - y * size / 24.0, size, c)
    }

    // grows around the spot where the icon rests, so it never jumps sideways
    #[allow(clippy::too_many_arguments)]
    pub fn icon_grow(&mut self, d: &'static str, cx: f32, cy: f32, size: f32, w: f32, grow: f32, top: C, bot: C) {
        let rest = |c: f32, m: f32| (((c - size / 2.0) * self.base + m).round() - m) / self.base + size / 2.0;
        let (x, y) = (rest(cx, self.now.M31), rest(cy, self.now.M32));
        let ink = |p: &Pen, r: R| if w > 0.0 { p.b(top).cast().unwrap() } else { p.gb(r, top, bot).cast().unwrap() };
        if (grow - 1.0).abs() < 0.002 {
            return self.shape(d, x, y, size, w, ink);
        }
        self.push(grow, x, y, 0.0, 0.0);
        self.shape(d, x, y, size, w, ink);
        self.pop();
    }

    // icons that stand still get a copy whose lines sit on whole pixels
    fn shape(&mut self, d: &'static str, cx: f32, cy: f32, size: f32, w: f32, ink: impl Fn(&Pen, R) -> ID2D1Brush) {
        let fill = d.starts_with(['#', '%']);
        let still = (self.now.M11 / self.base - 1.0).abs() < 1.0e-4 && (size * 2.0).fract() == 0.0;
        let (p, wide, all) = if still {
            let k = size / 24.0 * self.base;
            let w = if fill { 0.0 } else { ((w * k * 4.0).round() / 4.0).max(1.0) };
            let (x, y) = ((cx - size / 2.0) * self.base + self.now.M31, (cy - size / 2.0) * self.base + self.now.M32);
            let m = Matrix3x2::translation(x.round(), y.round());
            unsafe { self.dc.SetTransform(&m) };
            (self.g.path(d, Some((k, w))), w, 24.0 * k)
        } else {
            self.push(size / 24.0, 0.0, 0.0, cx - size / 2.0, cy - size / 2.0);
            (self.g.path(d, None), w, 24.0)
        };
        let b = ink(self, R::new(0.0, all / 12.0, all, all / 1.2));
        unsafe {
            if fill {
                self.dc.FillGeometry(&p, &b, None);
            } else {
                self.dc.DrawGeometry(&p, &b, wide, &self.g.round);
            }
            if still {
                self.dc.SetTransform(&self.now);
            }
        }
        if !still {
            self.pop();
        }
    }

    // text is sharp when its capitals are a whole number of pixels tall
    pub fn fit(&self, size: f32) -> f32 {
        let k = self.base * self.g.cap();
        (size * self.g.text.get().0 * k).round().max(5.0) / k
    }

    pub fn image(&self, b: &ID2D1Bitmap1, r: R, a: f32) {
        unsafe { self.dc.DrawBitmap(b, Some(&px(r)), a * self.alpha, D2D1_INTERPOLATION_MODE_LINEAR, None, None) };
    }
    // the picture of a song, made much smaller without getting rough. It fills r
    pub fn cover(&self, a: &std::sync::Arc<crate::wallpaper::Rgba>, r: R) {
        let mut v = self.g.covers.borrow_mut();
        let i = match v.iter().position(|c| std::sync::Arc::ptr_eq(&c.0, a)) {
            Some(i) => i,
            None => {
                let Some(b) = self.g.bitmap(&a.px, a.w, a.h) else { return };
                if v.len() > 4 {
                    v.remove(0);
                }
                v.push((a.clone(), b));
                v.len() - 1
            }
        };
        let (w, h) = (a.w as f32, a.h as f32);
        let k = (w / r.w).min(h / r.h);
        let src = R::mid(w / 2.0, h / 2.0, r.w * k, r.h * k);
        unsafe { self.dc.DrawBitmap(&v[i].1, Some(&px(r)), self.alpha, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&px(src)), None) };
    }
    // every pixel stays a hard square
    pub fn pixels(&self, b: &ID2D1Bitmap1, r: R, src: R) {
        unsafe { self.dc.DrawBitmap(b, Some(&px(r)), self.alpha, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&px(src)), None) };
    }
    pub fn image_part(&self, b: &ID2D1Bitmap1, r: R, src: R, a: f32) {
        unsafe { self.dc.DrawBitmap(b, Some(&px(r)), a * self.alpha, D2D1_INTERPOLATION_MODE_LINEAR, Some(&px(src)), None) };
    }

    pub fn tw(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.g.lay(s, self.fit(size), weight, 1.0e5, false).w
    }

    // the empty bit in front of the first letter and behind the last one
    pub fn blank(&self, s: &str, size: f32, weight: u16) -> (f32, f32) {
        let l = self.g.lay(s, self.fit(size), weight, 1.0e5, false);
        match unsafe { l.layout.GetOverhangMetrics() } {
            Ok(o) => (-o.left, l.w - 1.0e5 - o.right),
            _ => (0.0, 0.0),
        }
    }

    // cy is the middle of the capital letters, so text lines up with icons
    pub fn text(&self, s: &str, x: f32, cy: f32, size: f32, weight: u16, c: C, al: Al) -> f32 {
        self.text_max(s, x, cy, size, weight, c, al, 1.0e5)
    }
    pub fn text_max(&self, s: &str, x: f32, cy: f32, size: f32, weight: u16, c: C, al: Al, maxw: f32) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let size = self.fit(size);
        let l = self.g.lay(s, size, weight, maxw, false);
        let cap = self.g.cap();
        let lx = match al {
            Al::L => x,
            Al::M => x - l.w / 2.0,
            Al::R => x - l.w,
        };
        let y = cy + size * cap / 2.0 - l.base;
        unsafe {
            self.dc.cast::<ID2D1RenderTarget>().unwrap().DrawTextLayout(v2(lx, y), &l.layout, self.b(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
        l.w
    }
    // in a font of its own, to show what it looks like. Empty = ours
    pub fn text_in(&self, font: &str, s: &str, x: f32, cy: f32, size: f32, c: C, maxw: f32) {
        let size = self.fit(size);
        let (l, cap) = self.g.lay_in(font, s, size, maxw);
        unsafe {
            self.dc.cast::<ID2D1RenderTarget>().unwrap().DrawTextLayout(v2(x, cy + size * cap / 2.0 - l.base), &l.layout, self.b(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }
    pub fn para(&self, s: &str, x: f32, y: f32, w: f32, size: f32, weight: u16, c: C) -> f32 {
        let l = self.g.lay(s, self.fit(size), weight, w, true);
        unsafe {
            self.dc.cast::<ID2D1RenderTarget>().unwrap().DrawTextLayout(v2(x, y), &l.layout, self.b(c), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        l.h
    }

    // cheap soft shadow: a stack of faint outlines
    pub fn shadow(&self, r: R, rad: impl Into<Rad>, size: f32, dy: f32, a: f32) {
        if a <= 0.0 {
            return;
        }
        let rad = rad.into();
        let n = 14;
        for i in 0..n {
            let t = i as f32 / n as f32;
            let d = size * t;
            let k = (1.0 - t) * (1.0 - t) * a * 0.16;
            let q = r.shift(0.0, dy * t).grow(d);
            self.paint(q, rad.more(d), size / n as f32 * 2.2, Ink::One(C::k(k)));
        }
    }
}

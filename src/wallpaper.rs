use crate::{geom::*, gfx::*};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::Common::*,
            Imaging::*,
        },
        System::Com::*,
        UI::Shell::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Default, PartialEq)]
pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

#[derive(Clone, PartialEq)]
pub struct Paper {
    pub img: Option<std::sync::Arc<Rgba>>,
    original: (u32, u32),
    pub back: C,
    pub how: i32,
}

pub fn decode(wic: &IWICImagingFactory, path: &str, max: u32) -> Result<Rgba> {
    decode_sized(wic, path, max).map(|(img, _)| img)
}

fn decode_sized(wic: &IWICImagingFactory, path: &str, max: u32) -> Result<(Rgba, (u32, u32))> {
    unsafe {
        let d = wic.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        frame(wic, &d.GetFrame(0)?.cast()?, max)
    }
}

pub fn decode_bytes(wic: &IWICImagingFactory, data: &[u8], max: u32) -> Result<Rgba> {
    unsafe {
        let s = wic.CreateStream()?;
        s.InitializeFromMemory(data)?;
        let d = wic.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        frame(wic, &d.GetFrame(0)?.cast()?, max).map(|(img, _)| img)
    }
}

unsafe fn frame(wic: &IWICImagingFactory, src: &IWICBitmapSource, max: u32) -> Result<(Rgba, (u32, u32))> {
    let (mut w, mut h) = (0, 0);
    src.GetSize(&mut w, &mut h)?;
    let original = (w, h);
    let mut src = src.clone();
    if w.max(h) > max {
        let k = max as f32 / w.max(h) as f32;
        (w, h) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
        let sc = wic.CreateBitmapScaler()?;
        sc.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
        src = sc.cast()?;
    }
    let c = wic.CreateFormatConverter()?;
    c.Initialize(&src, &GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut px = vec![0u8; (w * h * 4) as usize];
    c.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
    Ok((Rgba { w, h, px }, original))
}

// the picture Windows shows on the monitor that contains (x, y)
pub fn for_monitor(x: i32, y: i32) -> Paper {
    let mut p = Paper { img: None, original: (0, 0), back: C::hex(0x101012), how: 4 };
    let _ = (|| -> Result<()> {
        unsafe {
            let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            let c = d.GetBackgroundColor()?.0;
            p.back = C((c & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, ((c >> 16) & 255) as f32 / 255.0, 1.0);
            p.how = d.GetPosition()?.0;
            for i in 0..d.GetMonitorDevicePathCount()? {
                let id = d.GetMonitorDevicePathAt(i)?;
                let Ok(r) = d.GetMonitorRECT(PCWSTR(id.0)) else { continue };
                if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
                    let f = d.GetWallpaper(PCWSTR(id.0))?.to_string().unwrap_or_default();
                    if !f.is_empty() {
                        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                        if let Ok((img, size)) = decode_sized(&wic, &f, 2880) {
                            p.img = Some(std::sync::Arc::new(img));
                            p.original = size;
                        }
                    }
                }
            }
            Ok(())
        }
    })();
    // tests: "3 80607a" = how it is placed and the colour next to it, and maybe another picture
    #[cfg(debug_assertions)]
    if let Some((how, c)) = std::env::var("EDGELUME_PAPER").ok().as_deref().and_then(|v| v.split_once(' ')) {
        let (c, file) = c.split_once(' ').unwrap_or((c, ""));
        (p.how, p.back) = (how.parse().unwrap_or(4), C::hex(u32::from_str_radix(c, 16).unwrap_or(0)));
        if let Some((i, size)) = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.ok().and_then(|w| decode_sized(&w, file, 2880).ok()) {
            p.img = Some(std::sync::Arc::new(i));
            p.original = size;
        }
    }
    p
}

// true when the picture leaves stripes of plain colour on one of the screens
pub fn stripes() -> bool {
    let look = || -> Result<bool> {
        unsafe {
            let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            let how = d.GetPosition()?.0;
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            for i in 0..d.GetMonitorDevicePathCount()? {
                let id = d.GetMonitorDevicePathAt(i)?;
                let Ok(r) = d.GetMonitorRECT(PCWSTR(id.0)) else { continue };
                let f = d.GetWallpaper(PCWSTR(id.0))?.to_string().unwrap_or_default();
                let (mut w, mut h) = (0, 0);
                if f.is_empty() || wic.CreateDecoderFromFilename(&HSTRING::from(f), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).and_then(|d| d.GetFrame(0)).and_then(|f| f.GetSize(&mut w, &mut h)).is_err() {
                    continue;
                }
                if bare(how, w as f32, h as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    };
    look().unwrap_or(false)
}
fn bare(how: i32, iw: f32, ih: f32, w: f32, h: f32) -> bool {
    let r = lay(how, iw, ih, w, h);
    r.w < w - 1.0 || r.h < h - 1.0
}
// the same picture, as large as it has to be to cover every screen
pub fn fill() {
    if !crate::dry("wallpaper, fill") {
        unsafe {
            let _ = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL).and_then(|d| d.SetPosition(DWPOS_FILL));
        }
    }
}

pub fn stamp() -> String {
    unsafe {
        let Ok(d) = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) else { return String::new() };
        let mut s = d.GetPosition().map(|p| p.0).unwrap_or(0).to_string();
        for i in 0..d.GetMonitorDevicePathCount().unwrap_or(0) {
            if let Ok(id) = d.GetMonitorDevicePathAt(i) {
                if let Ok(w) = d.GetWallpaper(PCWSTR(id.0)) {
                    let f = w.to_string().unwrap_or_default();
                    let t = std::fs::metadata(&f).and_then(|m| m.modified()).map(|t| format!("{t:?}")).unwrap_or_default();
                    s += &format!("|{f}{t}");
                }
            }
        }
        s
    }
}

// where the picture lands on a w x h screen
fn lay(how: i32, iw: f32, ih: f32, w: f32, h: f32) -> R {
    let k = match how {
        0 => 1.0,
        3 => (w / iw).min(h / ih),
        1 | 2 => return R::new(0.0, 0.0, w, h),
        _ => (w / iw).max(h / ih),
    };
    R::mid(w / 2.0, h / 2.0, iw * k, ih * k)
}

// Extend the edge pixels across narrow gaps without moving the picture.
fn placement(how: i32, iw: f32, ih: f32, w: f32, h: f32, near: f32) -> (R, R) {
    let image = lay(how, iw, ih, w, h);
    if how == 1 {
        return (R::new(0.0, 0.0, iw, ih), image);
    }
    let gap = |v| if v < near.max(0.01) { 0.0 } else { v };
    let (x, y) = (gap(image.x), gap(image.y));
    (image, R::new(x, y, w - 2.0 * x, h - 2.0 * y))
}

// A picture that reaches the end of the part also fills its last, broken pixel.
// Otherwise the plain colour shines through there
fn to_end(r: R, part: R, w: f32, h: f32) -> R {
    let far = |end: f32, part: f32, all: f32| if end >= part - 0.01 { (all - end).max(0.0) } else { 0.0 };
    R::new(r.x, r.y, r.w + far(r.r(), part.w, w), r.h + far(r.b(), part.h, h))
}

impl Paper {
    // cut `part` out of a w x h screen, blur it, return it as a bitmap.
    // near = a stripe of plain colour up to this wide gets the picture too, it looks like a gap in the bar
    pub fn strip(&self, g: &Gfx, w: f32, h: f32, part: R, blur: f32, sat: f32, near: f32) -> Option<ID2D1Bitmap1> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let size = D2D_SIZE_U { width: part.w.ceil() as u32, height: part.h.ceil() as u32 };
            let raw = g.res.CreateBitmap(size, None, 0, &props).ok()?;
            let out = g.res.CreateBitmap(size, None, 0, &props).ok()?;
            let dc = &g.res;
            dc.SetTarget(&raw);
            dc.BeginDraw();
            dc.SetTransform(&Matrix3x2::identity());
            dc.Clear(Some(&col(self.back)));
            if let Some(i) = &self.img {
                if let Some(b) = g.bitmap(&i.px, i.w, i.h) {
                    let (iw, ih) = (self.original.0 as f32, self.original.1 as f32);
                    let (image, area) = placement(self.how, iw, ih, w, h, near);
                    let area = to_end(area.shift(-part.x, -part.y), part, size.width as f32, size.height as f32);
                    let edge = if self.how == 1 { D2D1_EXTEND_MODE_WRAP } else { D2D1_EXTEND_MODE_CLAMP };
                    let mode = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: edge, extendModeY: edge, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
                    let transform = Matrix3x2 { M11: image.w / i.w as f32, M22: image.h / i.h as f32, M31: image.x - part.x, M32: image.y - part.y, ..Default::default() };
                    if let Ok(brush) = dc.CreateBitmapBrush(&b, Some(&mode), Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform })) {
                        dc.FillRectangle(&px(area), &brush);
                    } else {
                        dc.DrawBitmap(&b, Some(&px(image.shift(-part.x, -part.y))), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
                    }
                }
            }
            dc.EndDraw(None, None).ok()?;
            let s = dc.CreateEffect(&CLSID_D2D1Saturation).ok()?;
            s.SetInput(0, &raw, true);
            let _ = s.SetValue(0, D2D1_PROPERTY_TYPE_FLOAT, &sat.min(2.0).to_ne_bytes());
            let b = dc.CreateEffect(&CLSID_D2D1GaussianBlur).ok()?;
            b.SetInput(0, &s.GetOutput().ok()?, true);
            let _ = b.SetValue(0, D2D1_PROPERTY_TYPE_FLOAT, &blur.max(0.01).to_ne_bytes());
            let _ = b.SetValue(2, D2D1_PROPERTY_TYPE_ENUM, &1u32.to_ne_bytes());
            dc.SetTarget(&out);
            dc.BeginDraw();
            dc.DrawImage(&b.GetOutput().ok()?, Some(&Vector2 { X: 0.0, Y: 0.0 }), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
            let ok = dc.EndDraw(None, None).is_ok();
            dc.SetTarget(None);
            ok.then_some(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thin_stripes_are_covered() {
        let at = |how, w, h| placement(how, 1376.0, 768.0, w, h, 80.0).1;
        for (w, h) in [(1920.0, 1080.0), (1920.0, 1200.0), (1366.0, 768.0), (2560.0, 1440.0), (1370.0, 768.0)] {
            let r = at(3, w, h);
            assert!(r.x <= 0.01 && r.y <= 0.01 && r.r() >= w - 0.01 && r.b() >= h - 0.01, "{w}x{h} {r:?}");
        }
        // a small picture in the middle stays small
        assert!(at(0, 1920.0, 1080.0).y > 100.0);
        assert!(placement(3, 1376.0, 768.0, 1920.0, 1080.0, 0.0).1.y > 1.0);
    }

    #[test]
    fn fit_keeps_desktop_coordinates() {
        for dpi in [1.0, 1.25, 1.5] {
            let (image, area) = placement(3, 1376.0, 768.0, 1920.0, 1080.0, 66.0 * dpi);
            assert!(image.y > 4.0 && (image.x + image.w / 8.0 - 240.0).abs() < 0.01);
            assert_eq!(area, R::new(0.0, 0.0, 1920.0, 1080.0));
        }
    }

    #[test]
    fn last_row_is_full() {
        let part = R::new(0.0, 0.0, 1920.0, 238.5);
        assert_eq!(to_end(R::new(0.0, -841.5, 1920.0, 1080.0), part, 1920.0, 239.0).b(), 239.0);
        // a picture that ends earlier stays as it is
        assert_eq!(to_end(R::new(0.0, 0.0, 900.0, 100.0), part, 1920.0, 239.0), R::new(0.0, 0.0, 900.0, 100.0));
    }

    #[test]
    fn stripes_are_found() {
        // Fit: a picture that is a little too wide leaves some rows free
        assert!(bare(3, 1376.0, 768.0, 2560.0, 1440.0));
        assert!(!bare(3, 1920.0, 1080.0, 2560.0, 1440.0) && !bare(4, 1376.0, 768.0, 2560.0, 1440.0) && !bare(2, 10.0, 10.0, 2560.0, 1440.0));
        assert!(bare(0, 1376.0, 768.0, 2560.0, 1440.0) && !bare(0, 3840.0, 2160.0, 2560.0, 1440.0));
    }
}

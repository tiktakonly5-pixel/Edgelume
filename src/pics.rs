// Small pictures of files and copied images, and saving pictures as png
use crate::{apps, art::*, geom::*, gfx::*, live, wallpaper::*};
use std::{
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex},
};
use windows::{
    core::*,
    Win32::{
        Graphics::{Direct2D::*, Gdi::DeleteObject, Imaging::*},
        System::Com::*,
        UI::Shell::*,
    },
};

pub fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

// rgba without see-through parts -> png file
pub fn png(p: &Rgba) -> Result<Vec<u8>> {
    unsafe {
        let w = wic()?;
        let s: IStream = SHCreateMemStream(None).ok_or(Error::from_hresult(windows::Win32::Foundation::E_OUTOFMEMORY))?;
        let e = w.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut f = None;
        e.CreateNewFrame(&mut f, std::ptr::null_mut())?;
        let f = f.ok_or(Error::empty())?;
        f.Initialize(None)?;
        f.SetSize(p.w, p.h)?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        f.SetPixelFormat(&mut fmt)?;
        let line = (p.w as usize * 3).next_multiple_of(4);
        let mut b = vec![0u8; line * p.h as usize];
        for y in 0..p.h as usize {
            for x in 0..p.w as usize {
                let a = &p.px[(y * p.w as usize + x) * 4..][..3];
                b[y * line + x * 3..][..3].copy_from_slice(&[a[2], a[1], a[0]]);
            }
        }
        f.WritePixels(p.h, line as u32, &b)?;
        f.Commit()?;
        e.Commit()?;
        let mut st = STATSTG::default();
        s.Stat(&mut st, STATFLAG_NONAME)?;
        let mut out = vec![0u8; st.cbSize as usize];
        s.Seek(0, STREAM_SEEK_SET, None)?;
        s.Read(out.as_mut_ptr() as _, out.len() as u32, None).ok()?;
        Ok(out)
    }
}

pub fn cut(p: &Rgba, x: u32, y: u32, w: u32, h: u32) -> Rgba {
    let (x, y) = (x.min(p.w), y.min(p.h));
    let (w, h) = (w.min(p.w - x), h.min(p.h - y));
    let px = (y..y + h).flat_map(|r| p.px[((r * p.w + x) * 4) as usize..][..(w * 4) as usize].iter().copied()).collect();
    Rgba { w, h, px }
}

// they are read again when a panel wants them
pub fn forget() {
    THUMBS.lock().unwrap().take();
}

// what Explorer shows for a file, none = it only has an icon
static THUMBS: Mutex<Option<HashMap<String, Option<Arc<Rgba>>>>> = Mutex::new(None);

pub fn thumb(path: &str) -> Option<Arc<Rgba>> {
    let mut t = THUMBS.lock().unwrap();
    let m = t.get_or_insert_with(HashMap::new);
    if let Some(v) = m.get(path) {
        return v.clone();
    }
    m.insert(path.into(), None);
    let path = path.to_string();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let get = || -> Option<Rgba> {
            let i: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(&path), None).ok()?;
            let b = i.GetImage(windows::Win32::Foundation::SIZE { cx: 256, cy: 256 }, SIIGBF_THUMBNAILONLY).ok()?;
            let r = apps::from_hbitmap(b);
            let _ = DeleteObject(b.into());
            r
        };
        if let Some(r) = get() {
            THUMBS.lock().unwrap().get_or_insert_with(HashMap::new).insert(path, Some(Arc::new(r)));
            live::poke();
        }
    });
    None
}

// a picture from the web, asked once and only kept in memory
pub fn web(url: &str) -> Option<Arc<Rgba>> {
    let mut t = THUMBS.lock().unwrap();
    let m = t.get_or_insert_with(HashMap::new);
    if let Some(v) = m.get(url) {
        return v.clone();
    }
    m.insert(url.into(), None);
    if crate::testing() {
        return None;
    }
    let url = url.to_string();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let get = || decode_bytes(&wic().ok()?, &live::load(&url, "", None).ok()?, 400).ok();
        if let Some(r) = get() {
            THUMBS.lock().unwrap().get_or_insert_with(HashMap::new).insert(url, Some(Arc::new(r)));
            live::poke();
        }
    });
    None
}

// which picture of the icon list belongs to a file, asked once per file
pub fn icon_key(path: &str) -> String {
    thread_local!(static SEEN: std::cell::RefCell<HashMap<String, String>> = Default::default());
    SEEN.with_borrow_mut(|m| {
        m.entry(path.into()).or_insert_with(|| if std::path::Path::new(path).is_dir() { format!("find:{path}") } else { crate::find::file_key(path) }).clone()
    })
}

// the middle square of a picture, sharp in every size
#[derive(Default)]
pub struct Squares(HashMap<usize, (Arc<Rgba>, Rc<Art>)>);

impl Squares {
    pub fn get(&mut self, p: &Arc<Rgba>) -> Rc<Art> {
        if self.0.len() > 120 {
            self.0.clear();
        }
        let (_, a) = self.0.entry(Arc::as_ptr(p) as usize).or_insert_with(|| {
            let s = p.w.min(p.h);
            let n = s.clamp(1, 160);
            let px = resize(&p.px, p.w as usize, p.h as usize, (p.w - s) as f32 / 2.0, (p.h - s) as f32 / 2.0, s as f32, n as usize);
            (p.clone(), Art::new(px, n))
        });
        a.clone()
    }
}

// whole pictures, kept on the graphics card while a panel is open
#[derive(Default)]
pub struct Wholes(HashMap<usize, (Arc<Rgba>, ID2D1Bitmap1)>);

impl Wholes {
    // fills r and cuts off what is too much
    pub fn draw(&mut self, pen: &Pen, p: &Arc<Rgba>, r: R, rad: impl Into<Rad>) {
        let k = Arc::as_ptr(p) as usize;
        if !self.0.contains_key(&k) {
            let Some(b) = pen.g.bitmap(&p.px, p.w, p.h) else { return };
            if self.0.len() > 80 {
                self.0.clear();
            }
            self.0.insert(k, (p.clone(), b));
        }
        let (w, h) = (p.w as f32, p.h as f32);
        let f = (r.w / w).max(r.h / h);
        pen.clip_round(r, rad);
        pen.image_part(&self.0[&k].1, r, R::mid(w / 2.0, h / 2.0, r.w / f, r.h / f), 1.0);
        pen.unclip_round();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_and_back() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // an odd width, so every line needs filling up
        let px: Vec<u8> = (0..7 * 5).flat_map(|i| [i as u8 * 7, 255 - i as u8, i as u8, 255]).collect();
        let a = Rgba { w: 7, h: 5, px };
        let b = png(&a).unwrap();
        assert!(b.starts_with(b"\x89PNG"));
        assert!(decode_bytes(&wic().unwrap(), &b, 100).unwrap() == a);
        let c = cut(&a, 2, 1, 3, 2);
        assert_eq!((c.w, c.h, c.px[0], c.px.len()), (3, 2, 9 * 7, 24));
        assert_eq!(cut(&a, 6, 4, 9, 9).px.len(), 4);
    }
}

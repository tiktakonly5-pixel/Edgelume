// The song tile moves with what the speakers really play
use crate::{geom::*, live, theme::*, ui::*};
use std::{
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{Media::Audio::*, System::Com::*},
};

pub const N: usize = 26;
const LEN: usize = 2048;
static LEVEL: [AtomicU32; N] = [const { AtomicU32::new(0) }; N];
static LOUD: AtomicBool = AtomicBool::new(false);

pub fn draw(ui: &mut Ui, th: &Theme, r: R, demo: bool) {
    if !demo && !LOUD.load(Relaxed) {
        return;
    }
    let step = (r.w - 24.0) / N as f32;
    for i in 0..N {
        let v = if demo { 0.42 + 0.3 * (i as f32 * 0.9).sin() + 0.2 * (i as f32 * 2.3).cos() } else { f32::from_bits(LEVEL[i].load(Relaxed)) };
        let h = (r.h - 14.0) * v.clamp(0.0, 1.0);
        if h > 0.6 {
            let q = R::new(r.x + 12.0 + step * i as f32 + 0.8, r.b() - 5.0 - h, step - 1.6, h);
            ui.pen.fill2(q, if th.tr < 1.0 { 0.0 } else { 1.6 }, th.text.a(0.2), th.text.a(0.07));
        }
    }
    // thirty pictures a second are enough for this
    ui.later |= !demo;
}

fn wanted() -> bool {
    let c = live::cfg();
    c.beat && c.has("media") && live::LIVE.lock().unwrap().as_ref().and_then(|l| l.media.as_ref()).is_some_and(|m| m.playing)
}

pub fn work() {
    loop {
        if wanted() {
            let _ = unsafe { speaker() }.and_then(|(d, id)| listen(d, id));
        }
        LEVEL.iter().for_each(|l| l.store(0, Relaxed));
        LOUD.store(false, Relaxed);
        std::thread::sleep(Duration::from_millis(600));
    }
}

unsafe fn speaker() -> Result<(IMMDevice, String)> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let d = e.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let id = d.GetId()?;
    let s = id.to_string().unwrap_or_default();
    CoTaskMemFree(Some(id.0 as _));
    Ok((d, s))
}

// reads along with the speakers until the music stops or goes somewhere else
fn listen(d: IMMDevice, id: String) -> Result<()> {
    unsafe {
        let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (rate, ch, bits) = ((*f).nSamplesPerSec, (*f).nChannels.max(1) as usize, (*f).wBitsPerSample);
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None);
        CoTaskMemFree(Some(f as _));
        r?;
        if bits != 32 {
            return Ok(());
        }
        let cap: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        let mut last = [0f32; LEN];
        let (mut now, mut top) = ([0f32; N], 0.02f32);
        let (mut check, mut heard) = (Instant::now(), Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(24));
            let mut fresh = false;
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut how) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut p, &mut n, &mut how, None, None)?;
                let mute = how & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let v = std::slice::from_raw_parts(p as *const f32, if mute { 0 } else { n as usize * ch });
                let m = (n as usize).min(LEN);
                last.copy_within(m.., 0);
                for i in 0..m {
                    let at = (n as usize - m + i) * ch;
                    last[LEN - m + i] = if mute { 0.0 } else { v[at..at + ch].iter().sum::<f32>() / ch as f32 };
                }
                cap.ReleaseBuffer(n)?;
                fresh = true;
            }
            if !fresh && heard.elapsed().as_millis() > 120 {
                // no packets at all: nothing plays
                last = [0.0; LEN];
            }
            if fresh {
                heard = Instant::now();
            }
            let b = bands(&last, rate as f32);
            top = (top * 0.996).max(b.iter().cloned().fold(0.004, f32::max));
            let mut loud = false;
            for i in 0..N {
                let v = (b[i] / top).powf(0.7);
                now[i] = if v > now[i] { lerp(now[i], v, 0.6) } else { lerp(now[i], v, 0.2) };
                loud |= now[i] > 0.02;
                LEVEL[i].store(now[i].to_bits(), Relaxed);
            }
            if loud && !LOUD.swap(true, Relaxed) {
                live::poke();
            } else if !loud {
                LOUD.store(false, Relaxed);
            }
            if check.elapsed().as_millis() > 1500 {
                check = Instant::now();
                if !wanted() || speaker()?.1 != id {
                    let _ = c.Stop();
                    return Ok(());
                }
            }
        }
    }
}

// how strong the sound is from deep to high
fn bands(s: &[f32; LEN], rate: f32) -> [f32; N] {
    let mut re: Vec<f32> = s.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / LEN as f32).cos())).collect();
    let mut im = vec![0f32; LEN];
    fft(&mut re, &mut im);
    let edge = |i: usize| 45.0 * (12000.0f32 / 45.0).powf(i as f32 / N as f32) / rate * LEN as f32;
    let mut out = [0f32; N];
    for i in 0..N {
        let (a, b) = (edge(i), edge(i + 1));
        let (lo, hi) = ((a.floor() as usize).max(1), (b.ceil() as usize).min(LEN / 2));
        let m = (lo..hi.max(lo + 1)).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max);
        // high tones are always weaker, so they get some help
        out[i] = m * 2.0 / LEN as f32 * (1.0 + i as f32 / N as f32 * 4.0);
    }
    out
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-std::f32::consts::TAU / len as f32).sin_cos();
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in i..i + len / 2 {
                let m = k + len / 2;
                let (tr, ti) = (re[m] * cr - im[m] * ci, re[m] * ci + im[m] * cr);
                (re[m], im[m]) = (re[k] - tr, im[k] - ti);
                re[k] += tr;
                im[k] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(hz: f32) -> usize {
        let mut s = [0f32; LEN];
        s.iter_mut().enumerate().for_each(|(i, v)| *v = 0.5 * (std::f32::consts::TAU * hz * i as f32 / 48000.0).sin());
        let b = bands(&s, 48000.0);
        (0..N).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap()
    }
    #[test]
    fn deep_left_high_right() {
        let v = [60.0, 250.0, 1000.0, 4000.0, 10000.0].map(tone);
        assert!(v.windows(2).all(|w| w[0] < w[1]), "{v:?}");
        assert!(v[0] < 4 && v[4] > 21, "{v:?}");
        assert!(bands(&[0.0; LEN], 48000.0).iter().all(|v| *v == 0.0));
    }
    // Plays a tone on the digital output, where nobody hears it, and listens there:
    // cargo test real_sound -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_sound() {
        const NAME: windows::Win32::Foundation::PROPERTYKEY = windows::Win32::Foundation::PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let all = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).unwrap();
            let d = (0..all.GetCount().unwrap())
                .map(|i| all.Item(i).unwrap())
                .find(|d| {
                    let n = d.OpenPropertyStore(STGM_READ).unwrap().GetValue(&NAME).unwrap().to_string();
                    n.contains("S/PDIF") || n.contains("Digital")
                })
                .expect("no digital output");
            let c: IAudioClient = d.Activate(CLSCTX_ALL, None).unwrap();
            let f = c.GetMixFormat().unwrap();
            let (rate, ch) = ((*f).nSamplesPerSec, (*f).nChannels as usize);
            c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, f, None).unwrap();
            let r: IAudioRenderClient = c.GetService().unwrap();
            live::want(&crate::config::Config::default());
            *live::LIVE.lock().unwrap() = Some(live::Live { media: Some(live::Media { playing: true, ..Default::default() }), ..Default::default() });
            let mut best = vec![];
            for hz in [80.0, 1000.0, 8000.0] {
                let n = rate / 5 * 4;
                let p = std::slice::from_raw_parts_mut(r.GetBuffer(n).unwrap() as *mut f32, n as usize * ch);
                p.iter_mut().enumerate().for_each(|(i, v)| *v = 0.3 * (std::f32::consts::TAU * hz * (i / ch) as f32 / rate as f32).sin());
                r.ReleaseBuffer(n, 0).unwrap();
                c.Start().unwrap();
                let id = d.GetId().unwrap().to_string().unwrap();
                // it isn't the usual output, so listening stops by itself
                let t = std::thread::spawn(move || {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
                    listen(e.GetDevice(&HSTRING::from(id)).unwrap(), "test".into()).map_err(|e| e.to_string())
                });
                std::thread::sleep(Duration::from_millis(500));
                let v: Vec<f32> = LEVEL.iter().map(|l| f32::from_bits(l.load(Relaxed))).collect();
                println!("{hz} Hz, loud {} {:?}", LOUD.load(Relaxed), v.iter().map(|v| (v * 9.0) as u8).collect::<Vec<_>>());
                best.push((0..N).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap());
                println!("ended {:?}", t.join().unwrap());
                c.Stop().unwrap();
                c.Reset().unwrap();
            }
            assert!(best[0] < 5 && (10..20).contains(&best[1]) && best[2] > 21, "{best:?}");
        }
    }
}

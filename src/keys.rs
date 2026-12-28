// The Windows key opens our Start panel, Alt + Tab our list of windows, and Esc closes panels that don't have the keyboard
use crate::live::{poke_key, poke_with};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::Win32::{
    Foundation::*,
    System::{SystemInformation::GetTickCount, Threading::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const WM_START: u32 = WM_APP + 2;
pub const WM_AWAY: u32 = WM_APP + 3;
pub const WM_CLIP: u32 = WM_APP + 4;
// w = 1 goes backwards
pub const WM_TAB: u32 = WM_APP + 5;
pub const WM_PICK: u32 = WM_APP + 6;
// w = the key
pub const WM_NAV: u32 = WM_APP + 7;

// own Start is in use
pub static START: AtomicBool = AtomicBool::new(false);
// Win + V opens our clipboard
pub static CLIP: AtomicBool = AtomicBool::new(false);
// a panel is open that gets no keys itself
pub static PANEL: AtomicBool = AtomicBool::new(false);
// own Alt + Tab is in use, and its list is open
pub static TAB: AtomicBool = AtomicBool::new(false);
pub static SWITCH: AtomicBool = AtomicBool::new(false);
// when the bar was last seen working. If it hangs, Windows has to do Alt + Tab
static BEAT: AtomicU32 = AtomicU32::new(0);

pub fn beat() {
    BEAT.store(unsafe { GetTickCount() }, Relaxed);
}
fn alive() -> bool {
    unsafe { GetTickCount() }.wrapping_sub(BEAT.load(Relaxed)) < 1500
}

// marks the keys we press ourselves
pub const OURS: usize = 0x57_4c_51;

#[derive(PartialEq, Debug)]
enum Do {
    Pass,
    Eat,
    Start,
    Clip,
    Away,
    // backwards, and is it the first one
    Tab(bool, bool),
    Nav,
    Pick,
}

struct State {
    // the Windows key is held, nothing else was pressed since, and when it was last heard of
    down: bool,
    alone: bool,
    last: u32,
    // the V of a Win + V that we took
    v: bool,
    // Ctrl + Alt + Tab: the list stays when the keys are let go
    stay: bool,
}
static mut NOW: State = State { down: false, alone: false, last: 0, v: false, stay: false };

// keys that are held
#[derive(Clone, Copy, Default)]
struct Held {
    alt: bool,
    ctrl: bool,
    shift: bool,
    win: bool,
}

impl State {
    fn tab(&mut self, k: VIRTUAL_KEY, up: bool, h: Held) -> Do {
        let open = SWITCH.load(Relaxed);
        match k {
            VK_MENU | VK_LMENU | VK_RMENU if up && open && !self.stay => Do::Pick,
            VK_TAB if !up && (open || h.alt && !h.win) => {
                if !open {
                    self.stay = h.ctrl;
                    SWITCH.store(true, Relaxed);
                }
                Do::Tab(h.shift, !open)
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_RETURN | VK_SPACE | VK_DELETE | VK_ESCAPE if open && !up => Do::Nav,
            _ => Do::Pass,
        }
    }

    // held = which of (Windows, any other modifier) are down
    fn key(&mut self, k: VIRTUAL_KEY, up: bool, time: u32, held: impl Fn() -> (bool, bool)) -> Do {
        let old = time.wrapping_sub(self.last) > 1200;
        if matches!(k, VK_LWIN | VK_RWIN) {
            if up {
                let start = self.down && self.alone && START.load(Relaxed);
                self.down = false;
                return if start { Do::Start } else { Do::Pass };
            }
            // Win+L locks the screen and swallows the release, so an old press doesn't count
            if !self.down || old {
                // not with another key held, that is some other shortcut
                (self.down, self.alone) = (true, !held().1);
            }
            self.last = time;
            return Do::Pass;
        }
        if k == VK_V && self.v {
            self.v = !up;
            self.last = time;
            return Do::Eat;
        }
        if up {
            return Do::Pass;
        }
        self.alone = false;
        if k == VK_V && self.down && !old && CLIP.load(Relaxed) && held() == (true, false) {
            self.v = true;
            self.last = time;
            return Do::Clip;
        }
        if k == VK_ESCAPE && PANEL.load(Relaxed) { Do::Away } else { Do::Pass }
    }
}

// Windows opens its own Start only when nothing else was pressed.
// This key means nothing to anybody
unsafe fn nothing() {
    let k = |up| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xe8), dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, dwExtraInfo: OURS, ..Default::default() } },
    };
    SendInput(&[k(false), k(true)], std::mem::size_of::<INPUT>() as i32);
}

unsafe extern "system" fn hook(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
    if n == HC_ACTION as i32 && k.dwExtraInfo != OURS {
        let any = |v: &[VIRTUAL_KEY]| v.iter().any(|v| GetAsyncKeyState(v.0 as i32) < 0);
        let held = || (any(&[VK_LWIN, VK_RWIN]), any(&[VK_CONTROL, VK_MENU, VK_SHIFT]));
        let (key, up) = (VIRTUAL_KEY(k.vkCode as u16), k.flags.contains(LLKHF_UP));
        if TAB.load(Relaxed) && alive() {
            // the flag alone is not enough, with Ctrl it isn't set
            let h = Held { alt: k.flags.contains(LLKHF_ALTDOWN) || any(&[VK_MENU]), ctrl: any(&[VK_CONTROL]), shift: any(&[VK_SHIFT]), win: any(&[VK_LWIN, VK_RWIN]) };
            match NOW.tab(key, up, h) {
                Do::Tab(back, first) => {
                    if first {
                        // or the window behind opens its menu when Alt is let go
                        nothing();
                    }
                    poke_key(WM_TAB, back as usize);
                    return LRESULT(1);
                }
                Do::Nav => {
                    poke_key(WM_NAV, key.0 as usize);
                    return LRESULT(1);
                }
                Do::Pick => poke_with(WM_PICK),
                _ => {}
            }
        }
        match NOW.key(key, up, k.time, held) {
            Do::Eat => return LRESULT(1),
            Do::Start => {
                nothing();
                poke_with(WM_START);
            }
            Do::Clip => {
                nothing();
                poke_with(WM_CLIP);
                return LRESULT(1);
            }
            Do::Away => {
                poke_with(WM_AWAY);
                return LRESULT(1);
            }
            _ => {}
        }
    }
    CallNextHookEx(None, n, w, l)
}

pub fn watch() {
    let _ = std::thread::Builder::new().name("keys".into()).spawn(|| unsafe {
        // every key press waits for this thread
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let _keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_key() {
        let mut s = State { down: false, alone: false, last: 0, v: false, stay: false };
        let (w, v, a) = (VK_LWIN, VK_V, VIRTUAL_KEY(0x41));
        START.store(true, Relaxed);
        CLIP.store(true, Relaxed);
        let win = || (true, false);
        let none = || (false, false);
        // alone it opens Start
        assert_eq!(s.key(w, false, 5000, none), Do::Pass);
        assert_eq!(s.key(w, true, 5100, none), Do::Start);
        // with V the clipboard, once, and Start stays closed
        assert_eq!(s.key(w, false, 6000, none), Do::Pass);
        assert_eq!(s.key(v, false, 6100, win), Do::Clip);
        assert_eq!(s.key(v, false, 6600, win), Do::Eat);
        assert_eq!(s.key(v, true, 6700, win), Do::Eat);
        // again while the Windows key is still held
        assert_eq!(s.key(v, false, 7000, win), Do::Clip);
        assert_eq!(s.key(v, true, 7100, win), Do::Eat);
        assert_eq!(s.key(w, true, 7200, none), Do::Pass);
        // plain typing, other shortcuts, and paste are left alone
        assert_eq!(s.key(v, false, 8000, none), Do::Pass);
        assert_eq!(s.key(v, true, 8100, none), Do::Pass);
        assert_eq!(s.key(w, false, 9000, none), Do::Pass);
        assert_eq!(s.key(a, false, 9100, win), Do::Pass);
        assert_eq!(s.key(w, true, 9200, none), Do::Pass);
        assert_eq!(s.key(w, false, 10000, none), Do::Pass);
        assert_eq!(s.key(v, false, 10100, || (true, true)), Do::Pass);
        assert_eq!(s.key(w, true, 10200, none), Do::Pass);
        // after Win + L the release never comes
        assert_eq!(s.key(w, false, 11000, none), Do::Pass);
        assert_eq!(s.key(VIRTUAL_KEY(0x4c), false, 11100, win), Do::Pass);
        assert_eq!(s.key(v, false, 60000, none), Do::Pass);
        // switched off
        CLIP.store(false, Relaxed);
        s.key(w, false, 70000, none);
        assert_eq!(s.key(v, false, 70100, win), Do::Pass);
    }
    #[test]
    fn alt_tab() {
        let mut s = State { down: false, alone: false, last: 0, v: false, stay: false };
        let (alt, no) = (Held { alt: true, ..Default::default() }, Held::default());
        // Tab alone is just a Tab, and so are the arrows
        assert_eq!(s.tab(VK_TAB, false, no), Do::Pass);
        assert_eq!(s.tab(VK_LEFT, false, alt), Do::Pass);
        assert_eq!(s.tab(VK_TAB, false, Held { win: true, ..alt }), Do::Pass);
        assert_eq!(s.tab(VK_TAB, false, alt), Do::Tab(false, true));
        assert_eq!(s.tab(VK_TAB, false, Held { shift: true, ..alt }), Do::Tab(true, false));
        assert_eq!(s.tab(VK_LEFT, false, alt), Do::Nav);
        assert_eq!(s.tab(VK_LMENU, true, no), Do::Pick);
        SWITCH.store(false, Relaxed);
        assert_eq!(s.tab(VK_LMENU, true, no), Do::Pass);
        // with Ctrl it waits for Enter
        assert_eq!(s.tab(VK_TAB, false, Held { ctrl: true, ..alt }), Do::Tab(false, true));
        assert_eq!(s.tab(VK_LMENU, true, no), Do::Pass);
        assert_eq!(s.tab(VK_TAB, false, no), Do::Tab(false, false));
        assert_eq!(s.tab(VK_RETURN, false, no), Do::Nav);
        SWITCH.store(false, Relaxed);
    }
}

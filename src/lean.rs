// Gives memory back when the bar has nothing to do
use crate::{apps, bar::*, find, pics, toast};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
use windows::Win32::System::{Memory::*, Threading::*};

pub struct Lean {
    calm: Instant,
    due: bool,
}

impl Lean {
    // the first time comes when the start is over
    pub fn new() -> Lean {
        Lean { calm: Instant::now() + Duration::from_secs(8), due: true }
    }

    // used = a panel is open. True = it is time to tidy up
    pub fn step(&mut self, used: bool) -> bool {
        if used {
            (self.calm, self.due) = (Instant::now(), true);
        }
        self.due && self.calm.elapsed().as_secs() >= 4 && std::mem::take(&mut self.due)
    }
    // something else was closed
    pub fn again(&mut self) {
        (self.calm, self.due) = (self.calm.max(Instant::now()), true);
    }
}

pub fn tidy(bars: &mut [Bar], sh: &mut Shared) {
    // the small icons of the app list stay, so Start has them at once
    let bar: HashSet<&str> = sh.order.iter().filter_map(|o| o.strip_prefix("app:")).collect();
    apps::with(|a| {
        let list: HashSet<&str> = a.index.iter().map(|s| s.path.as_str()).collect();
        a.icons.retain(|k, _| k.strip_prefix("find:").map_or(bar.contains(k.as_str()), |p| list.contains(p)));
        a.icons.shrink_to_fit();
    });
    sh.drop_art();
    pics::forget();
    toast::forget();
    find::forget();
    for b in bars.iter_mut() {
        b.rest();
    }
    sh.g.trim();
    unsafe {
        // the heaps hold on to freed blocks until they are asked
        let o = [1u32, 0];
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&o as *const _ as _), std::mem::size_of_val(&o));
        // what was only needed for the start or a panel goes, what is in use comes back by itself
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_once_and_only_when_calm() {
        let mut l = Lean::new();
        assert!(!l.step(false) && !l.step(true));
        l.calm = Instant::now() - Duration::from_secs(5);
        assert!(l.step(false) && !l.step(false));
        l.again();
        assert!(!l.step(false));
        l.calm = Instant::now() - Duration::from_secs(5);
        assert!(!l.step(true) && !l.step(false));
    }
}

// What is different when we come from the Microsoft Store
use std::os::windows::process::CommandExt;
use windows::{
    core::*,
    ApplicationModel::{Activation::ActivationKind, AppInstance, StartupTask, StartupTaskState},
    Win32::{Foundation::ERROR_SUCCESS, Storage::Packaging::Appx::GetCurrentPackageFamilyName},
};

// same name as in the manifest
const TASK: &HSTRING = h!("EdgelumeStart");

// name of our package, none = the normal exe
pub fn family() -> Option<String> {
    let (mut b, mut n) = ([0u16; 256], 256u32);
    let ok = unsafe { GetCurrentPackageFamilyName(&mut n, Some(PWSTR(b.as_mut_ptr()))) } == ERROR_SUCCESS;
    ok.then(|| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]))
}

// Windows started us at sign-in
pub fn signed_in() -> bool {
    family().is_some() && AppInstance::GetActivatedEventArgs().and_then(|a| a.Kind()).is_ok_and(|k| k == ActivationKind::StartupTask)
}

pub fn autostart(on: bool) -> Result<()> {
    let t = StartupTask::GetAsync(TASK)?.join()?;
    if on { t.RequestEnableAsync()?.join().map(drop) } else { t.Disable() }
}
pub fn autostart_on() -> bool {
    let s = StartupTask::GetAsync(TASK).and_then(|t| t.join()).and_then(|t| t.State());
    s.is_ok_and(|s| s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy)
}

// our own registry writes stay private, reg.exe writes the real one
pub fn write(key: &str, name: &str, v: u32) -> bool {
    let a = ["add", key, "/v", name, "/t", "REG_DWORD", "/d", &v.to_string(), "/f"];
    std::process::Command::new("reg.exe").args(a).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}

#[cfg(debug_assertions)]
pub fn check(out: &str, deep: bool) {
    use std::io::Write;
    let _ = std::fs::write(crate::config::dir().join(if deep { "child.txt" } else { "parent.txt" }), "x");
    let l = |n: &str| crate::config::dir().join(n).exists();
    let on = autostart_on();
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(out) {
        let _ = writeln!(f, "deep {deep} family {:?} dir {:?} parent file {} auto {on}", family(), crate::config::dir(), l("parent.txt"));
    }
    if !deep {
        let mut c = crate::config::Config::load();
        let was = c.theme.clone();
        for t in ["moss", "cobalt"] {
            c.theme = t.into();
            c.save();
            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(out) {
                let _ = writeln!(f, "had {was}, saved {t}, read {}", crate::config::Config::load().theme);
            }
        }
        let _ = write("HKCU\\Software\\EdgelumeProbe", "reg", 1);
        let a = autostart(true);
        let b = autostart_on();
        let c = autostart(false);
        let _ = std::process::Command::new(std::env::current_exe().unwrap()).args(["--store-check", out, "deep"]).status();
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(out) {
            let _ = writeln!(f, "turn on {a:?} is on {b} turn off {c:?} is on {} | child file seen {}", autostart_on(), l("child.txt"));
        }
    }
}

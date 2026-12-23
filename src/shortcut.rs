use crate::Dock;
use anyhow::{Context, Result, ensure};
use slint::ComponentHandle;
use std::{cell::RefCell, path::PathBuf};
use windows::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Copy, Clone, Debug, PartialEq)]
struct Combo {
    mods: u32,
    key: u32,
}
const DEFAULT: Combo = Combo {
    mods: MOD_CONTROL.0 | MOD_SHIFT.0,
    key: 32,
};
impl Combo {
    fn parse(s: &str) -> Option<Self> {
        let (m, k) = s.trim().split_once(' ')?;
        let c = Self {
            mods: m.parse().ok()?,
            key: k.parse().ok()?,
        };
        c.valid().then_some(c)
    }
    fn valid(self) -> bool {
        self.mods & !7 == 0
            && self.mods & (MOD_CONTROL.0 | MOD_ALT.0) != 0
            && matches!(self.key,32|48..=57|65..=90|112..=122)
    }
    fn label(self) -> String {
        let mut s = String::new();
        for (flag, name) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
        ] {
            if self.mods & flag.0 != 0 {
                s += name;
                s += " + ";
            }
        }
        match self.key {
            32 => s += "Space",
            112..=122 => s += &format!("F{}", self.key - 111),
            k => s.push(k as u8 as char),
        }
        s
    }
    fn register(self, h: HWND, id: i32) -> Result<()> {
        ensure!(
            self.valid(),
            "Use Ctrl or Alt with a letter, number, Space or F1–F11."
        );
        unsafe { RegisterHotKey(h, id, HOT_KEY_MODIFIERS(self.mods) | MOD_NOREPEAT, self.key) }
            .context("Shortcut unavailable. Try another combination.")?;
        Ok(())
    }
}
struct Bindings {
    ui: slint::Weak<Dock>,
    file: PathBuf,
    current: Option<(i32, Combo)>,
}
thread_local! {static STATE:RefCell<Option<Bindings>>=const{RefCell::new(None)};}
pub fn init(h: HWND, ui: &Dock, home: PathBuf) {
    let file = home.join("shortcut.txt");
    let combo = std::fs::read_to_string(&file)
        .ok()
        .and_then(|s| Combo::parse(&s))
        .unwrap_or(DEFAULT);
    let current = match combo.register(h, 73) {
        Ok(()) => {
            ui.set_shortcut(combo.label().into());
            Some((73, combo))
        }
        Err(_) => {
            ui.set_shortcut("Choose shortcut".into());
            ui.set_status("Shortcut unavailable. Choose another in Settings.".into());
            None
        }
    };
    STATE.with(|s| {
        s.replace(Some(Bindings {
            ui: ui.as_weak(),
            file,
            current,
        }))
    });
}
fn save(state: &mut Bindings, h: HWND, combo: Combo) -> Result<()> {
    if state.current.is_some_and(|(_, old)| old == combo) {
        return Ok(());
    }
    let next = if matches!(state.current, Some((73, _))) {
        74
    } else {
        73
    };
    combo.register(h, next)?;
    let persist = (|| -> Result<()> {
        std::fs::create_dir_all(state.file.parent().context("Missing settings directory")?)?;
        let tmp = state
            .file
            .with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&tmp, format!("{} {}", combo.mods, combo.key))?;
        std::fs::rename(tmp, &state.file)?;
        Ok(())
    })();
    if let Err(e) = persist {
        unsafe {
            let _ = UnregisterHotKey(h, next);
        }
        return Err(e);
    }
    if let Some((id, _)) = state.current {
        unsafe {
            let _ = UnregisterHotKey(h, id);
        }
    }
    state.current = Some((next, combo));
    Ok(())
}
pub fn reset(h: HWND) -> Result<()> {
    STATE.with(|s| {
        let mut slot = s.borrow_mut();
        let state = slot.as_mut().context("Not initialized")?;
        save(state, h, DEFAULT)?;
        if let Some(ui) = state.ui.upgrade() {
            ui.set_shortcut(DEFAULT.label().into());
            ui.set_recording(false);
        }
        Ok(())
    })
}
pub fn handle(h: HWND, msg: u32, key: u32) -> bool {
    STATE.with(|s| {
        let mut slot = s.borrow_mut();
        let Some(state) = slot.as_mut() else {
            return false;
        };
        let Some(ui) = state.ui.upgrade() else {
            return false;
        };
        if !ui.get_recording() || ui.get_panel() != 2 {
            return false;
        }
        if msg == WM_HOTKEY || key == 27 {
            ui.set_recording(false);
            ui.set_status("".into());
            return true;
        }
        if matches!(key,16..=18|160..=165) {
            return true;
        }
        let mut mods = 0;
        for (vk, flag) in [
            (VK_CONTROL, MOD_CONTROL),
            (VK_MENU, MOD_ALT),
            (VK_SHIFT, MOD_SHIFT),
        ] {
            if unsafe { GetKeyState(vk.0.into()) } < 0 {
                mods |= flag.0
            }
        }
        let combo = Combo { mods, key };
        match save(state, h, combo) {
            Ok(()) => {
                ui.set_shortcut(combo.label().into());
                ui.set_recording(false);
                ui.set_status("".into());
            }
            Err(e) => ui.set_status(e.to_string().into()),
        }
        true
    })
}
pub fn close(h: HWND) {
    let state = STATE.with(|s| s.take());
    let id = state.and_then(|v| v.current).map_or(73, |(id, _)| id);
    unsafe {
        let _ = UnregisterHotKey(h, id);
    }
}
#[cfg(debug_assertions)]
pub fn test_binding(h: HWND, ui: &Dock, home: PathBuf) -> Result<()> {
    let mut prior = [0u8; 256];
    let mut keys = [0u8; 256];
    keys[VK_CONTROL.0 as usize] = 128;
    keys[VK_SHIFT.0 as usize] = 128;
    unsafe {
        GetKeyboardState(&mut prior)?;
        SetKeyboardState(&keys)?;
        SendMessageW(
            h,
            WM_KEYDOWN,
            windows::Win32::Foundation::WPARAM(0x78),
            windows::Win32::Foundation::LPARAM(0),
        );
        SetKeyboardState(&prior)?;
    }
    ensure!(
        ui.get_shortcut() == "Ctrl + Shift + F9",
        "Recording failed: {}",
        ui.get_status()
    );
    close(h);
    init(h, ui, home.clone());
    ensure!(ui.get_shortcut() == "Ctrl + Shift + F9", "Reload failed");
    let busy = Combo { mods: 6, key: 0x79 };
    busy.register(h, 75)?;
    STATE.with(|s| assert!(save(s.borrow_mut().as_mut().unwrap(), h, busy).is_err()));
    unsafe {
        UnregisterHotKey(h, 75)?;
    }
    ensure!(
        std::fs::read_to_string(home.join("shortcut.txt"))? == "6 120",
        "Conflict overwrote setting"
    );
    reset(h)?;
    ensure!(ui.get_shortcut() == DEFAULT.label(), "Reset failed");
    close(h);
    std::fs::remove_file(home.join("shortcut.txt"))?;
    std::fs::remove_dir(home)?;
    eprintln!("Binding recorded, reloaded, conflict rejected and default restored.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validation() {
        assert_eq!(Combo::parse("6 32"), Some(DEFAULT));
        assert_eq!(Combo::parse("3 68").unwrap().label(), "Ctrl + Alt + D");
        for bad in ["4 65", "2 123", "0 32", "NaN", "255 66"] {
            assert!(Combo::parse(bad).is_none())
        }
    }
}

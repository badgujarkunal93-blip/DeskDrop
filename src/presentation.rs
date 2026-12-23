use crate::Dock;
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    UI::{Input::*, WindowsAndMessaging::*},
};

thread_local! {
 static UI: RefCell<Option<slint::Weak<Dock>>>=const{RefCell::new(None)};
 static GENERATION:Cell<u64>=const{Cell::new(0)};
 static BUSY:Cell<u32>=const{Cell::new(0)};
}
pub fn guarded<T>(f: impl FnOnce() -> T) -> T {
    BUSY.set(BUSY.get() + 1);
    let r = f();
    BUSY.set(BUSY.get() - 1);
    r
}
pub fn init(h: HWND, ui: &Dock) {
    // Receive mouse button releases even if another app already has focus.
    let mouse = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: h,
    };
    if let Err(e) = unsafe { RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) }
    {
        eprintln!("Outside click fallback unavailable: {e}");
    }

    UI.with(|v| v.replace(Some(ui.as_weak())));
    crate::glass::init(h);
}
fn ui() -> Option<Dock> {
    UI.with(|v| v.borrow().as_ref().and_then(|w| w.upgrade()))
}
pub fn dismiss(h: HWND) {
    if BUSY.get() != 0 {
        return;
    }
    GENERATION.set(GENERATION.get() + 1);
    if let Some(ui) = ui() {
        ui.set_panel(0);
        ui.set_selected(-1);
        ui.set_trash_hover(false);
    }
    unsafe {
        let _ = ShowWindow(h, SW_SHOWMINNOACTIVE);
    }
}
pub fn mouse(h: HWND, l: LPARAM) {
    unsafe {
        if BUSY.get() != 0 || IsIconic(h).as_bool() {
            return;
        }
        let mut data = RAWINPUT::default();
        let mut len = size_of::<RAWINPUT>() as u32;
        if GetRawInputData(
            HRAWINPUT(l.0 as _),
            RID_INPUT,
            Some((&mut data as *mut RAWINPUT).cast()),
            &mut len,
            size_of::<RAWINPUTHEADER>() as u32,
        ) == u32::MAX
            || data.header.dwType != RIM_TYPEMOUSE.0
        {
            return;
        }
        let buttons = u32::from(data.data.mouse.Anonymous.Anonymous.usButtonFlags);
        if buttons
            & (RI_MOUSE_LEFT_BUTTON_UP | RI_MOUSE_RIGHT_BUTTON_UP | RI_MOUSE_MIDDLE_BUTTON_UP)
            == 0
        {
            return;
        }
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            return;
        }
        let hit = WindowFromPoint(pt);
        if hit != h && GetWindow(hit, GW_OWNER).ok() != Some(h) {
            dismiss(h);
        }
    }
}
pub fn lost_focus(h: HWND) {
    if BUSY.get() != 0 {
        return;
    }
    let token = GENERATION.get();
    slint::Timer::single_shot(Duration::from_millis(35), move || unsafe {
        if GENERATION.get() != token || !IsWindow(h).as_bool() || IsIconic(h).as_bool() {
            return;
        }
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
        // Keep the drop target visible while the user drags from another window.
        if GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 {
            lost_focus(h);
            return;
        }
        let front = GetForegroundWindow();
        if front != h && GetWindow(front, GW_OWNER).ok() != Some(h) {
            dismiss(h);
        }
    });
}
pub fn toggle(h: HWND) {
    unsafe {
        if !IsIconic(h).as_bool() && IsWindowVisible(h).as_bool() {
            dismiss(h);
            return;
        }
        GENERATION.set(GENERATION.get() + 1);
        let _ = ShowWindow(h, SW_RESTORE);
        let _ = SetForegroundWindow(h);
        let mut rect = RECT::default();
        if GetWindowRect(h, &mut rect).is_err() {
            return;
        }
        let mut area = RECT::default();
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut area as *mut RECT).cast()),
            Default::default(),
        )
        .is_err()
        {
            return;
        }
        let height = rect.bottom - rect.top;
        let x = (area.right + area.left - (rect.right - rect.left)) / 2;
        animate(
            h,
            GENERATION.get(),
            Instant::now(),
            x,
            area.bottom - height,
            height * 145 / 386,
        );
    }
}
fn animate(h: HWND, token: u64, start: Instant, x: i32, y: i32, distance: i32) {
    if GENERATION.get() != token {
        return;
    }
    let t = (start.elapsed().as_secs_f32() / 0.22).min(1.);
    let offset = (distance as f32 * (1. - t).powi(3)).round() as i32;
    unsafe {
        if !IsWindow(h).as_bool() || IsIconic(h).as_bool() {
            return;
        }
        let _ = SetWindowPos(
            h,
            HWND_TOPMOST,
            x,
            y + offset,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    if t < 1. {
        slint::Timer::single_shot(Duration::from_millis(8), move || {
            animate(h, token, start, x, y, distance)
        });
    }
}

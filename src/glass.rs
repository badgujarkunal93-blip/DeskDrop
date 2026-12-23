//! Clip the *brush*, not just the window. DWM system backdrops ignore
//! the window region and otherwise bleed through the transparent corners.
use std::cell::RefCell;
use windows::{
    Foundation::Numerics::{Vector2, Vector3},
    System::DispatcherQueueController,
    UI::Composition::{
        CompositionRoundedRectangleGeometry, Compositor, Desktop::DesktopWindowTarget, SpriteVisual,
    },
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::WinRT::{Composition::ICompositorDesktopInterop, *},
        UI::WindowsAndMessaging::*,
    },
    core::{Interface, Result, w},
};

struct Pane {
    sprite: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
}
impl Pane {
    fn new(c: &Compositor) -> Result<Self> {
        let sprite = c.CreateSpriteVisual()?;
        let shape = c.CreateRoundedRectangleGeometry()?;
        sprite.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
        sprite.SetBrush(&c.CreateHostBackdropBrush()?)?;
        Ok(Self { sprite, shape })
    }
    fn place(&self, s: f32, x: i32, y: i32, w: i32, h: i32, r: i32) -> Result<()> {
        let size = Vector2 {
            X: w as f32 * s,
            Y: h as f32 * s,
        };
        let radius = r as f32 * s;
        self.shape.SetSize(size)?;
        self.shape.SetCornerRadius(Vector2 {
            X: radius,
            Y: radius,
        })?;
        self.sprite.SetSize(size)?;
        self.sprite.SetOffset(Vector3 {
            X: x as f32 * s,
            Y: y as f32 * s,
            Z: 0.,
        })?;
        self.sprite.SetIsVisible(true)
    }
}
struct Surface {
    hwnd: HWND,
    dock: Pane,
    popup: Pane,
    _target: DesktopWindowTarget,
    _compositor: Compositor,
    _controller: Option<DispatcherQueueController>,
}
impl Surface {
    fn create(hwnd: HWND) -> Result<Self> {
        let queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })
        }
        .ok();
        let c = Compositor::new()?;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let enabled = 1i32;
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                (&enabled as *const i32).cast(),
                4,
            )?;
        }
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, true)? };
        let root = c.CreateContainerVisual()?;
        let dock = Pane::new(&c)?;
        let popup = Pane::new(&c)?;
        root.Children()?.InsertAtTop(&dock.sprite)?;
        root.Children()?.InsertAtTop(&popup.sprite)?;
        target.SetRoot(&root)?;
        Ok(Self {
            hwnd,
            dock,
            popup,
            _target: target,
            _compositor: c,
            _controller: queue,
        })
    }
    fn layout(&self, s: f32, i: i32, p: i32) -> Result<()> {
        self.dock.place(s, 11, 253, 726, 120, 29)?;
        if p > 0 {
            self.popup.place(s, 387, 13, 348, 231, 23)
        } else if i >= 0 {
            self.popup
                .place(s, (i * 92 - 84).clamp(12, 414) + 1, 11, 320, 233, 17)
        } else {
            self.popup.sprite.SetIsVisible(false)
        }
    }
}
thread_local! {static GLASS:RefCell<Option<Surface>>=const{RefCell::new(None)};}
pub fn init(_: HWND) {
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT,
            w!("Static"),
            None,
            WS_POPUP | WS_DISABLED,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
    }) else {
        return;
    };
    match Surface::create(hwnd) {
        Ok(surface) => GLASS.with(|g| *g.borrow_mut() = Some(surface)),
        Err(e) => {
            eprintln!("Using tint without blur: {e}");
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}
pub fn close() {
    if let Some(surface) = GLASS.with(|g| g.take()) {
        let hwnd = surface.hwnd;
        drop(surface);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}
pub fn layout(h: HWND, s: f32, i: i32, p: i32) {
    GLASS.with(|g| {
        if let Some(surface) = g.borrow().as_ref() {
            crate::shell::clip(surface.hwnd, s, i, p);
            let _ = surface.layout(s, i, p);
        }
    });
    sync(h)
}
pub fn sync(h: HWND) {
    let Some(pane) = GLASS.with(|g| g.borrow().as_ref().map(|s| s.hwnd)) else {
        return;
    };
    unsafe {
        let mut r = RECT::default();
        if IsIconic(h).as_bool()
            || !IsWindowVisible(h).as_bool()
            || GetWindowRect(h, &mut r).is_err()
        {
            let _ = ShowWindow(pane, SW_HIDE);
        } else {
            let _ = SetWindowPos(
                pane,
                h,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

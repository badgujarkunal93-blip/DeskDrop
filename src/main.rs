#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod drop_target;
mod duplicates;
mod glass;
mod library;
mod native;
mod presentation;
mod shell;
mod shortcut;
mod watch;
use anyhow::{Result, ensure};
use library::Entry;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, Image, Model, SharedPixelBuffer, VecModel};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{self, Sender},
    time::{Duration, UNIX_EPOCH},
};
use watch::Event;
use windows::{
    Win32::{
        Foundation::*,
        System::Ole::*,
        UI::{Shell::FOLDERID_LocalAppData, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};
slint::slint! { #[edition = "1.19"] export {Dock,Card} from "ui/dock.slint"; }

fn size(bytes: u64) -> String {
    let mut v = bytes as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if v < 1024. || unit == "TB" {
            return if unit == "B" {
                format!("{bytes} B")
            } else {
                format!("{v:.1} {unit}")
            };
        }
        v /= 1024.
    }
    unreachable!()
}
fn age(stamp: i64) -> String {
    let seconds = (UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64 - stamp) / 1000;
    match seconds {
        ..60 => "Just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        86400..2592000 => format!("{} d ago", seconds / 86400),
        2592000..31536000 => format!("{} mo ago", seconds / 2592000),
        _ => format!("{} yr ago", seconds / 31536000),
    }
}
const PAGE_SIZE: usize = 6;
fn visible(rows: &[Entry], page: usize) -> Vec<Entry> {
    rows.iter()
        .filter(|e| e.pinned)
        .chain(rows.iter().filter(|e| !e.pinned))
        .skip(page * PAGE_SIZE)
        .take(PAGE_SIZE)
        .cloned()
        .collect()
}
type Request = (u64, Vec<Entry>);
#[derive(Default)]
struct View {
    all: Vec<Entry>,
    shown: Vec<Entry>,
    generation: u64,
}
fn refresh(ui: &Dock, state: &RefCell<View>, tx: &Sender<Request>) {
    let mut view = state.borrow_mut();
    let page = ui
        .get_page()
        .clamp(0, (view.all.len().saturating_sub(1) / PAGE_SIZE) as i32);
    ui.set_page(page);
    ui.set_more(view.all.len() > (page as usize + 1) * PAGE_SIZE);
    let rows = visible(&view.all, page as usize);
    if rows == view.shown {
        return;
    }
    ui.set_selected(-1);
    ui.set_trash_hover(false);
    view.shown = rows;
    view.generation += 1;
    ui.set_generation(view.generation as i32);
    let _ = tx.send((view.generation, view.shown.clone()));
    ui.set_cards(
        Rc::new(VecModel::from(
            view.shown
                .iter()
                .map(|e| {
                    let name = e.path.file_name().unwrap_or_default().to_string_lossy();
                    let ext = e
                        .path
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    Card {
                        suffix: ext
                            .chars()
                            .take(5)
                            .collect::<String>()
                            .to_uppercase()
                            .into(),
                        name: name.as_ref().into(),
                        pinned: e.pinned,
                        age: age(e.stamp).into(),
                        detail: format!("{}   ·   {}", size(e.bytes), age(e.stamp)).into(),
                        photo: matches!(
                            ext.as_str(),
                            "png"
                                | "bmp"
                                | "jpg"
                                | "jpeg"
                                | "webp"
                                | "heic"
                                | "heif"
                                | "avif"
                                | "tif"
                                | "tiff"
                                | "gif"
                        ),
                        ..Default::default()
                    }
                })
                .collect::<Vec<_>>(),
        ))
        .into(),
    );
}
fn storage(
    ui: &Dock,
    view: Rc<RefCell<View>>,
    home: PathBuf,
    tx: Sender<Event>,
    rx: mpsc::Receiver<Event>,
) -> Sender<Request> {
    let (images, queue) = mpsc::channel::<Request>();
    let weak = ui.as_weak();
    let send = images.clone();

    let image_ui = weak.clone();
    std::thread::spawn(move || {
        if unsafe { OleInitialize(None) }.is_err() {
            return;
        }
        while let Ok(req) = queue.recv() {
            let (revision, rows) = queue.try_iter().last().unwrap_or(req);
            for (i, row) in rows.iter().enumerate() {
                if let Ok(shell::Pixels(w, h, data)) = shell::thumbnail(&row.path) {
                    let _ = image_ui.upgrade_in_event_loop(move |ui| {
                        if ui.get_generation() != revision as i32 {
                            return;
                        }
                        let model = ui.get_cards();
                        if let Some(mut card) = model.row_data(i) {
                            card.thumb = Image::from_rgba8_premultiplied(
                                SharedPixelBuffer::clone_from_slice(&data, w, h),
                            );
                            model.set_row_data(i, card)
                        }
                    });
                }
            }
            if let Ok(n) = native::trash_size() {
                let _ = image_ui.upgrade_in_event_loop(move |ui| ui.set_total(size(n).into()));
            }
        }
        unsafe { OleUninitialize() }
    });
    let _ = images.send((0, vec![]));
    let on_update = ui.as_weak();
    ui.on_reload(move || refresh(&on_update.upgrade().unwrap(), &view, &send));
    std::thread::spawn(move || {
        let result = watch::worker(home, tx, rx, |rows, enabled, error| {
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_capture(enabled);
                if !error.is_empty() {
                    ui.set_status(error.into())
                }
                STORE.with(|s| s.borrow_mut().all = rows);
                ui.invoke_reload();
            });
        });
        if let Err(e) = result {
            let _ = weak.upgrade_in_event_loop(move |ui| ui.set_status(e.to_string().into()));
        }
    });
    images
}
thread_local! {static STORE:Rc<RefCell<View>>=Default::default();}
fn handle(ui: &Dock) -> Result<HWND> {
    let RawWindowHandle::Win32(raw) = ui.window().window_handle().window_handle()?.as_raw() else {
        anyhow::bail!("Expected Win32")
    };
    Ok(HWND(raw.hwnd.get() as _))
}
// Keep a copy of the departing card, since a file notification can replace
// the model before the animation finishes.
fn recycled(ui: &Dock, card: Card, origin: f32) {
    ui.set_departing(card);
    ui.set_origin(origin);
    ui.set_transit(0.);
    ui.set_trash_hover(false);
    ui.set_selected(-1);
    thread_local! {static MOTION:slint::Timer=Default::default();}
    let weak = ui.as_weak();
    let start = std::time::Instant::now();
    MOTION.with(|timer| {
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(16),
            move || {
                let t = (start.elapsed().as_secs_f32() / 0.46).min(1.);
                if let Some(ui) = weak.upgrade() {
                    ui.set_transit(t);
                    if t >= 1. {
                        ui.set_departing(Card::default());
                    }
                }
                if t >= 1. {
                    MOTION.with(|timer| timer.stop());
                }
            },
        )
    });
}
fn recycle_row(ui: &Dock, h: HWND, row: &Entry, origin: f32, tx: &Sender<Event>) -> Result<()> {
    let p = &row.path;
    let card = STORE
        .with(|s| s.borrow().shown.iter().position(|r| r.path == *p))
        .and_then(|i| ui.get_cards().row_data(i))
        .unwrap_or_default();
    let m = p.symlink_metadata()?;
    ensure!(
        m.len() == row.bytes
            && m.modified()?.duration_since(UNIX_EPOCH)?.as_millis() as i64 == row.stamp,
        "File changed. Refresh before recycling."
    );
    native::recycle(h, p)?;
    recycled(ui, card, origin);
    tx.send(Event::Remove(p.clone()))?;
    Ok(())
}
thread_local! {
    static PENDING_DRAG: RefCell<Option<(HWND, Entry)>> = const { RefCell::new(None) };
}

fn install_drag_handoff(ui: &Dock) -> Result<()> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetCapture, ReleaseCapture, VK_LBUTTON,
    };
    let weak = ui.as_weak();
    ui.window()
        .set_rendering_notifier(move |state, _| {
            // Shell drag blocks Slint. Let the frame without the floating card
            // reach the screen before handing control to the Windows event loop.
            if let slint::RenderingState::AfterRendering = state
                && let Some((h, row)) = PENDING_DRAG.with(|p| p.take())
            {
                let weak = weak.clone();
                slint::Timer::single_shot(Duration::ZERO, move || {
                    let Some(ui) = weak.upgrade() else { return };
                    // OLE consumes the real button-up. End Slint's pointer grab
                    // outside the cards so the next press targets a fresh card.
                    ui.window()
                        .dispatch_event(slint::platform::WindowEvent::PointerReleased {
                            position: slint::LogicalPosition::new(-1., -1.),
                            button: slint::platform::PointerEventButton::Left,
                        });
                    unsafe {
                        if GetCapture() == h {
                            let _ = ReleaseCapture();
                        }
                    }
                    if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0
                        && let Err(e) = drop_target::start(h, row)
                    {
                        ui.set_status(e.to_string().into());
                    }
                    ui.set_trash_hover(false);
                    ui.window().request_redraw();
                });
            }
        })
        .map_err(|e| anyhow::anyhow!("Drag handoff unavailable: {e:?}"))
}

fn action(ui: &Dock, tx: &Sender<Event>, home: &Path, op: i32, i: i32) -> Result<()> {
    let h = handle(ui)?;
    match op {
        7 => {
            ui.set_page(ui.get_page() + i);
            ui.invoke_reload()
        }
        8 => {
            std::process::Command::new("explorer.exe")
                .arg("shell:RecycleBinFolder")
                .spawn()?;
        }
        9 => presentation::dismiss(h),
        10 => tx.send(Event::Toggle)?,
        11 => {
            std::process::Command::new("explorer.exe")
                .arg(home)
                .spawn()?;
        }
        12 => slint::quit_event_loop()?,
        14 => shortcut::reset(h)?,
        _ => {
            let row = STORE
                .with(|s| s.borrow().shown.get(i as usize).cloned())
                .ok_or(anyhow::anyhow!("Selection changed"))?;
            let p = &row.path;
            match op {
                1 => {
                    PENDING_DRAG.with(|p| p.replace(Some((h, row))));
                    ui.window().request_redraw();
                }
                3 => native::drag(h, p, true)?,
                2 => {
                    std::process::Command::new("explorer.exe").arg(p).spawn()?;
                }
                4 => {
                    std::process::Command::new("explorer.exe")
                        .arg(p.parent().unwrap_or(p))
                        .spawn()?;
                }
                5 => tx.send(Event::Pin(p.clone()))?,
                6 | 13 => presentation::guarded(|| {
                    recycle_row(
                        ui,
                        h,
                        &row,
                        if op == 13 { 634. } else { 66. + 92. * i as f32 },
                        tx,
                    )
                })?,
                _ => (),
            }
        }
    }
    Ok(())
}
fn setup(ui: Dock, tx: Sender<Event>, rx: mpsc::Receiver<Event>) -> Result<()> {
    let hwnd = handle(&ui)?;
    unsafe {
        ensure!(IsWindow(hwnd).as_bool(), "Invalid dock window");
        let mut area = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut area as *mut RECT).cast()),
            Default::default(),
        )?;
        let sz = ui.window().size();
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            (area.right + area.left - sz.width as i32) / 2,
            area.bottom - sz.height as i32,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        )?;
    }
    native::install(hwnd, tx.clone())?;
    presentation::init(hwnd, &ui);
    ui.on_region({
        let weak = ui.as_weak();
        move || {
            if let Some(ui) = weak.upgrade() {
                shell::region(
                    hwnd,
                    ui.window().scale_factor(),
                    ui.get_selected(),
                    ui.get_panel(),
                );
            }
        }
    });
    ui.invoke_region();
    let _target = drop_target::install(hwnd, &ui, tx.clone())?;
    let smoke = std::env::args().any(|a| a == "--smoke");
    let home = native::known(&FOLDERID_LocalAppData)?.join("DropDock");
    if !smoke {
        shortcut::init(hwnd, &ui, home.clone());
        storage(&ui, STORE.with(Clone::clone), home.clone(), tx.clone(), rx);
        let weak = ui.as_weak();
        ui.on_action(move |op, i| {
            if let Some(ui) = weak.upgrade() {
                ui.set_status("".into());
                if let Err(e) = action(&ui, &tx, &home, op, i) {
                    ui.set_status(e.to_string().into())
                }
            }
        });
        ui.invoke_region();
    } else {
        if cfg!(debug_assertions) && Path::new("src/main.rs").exists() {
            let db = library::Library::open(Path::new(":memory:"))?;
            let sample = std::env::current_dir()?.join("ui").join("icon.png");
            if std::env::args().any(|a| a == "--test-trash") {
                native::shortcut(hwnd)?;
                let file = std::env::current_dir()?
                    .join("target")
                    .join(format!("DockTest-{}.png", UNIX_EPOCH.elapsed()?.as_nanos()));
                let mut out = std::fs::File::create_new(&file)?;
                std::io::copy(&mut std::fs::File::open(&sample)?, &mut out)?;
                drop(out);
                db.add(&file, 1)?;
                let weak = ui.as_weak();
                let expected = file.clone();
                let gesture = std::env::args().any(|a| a == "--gesture");
                ui.on_action(move |op, i| {
                    if gesture && op == 1 {
                        action(&weak.upgrade().unwrap(), &tx, &home, op, i).unwrap();
                        return;
                    }
                    assert_eq!((op, i), (13, 0));
                    assert_eq!(STORE.with(|s| s.borrow().shown[0].path.clone()), expected);
                    action(&weak.upgrade().unwrap(), &tx, &home, op, i).unwrap();
                    assert!(matches!(rx.try_recv(),Ok(Event::Remove(path)) if path==expected));
                });
                let weak = ui.as_weak();
                slint::Timer::single_shot(
                    Duration::from_millis(if gesture { 6000 } else { 450 }),
                    move || {
                        if gesture {
                            assert!(!file.exists(), "Native gesture did not recycle file");
                            eprintln!("Recycled {}", file.display());
                            return;
                        }
                        use slint::{
                            LogicalPosition as Pos,
                            platform::{PointerEventButton, WindowEvent::*},
                        };
                        let ui = weak.upgrade().unwrap();
                        let h = handle(&ui).unwrap();
                        unsafe {
                            for minimized in [true, false] {
                                SendMessageW(h, WM_HOTKEY, WPARAM(73), LPARAM(0));
                                assert_eq!(IsIconic(h).as_bool(), minimized);
                            }
                        }
                        #[cfg(debug_assertions)]
                        if std::env::args().any(|a| a == "--return") {
                            let row = STORE.with(|s| s.borrow().shown[0].clone());
                            drop_target::check_return(&ui, &_target, row).unwrap();
                            slint::Timer::single_shot(Duration::from_millis(200), move || {
                                assert!(!file.exists(), "Returned drag failed");
                                eprintln!("Recycled {}", file.display());
                            });
                            return;
                        }
                        let button = PointerEventButton::Left;
                        for event in [
                            PointerPressed {
                                position: Pos::new(68., 306.),
                                button,
                            },
                            PointerMoved {
                                position: Pos::new(185., 307.),
                            },
                            PointerMoved {
                                position: Pos::new(642., 309.),
                            },
                            PointerReleased {
                                position: Pos::new(642., 309.),
                                button,
                            },
                        ] {
                            ui.window().dispatch_event(event);
                        }
                        assert!(!file.exists(), "Drag did not recycle test file");
                        assert!(ui.get_transit() < 1.0);
                        let weak = ui.as_weak();
                        slint::Timer::single_shot(Duration::from_millis(120), move || {
                            let t = weak.upgrade().unwrap().get_transit();
                            assert!(t > 0. && t < 1., "Animation progress {t}");
                            eprintln!("Recycle progress {t}");
                        });
                        eprintln!("Recycled {}", file.display());
                    },
                );
            } else {
                db.add(&sample, 3)?;
                if std::env::args().any(|a| a == "--drag-out") {
                    db.add(&std::env::current_dir()?.join("README.md"), 3)?;
                    let weak = ui.as_weak();
                    ui.on_action(move |op, i| {
                        assert_eq!(op, 1);
                        action(&weak.upgrade().unwrap(), &tx, &home, op, i).unwrap();
                    });
                }
                if std::env::args().any(|a| a == "--hover") {
                    let weak = ui.as_weak();
                    slint::Timer::single_shot(Duration::from_millis(400), move || {
                        use slint::{
                            LogicalPosition as Pos,
                            platform::{PointerEventButton, WindowEvent::*},
                        };
                        let ui = weak.upgrade().unwrap();
                        let button = PointerEventButton::Left;
                        for event in [
                            PointerPressed {
                                position: Pos::new(68., 306.),
                                button,
                            },
                            PointerMoved {
                                position: Pos::new(210., 307.),
                            },
                            PointerMoved {
                                position: Pos::new(619., 300.),
                            },
                        ] {
                            ui.window().dispatch_event(event);
                        }
                        assert_eq!(ui.get_dragging(), 0);
                        assert!(ui.get_trash_hover());
                        if std::env::args().any(|a| a == "--drag-out") {
                            ui.window().dispatch_event(PointerMoved {
                                position: Pos::new(210., 220.),
                            });
                            assert_eq!(ui.get_dragging(), -1);
                            assert!(!ui.get_trash_hover());
                            let pending_path = || {
                                PENDING_DRAG.with(|p| p.borrow().as_ref().unwrap().1.path.clone())
                            };
                            let first = pending_path();
                            slint::Timer::single_shot(Duration::from_millis(200), move || {
                                assert!(PENDING_DRAG.with(|p| p.borrow().is_none()));
                                // No real pointer-up reaches the dock during a shell drag.
                                ui.window().dispatch_event(PointerPressed {
                                    position: Pos::new(160., 306.),
                                    button,
                                });
                                ui.window().dispatch_event(PointerMoved {
                                    position: Pos::new(160., 220.),
                                });
                                assert_eq!(ui.get_dragging(), -1);
                                assert_ne!(pending_path(), first);
                                assert_eq!(
                                    pending_path(),
                                    STORE.with(|s| s.borrow().shown[1].path.clone())
                                );
                                eprintln!("Consecutive drag handoff passed");
                            });
                        }
                    });
                }
                if std::env::args().any(|a| a == "--controls") {
                    let weak = ui.as_weak();
                    let actions = Rc::new(RefCell::new(Vec::new()));
                    let log = actions.clone();
                    ui.on_action(move |op, i| log.borrow_mut().push((op, i)));
                    slint::Timer::single_shot(Duration::from_millis(350), move || {
                        use slint::{
                            LogicalPosition as Pos,
                            platform::{PointerEventButton, WindowEvent::*},
                        };
                        let ui = weak.upgrade().unwrap();
                        let click = |x, y, button| {
                            let position = Pos::new(x, y);
                            for e in [
                                PointerMoved { position },
                                PointerPressed { position, button },
                                PointerReleased { position, button },
                            ] {
                                ui.window().dispatch_event(e)
                            }
                        };
                        let left = PointerEventButton::Left;
                        click(708., 292., left);
                        assert_eq!(ui.get_panel(), 2, "Settings failed");
                        let mut r = RECT::default();
                        unsafe {
                            GetWindowRect(hwnd, &mut r).unwrap();
                            let scale = ui.window().scale_factor();
                            assert_eq!(
                                WindowFromPoint(POINT {
                                    x: r.left + (540. * scale) as i32,
                                    y: r.top + (145. * scale) as i32
                                }),
                                hwnd,
                                "Settings cropped"
                            );
                        }
                        #[cfg(debug_assertions)]
                        if std::env::args().any(|a| a == "--check-binding") {
                            let home = std::env::temp_dir().join(format!(
                                "dock-key-{}",
                                UNIX_EPOCH.elapsed().unwrap().as_nanos()
                            ));
                            shortcut::init(hwnd, &ui, home.clone());
                            click(571., 138., left);
                            assert!(ui.get_recording());
                            shortcut::test_binding(hwnd, &ui, home).unwrap();
                        }
                        click(541., 94., left);
                        click(541., 170., left);
                        click(465., 218., left);
                        assert_eq!(ui.get_panel(), 3);
                        click(550., 216., left);
                        assert_eq!(ui.get_panel(), 2);
                        click(633., 218., left);
                        click(708., 292., left);
                        click(641., 305., left);
                        click(591., 313., left);
                        click(68., 306., PointerEventButton::Right);
                        assert_eq!(ui.get_selected(), 0);
                        click(289., 214., left);
                        eprintln!("Actions {:?}", actions.borrow());
                        assert_eq!(
                            &*actions.borrow(),
                            &[(10, 0), (11, 0), (12, 0), (8, 0), (7, 1), (6, 0)]
                        );
                        click(708., 292., left);
                    });
                }
                if let Some(win) = std::env::var_os("WINDIR") {
                    let dir = PathBuf::from(win).join("Web").join("Wallpaper");
                    for folder in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                        for photo in std::fs::read_dir(folder.path())
                            .into_iter()
                            .flatten()
                            .flatten()
                            .take(2)
                        {
                            let _ = db.add(&photo.path(), 3);
                        }
                    }
                }
            }
            let (view_tx, view_rx) = mpsc::channel();
            STORE.with(|s| {
                s.borrow_mut().all = db.list().unwrap();
                refresh(&ui, s, &view_tx);
            });
            let model = ui.get_cards();
            for (i, e) in view_rx.recv()?.1.iter().enumerate() {
                if let Ok(shell::Pixels(w, h, data)) =
                    shell::thumbnail(&e.path).inspect_err(|e| eprintln!("{e:#}"))
                {
                    let mut card = model.row_data(i).unwrap();
                    card.thumb = Image::from_rgba8_premultiplied(
                        SharedPixelBuffer::clone_from_slice(&data, w, h),
                    );
                    model.set_row_data(i, card)
                }
            }
            ui.set_selected(-1);
            if let Ok(bytes) = native::trash_size() {
                ui.set_total(size(bytes).into());
            }
        }
        let weak = ui.as_weak();
        let delay = if std::env::args().any(|a| a == "--gesture") {
            6600
        } else {
            900
        };
        slint::Timer::single_shot(Duration::from_millis(delay), move || {
            if let Some(ui) = weak.upgrade() {
                let b = ui.window().take_snapshot().unwrap();
                if cfg!(debug_assertions) && Path::new("target").is_dir() {
                    image::save_buffer(
                        "target/dock.png",
                        if ui.get_panel() > 0 {
                            b.as_bytes()
                        } else {
                            &b.as_bytes()
                                [4 * b.width() as usize * (b.height() * 245 / 386) as usize..]
                        },
                        b.width(),
                        if ui.get_panel() > 0 {
                            b.height()
                        } else {
                            b.height() - b.height() * 245 / 386
                        },
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
                let at = |x: usize, y: usize| {
                    b.as_bytes()[4
                        * ((y * b.height() as usize / 386) * b.width() as usize
                            + x * b.width() as usize / 748)
                        + 3]
                };
                assert_eq!(at(0, 0), 0);
                assert!(at(500, 350) > 0);
                eprintln!(
                    "Rendered {}x{} alpha {} {}",
                    b.width(),
                    b.height(),
                    at(0, 0),
                    at(500, 350)
                );
            }
            let _ = slint::quit_event_loop();
        });
    }
    Ok(())
}
fn report(e: anyhow::Error) {
    eprintln!("{e:#}");
    if !std::env::args().any(|a| a == "--smoke") {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(format!("{e:#}")),
                w!("DropDock"),
                MB_ICONERROR,
            );
        }
    }
}
fn run() -> Result<()> {
    let ui = Dock::new()?;
    install_drag_handoff(&ui)?;
    let (tx, rx) = mpsc::channel();
    ui.show()?;
    let weak = ui.as_weak();
    let stop = tx.clone();
    let clock = slint::Timer::default();
    let tick = ui.as_weak();
    clock.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(60),
        move || {
            if let Some(ui) = tick.upgrade() {
                let model = ui.get_cards();
                STORE.with(|s| {
                    for (i, e) in s.borrow().shown.iter().enumerate() {
                        if let Some(mut card) = model.row_data(i) {
                            card.age = age(e.stamp).into();
                            card.detail = format!("{}   ·   {}", size(e.bytes), card.age).into();
                            model.set_row_data(i, card)
                        }
                    }
                });
            }
        },
    );
    let failed = Rc::new(std::cell::Cell::new(false));
    let startup = failed.clone();
    slint::Timer::single_shot(Duration::from_millis(100), move || {
        if let Some(ui) = weak.upgrade()
            && let Err(e) = setup(ui, tx, rx)
        {
            startup.set(true);
            report(e);
            let _ = slint::quit_event_loop();
        }
    });
    slint::run_event_loop()?;
    let _ = stop.send(Event::Stop);
    ensure!(!failed.get(), "Dock initialization failed");
    Ok(())
}
fn main() {
    let result = unsafe { OleInitialize(None) }
        .map_err(Into::into)
        .and_then(|_| {
            let r = run();
            unsafe { OleUninitialize() }
            r
        });
    if let Err(e) = result {
        report(e);
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<Entry> {
        (0..250)
            .map(|n| Entry {
                path: format!("Capture-{n}.png").into(),
                stamp: n,
                bytes: 1234,
                pinned: n == 4,
                kind: 1,
            })
            .collect()
    }
    #[test]
    fn page_keeps_pins_first() {
        let rows = sample();
        let first = visible(&rows, 0);
        assert_eq!(first.len(), PAGE_SIZE);
        assert!(first[0].pinned);
        assert_eq!(visible(&rows, 1)[0].stamp, 6);
        assert!(visible(&rows, 42).is_empty());
    }
    #[test]
    fn sizes() {
        assert_eq!(size(1024), "1.0 KB");
        assert_eq!(size(12), "12 B")
    }
    #[test]
    #[ignore = "release benchmark"]
    fn bench_page() {
        let rows = sample();
        let start = std::time::Instant::now();
        for _ in 0..10000 {
            std::hint::black_box(visible(&rows, std::hint::black_box(2)));
        }
        println!("10000 page selections over 250 rows: {:?}", start.elapsed());
    }
    #[test]
    #[ignore = "release benchmark"]
    fn bench_db() {
        let db = library::Library::open(Path::new(":memory:")).unwrap();
        let start = std::time::Instant::now();
        for _ in 0..1000 {
            db.add(Path::new("ui/icon.png"), 3).unwrap();
            std::hint::black_box(db.list().unwrap());
        }
        println!(
            "1000 in-memory upsert + list iterations (one file): {:?}",
            start.elapsed()
        );
    }
}

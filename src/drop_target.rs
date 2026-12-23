use crate::{Dock, Entry, Event, library, native, presentation};
use slint::ComponentHandle;
use std::{
    cell::RefCell, ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, sync::mpsc::Sender,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::ScreenToClient,
        System::{Com::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::Shell::*,
    },
    core::{Result, implement},
};

thread_local! {static SOURCE: RefCell<Option<Entry>>=const{RefCell::new(None)};}
pub fn start(h: HWND, row: Entry) -> anyhow::Result<()> {
    SOURCE.with(|s| s.replace(Some(row.clone())));
    let result = presentation::guarded(|| native::drag(h, &row.path, false));
    SOURCE.with(|s| s.take());
    result
}
#[implement(IDropTarget)]
struct Target {
    helper: Option<IDropTargetHelper>,
    h: HWND,
    ui: slint::Weak<Dock>,
    tx: Sender<Event>,
    files: RefCell<Vec<PathBuf>>,
}
fn files(data: &IDataObject) -> Result<Vec<PathBuf>> {
    unsafe {
        let items: IShellItemArray = SHCreateShellItemArrayFromDataObject(data)?;
        let mut result = Vec::new();
        let count = items.GetCount()?;
        if count > 250 {
            return Ok(result);
        }
        for i in 0..count {
            let name = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(OsString::from_wide(name.as_wide()));
            CoTaskMemFree(Some(name.0.cast()));
            result.push(path);
        }
        Ok(result)
    }
}
fn over_bin(h: HWND, pt: &POINTL, scale: f32) -> bool {
    let mut p = POINT { x: pt.x, y: pt.y };
    if !unsafe { ScreenToClient(h, &mut p) }.as_bool() {
        return false;
    }
    (604.0..=683.0).contains(&(p.x as f32 / scale))
        && (264.0..=362.0).contains(&(p.y as f32 / scale))
}
impl Target_Impl {
    fn update(&self, pt: &POINTL, effect: *mut DROPEFFECT) -> bool {
        let Some(ui) = self.ui.upgrade() else {
            return false;
        };
        let trash = over_bin(self.h, pt, ui.window().scale_factor());
        let paths = self.files.borrow();
        let valid = if trash {
            paths.len() == 1 && library::candidate(&paths[0])
        } else {
            paths.iter().any(|p| library::candidate(p))
        };
        ui.set_trash_hover(trash && valid);
        if !effect.is_null() {
            unsafe {
                *effect = if valid && ((*effect).0 & DROPEFFECT_COPY.0) != 0 {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                }
            }
        }
        trash
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.files
            .replace(data.and_then(|o| files(o).ok()).unwrap_or_default());
        self.update(pt, effect);
        if let (Some(helper), Some(data)) = (&self.helper, data)
            && !effect.is_null()
        {
            unsafe {
                let _ = helper.DragEnter(self.h, data, &POINT { x: pt.x, y: pt.y }, *effect);
            }
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.update(pt, effect);
        if let Some(helper) = &self.helper
            && !effect.is_null()
        {
            unsafe {
                let _ = helper.DragOver(&POINT { x: pt.x, y: pt.y }, *effect);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if let Some(helper) = &self.helper {
            unsafe {
                let _ = helper.DragLeave();
            }
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.set_trash_hover(false);
        }
        self.files.take();
        Ok(())
    }
    fn Drop(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let trash = self.update(pt, effect);
        let paths = self.files.take();
        if let Some(ui) = self.ui.upgrade() {
            ui.set_trash_hover(false);
        }
        if let (Some(helper), Some(data)) = (&self.helper, data)
            && !effect.is_null()
        {
            unsafe {
                let _ = helper.Drop(data, &POINT { x: pt.x, y: pt.y }, *effect);
            }
        }
        if effect.is_null() || unsafe { *effect } == DROPEFFECT_NONE {
            if trash && let Some(ui) = self.ui.upgrade() {
                ui.set_status("Drop one supported file onto Trash".into())
            }
            return Ok(());
        }
        if data.and_then(|d| files(d).ok()).as_ref() != Some(&paths) {
            unsafe { *effect = DROPEFFECT_NONE };
            return Ok(());
        }
        if !trash {
            let _ = self.tx.send(Event::Files(paths, 3));
            return Ok(());
        }
        let path = paths[0].clone();
        let row = SOURCE
            .with(|s| s.borrow().clone())
            .filter(|r| r.path == path);
        let weak = self.ui.clone();
        let tx = self.tx.clone();
        // Let OLE finish the drag before entering a Shell dialog or changing the model.
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(ui) = weak.upgrade() {
                let result = presentation::guarded(|| -> anyhow::Result<()> {
                    let h = crate::handle(&ui)?;
                    if let Some(row) = row {
                        crate::recycle_row(&ui, h, &row, 634., &tx)?;
                    } else {
                        anyhow::ensure!(
                            path.is_file() && !path.is_symlink(),
                            "Only regular files can be recycled"
                        );
                        let suffix = path
                            .extension()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_uppercase();
                        native::recycle(h, &path)?;
                        crate::recycled(
                            &ui,
                            crate::Card {
                                suffix: suffix.into(),
                                ..Default::default()
                            },
                            634.,
                        );
                        tx.send(Event::Remove(path))?;
                    }
                    Ok(())
                });
                if let Err(e) = result {
                    ui.set_status(e.to_string().into());
                }
            }
        });
        Ok(())
    }
}
pub fn install(h: HWND, ui: &Dock, tx: Sender<Event>) -> Result<IDropTarget> {
    let target: IDropTarget = Target {
        helper: unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok(),
        h,
        ui: ui.as_weak(),
        tx,
        files: Default::default(),
    }
    .into();
    unsafe {
        let _ = RevokeDragDrop(h);
        RegisterDragDrop(h, &target)?;
    }
    Ok(target)
}
#[cfg(debug_assertions)]
pub fn check_return(ui: &Dock, target: &IDropTarget, row: Entry) -> anyhow::Result<()> {
    use windows::{Win32::Graphics::Gdi::ClientToScreen, core::HSTRING};
    unsafe {
        let h = crate::handle(ui)?;
        let item: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(row.path.as_os_str()), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        let screen = |x: f32| {
            let scale = ui.window().scale_factor();
            let mut p = POINT {
                x: (x * scale) as i32,
                y: (310. * scale) as i32,
            };
            assert!(ClientToScreen(h, &mut p).as_bool());
            POINTL { x: p.x, y: p.y }
        };
        let mut effect = DROPEFFECT_COPY;
        if !std::env::args().any(|a| a == "--external") {
            SOURCE.with(|s| s.replace(Some(row)));
        } else {
            eprintln!("External test {}", row.path.display());
        }
        target.DragEnter(&data, Default::default(), screen(125.), &mut effect)?;
        assert!(!ui.get_trash_hover());
        target.DragOver(Default::default(), screen(645.), &mut effect)?;
        assert!(ui.get_trash_hover());
        target.Drop(&data, Default::default(), screen(645.), &mut effect)?;
        SOURCE.with(|s| s.take());
        assert_eq!(effect, DROPEFFECT_COPY);
        assert!(!ui.get_trash_hover());
    }
    Ok(())
}

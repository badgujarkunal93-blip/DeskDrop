use crate::Event;
use anyhow::{Result, ensure};
use std::{
    cell::RefCell,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, DataExchange::*, Memory::*, Ole::*},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{GUID, HSTRING, Interface, PCWSTR},
};

pub fn known(id: &GUID) -> Result<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None)?;
        let path = PathBuf::from(OsString::from_wide(p.as_wide()));
        CoTaskMemFree(Some(p.0.cast()));
        Ok(path)
    }
}

thread_local! {static EVENTS:RefCell<Option<Sender<Event>>>=const{RefCell::new(None)};}
pub fn recent_target(link: &Path) -> Result<PathBuf> {
    unsafe {
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let persist: IPersistFile = shortcut.cast()?;
        persist.Load(&HSTRING::from(link.as_os_str()), STGM_READ)?;
        let mut buf = vec![0; 32768];
        shortcut.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        let p = PathBuf::from(OsString::from_wide(&buf[..len]));
        ensure!(
            matches!(p.components().next(),Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::Disk(_))),
            "Not a local document"
        );
        Ok(p)
    }
}
pub fn shortcut(h: HWND) -> Result<()> {
    unsafe {
        RegisterHotKey(
            h,
            73,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            VK_SPACE.0.into(),
        )?;
    }
    Ok(())
}
fn send(e: Event) {
    EVENTS.with(|s| {
        if let Some(tx) = s.borrow().as_ref() {
            let _ = tx.send(e);
        }
    })
}
fn paths(h: HDROP) -> Vec<PathBuf> {
    unsafe {
        (0..DragQueryFileW(h, u32::MAX, None).min(250))
            .filter_map(|i| {
                let mut v = vec![0; 1 + DragQueryFileW(h, i, None) as usize];
                let n = DragQueryFileW(h, i, Some(&mut v)) as usize;
                (n > 0).then(|| PathBuf::from(OsString::from_wide(&v[..n])))
            })
            .collect()
    }
}
unsafe extern "system" fn handler(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        match msg {
            WM_KEYDOWN | WM_SYSKEYDOWN
                if l.0 & (1 << 30) == 0 && crate::shortcut::handle(h, msg, w.0 as u32) =>
            {
                return LRESULT(0);
            }
            WM_HOTKEY if matches!(w.0, 73 | 74) => {
                if crate::shortcut::handle(h, msg, w.0 as u32) {
                    return LRESULT(0);
                }
                crate::presentation::toggle(h);
                return LRESULT(0);
            }
            WM_INPUT => crate::presentation::mouse(h, l),
            WM_ACTIVATE if w.0 & 0xffff == 0 => crate::presentation::lost_focus(h),
            WM_WINDOWPOSCHANGED => crate::glass::sync(h),
            WM_DESTROY => {
                crate::glass::close();
                let _ = RevokeDragDrop(h);
            }
            WM_CLIPBOARDUPDATE => send(Event::Clipboard),
            WM_NCDESTROY => {
                crate::shortcut::close(h);
                let _ = RemoveClipboardFormatListener(h);
                let _ = RemoveWindowSubclass(h, Some(handler), 1);
            }
            _ => (),
        }
        DefSubclassProc(h, msg, w, l)
    }
}
pub fn install(h: HWND, tx: Sender<Event>) -> Result<()> {
    EVENTS.with(|s| s.replace(Some(tx)));
    unsafe {
        SetWindowSubclass(h, Some(handler), 1, 0).ok()?;

        AddClipboardFormatListener(h)?;
    }
    Ok(())
}
struct Clip;
impl Drop for Clip {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
pub fn clipboard(dir: &Path, db: &crate::library::Library) -> Result<Option<Event>> {
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0.into()).is_err()
            && IsClipboardFormatAvailable(CF_DIB.0.into()).is_err()
        {
            return Ok(None);
        }
        for _ in 0..4 {
            if OpenClipboard(None).is_ok() {
                let guard = Clip;
                if let Ok(h) = GetClipboardData(CF_HDROP.0.into()) {
                    return Ok(Some(Event::Files(paths(HDROP(h.0)), 3)));
                }
                let mem = HGLOBAL(GetClipboardData(CF_DIB.0.into())?.0);
                let len = GlobalSize(mem);
                ensure!(
                    len > 0 && len <= 64 * 1024 * 1024,
                    "Clipboard image exceeds 64 MiB"
                );
                let ptr = GlobalLock(mem);
                ensure!(!ptr.is_null(), "Clipboard locked");
                let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec();
                let _ = GlobalUnlock(mem);
                drop(guard);
                let img = decode_dib(bytes)?;
                if let Some(p) = crate::duplicates::Groups(&db.0).existing(&img)? {
                    db.touch(&p, std::time::UNIX_EPOCH.elapsed()?.as_millis() as i64)?;
                    return Ok(Some(Event::Files(vec![p], 3)));
                }
                return Ok(Some(Event::Files(vec![write_capture(dir, &img)?], 1)));
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        anyhow::bail!("Clipboard busy")
    }
}
#[cfg(test)]
fn save_dib(dir: &Path, bytes: Vec<u8>) -> Result<PathBuf> {
    write_capture(dir, &decode_dib(bytes)?)
}
fn decode_dib(bytes: Vec<u8>) -> Result<image::DynamicImage> {
    use image::ImageDecoder;
    let dec = image::codecs::bmp::BmpDecoder::new_without_file_header(std::io::Cursor::new(bytes))?;
    ensure!(
        dec.total_bytes() <= 64 * 1024 * 1024,
        "Decoded image too large"
    );
    Ok(image::DynamicImage::from_decoder(dec)?)
}
fn write_capture(dir: &Path, img: &image::DynamicImage) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let time = std::time::UNIX_EPOCH.elapsed()?.as_nanos();
    let path = dir.join(format!("Capture-{time}.png"));
    let file = std::fs::File::create_new(&path)?;
    let mut out = std::io::BufWriter::new(file);
    img.write_to(&mut out, image::ImageFormat::Png)?;
    std::io::Write::flush(&mut out)?;
    Ok(path)
}
fn drag_image(item: &IShellItem, data: &IDataObject) -> Result<()> {
    use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
    unsafe {
        let helper: IDragSourceHelper =
            CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
        let factory: IShellItemImageFactory = item.cast()?;
        let bitmap = factory.GetImage(SIZE { cx: 108, cy: 84 }, SIIGBF_RESIZETOFIT)?;
        let mut desc = BITMAP::default();
        if GetObjectW(
            bitmap,
            size_of::<BITMAP>() as _,
            Some((&mut desc as *mut BITMAP).cast()),
        ) == 0
        {
            let _ = DeleteObject(bitmap);
            anyhow::bail!("Missing drag bitmap")
        }
        let image = SHDRAGIMAGE {
            sizeDragImage: SIZE {
                cx: desc.bmWidth,
                cy: desc.bmHeight,
            },
            ptOffset: POINT {
                x: desc.bmWidth / 2,
                y: desc.bmHeight / 2,
            },
            hbmpDragImage: bitmap,
            crColorKey: COLORREF(u32::MAX),
        };
        // The shell owns the bitmap on success.
        if let Err(e) = helper.InitializeFromBitmap(&image, data) {
            let _ = DeleteObject(bitmap);
            return Err(e.into());
        }
    }
    Ok(())
}
pub fn drag(h: HWND, path: &Path, copy: bool) -> Result<()> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        if copy {
            OleSetClipboard(&data)?;
            OleFlushClipboard()?
        } else {
            if let Err(e) = drag_image(&item, &data) {
                eprintln!("Shell drag preview unavailable: {e}");
            }
            SHDoDragDrop(h, &data, None, DROPEFFECT_COPY)?;
        }
    }
    Ok(())
}
pub fn recycle(h: HWND, path: &Path) -> Result<()> {
    ensure!(
        path.is_file() && !path.is_symlink(),
        "Only regular files can be recycled"
    );
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        let Some(std::path::Component::Prefix(prefix)) = path.components().next() else {
            anyhow::bail!("Expected a local file")
        };
        let std::path::Prefix::Disk(letter) = prefix.kind() else {
            anyhow::bail!("Only local drive paths can be recycled")
        };
        let root = HSTRING::from(format!("{}:\\", letter as char));
        let mut bin = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as _,
            ..Default::default()
        };
        SHQueryRecycleBinW(&root, &mut bin)?;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        op.SetOwnerWindow(h)?;
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING,
        )?;
        op.DeleteItem(&item, None)?;
        op.PerformOperations()?;
        ensure!(
            !op.GetAnyOperationsAborted()?.as_bool() && !path.try_exists()?,
            "Recycle cancelled or failed"
        );
    }
    Ok(())
}
pub fn trash_size() -> Result<u64> {
    unsafe {
        let mut q = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as _,
            ..Default::default()
        };
        SHQueryRecycleBinW(PCWSTR::null(), &mut q)?;
        Ok(q.i64Size as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_roundtrip() {
        let dir = std::env::temp_dir().join(format!("dropdock-dib-{}", std::process::id()));
        let mut encoded = std::io::Cursor::new(vec![]);
        let rgb = image::RgbImage::from_pixel(3, 2, image::Rgb([11, 22, 33]));
        rgb.write_to(&mut encoded, image::ImageFormat::Bmp).unwrap();
        let path = save_dib(&dir, encoded.into_inner()[14..].to_vec()).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgb8(), rgb);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn malformed_dib_rejected() {
        assert!(save_dib(Path::new("."), vec![0; 40]).is_err())
    }
    #[test]
    fn directories_never_recycled() {
        assert!(recycle(HWND::default(), Path::new(".")).is_err())
    }
}

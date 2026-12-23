use anyhow::{Result, ensure};
use std::{mem::size_of, path::Path};
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::Shell::*},
    core::HSTRING,
};

pub fn region(h: HWND, scale: f32, index: i32, panel: i32) {
    clip(h, scale, index, panel);
    crate::glass::layout(h, scale, index, panel);
}
pub fn clip(h: HWND, scale: f32, index: i32, panel: i32) {
    let px = |x: i32| (x as f32 * scale).round() as i32;
    unsafe {
        let make = |x, y, w, b, r| CreateRoundRectRgn(px(x), px(y), px(x + w), px(b), px(r), px(r));
        let base = make(6, 248, 736, 378, 60);
        if index >= 0 || panel > 0 {
            let extra = if panel > 0 {
                make(383, 9, 356, 249, 48)
            } else {
                make((index * 92 - 84).clamp(12, 414) - 3, 7, 328, 249, 36)
            };
            CombineRgn(base, base, extra, RGN_OR);
            let _ = DeleteObject(extra);
        }
        if SetWindowRgn(h, base, true) == 0 {
            let _ = DeleteObject(base);
        }
    }
}
pub struct Pixels(pub u32, pub u32, pub Vec<u8>);
struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0);
        }
    }
}
pub fn thumbnail(path: &Path) -> Result<Pixels> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        let bmp = Bitmap(
            factory
                .GetImage(SIZE { cx: 400, cy: 220 }, SIIGBF_BIGGERSIZEOK)
                .or_else(|_| factory.GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_ICONONLY))?,
        );
        let mut info = BITMAP::default();
        ensure!(
            GetObjectW(
                bmp.0,
                size_of::<BITMAP>() as _,
                Some((&mut info as *mut BITMAP).cast())
            ) > 0,
            "Missing bitmap"
        );
        let (w, h) = (info.bmWidth, info.bmHeight);
        ensure!(
            w > 0 && h > 0 && w <= 2048 && h <= 2048,
            "Unexpected thumbnail size"
        );
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bmp.0,
            0,
            h as _,
            Some(data.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        ensure!(lines == h, "Failed reading thumbnail");
        let opaque = data.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
        for p in data.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            if opaque {
                p[3] = 255
            }
        }
        Ok(Pixels(w as _, h as _, data))
    }
}
#[test]
fn reads_shell_image() {
    unsafe {
        windows::Win32::System::Ole::OleInitialize(None).unwrap();
    }
    let p = std::env::current_exe().unwrap();
    let Pixels(w, h, v) = thumbnail(&p).unwrap();
    assert_eq!(v.len(), (w * h * 4) as usize);
    unsafe { windows::Win32::System::Ole::OleUninitialize() }
}

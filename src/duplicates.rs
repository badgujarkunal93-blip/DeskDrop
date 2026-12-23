//! Preserve each original on disk and in SQLite. Only collapse the view.
use crate::library::Entry;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub fn pixels(img: &image::DynamicImage) -> Vec<u8> {
    let mut h = blake3::Hasher::new();
    h.update(b"rgba8");
    h.update(&img.width().to_le_bytes());
    h.update(&img.height().to_le_bytes());
    if let Some(rgba) = img.as_rgba8() {
        h.update(rgba.as_raw());
    } else {
        h.update(img.to_rgba8().as_raw());
    }
    h.finalize().as_bytes().to_vec()
}

fn digest(p: &Path) -> Result<Vec<u8>> {
    if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
        let mut reader = image::ImageReader::open(p)?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(96 * 1024 * 1024);
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        reader.limits(limits);
        if let Ok(img) = reader.decode() {
            return Ok(pixels(&img));
        }
    }
    let mut h = blake3::Hasher::new();
    h.update(b"file");
    h.update_reader(fs::File::open(p)?)?;
    Ok(h.finalize().as_bytes().to_vec())
}

pub struct Groups<'a>(pub &'a Connection);
impl Groups<'_> {
    fn key(&self, row: &Entry) -> Result<Option<Vec<u8>>> {
        let p = &row.path;
        let meta = p.symlink_metadata()?;
        // Avoid cloud recalls, links, empty downloads and large reads.
        if !meta.is_file()
            || meta.file_attributes() & (0x1000 | 0x40000 | 0x400000) != 0
            || meta.len() == 0
            || meta.len() > 128 * 1024 * 1024
        {
            return Ok(None);
        }
        let modified = meta.modified()?.duration_since(UNIX_EPOCH)?.as_nanos() as i64;
        let args = params![p.to_str(), modified, meta.len()];
        if let Some(hash) = self
            .0
            .query_row(
                "SELECT hash FROM fingerprints WHERE path=?1 AND modified=?2 AND bytes=?3",
                args,
                |r| r.get(0),
            )
            .optional()?
        {
            return Ok(Some(hash));
        }
        let hash = digest(p)?;
        if p.metadata()?.modified()? != meta.modified()? {
            return Ok(None);
        }
        self.0.execute(
            "INSERT OR REPLACE INTO fingerprints VALUES (?1,?2,?3,?4)",
            params![p.to_str(), modified, meta.len(), hash],
        )?;
        Ok(Some(hash))
    }
    pub fn visible(&self, rows: Vec<Entry>, captures: &Path) -> Result<Vec<Entry>> {
        self.0.execute(
            "DELETE FROM fingerprints WHERE path NOT IN (SELECT path FROM files)",
            [],
        )?;
        let mut out: Vec<Entry> = Vec::new();
        let mut slots = HashMap::new();
        let rank = |r: &Entry| {
            (
                r.pinned,
                !r.path.starts_with(captures),
                r.kind == 1,
                r.kind == 2,
            )
        };
        for row in rows {
            let key = self.key(&row).ok().flatten().unwrap_or_else(|| {
                format!("path:{}", row.path.to_string_lossy().to_lowercase()).into_bytes()
            });
            let i = *slots.entry(key).or_insert(out.len());
            if i == out.len() {
                out.push(row)
            } else if rank(&row) > rank(&out[i]) {
                out[i] = row
            }
        }
        Ok(out)
    }
    pub fn existing(&self, img: &image::DynamicImage) -> Result<Option<PathBuf>> {
        let mut q = self
            .0
            .prepare("SELECT path,modified,bytes FROM fingerprints WHERE hash=? ORDER BY path")?;
        let mut rows = q.query([pixels(img)])?;
        while let Some(r) = rows.next()? {
            let p = PathBuf::from(r.get::<_, String>(0)?);
            if let Ok(m) = p.symlink_metadata()
                && m.is_file()
                && m.len() == r.get::<_, u64>(2)?
                && m.modified()?.duration_since(UNIX_EPOCH)?.as_nanos() as i64
                    == r.get::<_, i64>(1)?
            {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    #[test]
    fn clipboard_and_screenshot_share_a_card() {
        let db = Library::open(Path::new(":memory:")).unwrap();
        let home = std::env::temp_dir().join(format!("Dock-PNG-{}", std::process::id()));
        let dir = home.join("Captures");
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("Capture-1.png");
        let b = home.join("Screenshot.png");
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            24,
            24,
            image::Rgb([12, 32, 201]),
        ));
        img.save(&a).unwrap();
        img.to_rgba8().save(&b).unwrap();
        assert_ne!(fs::read(&a).unwrap(), fs::read(&b).unwrap());
        db.add(&a, 1).unwrap();
        db.add(&b, 1).unwrap();
        db.touch(&a, i64::MAX).unwrap();
        let cards = db.cards(&home).unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].path, b);
        assert!(Groups(&db.0).existing(&img).unwrap().is_some());
        db.pin(&a).unwrap();
        assert_eq!(db.cards(&home).unwrap()[0].path, a);
        fs::remove_file(a).unwrap();
        fs::remove_file(b).unwrap();
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(home).unwrap();
    }
    #[test]
    fn explorer_copy_splits_when_edited() {
        let db = Library::open(Path::new(":memory:")).unwrap();
        let home = std::env::temp_dir().join(format!("Dock-PDF-{}", std::process::id()));
        fs::create_dir(&home).unwrap();
        let a = home.join("Report.pdf");
        let b = home.join("Report (1).pdf");
        fs::write(&a, b"first").unwrap();
        fs::copy(&a, &b).unwrap();
        db.add(&a, 2).unwrap();
        db.add(&b, 3).unwrap();
        db.touch(&b, i64::MAX).unwrap();
        assert_eq!(db.cards(&home).unwrap().len(), 1);
        fs::write(&b, b"updated").unwrap();
        db.add(&b, 3).unwrap();
        assert_eq!(db.cards(&home).unwrap().len(), 2);
        fs::remove_file(a).unwrap();
        fs::remove_file(b).unwrap();
        fs::remove_dir(home).unwrap();
    }
}

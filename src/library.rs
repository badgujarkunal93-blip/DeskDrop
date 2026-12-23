use anyhow::Result;
use rusqlite::{Connection, params};
use std::{
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: i32,
    pub pinned: bool,
    pub stamp: i64,
    pub bytes: u64,
}
pub struct Library(pub(crate) Connection);
pub fn candidate(p: &Path) -> bool {
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    !name.starts_with(['.', '~'])
        && matches!(
            name.rsplit_once('.').map(|(_, ext)| ext),
            Some(
                "pdf"
                    | "xls"
                    | "xlsx"
                    | "xlsm"
                    | "xlsb"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "webp"
                    | "bmp"
                    | "gif"
                    | "heic"
                    | "heif"
                    | "avif"
                    | "tif"
                    | "tiff"
            )
        )
}
impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA secure_delete=ON;
 CREATE TABLE IF NOT EXISTS files(path TEXT PRIMARY KEY,kind INTEGER,pinned INTEGER DEFAULT 0, stamp INTEGER, bytes INTEGER);
 CREATE TABLE IF NOT EXISTS fingerprints(path TEXT PRIMARY KEY,modified INTEGER,bytes INTEGER,hash BLOB);
 CREATE TRIGGER IF NOT EXISTS cleanup AFTER DELETE ON files BEGIN DELETE FROM fingerprints WHERE path=OLD.path; END;
 CREATE INDEX IF NOT EXISTS recent ON files(stamp DESC);")?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS activity(path TEXT PRIMARY KEY, used INTEGER NOT NULL);",
        )?;
        let lib = Self(db);
        for e in lib.list()? {
            if !candidate(&e.path) || e.path.is_dir() {
                lib.remove(&e.path)?;
            }
        }
        Ok(lib)
    }
    pub fn add(&self, p: &Path, k: i32) -> Result<()> {
        let meta = p.symlink_metadata()?;
        if !meta.is_file() || !candidate(p) {
            return Ok(());
        }
        let stamp = meta.modified()?.duration_since(UNIX_EPOCH)?.as_millis() as i64;
        self.0.execute("INSERT INTO files(path,kind,stamp,bytes) VALUES(?1,?2,?3,?4) ON CONFLICT(path) DO UPDATE SET stamp=excluded.stamp,bytes=excluded.bytes,kind=CASE WHEN excluded.kind=3 THEN files.kind ELSE excluded.kind END",params![p.to_str().ok_or(anyhow::anyhow!("Unsupported filename"))?,k,stamp,meta.len()])?;
        Ok(())
    }
    pub fn touch(&self, p: &Path, when: i64) -> Result<()> {
        self.0.execute("INSERT INTO activity SELECT path,?2 FROM files WHERE path=?1 ON CONFLICT(path) DO UPDATE SET used=max(used,excluded.used)",params![p.to_str(),when])?;
        Ok(())
    }
    pub fn remove(&self, p: &Path) -> Result<()> {
        self.0
            .execute("DELETE FROM activity WHERE path=?", [p.to_str()])?;
        self.0
            .execute("DELETE FROM files WHERE path=?", [p.to_str()])?;
        Ok(())
    }
    pub fn pin(&self, p: &Path) -> Result<()> {
        self.0.execute(
            "UPDATE files SET pinned=1-pinned WHERE path=?",
            [p.to_str()],
        )?;
        Ok(())
    }
    pub fn cards(&self, home: &Path) -> Result<Vec<Entry>> {
        crate::duplicates::Groups(&self.0).visible(self.list()?, &home.join("Captures"))
    }
    pub fn list(&self) -> Result<Vec<Entry>> {
        self.0.execute("DELETE FROM files WHERE pinned=0 AND path IN (SELECT path FROM files LEFT JOIN activity USING(path) WHERE pinned=0 ORDER BY max(stamp,coalesce(used,0)) DESC LIMIT -1 OFFSET 250)",[])?;
        self.0.execute(
            "DELETE FROM activity WHERE path NOT IN (SELECT path FROM files)",
            [],
        )?;
        let mut q = self
            .0
            .prepare("SELECT path,kind,pinned,stamp,bytes FROM files LEFT JOIN activity USING(path) ORDER BY max(stamp,coalesce(used,0)) DESC,path")?;
        Ok(q.query_map([], |r| {
            Ok(Entry {
                path: PathBuf::from(r.get::<_, String>(0)?),
                kind: r.get(1)?,
                pinned: r.get(2)?,
                stamp: r.get(3)?,
                bytes: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_downloads() {
        for n in [
            "x.part",
            "X.CRDOWNLOAD",
            "~file",
            ".cache",
            "desktop.ini",
            "app.exe",
            "main.rs",
            "~$budget.xlsx",
            "photo.png.lnk",
            "movie.mp4",
        ] {
            assert!(!candidate(Path::new(n)))
        }
        assert!(candidate(Path::new("Résumé.pdf")))
    }
    #[test]
    fn only_daily_files() {
        for name in [
            "budget.XLSX",
            "scores.xls",
            "Report.PDF",
            "Capture.PNG",
            "photo.jpg",
            "camera.heic",
        ] {
            assert!(candidate(Path::new(name)))
        }
        let dir = std::env::temp_dir().join(format!("dropdock-{}.png", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let db = Library::open(Path::new(":memory:")).unwrap();
        db.add(&dir, 1).unwrap();
        assert!(db.list().unwrap().is_empty());
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn pin_survives_updates() {
        let db = Library::open(Path::new(":memory:")).unwrap();
        let p = Path::new("ui/icon.png");
        db.add(p, 2).unwrap();
        db.touch(p, 42).unwrap();
        db.pin(p).unwrap();
        db.add(p, 3).unwrap();
        let rows = db.list().unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].pinned);
        assert_eq!(rows[0].kind, 2);
        db.remove(p).unwrap();
        assert!(db.list().unwrap().is_empty());
        assert!(p.exists())
    }
}

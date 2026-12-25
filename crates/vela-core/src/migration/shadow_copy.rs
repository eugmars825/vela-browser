use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Read-only shadow copy helper so open browsers never cause SQLITE_BUSY or corruption.
/// Automatically removes its temporary directory on drop.
pub struct ShadowCopy {
    dir: PathBuf,
}

impl ShadowCopy {
    pub fn new() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("vela-mig-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn copy_sqlite(&self, src: &Path) -> Option<PathBuf> {
        if !src.is_file() {
            return None;
        }
        let name = src.file_name()?;
        let dst = self.dir.join(name);
        copy_file_shared(src, &dst).ok()?;
        for suffix in ["-wal", "-shm", "-journal"] {
            let side = PathBuf::from(format!("{}{}", src.display(), suffix));
            if side.is_file() {
                let side_dst = PathBuf::from(format!("{}{}", dst.display(), suffix));
                let _ = copy_file_shared(&side, &side_dst);
            }
        }
        Some(dst)
    }

    pub fn copy_file(&self, src: &Path) -> Option<PathBuf> {
        if !src.is_file() {
            return None;
        }
        let name = src.file_name()?;
        let dst = self.dir.join(name);
        copy_file_shared(src, &dst).ok()?;
        Some(dst)
    }
}

impl Drop for ShadowCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn copy_file_shared(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        const SHARE_ALL: u32 = 0x00000001 | 0x00000002 | 0x00000004;
        let mut reader = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_ALL)
            .open(src)?;
        let mut writer = std::fs::File::create(dst)?;
        std::io::copy(&mut reader, &mut writer)?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::fs::copy(src, dst)?;
        Ok(())
    }
}

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn create_private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("无法创建目录 {}", path.display()))?;
    set_mode(path, 0o700).with_context(|| format!("无法设置目录权限 {}", path.display()))?;
    Ok(())
}

pub fn atomic_write(path: &Path, data: &[u8], mode: u32) -> Result<()> {
    let parent = path
        .parent()
        .with_context(|| format!("路径没有父目录：{}", path.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("无法创建目录 {}", parent.display()))?;

    let mut last_error = None;
    let mut temp = None;
    for _ in 0..32 {
        let candidate = temp_path(path);
        match open_new_file(&candidate, mode) {
            Ok(file) => {
                temp = Some((candidate, file));
                break;
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                last_error = Some(err);
                continue;
            }
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("无法创建临时文件 {}", candidate.display()));
            }
        }
    }
    let (temp_path, mut file) = temp.ok_or_else(|| {
        anyhow::anyhow!(
            "无法在 {} 创建唯一的临时文件{}",
            parent.display(),
            last_error.map(|err| format!("：{err}")).unwrap_or_default()
        )
    })?;

    let write_result = (|| -> Result<()> {
        file.write_all(data)
            .with_context(|| format!("写入临时文件失败 {}", temp_path.display()))?;
        file.sync_all()
            .with_context(|| format!("刷新临时文件失败 {}", temp_path.display()))?;
        set_mode(&temp_path, mode)
            .with_context(|| format!("设置临时文件权限失败 {}", temp_path.display()))?;
        drop(file);
        fs::rename(&temp_path, path).with_context(|| format!("无法替换文件 {}", path.display()))?;
        sync_parent_dir(parent);
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    Ok(())
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "gitid".to_string());
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.tmp.{}.{counter}", std::process::id()))
}

fn open_new_file(path: &Path, mode: u32) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    options.open(path)
}

fn sync_parent_dir(parent: &Path) {
    #[cfg(unix)]
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = parent;
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    // Windows 没有 POSIX mode；ssh-keygen/用户目录 ACL 负责密钥保护。
    Ok(())
}

#[cfg(unix)]
pub fn file_mode(path: &Path) -> Result<u32> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::metadata(path)
        .with_context(|| format!("无法读取文件权限 {}", path.display()))?
        .permissions()
        .mode()
        & 0o777)
}

pub fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("无法读取文件 {}", path.display())),
    }
}

pub fn remove_file_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err).with_context(|| format!("无法删除文件 {}", path.display())),
    }
}

pub fn restore_optional_file(path: &Path, old_bytes: Option<&[u8]>, mode: u32) -> Result<()> {
    match old_bytes {
        Some(bytes) => atomic_write(path, bytes, mode),
        None => remove_file_if_exists(path),
    }
}

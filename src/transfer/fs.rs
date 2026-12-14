use super::{Batch, Conflict, Item, LEGACY_STAGE, Manifest, STAGE};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, File},
    io::{Seek, SeekFrom},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    time::Duration,
};
use walkdir::WalkDir;
use windows_sys::Win32::{
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_WRITE_ATTRIBUTES, FileAttributeTagInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx, MoveFileW, SetFileAttributesW,
    },
    System::SystemServices::{IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK},
};

pub(crate) fn safe_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 1024
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| {
            c.is_control()
                || r#"\/:*?"<>|"#.contains(c)
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !["LPT", "COM"].iter().any(|p| {
            stem.strip_prefix(p)
                .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
        })
        && !name.eq_ignore_ascii_case(STAGE)
        && !name.eq_ignore_ascii_case(LEGACY_STAGE)
}

pub(crate) fn stamp(m: &fs::Metadata) -> i64 {
    (m.last_write_time() / 10_000_000) as i64 - 11_644_473_600
}

pub(crate) fn is_symlink(m: &fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

pub fn scan(roots: &[PathBuf]) -> Result<Batch> {
    let mut manifest = Manifest {
        items: vec![],
        skipped: 0,
    };
    let mut paths = vec![];
    for root in roots {
        let root = root.canonicalize().unwrap_or_else(|_| root.clone());
        let parent = root
            .parent()
            .context("Select files or folders inside a drive")?;
        let mut entries = WalkDir::new(&root)
            .follow_links(false)
            .follow_root_links(false)
            .into_iter();
        while let Some(entry) = entries.next() {
            let entry = entry?;
            let m = fs::symlink_metadata(entry.path())?;
            if is_symlink(&m) || is_stage_name(entry.file_name()) {
                if entry.file_type().is_dir() {
                    entries.skip_current_dir()
                }
                manifest.skipped += 1;
                continue;
            }
            let path = entry
                .path()
                .strip_prefix(parent)?
                .to_str()
                .context("Unsupported filename")?
                .replace('\\', "/");
            manifest.items.push(Item {
                path,
                size: if m.is_dir() { 0 } else { m.len() },
                dir: m.is_dir(),
                modified: stamp(&m),
                hidden: m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0,
            });
            paths.push(entry.into_path());
        }
    }
    manifest.validate()?;
    Ok(Batch { manifest, paths })
}

pub(crate) fn clean_dir(dir: &Path) -> Result<()> {
    let m = match fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(dir)?;
            fs::symlink_metadata(dir)?
        }
        Err(e) => return Err(e.into()),
    };
    ensure!(m.is_dir() && !is_symlink(&m), "Unsafe destination directory");
    Ok(())
}

pub(crate) fn target(base: &Path, item: &Item) -> Result<(PathBuf, bool)> {
    let mut p = base.to_owned();
    let mut exists = false;
    let mut parts = item.path.split('/').peekable();
    while let Some(part) = parts.next() {
        p.push(part);
        if parts.peek().is_some() || item.dir {
            clean_dir(&p)?
        } else {
            match fs::symlink_metadata(&p) {
                Ok(m) => {
                    ensure!(!is_symlink(&m) && m.is_file(), "Unsafe destination file");
                    exists = true;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok((p, exists))
}

pub(crate) fn is_stage_name(name: &std::ffi::OsStr) -> bool {
    name.eq_ignore_ascii_case(STAGE) || name.eq_ignore_ascii_case(LEGACY_STAGE)
}

/// Destination staging folder, migrating a legacy `.kable-partials` folder
/// (and its `.kablepart` files) on first use so interrupted transfers resume.
pub(crate) fn stage_dir(base: &Path) -> PathBuf {
    let new = base.join(STAGE);
    let legacy = base.join(LEGACY_STAGE);
    if legacy.exists() && !new.exists() && fs::rename(&legacy, &new).is_ok() {
        if let Ok(entries) = fs::read_dir(&new) {
            for entry in entries.flatten() {
                if let Some(stem) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.strip_suffix(".kablepart"))
                {
                    let _ = fs::rename(entry.path(), new.join(format!("{stem}.tethrpart")));
                }
            }
        }
    }
    new
}

pub(crate) fn partial(dir: &Path, id: &str, i: &Item) -> PathBuf {
    let key = blake3::hash(format!("{id}:{}:{}:{}", i.path, i.size, i.modified).as_bytes());
    stage_dir(dir).join(format!("{}.tethrpart", key.to_hex()))
}

pub(crate) fn open_partial(temp: &Path, pos: u64) -> Result<File> {
    let mut f = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(temp)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // A staging file must not share storage with another name or be a symlink/junction.
    ensure!(
        unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } != 0
            && info.nNumberOfLinks == 1,
        "Unsafe staging file"
    );
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        let mut tag_info = FILE_ATTRIBUTE_TAG_INFO::default();
        ensure!(
            unsafe {
                GetFileInformationByHandleEx(
                    f.as_raw_handle(),
                    FileAttributeTagInfo,
                    (&mut tag_info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
                    size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
                )
            } != 0
                && !matches!(
                    tag_info.ReparseTag,
                    IO_REPARSE_TAG_SYMLINK | IO_REPARSE_TAG_MOUNT_POINT
                ),
            "Unsafe staging file"
        );
    }
    let length = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
    ensure!(length >= pos, "Invalid partial file");
    if length > pos {
        f.set_len(pos)?;
    }
    if pos > 0 {
        f.seek(SeekFrom::Start(pos))?;
    }
    Ok(f)
}

pub(crate) fn publish(temp: &Path, dest: &Path, conflict: Conflict) -> Result<()> {
    if conflict == Conflict::Replace {
        match fs::rename(temp, dest) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                if let Ok(meta) = fs::symlink_metadata(dest)
                    && meta.is_file()
                    && !is_symlink(&meta)
                    && meta.permissions().readonly()
                {
                    let mut perms = meta.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(dest, perms);
                    return Ok(fs::rename(temp, dest)?);
                }
                return Err(err.into());
            }
            Err(err) => return Err(err.into()),
        }
    }
    let stem = dest.file_stem().unwrap().to_string_lossy();
    let ext = dest
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let src = wide_path(temp);
    for n in 0..10000 {
        let path = if n == 0 {
            dest.to_owned()
        } else {
            dest.with_file_name(format!("{stem} ({n}){ext}"))
        };
        // MoveFileW fails atomically if the destination already exists.
        let dst = wide_path(&path);
        if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } != 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if err.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(err.into());
        }
        if conflict == Conflict::Skip {
            fs::remove_file(temp)?;
            return Ok(());
        }
    }
    bail!("Too many duplicate file names")
}

pub(crate) fn set_modified(file: &File, item: &Item) -> Result<()> {
    let offset = Duration::from_secs(item.modified.unsigned_abs());
    let epoch = std::time::UNIX_EPOCH;
    let modified = if item.modified >= 0 {
        epoch.checked_add(offset)
    } else {
        epoch.checked_sub(offset)
    }
    .context("Invalid timestamp")?;
    file.set_modified(modified)?;
    Ok(())
}

pub(crate) fn attributes(path: &Path, item: &Item) -> Result<()> {
    let f = File::options()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    set_modified(&f, item)?;
    drop(f);
    set_hidden(path, item)
}

pub(crate) fn set_hidden(path: &Path, item: &Item) -> Result<()> {
    if item.hidden {
        let name = wide_path(path);
        let flags = fs::metadata(path)?.file_attributes();
        if unsafe { SetFileAttributesW(name.as_ptr(), flags | FILE_ATTRIBUTE_HIDDEN) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}

/// Only remove files matching the private staging format, after UI confirmation.
pub fn discard_partials(base: &Path) -> Result<usize> {
    let base = base.canonicalize().unwrap_or_else(|_| base.to_owned());
    // Migrate legacy staging first; also sweep a leftover legacy folder if
    // both existed (stage_dir only renames when the new folder is absent).
    let mut dirs = vec![(stage_dir(&base), ".tethrpart")];
    let legacy = base.join(LEGACY_STAGE);
    if legacy.exists() {
        dirs.push((legacy, ".kablepart"));
    }
    let mut count = 0;
    for (dir, suffix) in dirs {
        if !dir.try_exists()? {
            continue;
        }
        ensure!(
            !is_symlink(&fs::symlink_metadata(&base)?)
                && !is_symlink(&fs::symlink_metadata(&dir)?),
            "Unsafe staging directory"
        );
        for item in fs::read_dir(&dir)? {
            let item = item?;
            let name = item.file_name();
            if let Some(key) = name.to_str().and_then(|s| s.strip_suffix(suffix))
                && key.len() == 64
                && key.bytes().all(|c| c.is_ascii_hexdigit())
                && item.file_type()?.is_file()
                && !is_symlink(&item.metadata()?)
            {
                fs::remove_file(item.path())?;
                count += 1;
            }
        }
    }
    Ok(count)
}

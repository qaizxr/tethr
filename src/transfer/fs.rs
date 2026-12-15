use super::{Batch, Conflict, Item, LEGACY_STAGE, Manifest, STAGE};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, File},
    io::{ErrorKind, Seek, SeekFrom},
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
    Foundation::HANDLE,
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_WRITE_ATTRIBUTES, FileAttributeTagInfo, FileBasicInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx, MoveFileW, SetFileInformationByHandle,
    },
};

const REPARSE_TAG_NAME_SURROGATE: u32 = 0x2000_0000;

pub(crate) fn is_name_surrogate_tag(tag: u32) -> bool {
    tag & REPARSE_TAG_NAME_SURROGATE != 0
}

pub(crate) fn safe_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.encode_utf16().count() <= 255
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| {
            c.is_control()
                || r#"\/:*?"<>|"#.contains(c)
                || matches!(
                    c,
                    '\u{202a}'..='\u{202e}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{061c}'
                )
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

fn handle_is_name_surrogate(handle: HANDLE, attrs: u32) -> Result<bool> {
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        return Ok(false);
    }
    let mut tag_info = FILE_ATTRIBUTE_TAG_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileAttributeTagInfo,
            (&mut tag_info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    ensure!(ok != 0, std::io::Error::last_os_error());
    Ok(is_name_surrogate_tag(tag_info.ReparseTag))
}

/// Returns `true` for symlinks, directory junctions, mount points, and any
/// other Windows name-surrogate reparse point (bit `0x2000_0000`). Fails closed
/// if a reparse point's tag cannot be inspected.
pub(crate) fn is_reparse_link(path: &Path, m: &fs::Metadata) -> bool {
    if m.file_type().is_symlink() {
        return true;
    }
    let attrs = m.file_attributes();
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        return false;
    }
    let Ok(f) = File::options()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
    else {
        return true;
    };
    handle_is_name_surrogate(f.as_raw_handle(), attrs).unwrap_or(true)
}

pub(crate) fn join_rel(base: &Path, rel: &str) -> PathBuf {
    let mut p = base.to_owned();
    for part in rel.split('/') {
        p.push(part);
    }
    p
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
        // Check symlink/junction status BEFORE canonicalizing so selected root
        // symlinks or directory junctions are skipped rather than followed.
        let root_meta = fs::symlink_metadata(root)?;
        if is_reparse_link(root, &root_meta) || root.file_name().is_some_and(is_stage_name) {
            manifest.skipped += 1;
            continue;
        }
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
            if is_reparse_link(entry.path(), &m) || is_stage_name(entry.file_name()) {
                if entry.file_type().is_dir() || m.is_dir() {
                    entries.skip_current_dir();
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
        Err(e) if e.kind() == ErrorKind::NotFound => {
            fs::create_dir(dir)?;
            fs::symlink_metadata(dir)?
        }
        Err(e) => return Err(e.into()),
    };
    ensure!(
        m.is_dir() && !is_reparse_link(dir, &m),
        "Unsafe destination directory"
    );
    Ok(())
}

/// Read-only inspection of a destination path without creating directories.
pub(crate) fn inspect_target(base: &Path, item: &Item) -> Result<(PathBuf, bool)> {
    let mut p = base.to_owned();
    let mut exists = false;
    let mut parts = item.path.split('/').peekable();
    while let Some(part) = parts.next() {
        p.push(part);
        let is_dir_step = parts.peek().is_some() || item.dir;
        match fs::symlink_metadata(&p) {
            Ok(m) => {
                if is_dir_step {
                    ensure!(
                        m.is_dir() && !is_reparse_link(&p, &m),
                        "Unsafe destination directory"
                    );
                    if parts.peek().is_none() {
                        exists = true;
                    }
                } else {
                    ensure!(
                        !is_reparse_link(&p, &m) && m.is_file(),
                        "Unsafe destination file"
                    );
                    exists = true;
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                for rest in parts {
                    p.push(rest);
                }
                return Ok((p, false));
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok((p, exists))
}

pub(crate) fn target(base: &Path, item: &Item) -> Result<(PathBuf, bool)> {
    let mut p = base.to_owned();
    let mut exists = false;
    let mut parts = item.path.split('/').peekable();
    while let Some(part) = parts.next() {
        p.push(part);
        if parts.peek().is_some() || item.dir {
            clean_dir(&p)?;
        } else {
            match fs::symlink_metadata(&p) {
                Ok(m) => {
                    ensure!(
                        !is_reparse_link(&p, &m) && m.is_file(),
                        "Unsafe destination file"
                    );
                    exists = true;
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok((p, exists))
}

pub(crate) fn is_stage_name(name: &std::ffi::OsStr) -> bool {
    name.eq_ignore_ascii_case(STAGE) || name.eq_ignore_ascii_case(LEGACY_STAGE)
}

fn is_valid_partial_hex(stem: &str) -> bool {
    stem.len() == 64 && stem.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Destination staging folder, migrating a legacy `.kable-partials` folder
/// (and its `.kablepart` files) on first use so interrupted transfers resume,
/// without ever following a symlink or directory junction.
pub(crate) fn stage_dir(base: &Path) -> Result<PathBuf> {
    let new = base.join(STAGE);
    let legacy = base.join(LEGACY_STAGE);
    match fs::symlink_metadata(&new) {
        Ok(m) => {
            ensure!(
                m.is_dir() && !is_reparse_link(&new, &m),
                "Unsafe staging directory"
            );
            return Ok(new);
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    if let Ok(lm) = fs::symlink_metadata(&legacy)
        && lm.is_dir()
        && !is_reparse_link(&legacy, &lm)
        && fs::rename(&legacy, &new).is_ok()
        && let Ok(nm) = fs::symlink_metadata(&new)
        && nm.is_dir()
        && !is_reparse_link(&new, &nm)
        && let Ok(entries) = fs::read_dir(&new)
    {
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if let Some(stem) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_suffix(".kablepart"))
                && is_valid_partial_hex(stem)
                && let Ok(em) = fs::symlink_metadata(&entry_path)
                && em.is_file()
                && !is_reparse_link(&entry_path, &em)
            {
                let _ = fs::rename(&entry_path, new.join(format!("{stem}.tethrpart")));
            }
        }
    }
    Ok(new)
}

pub(crate) fn partial_in(stage: &Path, id: &str, i: &Item) -> PathBuf {
    let key = blake3::hash(format!("{id}:{}:{}:{}", i.path, i.size, i.modified).as_bytes());
    stage.join(format!("{}.tethrpart", key.to_hex()))
}

/// Opens an existing file read-only without following reparse points and
/// verifies handle metadata (not a directory, not a name-surrogate reparse
/// point, and optionally single hardlink).
pub(crate) fn open_safe_readonly(path: &Path, require_single_link: bool) -> Result<(File, u64)> {
    let f = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    ensure!(
        unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } != 0
            && info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0
            && (!require_single_link || info.nNumberOfLinks == 1)
            && !handle_is_name_surrogate(f.as_raw_handle(), info.dwFileAttributes)?,
        "Unsafe file"
    );
    let length = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
    Ok((f, length))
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
            && info.nNumberOfLinks == 1
            && info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0
            && !handle_is_name_surrogate(f.as_raw_handle(), info.dwFileAttributes)?,
        "Unsafe staging file"
    );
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

fn truncate_utf16(s: &str, max_units: usize) -> &str {
    let mut units = 0;
    let mut end = 0;
    for (idx, ch) in s.char_indices() {
        let next = units + ch.len_utf16();
        if next > max_units {
            break;
        }
        units = next;
        end = idx + ch.len_utf8();
    }
    &s[..end]
}

fn keep_both_name(stem: &str, ext: &str, n: u32) -> String {
    let tag = format!(" ({n})");
    let tag_u16 = tag.encode_utf16().count();
    let max_ext_u16 = 255usize.saturating_sub(tag_u16 + usize::from(!stem.is_empty()));
    let mut ext_fit = truncate_utf16(ext, max_ext_u16).trim_end_matches(['.', ' ']);
    if ext_fit == "." {
        ext_fit = "";
    }
    let avail_stem = 255usize.saturating_sub(tag_u16 + ext_fit.encode_utf16().count());
    let stem_fit = truncate_utf16(stem, avail_stem);
    format!("{stem_fit}{tag}{ext_fit}")
}

pub(crate) fn publish(temp: &Path, dest: &Path, conflict: Conflict) -> Result<()> {
    if conflict == Conflict::Replace {
        match fs::rename(temp, dest) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                if let Ok(meta) = fs::symlink_metadata(dest)
                    && meta.is_file()
                    && !is_reparse_link(dest, &meta)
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
    let stem = dest
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let ext = dest
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let src = wide_path(temp);
    for n in 0..10000u32 {
        let path = if n == 0 {
            dest.to_owned()
        } else {
            dest.with_file_name(keep_both_name(&stem, &ext, n))
        };
        // MoveFileW fails atomically if the destination already exists.
        let dst = wide_path(&path);
        if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } != 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        // On Windows, colliding with an existing directory can return AccessDenied.
        let collided = err.kind() == ErrorKind::AlreadyExists
            || (err.kind() == ErrorKind::PermissionDenied && fs::symlink_metadata(&path).is_ok());
        if !collided {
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

pub(crate) fn set_hidden_handle(file: &File, item: &Item) -> Result<()> {
    if !item.hidden {
        return Ok(());
    }
    let mut basic = FILE_BASIC_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            (&mut basic as *mut FILE_BASIC_INFO).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    ensure!(ok != 0, std::io::Error::last_os_error());
    // Zero timestamp fields tell SetFileInformationByHandle to leave times unchanged.
    basic.CreationTime = 0;
    basic.LastAccessTime = 0;
    basic.LastWriteTime = 0;
    basic.ChangeTime = 0;
    basic.FileAttributes |= FILE_ATTRIBUTE_HIDDEN;
    let set_ok = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileBasicInfo,
            (&basic as *const FILE_BASIC_INFO).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    ensure!(set_ok != 0, std::io::Error::last_os_error());
    Ok(())
}

pub(crate) fn attributes(path: &Path, item: &Item) -> Result<()> {
    let f = File::options()
        .access_mode(FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    set_modified(&f, item)?;
    set_hidden_handle(&f, item)
}

/// Only remove files matching the private staging format, after UI confirmation.
pub fn discard_partials(base: &Path) -> Result<usize> {
    // Verify `base` is a real directory (not a symlink/junction) BEFORE canonicalizing.
    let base_meta = fs::symlink_metadata(base)?;
    ensure!(
        base_meta.is_dir() && !is_reparse_link(base, &base_meta),
        "Unsafe staging directory"
    );
    let base = base.canonicalize().unwrap_or_else(|_| base.to_owned());
    let dirs = [
        (base.join(STAGE), &[".tethrpart", ".kablepart"][..]),
        (base.join(LEGACY_STAGE), &[".kablepart", ".tethrpart"][..]),
    ];
    let mut count = 0;
    for (dir, suffixes) in dirs {
        let dir_meta = match fs::symlink_metadata(&dir) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        ensure!(
            dir_meta.is_dir() && !is_reparse_link(&dir, &dir_meta),
            "Unsafe staging directory"
        );
        for item in fs::read_dir(&dir)? {
            let item = item?;
            let entry_path = item.path();
            let name = item.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            let matches_partial = suffixes
                .iter()
                .filter_map(|suffix| name_str.strip_suffix(suffix))
                .any(is_valid_partial_hex);
            if !matches_partial {
                continue;
            }
            let meta = fs::symlink_metadata(&entry_path)?;
            if meta.is_file() && !is_reparse_link(&entry_path, &meta) {
                fs::remove_file(&entry_path)?;
                count += 1;
            }
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_both_clamps_to_255_utf16_units() {
        let stem = "a".repeat(251);
        let name = keep_both_name(&stem, ".bin", 12);
        assert!(name.encode_utf16().count() <= 255);
        assert!(name.ends_with(" (12).bin"));

        let emoji_stem = "😀".repeat(126);
        let emoji_name = keep_both_name(&emoji_stem, ".txt", 1);
        assert!(emoji_name.encode_utf16().count() <= 255);
        assert!(emoji_name.ends_with(" (1).txt"));
    }
}

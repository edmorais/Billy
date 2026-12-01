//! Read-only access to library folders.
//!
//! Billy must never change anything inside a folder that belongs to a library. Every access
//! to library folders goes through this module, and nothing here can write, create, rename or
//! delete. Other modules must not call `std::fs` on library paths directly.
//!
//! The exceptions all act on one file, only when the user asks for it and confirms:
//! [`write_original`] ("Save to original file" in the reader), [`rename_file`] (a document's
//! Rename…) and [`move_to_recycle_bin`] (a document's Delete…, which can be undone from the
//! Recycle Bin).

use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::{DirEntry, WalkDir};

/// Opens a file for reading only. Other programs can still read, write, rename or delete the
/// file while Billy has it open, so Billy never locks your files.
pub fn open_read(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        const FILE_SHARE_DELETE: u32 = 0x4;
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE);
    }
    options.open(path)
}

pub fn metadata(path: &Path) -> io::Result<Metadata> {
    std::fs::metadata(path)
}

pub fn is_dir(path: &Path) -> bool {
    path.is_dir()
}

/// Resolves a folder path to its canonical form, without the `\\?\` prefix.
pub fn canonical_dir(path: &Path) -> io::Result<PathBuf> {
    let canonical = dunce::canonicalize(path)?;
    if !canonical.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a folder"));
    }
    Ok(canonical)
}

/// Walks a folder tree, skipping hidden and system items, names that start with `.`, and
/// Office lock files (`~$…`). Symbolic links and junctions are not followed. Subfolders for
/// which `skip_dir` returns true are left out, with everything inside them.
pub fn walk(
    root: &Path,
    mut skip_dir: impl FnMut(&Path) -> bool,
) -> impl Iterator<Item = walkdir::Result<DirEntry>> {
    WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(move |entry| {
            entry.depth() == 0
                || !(is_ignored(entry) || (entry.file_type().is_dir() && skip_dir(entry.path())))
        })
}

fn is_ignored(entry: &DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    if name.starts_with('.') || name.starts_with("~$") {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
        if let Ok(meta) = entry.metadata() {
            if meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
                return true;
            }
        }
    }
    false
}

/// THE ONLY FUNCTION THAT WRITES TO A LIBRARY FOLDER. Replaces a PDF with new contents, for
/// "Save to original file" in the reader, after the user has confirmed it.
///
/// The new contents, produced by `write`, go to a temporary `~$billy-…` file next to the
/// original first (the scanner ignores `~$` names). Only if that file is complete and starts
/// like a PDF does it replace the original, in one step. So a failed or wrong write never
/// leaves the original damaged.
pub fn write_original(path: &Path, write: impl FnOnce(&mut io::BufWriter<File>) -> io::Result<()>) -> io::Result<()> {
    if !path.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the original file is gone"));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = path.with_file_name(format!("~$billy-{name}.tmp"));
    let result = (|| {
        let mut out = io::BufWriter::new(File::create(&tmp)?);
        write(&mut out)?;
        io::Write::flush(&mut out)?;
        drop(out);
        let mut head = [0u8; 5];
        io::Read::read_exact(&mut File::open(&tmp)?, &mut head)?;
        if &head != b"%PDF-" {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "refusing to write something that is not a PDF"));
        }
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Characters Windows does not allow in file names.
const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// Names Windows keeps for devices, whatever the extension.
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
    "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// A new name for a PDF, checked and with its `.pdf` extension (added when it was left out).
pub fn clean_pdf_name(name: &str) -> Result<String, String> {
    let name = name.trim().trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return Err("The name can't be empty.".into());
    }
    // The scanner skips names like these (hidden files and Office lock files), so a document
    // renamed so would leave its library.
    if name.starts_with('.') || name.starts_with("~$") {
        return Err("A file name can't start with “.” or “~$”.".into());
    }
    if let Some(c) = name.chars().find(|c| FORBIDDEN.contains(c) || c.is_control()) {
        let shown = if c.is_control() { "control characters".to_string() } else { format!("“{c}”") };
        return Err(format!("A file name can't contain {shown}."));
    }
    let name = if is_pdf(Path::new(name)) { name.to_string() } else { format!("{name}.pdf") };
    let stem = name[..name.len() - 4].trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        return Err("The name can't be empty.".into());
    }
    let base = stem.split('.').next().unwrap_or(stem).to_ascii_uppercase();
    if RESERVED.contains(&base.as_str()) {
        return Err(format!("Windows keeps the name “{stem}” for itself."));
    }
    if name.chars().count() > 240 {
        return Err("That name is too long.".into());
    }
    Ok(name)
}

/// Renames a file within its folder, when the user asks for it. `new_name` must come from
/// [`clean_pdf_name`]. Never replaces another file. Returns the new path.
pub fn rename_file(path: &Path, new_name: &str) -> io::Result<PathBuf> {
    if !path.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the file is gone"));
    }
    let target = path.with_file_name(new_name);
    // Changing only the case of the name is fine; any other existing file is not replaced.
    let same_file = target.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase();
    if target.exists() && !same_file {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "a file with that name is already in the folder"));
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

/// Moves a file to the Recycle Bin, when the user asks for it and confirms. It can be put back
/// from there.
pub fn move_to_recycle_bin(path: &Path) -> io::Result<()> {
    if !path.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the file is gone"));
    }
    trash::delete(path).map_err(|e| io::Error::other(e.to_string()))
}

pub fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

/// Modification time in milliseconds since the Unix epoch.
pub fn mtime_ms(meta: &Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

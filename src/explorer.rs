use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", "dist", ".godot"];
pub const MAX_PREVIEW_BYTES: u64 = 1_048_576;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewContent {
    Text {
        text: String,
        language: String,
        mtime: Option<SystemTime>,
    },
    Markdown {
        text: String,
        mtime: Option<SystemTime>,
    },
    Image {
        path: PathBuf,
        size: u64,
    },
    Audio {
        path: PathBuf,
        size: u64,
    },
    Video {
        path: PathBuf,
        size: u64,
    },
    Model3d {
        path: PathBuf,
        size: u64,
        ext: String,
    },
    Pdf {
        path: PathBuf,
        size: u64,
    },
    Binary {
        size: u64,
    },
    TooLarge {
        size: u64,
    },
    Error(String),
}

pub fn list_dir(dir: &Path) -> io::Result<Vec<FileEntry>> {
    let mut entries = Vec::new();
    for item in std::fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().to_string();
        let is_dir = item.file_type()?.is_dir();
        entries.push(FileEntry {
            name,
            path: item.path(),
            is_dir,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

pub fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn validate_entry_name(name: &str) -> io::Result<&str> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains(['/', '\\', '\0'])
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid file or folder name",
        ));
    }
    Ok(trimmed)
}

pub fn create_file(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let name = validate_entry_name(name)?;
    let target = dir.join(name);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)?;
    Ok(target)
}

pub fn create_folder(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let name = validate_entry_name(name)?;
    let target = dir.join(name);
    std::fs::create_dir(&target)?;
    Ok(target)
}

pub fn rename_entry(path: &Path, new_name: &str) -> io::Result<PathBuf> {
    let new_name = validate_entry_name(new_name)?;
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "No parent directory"))?;
    let target = parent.join(new_name);
    if target == path {
        return Ok(target);
    }
    // Allow case-only renames on case-insensitive filesystems while refusing to clobber another sibling.
    let same_case_insensitive = path
        .file_name()
        .is_some_and(|cur| cur.to_string_lossy().eq_ignore_ascii_case(new_name));
    if !same_case_insensitive && std::fs::symlink_metadata(&target).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "A file or folder with that name already exists",
        ));
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

pub fn move_entry(src: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Source has no file name"))?;
    let meta = std::fs::symlink_metadata(src)?;
    if !dest_dir.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Destination is not a directory",
        ));
    }
    if meta.is_dir() {
        if let (Ok(cs), Ok(cd)) = (src.canonicalize(), dest_dir.canonicalize()) {
            if cd == cs || cd.starts_with(&cs) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Cannot move a folder into itself",
                ));
            }
        }
    }
    if let (Ok(sp), Ok(dp)) = (
        src.parent().unwrap_or(src).canonicalize(),
        dest_dir.canonicalize(),
    ) {
        if sp == dp {
            return Ok(src.to_path_buf());
        }
    }
    let target = dest_dir.join(name);
    if target == src {
        return Ok(target);
    }
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "A file or folder with that name already exists there",
        ));
    }
    std::fs::rename(src, &target)?;
    Ok(target)
}

pub fn delete_entry(path: &Path, project_root: &Path) -> io::Result<()> {
    let root = project_root.canonicalize()?;
    let meta = std::fs::symlink_metadata(path)?;
    // Verify containment via parent (not target) so deleting a symlink removes only the link.
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Cannot delete root"))?
        .canonicalize()?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Cannot delete root"))?;
    let resolved = parent.join(name);
    if resolved == root || !parent.starts_with(&root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Cannot delete outside the project root",
        ));
    }
    if !meta.file_type().is_symlink() && meta.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

pub fn unique_dest_path(dest_dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let direct = dest_dir.join(name);
    if std::fs::symlink_metadata(&direct).is_err() {
        return direct;
    }
    let (stem, ext) = if is_dir {
        (name, "")
    } else if let Some(dot) = name.rfind('.').filter(|&i| i > 0) {
        (&name[..dot], &name[dot..])
    } else {
        (name, "")
    };
    let copy_one = dest_dir.join(format!("{stem}-copy{ext}"));
    if std::fs::symlink_metadata(&copy_one).is_err() {
        return copy_one;
    }
    for n in 2..=9999 {
        let cand = dest_dir.join(format!("{stem}-copy-{n}{ext}"));
        if std::fs::symlink_metadata(&cand).is_err() {
            return cand;
        }
    }
    copy_one
}

pub fn copy_entry_into(src: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Source has no file name"))?;
    let meta = std::fs::symlink_metadata(src)?;
    if !dest_dir.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Destination is not a directory",
        ));
    }
    if meta.is_dir() {
        if let (Ok(cs), Ok(cd)) = (src.canonicalize(), dest_dir.canonicalize()) {
            if cd == cs || cd.starts_with(&cs) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Cannot copy a folder into itself",
                ));
            }
        }
    }
    let target = unique_dest_path(dest_dir, &name.to_string_lossy(), meta.is_dir());
    if meta.is_dir() {
        copy_dir_recursive(src, &target, 0)?;
    } else {
        std::fs::copy(src, &target)?;
    }
    Ok(target)
}

fn copy_dir_recursive(src: &Path, dst: &Path, depth: usize) -> io::Result<()> {
    if depth > 32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Folder nesting exceeds copy depth limit",
        ));
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_recursive(&from, &to, depth + 1)?;
        } else if ft.is_file() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn read_macos_pasteboard_image_bytes(out: &Path) -> bool {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG, NSPasteboardTypeTIFF};
    use objc2_foundation::NSString;

    let pb = NSPasteboard::generalPasteboard();
    // 1) Raw PNG directly (lossless, no decode/re-encode; arboard 3.7 only checks TIFF on macOS).
    if let Some(data) = pb.dataForType(unsafe { NSPasteboardTypePNG }) {
        let bytes = data.to_vec();
        if !bytes.is_empty() && std::fs::write(out, &bytes).is_ok() {
            return true;
        }
    }
    // 2) TIFF (covers Cmd+Ctrl+Shift+4 / Cmd+Shift+5 clipboard screenshots).
    if let Some(data) = pb.dataForType(unsafe { NSPasteboardTypeTIFF }) {
        let bytes = data.to_vec();
        if !bytes.is_empty() {
            if let Ok(img) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Tiff) {
                if img.save_with_format(out, image::ImageFormat::Png).is_ok() {
                    return true;
                }
            }
        }
    }
    // 3) Other common image UTIs copied by browsers/chat apps.
    for (uti, fmt) in [
        ("public.jpeg", image::ImageFormat::Jpeg),
        ("public.webp", image::ImageFormat::WebP),
        ("com.compuserve.gif", image::ImageFormat::Gif),
        ("com.microsoft.bmp", image::ImageFormat::Bmp),
    ] {
        let key = NSString::from_str(uti);
        if let Some(data) = pb.dataForType(&key) {
            let bytes = data.to_vec();
            if !bytes.is_empty() {
                if let Ok(img) = image::load_from_memory_with_format(&bytes, fmt) {
                    if img.save_with_format(out, image::ImageFormat::Png).is_ok() {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Saves a clipboard image as PNG to `out` (in-process via NSPasteboard/arboard).
pub fn write_clipboard_image_png(out: &Path) -> bool {
    #[cfg(target_os = "macos")]
    if read_macos_pasteboard_image_bytes(out) {
        return true;
    }
    let Some(mut cb) = arboard::Clipboard::new().ok() else {
        return false;
    };
    let Ok(img) = cb.get_image() else {
        return false;
    };
    let Some(rgba) =
        image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())
    else {
        return false;
    };
    rgba.save_with_format(out, image::ImageFormat::Png).is_ok()
}

pub fn paste_from_clipboard(dest_dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !dest_dir.is_dir() {
        return Err("Destination is not a directory".into());
    }
    if let Some(files) = arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get().file_list().ok())
    {
        let existing: Vec<PathBuf> = files.into_iter().filter(|p| p.exists()).collect();
        if !existing.is_empty() {
            let mut created = Vec::with_capacity(existing.len());
            for src in existing {
                let target = copy_entry_into(&src, dest_dir)
                    .map_err(|e| format!("Failed to paste {}: {e}", src.display()))?;
                created.push(target);
            }
            return Ok(created);
        }
    }
    let ts = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let out = unique_dest_path(dest_dir, &format!("pasted-{ts}.png"), false);
    if write_clipboard_image_png(&out) {
        return Ok(vec![out]);
    }
    Err("Clipboard has no files or image to paste".into())
}

pub fn save_file(path: &Path, text: &str) -> io::Result<Option<SystemTime>> {
    // Atomic write: temp file in the same dir + rename, so a crash never leaves a half-written file.
    // Resolve symlinks first so we replace the target, and keep the original permissions (exec bit).
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.repodeck-tmp"));
    std::fs::write(&tmp, text)?;
    if let Ok(meta) = std::fs::metadata(&target) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    if let Err(err) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(file_mtime(&target))
}

pub fn load_preview(path: &Path) -> PreviewContent {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(err) => return PreviewContent::Error(err.to_string()),
    };
    let size = meta.len();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => {
            return PreviewContent::Image {
                path: path.to_path_buf(),
                size,
            };
        }
        "mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac" => {
            return PreviewContent::Audio {
                path: path.to_path_buf(),
                size,
            };
        }
        "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" => {
            return PreviewContent::Video {
                path: path.to_path_buf(),
                size,
            };
        }
        "obj" | "stl" | "glb" | "gltf" | "fbx" => {
            return PreviewContent::Model3d {
                path: path.to_path_buf(),
                size,
                ext,
            };
        }
        "pdf" => {
            return PreviewContent::Pdf {
                path: path.to_path_buf(),
                size,
            };
        }
        _ => {}
    }
    if size > MAX_PREVIEW_BYTES {
        return PreviewContent::TooLarge { size };
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) => return PreviewContent::Error(err.to_string()),
    };
    let sample_len = bytes.len().min(8192);
    if bytes[..sample_len].contains(&0) {
        return PreviewContent::Binary { size };
    }
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(_) => return PreviewContent::Binary { size },
    };
    let mtime = meta.modified().ok();
    if ext == "md" || ext == "markdown" {
        return PreviewContent::Markdown { text, mtime };
    }
    PreviewContent::Text {
        text,
        language: ext,
        mtime,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn list_dir_shows_all_entries_including_hidden_and_sorts_dirs_first() {
        let dir = tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        std::fs::write(dir.path().join(".env"), "KEY=1").unwrap();
        std::fs::write(dir.path().join("README.md"), "# hi").unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[package]").unwrap();

        let entries = list_dir(dir.path()).unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec![".git", "node_modules", "src", ".env", "Cargo.toml", "README.md"]
        );
    }

    #[test]
    fn preview_detects_markdown_code_binary_and_size_limit() {
        let dir = tempdir().unwrap();
        let md = dir.path().join("README.md");
        std::fs::write(&md, "# RepoDeck").unwrap();
        assert!(matches!(load_preview(&md), PreviewContent::Markdown { .. }));

        let rs = dir.path().join("main.rs");
        std::fs::write(&rs, "fn main() {}").unwrap();
        match load_preview(&rs) {
            PreviewContent::Text { language, .. } => assert_eq!(language, "rs"),
            other => panic!("expected Text, got {other:?}"),
        }

        let bin = dir.path().join("blob.bin");
        std::fs::write(&bin, [0u8, 159, 146, 150]).unwrap();
        assert!(matches!(load_preview(&bin), PreviewContent::Binary { .. }));

        let pdf = dir.path().join("doc.pdf");
        std::fs::write(&pdf, b"%PDF-1.4\n%\x00\x01").unwrap();
        assert!(matches!(load_preview(&pdf), PreviewContent::Pdf { .. }));

        let big = dir.path().join("big.txt");
        std::fs::write(&big, vec![b'a'; (MAX_PREVIEW_BYTES + 10) as usize]).unwrap();
        assert!(matches!(
            load_preview(&big),
            PreviewContent::TooLarge { .. }
        ));
    }

    #[test]
    fn save_file_persists_text_and_returns_mtime() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("notes.md");
        std::fs::write(&file, "old").unwrap();

        let mtime = save_file(&file, "new content").unwrap();
        assert!(mtime.is_some());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new content");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let script = dir.path().join("run.sh");
            std::fs::write(&script, "old").unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let link = dir.path().join("link.sh");
            std::os::unix::fs::symlink(&script, &link).unwrap();

            save_file(&link, "echo hi").unwrap();
            assert!(std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink());
            assert_eq!(std::fs::read_to_string(&script).unwrap(), "echo hi");
            let mode = std::fs::metadata(&script).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    #[test]
    fn create_file_and_rename_entry_validate_names_and_collisions() {
        let dir = tempdir().unwrap();
        let created = create_file(dir.path(), " notes.txt ").unwrap();
        assert_eq!(created, dir.path().join("notes.txt"));
        assert!(created.is_file());

        // Cannot overwrite existing file or traverse outside directory.
        assert_eq!(
            create_file(dir.path(), "notes.txt").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        for bad in ["", "   ", ".", "..", "a/b", "a\\b", "bad\0name"] {
            assert_eq!(
                create_file(dir.path(), bad).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "expected InvalidInput for {bad:?}"
            );
            assert_eq!(
                rename_entry(&created, bad).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "expected InvalidInput for {bad:?}"
            );
        }

        let other = create_file(dir.path(), "other.txt").unwrap();
        assert_eq!(
            rename_entry(&created, "other.txt").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(other.is_file());

        let renamed = rename_entry(&created, "Notes.txt").unwrap();
        assert_eq!(renamed, dir.path().join("Notes.txt"));
        assert!(renamed.is_file());

        let renamed2 = rename_entry(&renamed, "renamed.md").unwrap();
        assert_eq!(renamed2, dir.path().join("renamed.md"));
        assert!(!dir.path().join("Notes.txt").exists());
        assert!(renamed2.is_file());

        let sub = create_folder(dir.path(), "sub").unwrap();
        assert!(sub.is_dir());
        assert_eq!(
            create_folder(dir.path(), "sub").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            create_folder(dir.path(), "../bad").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        let sub_renamed = rename_entry(&sub, "sub2").unwrap();
        assert_eq!(sub_renamed, dir.path().join("sub2"));
        assert!(sub_renamed.is_dir());
    }

    #[test]
    fn move_entry_and_delete_entry_enforce_guards() {
        let dir = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let ext_file = create_file(outside.path(), "keep.txt").unwrap();

        let sub = dir.path().join("sub");
        let nested = sub.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        let file = create_file(dir.path(), "a.txt").unwrap();

        // Moving into same dir is a no-op.
        assert_eq!(move_entry(&file, dir.path()).unwrap(), file);

        // Move file into subfolder and back to root.
        let moved = move_entry(&file, &sub).unwrap();
        assert_eq!(moved, sub.join("a.txt"));
        assert!(!file.exists() && moved.is_file());

        // Refuse overwrite collision.
        let dup = create_file(dir.path(), "a.txt").unwrap();
        assert_eq!(
            move_entry(&dup, &sub).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );

        // Refuse moving folder into itself or its descendant.
        assert_eq!(
            move_entry(&sub, &sub).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            move_entry(&sub, &nested).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );

        // Refuse deleting project root or outside project root.
        assert_eq!(
            delete_entry(dir.path(), dir.path()).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            delete_entry(&ext_file, dir.path()).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(ext_file.is_file());

        // Deleting a symlink removes only the link, leaving the target untouched.
        #[cfg(unix)]
        {
            let link = dir.path().join("ext_link.txt");
            std::os::unix::fs::symlink(&ext_file, &link).unwrap();
            delete_entry(&link, dir.path()).unwrap();
            assert!(!link.exists());
            assert!(ext_file.is_file());
        }

        // Delete file and directory tree.
        delete_entry(&dup, dir.path()).unwrap();
        assert!(!dup.exists());
        delete_entry(&sub, dir.path()).unwrap();
        assert!(!sub.exists());
    }

    #[test]
    fn copy_entry_into_copies_files_dirs_and_deduplicates_names() {
        let dir = tempdir().unwrap();
        let src_dir = dir.path().join("src");
        let dst_dir = dir.path().join("dst");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let file = src_dir.join("note.txt");
        std::fs::write(&file, "hello").unwrap();
        let c1 = copy_entry_into(&file, &dst_dir).unwrap();
        let c2 = copy_entry_into(&file, &dst_dir).unwrap();
        let c3 = copy_entry_into(&file, &dst_dir).unwrap();
        assert_eq!(c1.file_name().unwrap(), "note.txt");
        assert_eq!(c2.file_name().unwrap(), "note-copy.txt");
        assert_eq!(c3.file_name().unwrap(), "note-copy-2.txt");
        assert_eq!(std::fs::read_to_string(&c3).unwrap(), "hello");

        let dotfile = src_dir.join(".env");
        std::fs::write(&dotfile, "KEY=1").unwrap();
        let d1 = copy_entry_into(&dotfile, &dst_dir).unwrap();
        let d2 = copy_entry_into(&dotfile, &dst_dir).unwrap();
        assert_eq!(d1.file_name().unwrap(), ".env");
        assert_eq!(d2.file_name().unwrap(), ".env-copy");

        let sub = src_dir.join("sub");
        let nested = sub.join("inner");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("a.rs"), "fn a() {}").unwrap();
        let s1 = copy_entry_into(&sub, &dst_dir).unwrap();
        let s2 = copy_entry_into(&sub, &dst_dir).unwrap();
        assert_eq!(s1.file_name().unwrap(), "sub");
        assert_eq!(s2.file_name().unwrap(), "sub-copy");
        assert!(s2.join("inner/a.rs").is_file());

        // Refuse copying a folder into itself or its own descendant.
        assert_eq!(
            copy_entry_into(&sub, &sub).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            copy_entry_into(&sub, &nested).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
}

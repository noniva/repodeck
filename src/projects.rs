use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const SKIP_SCAN_DIRS: &[&str] = &["node_modules", "target", "dist", ".godot"];
const GIT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_SWITCHER_ICON_BYTES: u64 = 512 * 1024;
const SWITCHER_LUCIDE_ICONS: &[&str] = &[
    "folder-git",
    "layers",
    "zap",
    "briefcase",
    "flask-conical",
    "archive",
    "app-window",
    "settings",
    "folder",
];
const SWITCHER_IMAGE_EXTS: &[&str] = &["png", "svg", "webp", "jpg", "jpeg", "gif"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectIcon {
    LocalImage(PathBuf),
    Lucide(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectSwitcherMeta {
    pub display_name: Option<String>,
    pub icon: Option<ProjectIcon>,
    pub color: Option<[u8; 3]>,
    pub note: Option<String>,
}

pub fn load_project_switcher_meta(project_root: &Path) -> Option<ProjectSwitcherMeta> {
    let raw = std::fs::read_to_string(project_root.join(".project-switcher.json")).ok()?;
    parse_project_switcher_json(&raw, project_root)
}

pub fn parse_project_switcher_json(raw: &str, project_root: &Path) -> Option<ProjectSwitcherMeta> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return None;
    }
    let display_name = extract_json_string(trimmed, "displayName").filter(|s| !s.is_empty());
    let note = extract_json_string(trimmed, "note").filter(|s| !s.is_empty());
    let color = extract_json_string(trimmed, "color").and_then(|s| parse_hex_color(&s));
    let icon =
        extract_json_string(trimmed, "icon").and_then(|s| resolve_switcher_icon(&s, project_root));

    if display_name.is_none() && icon.is_none() && color.is_none() && note.is_none() {
        return None;
    }
    Some(ProjectSwitcherMeta {
        display_name,
        icon,
        color,
        note,
    })
}

fn resolve_switcher_icon(val: &str, project_root: &Path) -> Option<ProjectIcon> {
    let icon = val.trim();
    if icon.is_empty() {
        return None;
    }
    if SWITCHER_LUCIDE_ICONS.contains(&icon) {
        return Some(ProjectIcon::Lucide(icon.to_string()));
    }
    if icon.starts_with('/') || icon.contains('\\') || icon.split('/').any(|seg| seg == "..") {
        return None;
    }
    let full = project_root.join(icon);
    let ext = full.extension()?.to_string_lossy().to_lowercase();
    if !SWITCHER_IMAGE_EXTS.contains(&ext.as_str()) {
        return None;
    }
    let meta = std::fs::metadata(&full).ok()?;
    if !meta.is_file() || meta.len() > MAX_SWITCHER_ICON_BYTES {
        return None;
    }
    Some(ProjectIcon::LocalImage(full))
}

fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0;
    while let Some(rel) = json[search_from..].find(&needle) {
        let after_key = search_from + rel + needle.len();
        let rest = json[after_key..].trim_start();
        let Some(after_colon) = rest.strip_prefix(':') else {
            search_from = after_key;
            continue;
        };
        let val = after_colon.trim_start();
        let mut chars = val.chars();
        if chars.next() != Some('"') {
            return None;
        }
        let mut out = String::new();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => return Some(out),
                '\\' => {
                    if let Some(esc) = chars.next() {
                        match esc {
                            '"' | '\\' | '/' => out.push(esc),
                            'n' => out.push('\n'),
                            'r' => out.push('\r'),
                            't' => out.push('\t'),
                            _ => out.push(esc),
                        }
                    }
                }
                other => out.push(other),
            }
        }
        return None;
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScannedProject {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitBadge {
    pub branch: String,
    pub dirty_count: usize,
    pub modified_paths: HashSet<PathBuf>,
}

pub fn scan_workspace(root: &Path, max_depth: usize) -> Vec<ScannedProject> {
    let mut results = Vec::new();
    walk_scan(root, 0, max_depth, &mut results);
    results.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    results
}

fn walk_scan(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<ScannedProject>) {
    if dir.join(".git").exists() {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| dir.to_string_lossy().to_string());
        out.push(ScannedProject {
            name,
            path: dir.to_path_buf(),
        });
        return;
    }
    if depth >= max_depth {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || SKIP_SCAN_DIRS.contains(&name.as_str()) {
            continue;
        }
        walk_scan(&entry.path(), depth + 1, max_depth, out);
    }
}

pub fn parse_git_status_porcelain(output: &str, project_root: &Path) -> GitBadge {
    let mut badge = GitBadge::default();
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            let head = rest.split("...").next().unwrap_or(rest).trim();
            badge.branch = if let Some(b) = head.strip_prefix("No commits yet on ") {
                b.trim().to_string()
            } else {
                head.split_whitespace().next().unwrap_or("HEAD").to_string()
            };
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        badge.dirty_count += 1;
        let path_part = line[3..].trim();
        let effective = path_part
            .rsplit(" -> ")
            .next()
            .unwrap_or(path_part)
            .trim()
            .trim_matches('"');
        if !effective.is_empty() {
            badge.modified_paths.insert(project_root.join(effective));
        }
    }
    if badge.branch.is_empty() {
        badge.branch = "HEAD".to_string();
    }
    badge
}

pub fn fetch_git_badge(project_root: &Path) -> Option<GitBadge> {
    if !project_root.join(".git").exists() {
        return None;
    }
    let mut child = Command::new("git")
        .arg("-C")
        .arg(project_root)
        .args(["status", "--porcelain", "-b"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf);
        let _ = tx.send(buf);
    });

    let deadline = Instant::now() + GIT_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let output = rx.recv_timeout(Duration::from_millis(500)).ok()?;
                return Some(parse_git_status_porcelain(&output, project_root));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }
}

pub fn spawn_git_refresh(
    targets: Vec<(i64, PathBuf)>,
    ctx: egui::Context,
) -> mpsc::Receiver<(i64, Option<GitBadge>)> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for (id, path) in targets {
            let badge = fetch_git_badge(&path);
            if tx.send((id, badge)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scans_up_to_depth_two_and_skips_build_dirs() {
        let root = tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("alpha/.git")).unwrap();
        std::fs::create_dir_all(root.path().join("group/beta/.git")).unwrap();
        std::fs::create_dir_all(root.path().join("node_modules/ignored/.git")).unwrap();
        std::fs::create_dir_all(root.path().join("a/b/too_deep/.git")).unwrap();

        let found = scan_workspace(root.path(), 2);
        let names: Vec<_> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "beta"]);
    }

    #[test]
    fn parses_git_porcelain_branch_dirty_and_renames() {
        let root = Path::new("/repo");
        let sample =
            "## main...origin/main\n M src/main.rs\n?? \"docs/new file.md\"\nR  old.rs -> new.rs\n";
        let badge = parse_git_status_porcelain(sample, root);
        assert_eq!(badge.branch, "main");
        assert_eq!(badge.dirty_count, 3);
        assert!(badge.modified_paths.contains(&root.join("src/main.rs")));
        assert!(badge
            .modified_paths
            .contains(&root.join("docs/new file.md")));
        assert!(badge.modified_paths.contains(&root.join("new.rs")));
    }

    #[test]
    fn parses_project_switcher_json_with_local_icon_and_guards() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("media")).unwrap();
        std::fs::write(dir.path().join("media/icon.png"), b"pngdata").unwrap();

        let json = r##"{
            "displayName": "Demo App",
            "icon": "media/icon.png",
            "color": "#2ED8F3",
            "tags": ["Active", "Rust"],
            "note": "Demo note."
        }"##;
        let meta = parse_project_switcher_json(json, dir.path()).expect("meta should parse");
        assert_eq!(meta.display_name.as_deref(), Some("Demo App"));
        assert_eq!(meta.color, Some([0x2e, 0xd8, 0xf3]));
        assert_eq!(meta.note.as_deref(), Some("Demo note."));
        assert_eq!(
            meta.icon,
            Some(ProjectIcon::LocalImage(dir.path().join("media/icon.png")))
        );

        // Path traversal must be rejected.
        let bad = r#"{"icon": "../escape.png"}"#;
        assert!(parse_project_switcher_json(bad, dir.path()).is_none());

        // Built-in Lucide icon name resolves cleanly.
        let lucide = r#"{"displayName": "Lab", "icon": "flask-conical"}"#;
        let lm = parse_project_switcher_json(lucide, dir.path()).unwrap();
        assert_eq!(lm.icon, Some(ProjectIcon::Lucide("flask-conical".into())));

        // RepoDeck's own .project-switcher.json must load cleanly.
        let repo_meta = load_project_switcher_meta(Path::new(env!("CARGO_MANIFEST_DIR")))
            .expect("RepoDeck .project-switcher.json should load");
        assert_eq!(repo_meta.display_name.as_deref(), Some("RepoDeck"));
        assert!(matches!(repo_meta.icon, Some(ProjectIcon::LocalImage(_))));
    }

    #[test]
    fn parse_hex_color_rejects_non_ascii_without_panicking() {
        assert_eq!(parse_hex_color("#2ED8F3"), Some([0x2e, 0xd8, 0xf3]));
        assert_eq!(parse_hex_color("#a\u{20ac}bc"), None);
        assert_eq!(parse_hex_color("#zzzzzz"), None);
    }
}

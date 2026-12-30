use crate::terminal::is_safe_session_id;
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatHistoryEntry {
    pub agent_id: String,
    pub session_id: String,
    pub title: String,
    pub preview: Option<String>,
    pub updated_at_secs: i64,
    pub is_running: bool,
    pub step_count: Option<i64>,
}

pub fn load_project_chat_history(project_path: &Path) -> Vec<ChatHistoryEntry> {
    let mut entries = Vec::new();
    let Some(home) = home_dir() else {
        return entries;
    };

    let agy_db = home
        .join(".gemini")
        .join("antigravity-cli")
        .join("conversation_summaries.db");
    entries.extend(load_agy_history(&agy_db, project_path));

    let claude_jsonl = home.join(".claude").join("history.jsonl");
    entries.extend(load_claude_history(&claude_jsonl, project_path));

    let opencode_db = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share"))
        .join("opencode")
        .join("opencode.db");
    entries.extend(load_opencode_history(&opencode_db, project_path));

    entries.sort_by(|a, b| {
        b.updated_at_secs
            .cmp(&a.updated_at_secs)
            .then_with(|| a.session_id.cmp(&b.session_id))
    });
    entries
}

pub fn load_agy_history(db_path: &Path, project_path: &Path) -> Vec<ChatHistoryEntry> {
    let targets = normalized_project_targets(project_path);
    let Ok(conn) = open_readonly_sqlite(db_path) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT conversation_id, title, preview, step_count, last_modified_time, \
                workspace_uris, status, has_waiting_steps, killed \
         FROM conversation_summaries \
         WHERE parent_conversation_id = '' AND non_top_level = 0 \
         ORDER BY last_modified_time DESC",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, i64>(7)?,
            r.get::<_, i64>(8)?,
        ))
    }) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (id, raw_title, raw_preview, step_count, modified_str, uris_json, status, waiting, killed) =
            row;
        if !is_safe_session_id(&id) {
            continue;
        }
        let Ok(uris) = serde_json::from_str::<Vec<String>>(&uris_json) else {
            continue;
        };
        let matched = uris
            .iter()
            .filter_map(|u| file_uri_to_normalized_path(u))
            .any(|p| targets.contains(&p));
        if !matched {
            continue;
        }
        let title_clean = collapse_single_line(&raw_title);
        let preview_clean = collapse_single_line(&raw_preview);
        let title = if !title_clean.is_empty() {
            title_clean
        } else if !preview_clean.is_empty() {
            preview_clean.clone()
        } else {
            short_session_id(&id)
        };
        let preview = (!preview_clean.is_empty() && preview_clean != title).then_some(preview_clean);
        let is_running = killed == 0
            && (waiting != 0
                || matches!(
                    status.as_str(),
                    "CASCADE_RUN_STATUS_RUNNING"
                        | "CASCADE_RUN_STATUS_BUSY"
                        | "CASCADE_RUN_STATUS_CANCELING"
                ));
        out.push(ChatHistoryEntry {
            agent_id: "agy".to_string(),
            session_id: id,
            title,
            preview,
            updated_at_secs: parse_iso8601_to_unix(&modified_str).unwrap_or(0),
            is_running,
            step_count: (step_count > 0).then_some(step_count),
        });
    }
    out
}

pub fn load_claude_history(jsonl_path: &Path, project_path: &Path) -> Vec<ChatHistoryEntry> {
    let targets = normalized_project_targets(project_path);
    let Ok(file) = File::open(jsonl_path) else {
        return Vec::new();
    };
    struct Acc {
        updated_at_secs: i64,
        first_prompt: Option<String>,
        first_any: Option<String>,
        latest_text: Option<String>,
        latest_ts: i64,
        count: i64,
    }
    let mut by_session: HashMap<String, Acc> = HashMap::new();
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let Some(proj) = val.get("project").and_then(|v| v.as_str()) else {
            continue;
        };
        if !targets.contains(&normalize_path_str(proj)) {
            continue;
        }
        let Some(sid) = val.get("sessionId").and_then(|v| v.as_str()) else {
            continue;
        };
        if !is_safe_session_id(sid) {
            continue;
        }
        let ts_secs = val
            .get("timestamp")
            .and_then(|v| v.as_i64())
            .map(normalize_epoch_secs)
            .unwrap_or(0);
        let display = val
            .get("display")
            .and_then(|v| v.as_str())
            .map(collapse_single_line)
            .filter(|s| !s.is_empty());

        let acc = by_session.entry(sid.to_string()).or_insert(Acc {
            updated_at_secs: 0,
            first_prompt: None,
            first_any: None,
            latest_text: None,
            latest_ts: -1,
            count: 0,
        });
        acc.count += 1;
        if ts_secs > acc.updated_at_secs {
            acc.updated_at_secs = ts_secs;
        }
        if let Some(text) = display {
            if acc.first_any.is_none() {
                acc.first_any = Some(text.clone());
            }
            if acc.first_prompt.is_none() && !text.starts_with('/') {
                acc.first_prompt = Some(text.clone());
            }
            if ts_secs >= acc.latest_ts {
                acc.latest_ts = ts_secs;
                acc.latest_text = Some(text);
            }
        }
    }

    let mut out: Vec<ChatHistoryEntry> = by_session
        .into_iter()
        .map(|(sid, acc)| {
            let title = acc
                .first_prompt
                .or(acc.first_any)
                .unwrap_or_else(|| short_session_id(&sid));
            let preview = acc.latest_text.filter(|p| p != &title);
            ChatHistoryEntry {
                agent_id: "claude".to_string(),
                session_id: sid,
                title,
                preview,
                updated_at_secs: acc.updated_at_secs,
                is_running: false,
                step_count: Some(acc.count),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.updated_at_secs
            .cmp(&a.updated_at_secs)
            .then_with(|| a.session_id.cmp(&b.session_id))
    });
    out
}

pub fn load_opencode_history(db_path: &Path, project_path: &Path) -> Vec<ChatHistoryEntry> {
    let targets = normalized_project_targets(project_path);
    let mut target_iter = targets.iter();
    let Some(t1) = target_iter.next() else {
        return Vec::new();
    };
    let t2 = target_iter.next().unwrap_or(t1);
    let Ok(conn) = open_readonly_sqlite(db_path) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT id, title, time_updated \
         FROM session \
         WHERE (parent_id IS NULL OR parent_id = '') \
           AND time_archived IS NULL \
           AND directory IN (?1, ?2) \
         ORDER BY time_updated DESC",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([t1.as_str(), t2.as_str()], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    }) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (id, raw_title, time_updated) in rows.flatten() {
        if !is_safe_session_id(&id) {
            continue;
        }
        let clean = collapse_single_line(&raw_title);
        let title = if !clean.is_empty() {
            clean
        } else {
            short_session_id(&id)
        };
        out.push(ChatHistoryEntry {
            agent_id: "opencode".to_string(),
            session_id: id,
            title,
            preview: None,
            updated_at_secs: normalize_epoch_secs(time_updated),
            is_running: false,
            step_count: None,
        });
    }
    out
}

pub fn format_relative_time(updated_at_secs: i64, now_secs: i64) -> String {
    if updated_at_secs <= 0 {
        return String::new();
    }
    let delta = now_secs.saturating_sub(updated_at_secs);
    if delta < 60 {
        "now".to_string()
    } else if delta < 3600 {
        format!("{}m", delta / 60)
    } else if delta < 86_400 {
        format!("{}h", delta / 3600)
    } else if delta < 86_400 * 14 {
        format!("{}d", delta / 86_400)
    } else if delta < 86_400 * 60 {
        format!("{}w", delta / (86_400 * 7))
    } else if delta < 86_400 * 365 {
        format!("{}mo", delta / (86_400 * 30))
    } else {
        format!("{}y", delta / (86_400 * 365))
    }
}

pub fn compact_tab_title(title: &str) -> String {
    let clean = collapse_single_line(title);
    let mut chars = clean.chars();
    let head: String = chars.by_ref().take(24).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn open_readonly_sqlite(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let _ = conn.busy_timeout(Duration::from_millis(100));
    Ok(conn)
}

fn normalized_project_targets(project_path: &Path) -> HashSet<String> {
    let mut set = HashSet::new();
    set.insert(normalize_path_str(project_path.to_string_lossy().as_ref()));
    if let Ok(canon) = project_path.canonicalize() {
        set.insert(normalize_path_str(canon.to_string_lossy().as_ref()));
    }
    set
}

fn normalize_path_str(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    // Handle Windows file URI path like "/C:/repo" cleanly without touching POSIX roots.
    let bytes = s.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        s.remove(0);
    }
    while s.len() > 1 && (s.ends_with('/') || s.ends_with('\\')) {
        s.pop();
    }
    s
}

fn file_uri_to_normalized_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let decoded = percent_decode(rest);
    Some(normalize_path_str(&decoded))
}

fn percent_decode(input: &str) -> String {
    let raw = input.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let (Some(hi), Some(lo)) = (hex_val(raw[i + 1]), hex_val(raw[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(raw[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn collapse_single_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn short_session_id(id: &str) -> String {
    id.chars().take(8).collect()
}

fn normalize_epoch_secs(ts: i64) -> i64 {
    if ts > 10_000_000_000 {
        ts / 1000
    } else {
        ts
    }
}

/// Parses ISO-8601 timestamps (`YYYY-MM-DD[ T]HH:MM:SS[.frac][Z|±HH:MM]`) without extra crates.
fn parse_iso8601_to_unix(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 19 {
        return None;
    }
    let sep = s.as_bytes()[10];
    if sep != b'T' && sep != b' ' {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 59 {
        return None;
    }

    let mut tail = &s[19..];
    if let Some(rest) = tail.strip_prefix('.') {
        let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        tail = &rest[digits..];
    }
    let offset_secs: i64 = if tail.is_empty() || tail == "Z" || tail == "z" {
        0
    } else if tail.len() >= 6 && (tail.starts_with('+') || tail.starts_with('-')) {
        let sign = if tail.starts_with('+') { 1 } else { -1 };
        let oh: i64 = tail.get(1..3)?.parse().ok()?;
        let om: i64 = tail.get(4..6)?.parse().ok()?;
        sign * (oh * 3600 + om * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + min * 60 + sec - offset_secs)
}

/// Howard Hinnant's civil-to-days algorithm (days since 1970-01-01).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn loads_and_filters_agy_claude_and_opencode_history_by_exact_project_path() {
        let dir = tempdir().unwrap();
        let proj = dir.path().join("my repo");
        let sibling = dir.path().join("my repo-2");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        let proj_str = proj.canonicalize().unwrap().to_string_lossy().to_string();
        let sibling_str = sibling
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .to_string();
        let proj_uri = format!("file://{}", proj_str.replace(' ', "%20"));
        let sibling_uri = format!("file://{}", sibling_str.replace(' ', "%20"));

        // Antigravity DB
        let agy_db = dir.path().join("conversation_summaries.db");
        let conn = Connection::open(&agy_db).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                preview TEXT NOT NULL DEFAULT '',
                step_count INTEGER NOT NULL DEFAULT 0,
                last_modified_time TEXT NOT NULL,
                workspace_uris TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT '',
                parent_conversation_id TEXT NOT NULL DEFAULT '',
                non_top_level INTEGER NOT NULL DEFAULT 0,
                has_waiting_steps INTEGER NOT NULL DEFAULT 0,
                killed INTEGER NOT NULL DEFAULT 0
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            rusqlite::params![
                "agy-running-1",
                "  Main   task  ",
                "detail preview",
                12,
                "2026-12-30 19:00:00.123456+00:00",
                serde_json::to_string(&vec![&proj_uri]).unwrap(),
                "CASCADE_RUN_STATUS_RUNNING",
                "",
                0,
                0,
                0
            ],
        )
        .unwrap();
        // Empty title -> falls back to preview
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            rusqlite::params![
                "agy-fallback-2",
                "",
                "Preview title fallback",
                0,
                "2026-12-30 17:00:00+00:00",
                serde_json::to_string(&vec![&proj_uri]).unwrap(),
                "CASCADE_RUN_STATUS_IDLE",
                "",
                0,
                0,
                0
            ],
        )
        .unwrap();
        // Subagent row -> excluded
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            rusqlite::params![
                "agy-subagent-3",
                "Subagent",
                "",
                5,
                "2026-12-30 20:00:00+00:00",
                serde_json::to_string(&vec![&proj_uri]).unwrap(),
                "CASCADE_RUN_STATUS_IDLE",
                "agy-running-1",
                1,
                0,
                0
            ],
        )
        .unwrap();
        // Sibling prefix path -> MUST NOT match
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            rusqlite::params![
                "agy-sibling-4",
                "Wrong repo",
                "",
                1,
                "2026-12-30 21:00:00+00:00",
                serde_json::to_string(&vec![&sibling_uri]).unwrap(),
                "CASCADE_RUN_STATUS_IDLE",
                "",
                0,
                0,
                0
            ],
        )
        .unwrap();
        drop(conn);

        // Claude JSONL
        let claude_jsonl = dir.path().join("history.jsonl");
        let mut f = File::create(&claude_jsonl).unwrap();
        writeln!(
            f,
            "{}",
            serde_json::json!({
                "display": "/model",
                "timestamp": 1798653600000i64,
                "project": proj_str,
                "sessionId": "claude-s1"
            })
        )
        .unwrap();
        writeln!(
            f,
            "{}",
            serde_json::json!({
                "display": "Fix Thai rendering",
                "timestamp": 1798653660000i64,
                "project": proj_str,
                "sessionId": "claude-s1"
            })
        )
        .unwrap();
        writeln!(
            f,
            "{}",
            serde_json::json!({
                "display": "Follow up check",
                "timestamp": 1798653720000i64,
                "project": proj_str,
                "sessionId": "claude-s1"
            })
        )
        .unwrap();
        writeln!(
            f,
            "{}",
            serde_json::json!({
                "display": "Sibling prompt",
                "timestamp": 1798653900000i64,
                "project": sibling_str,
                "sessionId": "claude-wrong"
            })
        )
        .unwrap();
        drop(f);

        // OpenCode DB
        let opencode_db = dir.path().join("opencode.db");
        let oc = Connection::open(&opencode_db).unwrap();
        oc.execute_batch(
            "CREATE TABLE session (
                id TEXT PRIMARY KEY,
                parent_id TEXT,
                directory TEXT NOT NULL,
                title TEXT NOT NULL,
                time_updated INTEGER NOT NULL,
                time_archived INTEGER
            );",
        )
        .unwrap();
        oc.execute(
            "INSERT INTO session VALUES (?1, NULL, ?2, ?3, ?4, NULL)",
            rusqlite::params!["ses_ok1", &proj_str, "Refactor parser", 1798655000000i64],
        )
        .unwrap();
        oc.execute(
            "INSERT INTO session VALUES (?1, 'ses_ok1', ?2, 'Child', ?3, NULL)",
            rusqlite::params!["ses_child", &proj_str, 1798656000000i64],
        )
        .unwrap();
        oc.execute(
            "INSERT INTO session VALUES (?1, NULL, ?2, 'Archived', ?3, 1798655500000)",
            rusqlite::params!["ses_arch", &proj_str, 1798655500000i64],
        )
        .unwrap();
        oc.execute(
            "INSERT INTO session VALUES (?1, NULL, ?2, 'Sibling', ?3, NULL)",
            rusqlite::params!["ses_sib", &sibling_str, 1798657000000i64],
        )
        .unwrap();
        drop(oc);

        let agy = load_agy_history(&agy_db, &proj);
        assert_eq!(agy.len(), 2);
        assert_eq!(agy[0].session_id, "agy-running-1");
        assert_eq!(agy[0].title, "Main task");
        assert_eq!(agy[0].preview.as_deref(), Some("detail preview"));
        assert!(agy[0].is_running);
        assert_eq!(agy[0].step_count, Some(12));
        assert_eq!(agy[1].session_id, "agy-fallback-2");
        assert_eq!(agy[1].title, "Preview title fallback");
        assert_eq!(agy[1].preview, None);
        assert_eq!(agy[1].step_count, None);

        let claude = load_claude_history(&claude_jsonl, &proj);
        assert_eq!(claude.len(), 1);
        assert_eq!(claude[0].session_id, "claude-s1");
        assert_eq!(claude[0].title, "Fix Thai rendering");
        assert_eq!(claude[0].preview.as_deref(), Some("Follow up check"));
        assert_eq!(claude[0].step_count, Some(3));
        assert_eq!(claude[0].updated_at_secs, 1_798_653_720);

        let opencode = load_opencode_history(&opencode_db, &proj);
        assert_eq!(opencode.len(), 1);
        assert_eq!(opencode[0].session_id, "ses_ok1");
        assert_eq!(opencode[0].title, "Refactor parser");
    }

    #[test]
    fn parses_iso_utc_timestamps_and_formats_relative_time() {
        assert_eq!(parse_iso8601_to_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso8601_to_unix("2026-12-30 19:00:00.123+00:00"),
            Some(parse_iso8601_to_unix("2026-12-31T02:00:00+07:00").unwrap())
        );
        let now = 1_800_000_000i64;
        assert_eq!(format_relative_time(0, now), "");
        assert_eq!(format_relative_time(now - 20, now), "now");
        assert_eq!(format_relative_time(now - 300, now), "5m");
        assert_eq!(format_relative_time(now - 3 * 3600, now), "3h");
        assert_eq!(format_relative_time(now - 4 * 86_400, now), "4d");
        assert_eq!(format_relative_time(now - 21 * 86_400, now), "3w");
        assert_eq!(format_relative_time(now - 90 * 86_400, now), "3mo");
        assert_eq!(format_relative_time(now - 400 * 86_400, now), "1y");
    }

    #[test]
    fn compact_tab_title_handles_thai_unicode_without_panicking() {
        let short = "ทดสอบแท็บ";
        assert_eq!(compact_tab_title(short), short);
        let long = "ปรับบทสนทนาของระบบให้รองรับภาษาไทยยาวๆมากๆเกินยี่สิบสี่ตัว";
        let out = compact_tab_title(long);
        assert!(out.ends_with("..."));
        assert_eq!(out.chars().count(), 27);
    }
}

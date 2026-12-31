use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRecord {
    pub id: i64,
    pub name: String,
    pub path: PathBuf,
    pub pinned: bool,
    pub default_agent: Option<String>,
    pub created_at: i64,
    pub open_count: i64,
    pub last_opened_at: i64,
    pub last_preview_path: Option<PathBuf>,
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentProfile {
    pub id: &'static str,
    pub label: &'static str,
    pub command: &'static str,
    pub resume_args: &'static [&'static str],
}

pub const DEFAULT_AGENTS: &[AgentProfile] = &[
    AgentProfile {
        id: "claude",
        label: "Claude Code",
        command: "claude",
        resume_args: &["--continue"],
    },
    AgentProfile {
        id: "codex",
        label: "Codex CLI",
        command: "codex",
        resume_args: &["resume", "--last"],
    },
    AgentProfile {
        id: "agy",
        label: "Antigravity",
        command: "agy",
        resume_args: &["--continue"],
    },
    AgentProfile {
        id: "gemini",
        label: "Gemini CLI",
        command: "gemini",
        resume_args: &["--resume", "latest"],
    },
    AgentProfile {
        id: "opencode",
        label: "OpenCode",
        command: "opencode",
        resume_args: &["--continue"],
    },
    AgentProfile {
        id: "shell",
        label: "Plain Shell",
        command: "",
        resume_args: &[],
    },
];

pub fn resolve_agent(id: &str) -> &'static AgentProfile {
    DEFAULT_AGENTS
        .iter()
        .find(|a| a.id == id)
        .unwrap_or(&DEFAULT_AGENTS[0])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    En,
    Th,
}

impl Locale {
    pub fn as_str(self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::Th => "th",
        }
    }

    pub fn from_db(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("th") {
            Locale::Th
        } else {
            Locale::En
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Locale::En => Locale::Th,
            Locale::Th => Locale::En,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlowAnimationMode {
    Off,
    Eco,
    Full,
}

impl GlowAnimationMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Eco => "eco",
            Self::Full => "full",
        }
    }

    pub fn from_db(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "0" | "false" | "off" => Self::Off,
            "1" | "true" | "full" | "orbit" => Self::Full,
            _ => Self::Eco,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    pub default_agent: String,
    pub locale: Locale,
    pub media_volume: f32,
    pub glass_opacity: f32,
    pub glass_gloss: f32,
    pub light_animations: GlowAnimationMode,
    pub preview_word_wrap: bool,
    pub terminal_expanded: bool,
    pub sidebar_width: Option<f32>,
    pub terminal_width: Option<f32>,
    pub window_width: Option<f32>,
    pub window_height: Option<f32>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            default_agent: "claude".to_string(),
            locale: Locale::En,
            media_volume: 0.8,
            glass_opacity: 0.92,
            glass_gloss: 0.55,
            light_animations: GlowAnimationMode::Eco,
            preview_word_wrap: true,
            terminal_expanded: false,
            sidebar_width: None,
            terminal_width: None,
            window_width: None,
            window_height: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedTerminal {
    pub project_id: i64,
    pub agent_id: String,
    pub is_focused: bool,
    pub session_id: Option<String>,
    pub title: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionSnapshot {
    pub selected_project_id: Option<i64>,
    pub last_preview_path: Option<PathBuf>,
    pub terminals: Vec<SavedTerminal>,
}

pub struct StateStore {
    conn: Connection,
}

impl StateStore {
    pub fn default_db_path() -> PathBuf {
        if let Ok(override_path) = std::env::var("REPODECK_DB_PATH") {
            let trimmed = override_path.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".repodeck").join("repodeck.db")
    }

    pub fn open_default() -> rusqlite::Result<Self> {
        Self::open(&Self::default_db_path())
    }

    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|err| rusqlite::Error::ToSqlConversionFailure(Box::new(err)))?;
            }
        }
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> rusqlite::Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                path TEXT NOT NULL UNIQUE,
                pinned INTEGER NOT NULL DEFAULT 0,
                default_agent TEXT,
                created_at INTEGER NOT NULL,
                open_count INTEGER NOT NULL DEFAULT 0,
                last_opened_at INTEGER NOT NULL DEFAULT 0,
                last_preview_path TEXT
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS saved_terminals (
                sort_order INTEGER NOT NULL,
                project_id INTEGER NOT NULL,
                agent_id TEXT NOT NULL,
                is_focused INTEGER NOT NULL DEFAULT 0,
                session_id TEXT,
                title TEXT
            );
            CREATE TABLE IF NOT EXISTS pinned_preview_files (
                project_id INTEGER NOT NULL,
                path TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (project_id, path)
            );",
        )?;
        // Safe additive migration for existing DBs created before session_id / title existed.
        let cols: Vec<String> = {
            let mut stmt = self.conn.prepare("PRAGMA table_info(saved_terminals)")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
            rows.filter_map(Result::ok).collect()
        };
        if !cols.iter().any(|c| c == "session_id") {
            self.conn
                .execute("ALTER TABLE saved_terminals ADD COLUMN session_id TEXT", [])?;
        }
        if !cols.iter().any(|c| c == "title") {
            self.conn
                .execute("ALTER TABLE saved_terminals ADD COLUMN title TEXT", [])?;
        }
        // Safe additive migration for existing DBs created before usage sorting columns existed.
        let proj_cols: Vec<String> = {
            let mut stmt = self.conn.prepare("PRAGMA table_info(projects)")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
            rows.filter_map(Result::ok).collect()
        };
        if !proj_cols.iter().any(|c| c == "open_count") {
            self.conn.execute(
                "ALTER TABLE projects ADD COLUMN open_count INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !proj_cols.iter().any(|c| c == "last_opened_at") {
            self.conn.execute(
                "ALTER TABLE projects ADD COLUMN last_opened_at INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !proj_cols.iter().any(|c| c == "last_preview_path") {
            self.conn
                .execute("ALTER TABLE projects ADD COLUMN last_preview_path TEXT", [])?;
        }
        Ok(())
    }

    pub fn upsert_project(&self, name: &str, path: &Path) -> rusqlite::Result<i64> {
        let path_str = path.to_string_lossy().to_string();
        let now = now_secs();
        self.conn.execute(
            "INSERT INTO projects (name, path, pinned, created_at)
             VALUES (?1, ?2, 0, ?3)
             ON CONFLICT(path) DO UPDATE SET name = excluded.name",
            params![name, path_str, now],
        )?;
        self.conn.query_row(
            "SELECT id FROM projects WHERE path = ?1",
            params![path_str],
            |row| row.get(0),
        )
    }

    pub fn list_projects(&self) -> rusqlite::Result<Vec<ProjectRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, pinned, default_agent, created_at, open_count, last_opened_at, last_preview_path
             FROM projects
             ORDER BY pinned DESC, open_count DESC, last_opened_at DESC, name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let path_str: String = row.get(2)?;
            let pinned_int: i64 = row.get(3)?;
            let preview_str: Option<String> = row.get(8)?;
            Ok(ProjectRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                path: PathBuf::from(path_str),
                pinned: pinned_int != 0,
                default_agent: row.get(4)?,
                created_at: row.get(5)?,
                open_count: row.get(6)?,
                last_opened_at: row.get(7)?,
                last_preview_path: preview_str.filter(|s| !s.is_empty()).map(PathBuf::from),
            })
        })?;
        rows.collect()
    }

    pub fn record_project_open(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE projects
             SET open_count = open_count + 1, last_opened_at = ?1
             WHERE id = ?2",
            params![now_secs(), id],
        )?;
        Ok(())
    }

    pub fn set_project_preview_path(&self, id: i64, path: Option<&Path>) -> rusqlite::Result<()> {
        let val = path.map(|p| p.to_string_lossy().to_string());
        self.conn.execute(
            "UPDATE projects SET last_preview_path = ?1 WHERE id = ?2",
            params![val, id],
        )?;
        Ok(())
    }

    pub fn set_pinned(&self, id: i64, pinned: bool) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE projects SET pinned = ?1 WHERE id = ?2",
            params![if pinned { 1i64 } else { 0i64 }, id],
        )?;
        Ok(())
    }

    pub fn relocate_project(&self, id: i64, new_path: &Path) -> rusqlite::Result<()> {
        let name = new_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| new_path.to_string_lossy().to_string());
        self.conn.execute(
            "UPDATE projects SET name = ?1, path = ?2 WHERE id = ?3",
            params![name, new_path.to_string_lossy().to_string(), id],
        )?;
        Ok(())
    }

    pub fn remove_project(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM pinned_preview_files WHERE project_id = ?1",
            params![id],
        )?;
        self.conn
            .execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn load_pinned_preview_paths(&self, project_id: i64) -> rusqlite::Result<Vec<PathBuf>> {
        let mut stmt = self.conn.prepare(
            "SELECT path FROM pinned_preview_files
             WHERE project_id = ?1
             ORDER BY sort_order ASC, rowid ASC",
        )?;
        let rows = stmt.query_map(params![project_id], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(PathBuf::from(row?));
        }
        Ok(out)
    }

    pub fn save_pinned_preview_paths(
        &self,
        project_id: i64,
        paths: &[PathBuf],
    ) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM pinned_preview_files WHERE project_id = ?1",
            params![project_id],
        )?;
        for (idx, path) in paths.iter().enumerate() {
            tx.execute(
                "INSERT OR IGNORE INTO pinned_preview_files (project_id, path, sort_order)
                 VALUES (?1, ?2, ?3)",
                params![project_id, path.to_string_lossy().to_string(), idx as i64],
            )?;
        }
        tx.commit()
    }

    pub fn get_settings(&self) -> rusqlite::Result<AppSettings> {
        let mut settings = AppSettings::default();
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (key, val) = row?;
            match key.as_str() {
                "default_agent" => settings.default_agent = val,
                "locale" => settings.locale = Locale::from_db(&val),
                "media_volume" => {
                    if let Ok(v) = val.parse::<f32>() {
                        settings.media_volume = v.clamp(0.0, 1.0);
                    }
                }
                "glass_opacity" => {
                    if let Ok(v) = val.parse::<f32>() {
                        settings.glass_opacity = v.clamp(0.20, 1.0);
                    }
                }
                "glass_gloss" => {
                    if let Ok(v) = val.parse::<f32>() {
                        settings.glass_gloss = v.clamp(0.0, 1.0);
                    }
                }
                "light_animations" => {
                    settings.light_animations = GlowAnimationMode::from_db(&val);
                }
                "preview_word_wrap" => {
                    settings.preview_word_wrap = val != "0" && !val.eq_ignore_ascii_case("false");
                }
                "terminal_expanded" => {
                    settings.terminal_expanded = val == "1" || val.eq_ignore_ascii_case("true");
                }
                "sidebar_width" => {
                    settings.sidebar_width = val
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .map(|v| v.clamp(120.0, 900.0));
                }
                "terminal_width" => {
                    settings.terminal_width = val
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .map(|v| v.clamp(240.0, 3000.0));
                }
                "window_width" => {
                    settings.window_width = val
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .map(|v| v.clamp(900.0, 6000.0));
                }
                "window_height" => {
                    settings.window_height = val
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .map(|v| v.clamp(600.0, 4000.0));
                }
                _ => {}
            }
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> rusqlite::Result<()> {
        for (key, value) in [
            ("default_agent", settings.default_agent.clone()),
            ("locale", settings.locale.as_str().to_string()),
            ("media_volume", format!("{:.3}", settings.media_volume)),
            ("glass_opacity", format!("{:.3}", settings.glass_opacity)),
            ("glass_gloss", format!("{:.3}", settings.glass_gloss)),
            (
                "light_animations",
                settings.light_animations.as_str().to_string(),
            ),
            (
                "preview_word_wrap",
                if settings.preview_word_wrap { "1" } else { "0" }.to_string(),
            ),
            (
                "terminal_expanded",
                if settings.terminal_expanded { "1" } else { "0" }.to_string(),
            ),
        ] {
            self.conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        for (key, value) in [
            ("sidebar_width", settings.sidebar_width),
            ("terminal_width", settings.terminal_width),
            ("window_width", settings.window_width),
            ("window_height", settings.window_height),
        ] {
            if let Some(v) = value {
                self.conn.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, format!("{v:.1}")],
                )?;
            } else {
                self.conn
                    .execute("DELETE FROM settings WHERE key = ?1", params![key])?;
            }
        }
        Ok(())
    }

    pub fn load_session_snapshot(&self) -> rusqlite::Result<SessionSnapshot> {
        let mut snap = SessionSnapshot::default();
        let mut stmt = self.conn.prepare(
            "SELECT key, value FROM settings WHERE key IN ('last_project_id', 'last_preview_path')",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (k, v) = row?;
            match k.as_str() {
                "last_project_id" => snap.selected_project_id = v.parse::<i64>().ok(),
                "last_preview_path" if !v.is_empty() => {
                    snap.last_preview_path = Some(PathBuf::from(v))
                }
                _ => {}
            }
        }
        let mut t_stmt = self.conn.prepare(
            "SELECT project_id, agent_id, is_focused, session_id, title FROM saved_terminals ORDER BY sort_order ASC",
        )?;
        let t_rows = t_stmt.query_map([], |row| {
            let focused: i64 = row.get(2)?;
            let sid: Option<String> = row.get(3)?;
            let title: Option<String> = row.get(4)?;
            Ok(SavedTerminal {
                project_id: row.get(0)?,
                agent_id: row.get(1)?,
                is_focused: focused != 0,
                session_id: sid.filter(|s| !s.is_empty()),
                title: title.filter(|s| !s.trim().is_empty()),
            })
        })?;
        for r in t_rows {
            snap.terminals.push(r?);
        }
        Ok(snap)
    }

    pub fn save_session_snapshot(&self, snap: &SessionSnapshot) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        match snap.selected_project_id {
            Some(id) => {
                tx.execute(
                    "INSERT INTO settings (key, value) VALUES ('last_project_id', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![id.to_string()],
                )?;
            }
            None => {
                tx.execute("DELETE FROM settings WHERE key = 'last_project_id'", [])?;
            }
        }
        match &snap.last_preview_path {
            Some(path) => {
                tx.execute(
                    "INSERT INTO settings (key, value) VALUES ('last_preview_path', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![path.to_string_lossy().to_string()],
                )?;
            }
            None => {
                tx.execute("DELETE FROM settings WHERE key = 'last_preview_path'", [])?;
            }
        }
        tx.execute("DELETE FROM saved_terminals", [])?;
        for (idx, term) in snap.terminals.iter().enumerate() {
            tx.execute(
                "INSERT INTO saved_terminals (sort_order, project_id, agent_id, is_focused, session_id, title)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    idx as i64,
                    term.project_id,
                    term.agent_id,
                    if term.is_focused { 1i64 } else { 0i64 },
                    term.session_id,
                    term.title,
                ],
            )?;
        }
        tx.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn crud_pin_relocate_and_settings_persist() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("nested").join("repodeck.db");
        let store = StateStore::open(&db_path).unwrap();

        let id = store
            .upsert_project("RepoDeck", Path::new("/tmp/repodeck"))
            .unwrap();
        let id_again = store
            .upsert_project("RepoDeck", Path::new("/tmp/repodeck"))
            .unwrap();
        assert_eq!(id, id_again);

        store.set_pinned(id, true).unwrap();
        let items = store.list_projects().unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].pinned);

        store
            .relocate_project(id, Path::new("/tmp/repodeck-moved"))
            .unwrap();
        assert_eq!(
            store.list_projects().unwrap()[0].path,
            PathBuf::from("/tmp/repodeck-moved")
        );

        assert!(!AppSettings::default().terminal_expanded);
        let mut settings = AppSettings {
            default_agent: "gemini".into(),
            locale: Locale::Th,
            media_volume: 0.45,
            glass_opacity: 0.72,
            glass_gloss: 0.35,
            light_animations: GlowAnimationMode::Off,
            preview_word_wrap: false,
            terminal_expanded: true,
            sidebar_width: Some(312.5),
            terminal_width: Some(520.0),
            window_width: Some(1440.0),
            window_height: Some(900.0),
        };
        store.save_settings(&settings).unwrap();
        assert_eq!(store.get_settings().unwrap(), settings);

        settings.terminal_expanded = false;
        settings.light_animations = GlowAnimationMode::Full;
        settings.sidebar_width = None;
        settings.terminal_width = None;
        settings.window_width = None;
        settings.window_height = None;
        store.save_settings(&settings).unwrap();
        let reloaded = store.get_settings().unwrap();
        assert!(!reloaded.terminal_expanded);
        assert_eq!(reloaded.light_animations, GlowAnimationMode::Full);
        assert_eq!(reloaded.sidebar_width, None);
        assert_eq!(reloaded.terminal_width, None);
        assert_eq!(reloaded.window_width, None);
        assert_eq!(reloaded.window_height, None);
        assert_eq!(GlowAnimationMode::from_db("0"), GlowAnimationMode::Off);
        assert_eq!(GlowAnimationMode::from_db("1"), GlowAnimationMode::Full);
        assert_eq!(GlowAnimationMode::from_db("eco"), GlowAnimationMode::Eco);

        store.remove_project(id).unwrap();
        assert!(store.list_projects().unwrap().is_empty());
    }

    #[test]
    fn session_snapshot_persists_project_preview_and_terminals() {
        let dir = tempdir().unwrap();
        let store = StateStore::open(&dir.path().join("repodeck.db")).unwrap();
        let snap = SessionSnapshot {
            selected_project_id: Some(42),
            last_preview_path: Some(PathBuf::from("/tmp/demo/src/main.rs")),
            terminals: vec![
                SavedTerminal {
                    project_id: 42,
                    agent_id: "agy".into(),
                    is_focused: false,
                    session_id: Some("37bb058d-9b7b-4b2c-a3bb-2e332c8083ce".into()),
                    title: Some("fix-paste".into()),
                },
                SavedTerminal {
                    project_id: 7,
                    agent_id: "claude".into(),
                    is_focused: true,
                    session_id: Some("11111111-2222-4333-8444-555555555555".into()),
                    title: None,
                },
            ],
        };
        store.save_session_snapshot(&snap).unwrap();
        assert_eq!(store.load_session_snapshot().unwrap(), snap);

        // Verify additive migration on a legacy 4-column saved_terminals DB.
        let legacy_path = dir.path().join("legacy.db");
        {
            let raw = Connection::open(&legacy_path).unwrap();
            raw.execute_batch(
                "CREATE TABLE saved_terminals (
                    sort_order INTEGER NOT NULL,
                    project_id INTEGER NOT NULL,
                    agent_id TEXT NOT NULL,
                    is_focused INTEGER NOT NULL DEFAULT 0
                );
                INSERT INTO saved_terminals VALUES (0, 9, 'agy', 1);",
            )
            .unwrap();
        }
        let migrated = StateStore::open(&legacy_path).unwrap();
        let loaded = migrated.load_session_snapshot().unwrap();
        assert_eq!(loaded.terminals.len(), 1);
        assert_eq!(loaded.terminals[0].project_id, 9);
        assert_eq!(loaded.terminals[0].session_id, None);
        assert_eq!(loaded.terminals[0].title, None);
    }

    #[test]
    fn frequently_opened_projects_sort_to_top_and_legacy_db_migrates() {
        let dir = tempdir().unwrap();
        let store = StateStore::open(&dir.path().join("repodeck.db")).unwrap();
        let alpha = store.upsert_project("Alpha", Path::new("/tmp/a")).unwrap();
        let beta = store.upsert_project("Beta", Path::new("/tmp/b")).unwrap();
        let gamma = store.upsert_project("Gamma", Path::new("/tmp/c")).unwrap();

        // Unused projects stay alphabetical.
        let names = |s: &StateStore| -> Vec<String> {
            s.list_projects()
                .unwrap()
                .into_iter()
                .map(|p| p.name)
                .collect()
        };
        assert_eq!(names(&store), vec!["Alpha", "Beta", "Gamma"]);

        // Frequent opens float Gamma above Beta above Alpha, while pinned still leads.
        store.record_project_open(gamma).unwrap();
        store.record_project_open(gamma).unwrap();
        store.record_project_open(beta).unwrap();
        assert_eq!(names(&store), vec!["Gamma", "Beta", "Alpha"]);
        assert_eq!(store.list_projects().unwrap()[0].open_count, 2);

        store.set_pinned(alpha, true).unwrap();
        assert_eq!(names(&store), vec!["Alpha", "Gamma", "Beta"]);

        // Additive migration on legacy projects table without usage columns.
        let legacy_path = dir.path().join("legacy_proj.db");
        {
            let raw = Connection::open(&legacy_path).unwrap();
            raw.execute_batch(
                "CREATE TABLE projects (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    path TEXT NOT NULL UNIQUE,
                    pinned INTEGER NOT NULL DEFAULT 0,
                    default_agent TEXT,
                    created_at INTEGER NOT NULL
                );
                INSERT INTO projects (name, path, pinned, created_at) VALUES ('Old', '/tmp/old', 0, 1);",
            )
            .unwrap();
        }
        let migrated = StateStore::open(&legacy_path).unwrap();
        let rows = migrated.list_projects().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].open_count, 0);
        assert_eq!(rows[0].last_opened_at, 0);
        assert_eq!(rows[0].last_preview_path, None);
    }

    #[test]
    fn project_preview_path_persists_independently_per_project() {
        let dir = tempdir().unwrap();
        let store = StateStore::open(&dir.path().join("repodeck.db")).unwrap();
        let a = store.upsert_project("A", Path::new("/tmp/a")).unwrap();
        let b = store.upsert_project("B", Path::new("/tmp/b")).unwrap();

        let preview_a = Path::new("/tmp/a/README.md");
        store.set_project_preview_path(a, Some(preview_a)).unwrap();

        let find_preview = |id: i64| {
            store
                .list_projects()
                .unwrap()
                .into_iter()
                .find(|p| p.id == id)
                .unwrap()
                .last_preview_path
        };
        assert_eq!(find_preview(a), Some(preview_a.to_path_buf()));
        assert_eq!(find_preview(b), None);

        store.set_project_preview_path(a, None).unwrap();
        assert_eq!(find_preview(a), None);
    }

    #[test]
    fn pinned_preview_paths_persist_and_remove_cleanly() {
        let dir = tempdir().unwrap();
        let store = StateStore::open(&dir.path().join("repodeck.db")).unwrap();
        let a = store.upsert_project("A", Path::new("/tmp/a")).unwrap();
        let b = store.upsert_project("B", Path::new("/tmp/b")).unwrap();

        let p1 = PathBuf::from("/tmp/a/one.rs");
        let p2 = PathBuf::from("/tmp/a/two.md");
        store
            .save_pinned_preview_paths(a, &[p1.clone(), p2.clone(), p1.clone()])
            .unwrap();
        assert_eq!(
            store.load_pinned_preview_paths(a).unwrap(),
            vec![p1.clone(), p2.clone()]
        );
        assert!(store.load_pinned_preview_paths(b).unwrap().is_empty());

        store.remove_project(a).unwrap();
        assert!(store.load_pinned_preview_paths(a).unwrap().is_empty());
    }
}

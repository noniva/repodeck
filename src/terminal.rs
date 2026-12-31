use crate::state::resolve_agent;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Write};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_ROWS: u16 = 28;
pub const DEFAULT_COLS: u16 = 100;
pub const RUNNING_QUIET_WINDOW: Duration = Duration::from_secs(10);
const SCROLLBACK_LINES: usize = 4096;
const SYNC_BEGIN: &[u8] = b"\x1b[?2026h";
const SYNC_END: &[u8] = b"\x1b[?2026l";
const SYNC_MAX_BYTES: usize = 262_144;
const SYNC_MAX_AGE: Duration = Duration::from_millis(200);

#[derive(Default)]
struct SyncUpdateBuffer {
    in_sync: bool,
    started_at: Option<Instant>,
    buf: Vec<u8>,
}

impl SyncUpdateBuffer {
    fn feed(&mut self, bytes: &[u8], now: Instant, mut on_flush: impl FnMut(&[u8])) {
        self.buf.extend_from_slice(bytes);
        self.drain(now, &mut on_flush);
    }

    fn flush_if_stale(&mut self, now: Instant, mut on_flush: impl FnMut(&[u8])) {
        if self.in_sync
            && !self.buf.is_empty()
            && self
                .started_at
                .is_some_and(|t| now.duration_since(t) >= SYNC_MAX_AGE)
        {
            let data = std::mem::take(&mut self.buf);
            self.in_sync = false;
            self.started_at = None;
            on_flush(&data);
        }
    }

    fn flush_all(&mut self, mut on_flush: impl FnMut(&[u8])) {
        if !self.buf.is_empty() {
            let data = std::mem::take(&mut self.buf);
            on_flush(&data);
        }
        self.in_sync = false;
        self.started_at = None;
    }

    fn drain(&mut self, now: Instant, on_flush: &mut impl FnMut(&[u8])) {
        loop {
            if !self.in_sync {
                if let Some(pos) = find_subslice(&self.buf, SYNC_BEGIN) {
                    if pos > 0 {
                        on_flush(&self.buf[..pos]);
                    }
                    self.buf.drain(..pos + SYNC_BEGIN.len());
                    self.in_sync = true;
                    self.started_at = Some(now);
                } else {
                    let keep = partial_prefix_len(&self.buf, SYNC_BEGIN);
                    let emit = self.buf.len() - keep;
                    if emit > 0 {
                        on_flush(&self.buf[..emit]);
                        self.buf.drain(..emit);
                    }
                    break;
                }
            } else if let Some(pos) = find_subslice(&self.buf, SYNC_END) {
                if pos > 0 {
                    on_flush(&self.buf[..pos]);
                }
                self.buf.drain(..pos + SYNC_END.len());
                self.in_sync = false;
                self.started_at = None;
            } else {
                let over_cap = self.buf.len() > SYNC_MAX_BYTES;
                let timed_out = self
                    .started_at
                    .is_some_and(|t| now.duration_since(t) >= SYNC_MAX_AGE);
                if over_cap || timed_out {
                    on_flush(&self.buf);
                    self.buf.clear();
                    self.in_sync = false;
                    self.started_at = None;
                }
                break;
            }
        }
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn partial_prefix_len(buf: &[u8], pattern: &[u8]) -> usize {
    let max_k = buf.len().min(pattern.len().saturating_sub(1));
    for k in (1..=max_k).rev() {
        if buf[buf.len() - k..] == pattern[..k] {
            return k;
        }
    }
    0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentActivity {
    Running,
    Waiting,
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectRunState {
    None,
    Running,
    Waiting,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockStatus {
    None,
    Running,
    Waiting,
    AllDone,
}

pub enum TerminalEvent {
    Output(Vec<u8>),
    Exited(Option<i32>),
}

pub struct TerminalCallbacks {
    writer: mpsc::Sender<Vec<u8>>,
}

impl vt100::Callbacks for TerminalCallbacks {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if i1.is_some() || i2.is_some() {
            return;
        }
        let p0 = params
            .first()
            .and_then(|s| s.first())
            .copied()
            .unwrap_or(0);
        match c {
            'n' if p0 == 6 => {
                let (r, col) = screen.cursor_position();
                let reply = format!("\x1b[{};{}R", r + 1, col + 1);
                let _ = self.writer.send(reply.into_bytes());
            }
            'n' if p0 == 5 => {
                let _ = self.writer.send(b"\x1b[0n".to_vec());
            }
            'c' if p0 == 0 => {
                let _ = self.writer.send(b"\x1b[?62;22c".to_vec());
            }
            _ => {}
        }
    }
}

/// Rewrites bare CSI s/u (SCOSC/SCORC) to DEC ESC 7/8 because vt100 0.18.1 ignores CSI s/u.
#[derive(Default)]
struct AnsiNormalizer {
    tail: Vec<u8>,
}

impl AnsiNormalizer {
    fn feed(&mut self, bytes: &[u8], out: &mut Vec<u8>) {
        let mut combined;
        let input: &[u8] = if self.tail.is_empty() {
            bytes
        } else {
            combined = Vec::with_capacity(self.tail.len() + bytes.len());
            combined.extend_from_slice(&self.tail);
            combined.extend_from_slice(bytes);
            self.tail.clear();
            &combined
        };

        out.clear();
        out.reserve(input.len());
        let mut i = 0;
        while i < input.len() {
            if input[i] == 0x1b {
                let rem = input.len() - i;
                if rem == 1 {
                    self.tail.push(0x1b);
                    break;
                }
                if input[i + 1] == b'[' {
                    if rem == 2 {
                        self.tail.extend_from_slice(&input[i..]);
                        break;
                    }
                    match input[i + 2] {
                        b's' => {
                            out.extend_from_slice(b"\x1b7");
                            i += 3;
                            continue;
                        }
                        b'u' => {
                            out.extend_from_slice(b"\x1b8");
                            i += 3;
                            continue;
                        }
                        _ => {}
                    }
                }
            }
            out.push(input[i]);
            i += 1;
        }
    }

    fn flush(&mut self, out: &mut Vec<u8>) {
        out.clear();
        if !self.tail.is_empty() {
            out.extend_from_slice(&self.tail);
            self.tail.clear();
        }
    }
}

pub struct TerminalSession {
    pub id: u64,
    pub project_id: i64,
    pub project_name: String,
    pub project_path: PathBuf,
    pub agent_id: String,
    pub agent_label: String,
    pub external_session_id: Option<String>,
    pub custom_title: Option<String>,
    pub has_unread_output: bool,
    pub last_output_at: Option<Instant>,
    /// Ground-truth activity state from agent metadata (e.g. `agy` conversation_summaries.db).
    pub agent_state: Option<AgentActivity>,
    known_agy_ids: HashSet<String>,
    pub alive: bool,
    pub exit_code: Option<i32>,
    pub parser: vt100::Parser<TerminalCallbacks>,
    sync_buf: SyncUpdateBuffer,
    ansi_norm: AnsiNormalizer,
    pending_restore_size: Option<(u16, u16, Instant)>,
    writer: mpsc::Sender<Vec<u8>>,
    master: Box<dyn MasterPty + Send>,
    child: Option<Box<dyn Child + Send>>,
    rx: mpsc::Receiver<TerminalEvent>,
}

#[derive(Default)]
pub struct TerminalManager {
    next_id: u64,
    pub sessions: Vec<TerminalSession>,
}

fn is_meaningful_terminal_output(bytes: &[u8]) -> bool {
    #[derive(Clone, Copy)]
    enum State {
        Ground,
        Esc,
        Csi,
        Osc,
    }
    let mut state = State::Ground;
    let mut visible = 0usize;
    for &b in bytes {
        match state {
            State::Ground => {
                if b == 0x1b {
                    state = State::Esc;
                } else if b > b' ' && b != 0x7f {
                    visible += 1;
                    if visible >= 2 {
                        return true;
                    }
                }
            }
            State::Esc => {
                state = match b {
                    b'[' => State::Csi,
                    b']' => State::Osc,
                    0x40..=0x7E => State::Ground,
                    _ => State::Esc,
                };
            }
            State::Csi => {
                if (0x40..=0x7E).contains(&b) {
                    state = State::Ground;
                }
            }
            State::Osc => {
                if b == 0x07 || b == b'\\' {
                    state = State::Ground;
                }
            }
        }
    }
    false
}

fn nz(val: u16) -> NonZeroU16 {
    NonZeroU16::new(val.max(1)).unwrap_or(NonZeroU16::MIN)
}

fn generate_uuid_v4() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut h1 = std::collections::hash_map::RandomState::new().build_hasher();
    h1.write_u64(nanos ^ seq);
    let hi = h1.finish();
    let mut h2 = std::collections::hash_map::RandomState::new().build_hasher();
    h2.write_u64(hi ^ (seq.wrapping_mul(0x9e37_79b9_7f4a_7c15)));
    let lo = h2.finish();
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi.to_be_bytes());
    b[8..].copy_from_slice(&lo.to_be_bytes());
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub(crate) fn is_safe_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn agy_cli_root() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".gemini").join("antigravity-cli"))
}

fn snapshot_agy_conversation_ids(conv_dir: &Path) -> HashSet<String> {
    let Ok(entries) = std::fs::read_dir(conv_dir) else {
        return HashSet::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("db") {
                p.file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| is_safe_session_id(s))
                    .map(|s| s.to_string())
            } else {
                None
            }
        })
        .collect()
}

fn detect_new_agy_conversation_id(
    conv_dir: &Path,
    summaries_db: &Path,
    known_ids: &HashSet<String>,
    claimed_ids: &HashSet<String>,
    project_path: &Path,
) -> Option<String> {
    let current = snapshot_agy_conversation_ids(conv_dir);
    let mut new_ids: Vec<(SystemTime, String)> = current
        .into_iter()
        .filter(|id| !known_ids.contains(id) && !claimed_ids.contains(id))
        .map(|id| {
            let mtime = std::fs::metadata(conv_dir.join(format!("{id}.db")))
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            (mtime, id)
        })
        .collect();
    if new_ids.is_empty() {
        return None;
    }
    new_ids.sort_by(|a, b| b.0.cmp(&a.0));

    let norm_proj = project_path
        .canonicalize()
        .unwrap_or_else(|_| project_path.to_path_buf())
        .to_string_lossy()
        .to_string();

    if let Ok(conn) = Connection::open_with_flags(summaries_db, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        for (_, id) in &new_ids {
            let row = conn.query_row(
                "SELECT workspace_uris, parent_conversation_id, non_top_level
                 FROM conversation_summaries WHERE conversation_id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            );
            if let Ok((uris, parent, non_top)) = row {
                if !parent.is_empty() || non_top != 0 {
                    continue;
                }
                if uris.contains(&norm_proj)
                    || uris.contains(project_path.to_string_lossy().as_ref())
                {
                    return Some(id.clone());
                }
            }
        }
    }
    // Wait for conversation_summaries.db to record the row rather than guessing,
    // which could otherwise claim a sibling subagent DB created seconds earlier.
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AgySessionStatus {
    Busy,
    Waiting,
    Idle,
    InvalidSubagent,
}

fn read_agy_status_map(
    summaries_db: &Path,
    session_ids: &[&str],
) -> HashMap<String, AgySessionStatus> {
    let mut out = HashMap::new();
    let Ok(conn) = Connection::open_with_flags(summaries_db, OpenFlags::SQLITE_OPEN_READ_ONLY)
    else {
        return out;
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT status, has_waiting_steps, killed, parent_conversation_id, non_top_level
         FROM conversation_summaries WHERE conversation_id = ?1",
    ) else {
        return out;
    };
    for &id in session_ids {
        if let Ok((status, has_waiting_steps, killed, parent, non_top)) =
            stmt.query_row([id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })
        {
            if !parent.is_empty() || non_top != 0 {
                out.insert(id.to_string(), AgySessionStatus::InvalidSubagent);
                continue;
            }
            if killed != 0 {
                out.insert(id.to_string(), AgySessionStatus::Idle);
                continue;
            }
            if has_waiting_steps != 0 {
                out.insert(id.to_string(), AgySessionStatus::Waiting);
                continue;
            }
            // Parent can sit at IDLE/RUNNING while a descendant subagent waits on user approval.
            let has_waiting_descendant = conn
                .query_row(
                    "WITH RECURSIVE descendants(id) AS (
                        SELECT conversation_id FROM conversation_summaries
                        WHERE parent_conversation_id = ?1 AND killed = 0
                        UNION
                        SELECT c.conversation_id FROM conversation_summaries c
                        JOIN descendants d ON c.parent_conversation_id = d.id
                        WHERE c.killed = 0
                    )
                    SELECT 1 FROM descendants d
                    JOIN conversation_summaries c ON c.conversation_id = d.id
                    WHERE c.has_waiting_steps != 0
                    LIMIT 1",
                    [id],
                    |_| Ok(()),
                )
                .is_ok();
            if has_waiting_descendant {
                out.insert(id.to_string(), AgySessionStatus::Waiting);
                continue;
            }
            let mut busy = matches!(
                status.as_str(),
                "CASCADE_RUN_STATUS_RUNNING"
                    | "CASCADE_RUN_STATUS_BUSY"
                    | "CASCADE_RUN_STATUS_CANCELING"
            );
            if !busy {
                let has_busy_descendant = conn
                    .query_row(
                        "WITH RECURSIVE descendants(id) AS (
                            SELECT conversation_id FROM conversation_summaries
                            WHERE parent_conversation_id = ?1 AND killed = 0
                            UNION
                            SELECT c.conversation_id FROM conversation_summaries c
                            JOIN descendants d ON c.parent_conversation_id = d.id
                            WHERE c.killed = 0
                        )
                        SELECT 1 FROM descendants d
                        JOIN conversation_summaries c ON c.conversation_id = d.id
                        WHERE c.status IN (
                            'CASCADE_RUN_STATUS_RUNNING',
                            'CASCADE_RUN_STATUS_BUSY',
                            'CASCADE_RUN_STATUS_CANCELING'
                        )
                        LIMIT 1",
                        [id],
                        |_| Ok(()),
                    )
                    .is_ok();
                busy = has_busy_descendant;
            }
            out.insert(
                id.to_string(),
                if busy {
                    AgySessionStatus::Busy
                } else {
                    AgySessionStatus::Idle
                },
            );
        }
    }
    out
}

/// Tail-screen heuristic for non-`agy` AI CLIs when output goes quiet on an approval prompt.
pub(crate) fn screen_looks_waiting_for_input(screen_text: &str) -> bool {
    const PATTERNS: &[&str] = &[
        "do you want to proceed",
        "allow once",
        "allow always",
        "approve this",
        "esc to cancel",
        "(y/n)",
        "[y/n]",
        "yes, allow",
    ];
    let tail: Vec<String> = screen_text
        .lines()
        .rev()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(6)
        .map(|l| l.to_ascii_lowercase())
        .collect();
    tail.iter().any(|line| PATTERNS.iter().any(|p| line.contains(p)))
}

fn build_shell_command(
    cwd: &Path,
    agent_id: &str,
    agent_command: &str,
    resume_args: &[&str],
    explicit_session_id: Option<&str>,
    is_resume: bool,
) -> CommandBuilder {
    let valid_sid = explicit_session_id.filter(|s| is_safe_session_id(s));
    let primary_args: Vec<String> = match (is_resume, valid_sid, agent_id) {
        (true, Some(sid), "agy" | "claude") => vec!["--resume".into(), sid.into()],
        (true, Some(sid), "opencode") => vec!["--session".into(), sid.into()],
        (false, Some(sid), "claude") => vec!["--session-id".into(), sid.into()],
        (true, _, _) => resume_args.iter().map(|s| (*s).to_string()).collect(),
        _ => Vec::new(),
    };
    let primary_joined = primary_args.join(" ");
    // Claude: if the saved session was never written, start it fresh under the SAME id instead of
    // --continue, which would grab whichever conversation another tab used last.
    let fallback_continue = match (is_resume, valid_sid, agent_id) {
        (true, Some(sid), "claude") => format!("--session-id {sid}"),
        (true, Some(_), _) if !resume_args.is_empty() => resume_args.join(" "),
        _ => String::new(),
    };

    #[cfg(windows)]
    {
        let mut cmd = CommandBuilder::new("powershell.exe");
        cmd.arg("-NoLogo");
        if !agent_command.is_empty() {
            let launch = if primary_joined.is_empty() {
                format!("& '{agent_command}'")
            } else if !fallback_continue.is_empty() {
                format!(
                    "& '{agent_command}' {primary_joined}; if ($LASTEXITCODE -eq 1) {{ & '{agent_command}' {fallback_continue}; if ($LASTEXITCODE -eq 1) {{ & '{agent_command}' }} }}"
                )
            } else {
                format!(
                    "& '{agent_command}' {primary_joined}; if ($LASTEXITCODE -eq 1) {{ & '{agent_command}' }}"
                )
            };
            let script = format!(
                "if (Get-Command '{0}' -ErrorAction SilentlyContinue) {{ {1} }} else {{ Write-Host \"[RepoDeck] Command '{0}' not found; falling back to shell.\" }}",
                agent_command, launch
            );
            cmd.arg("-NoExit");
            cmd.arg("-Command");
            cmd.arg(script);
        }
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("CLICOLOR", "1");
        cmd
    }
    #[cfg(not(windows))]
    {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        let mut cmd = CommandBuilder::new(&shell);
        if !agent_command.is_empty() {
            let launch = if primary_joined.is_empty() {
                format!("exec '{agent_command}'")
            } else if !fallback_continue.is_empty() {
                format!(
                    "'{agent_command}' {primary_joined}; st=$?; if [ $st -eq 1 ]; then '{agent_command}' {fallback_continue}; st=$?; if [ $st -eq 1 ]; then exec '{agent_command}'; fi; fi"
                )
            } else {
                format!(
                    "'{agent_command}' {primary_joined}; st=$?; if [ $st -eq 1 ]; then exec '{agent_command}'; fi"
                )
            };
            let script = format!(
                "if command -v '{0}' >/dev/null 2>&1; then {1}; else echo \"[RepoDeck] Command '{0}' not found; falling back to shell.\"; exec '{2}' -l; fi",
                agent_command, launch, shell
            );
            cmd.arg("-lc");
            cmd.arg(script);
        } else {
            cmd.arg("-l");
        }
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("CLICOLOR", "1");
        let has_utf8_lang = std::env::var("LANG").ok().is_some_and(|v| {
            let up = v.to_ascii_uppercase();
            up.contains("UTF-8") || up.contains("UTF8")
        });
        if !has_utf8_lang {
            cmd.env("LANG", "en_US.UTF-8");
        }
        let has_utf8_ctype = std::env::var("LC_CTYPE").ok().is_some_and(|v| {
            let up = v.to_ascii_uppercase();
            up.contains("UTF-8") || up.contains("UTF8")
        });
        if !has_utf8_ctype {
            #[cfg(target_os = "macos")]
            cmd.env("LC_CTYPE", "UTF-8");
            #[cfg(not(target_os = "macos"))]
            cmd.env("LC_CTYPE", "en_US.UTF-8");
        }
        cmd
    }
}

impl TerminalSession {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        id: u64,
        project_id: i64,
        project_name: &str,
        project_path: &Path,
        agent_id: &str,
        resume: bool,
        resume_session_id: Option<&str>,
        ctx: Option<egui::Context>,
    ) -> io::Result<Self> {
        let profile = resolve_agent(agent_id);
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: DEFAULT_ROWS,
                cols: DEFAULT_COLS,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| io::Error::other(e.to_string()))?;

        // Snapshot existing conversations even on --resume so idle rebind never hijacks older DBs.
        let known_agy_ids = if profile.id == "agy" {
            agy_cli_root()
                .map(|r| snapshot_agy_conversation_ids(&r.join("conversations")))
                .unwrap_or_default()
        } else {
            HashSet::new()
        };

        let external_session_id = match (resume, resume_session_id, profile.id) {
            (_, Some(sid), _) if is_safe_session_id(sid) => Some(sid.to_string()),
            (false, None, "claude") => Some(generate_uuid_v4()),
            _ => None,
        };

        let cmd = build_shell_command(
            project_path,
            profile.id,
            profile.command,
            profile.resume_args,
            external_session_id.as_deref(),
            resume,
        );
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| io::Error::other(e.to_string()))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| io::Error::other(e.to_string()))?;
        let mut pty_writer = pair
            .master
            .take_writer()
            .map_err(|e| io::Error::other(e.to_string()))?;
        // Writes go through a thread: a child not reading stdin would otherwise block the UI on a full PTY buffer.
        let (writer, write_rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for bytes in write_rx {
                if pty_writer
                    .write_all(&bytes)
                    .and_then(|_| pty_writer.flush())
                    .is_err()
                {
                    break;
                }
            }
        });

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 32_768];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        let _ = tx.send(TerminalEvent::Exited(None));
                        if let Some(c) = &ctx {
                            c.request_repaint();
                        }
                        break;
                    }
                    Ok(n) => {
                        if tx.send(TerminalEvent::Output(buf[..n].to_vec())).is_err() {
                            break;
                        }
                        if let Some(c) = &ctx {
                            c.request_repaint();
                        }
                    }
                    Err(_) => {
                        let _ = tx.send(TerminalEvent::Exited(None));
                        if let Some(c) = &ctx {
                            c.request_repaint();
                        }
                        break;
                    }
                }
            }
        });

        Ok(Self {
            id,
            project_id,
            project_name: project_name.to_string(),
            project_path: project_path.to_path_buf(),
            agent_id: profile.id.to_string(),
            agent_label: profile.label.to_string(),
            external_session_id,
            custom_title: None,
            has_unread_output: false,
            last_output_at: None,
            agent_state: None,
            known_agy_ids,
            alive: true,
            exit_code: None,
            parser: vt100::Parser::new_with_callbacks(
                nz(DEFAULT_ROWS),
                nz(DEFAULT_COLS),
                SCROLLBACK_LINES,
                TerminalCallbacks {
                    writer: writer.clone(),
                },
            ),
            sync_buf: SyncUpdateBuffer::default(),
            ansi_norm: AnsiNormalizer::default(),
            pending_restore_size: None,
            writer,
            master: pair.master,
            child: Some(child),
            rx,
        })
    }

    pub fn in_sync_update(&self) -> bool {
        self.sync_buf.in_sync
    }

    pub fn poll(&mut self) {
        let now = Instant::now();
        if let Some((r, c, at)) = self.pending_restore_size {
            if now >= at {
                self.pending_restore_size = None;
                self.apply_size(r, c);
            }
        }
        let mut norm_buf = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            match event {
                TerminalEvent::Output(bytes) => {
                    // Hold DECSET 2026 synchronized-update frames until END arrives so the
                    // cursor never flashes at intermediate spinner/output coordinates mid-redraw.
                    let parser = &mut self.parser;
                    let ansi_norm = &mut self.ansi_norm;
                    self.sync_buf.feed(&bytes, now, |chunk| {
                        ansi_norm.feed(chunk, &mut norm_buf);
                        if !norm_buf.is_empty() {
                            parser.process(&norm_buf);
                        }
                    });
                    // Ignore tiny ANSI cursor/title ticks so idle TUI tabs don't all light up unread.
                    if is_meaningful_terminal_output(&bytes) {
                        self.has_unread_output = true;
                        self.last_output_at = Some(now);
                    }
                }
                TerminalEvent::Exited(code) => {
                    let parser = &mut self.parser;
                    let ansi_norm = &mut self.ansi_norm;
                    self.sync_buf.flush_all(|chunk| {
                        ansi_norm.feed(chunk, &mut norm_buf);
                        if !norm_buf.is_empty() {
                            parser.process(&norm_buf);
                        }
                    });
                    ansi_norm.flush(&mut norm_buf);
                    if !norm_buf.is_empty() {
                        parser.process(&norm_buf);
                    }
                    self.alive = false;
                    self.exit_code = self
                        .child
                        .as_mut()
                        .and_then(|c| c.try_wait().ok().flatten())
                        .map(|s| s.exit_code() as i32)
                        .or(code);
                }
            }
        }
        let parser = &mut self.parser;
        let ansi_norm = &mut self.ansi_norm;
        self.sync_buf.flush_if_stale(now, |chunk| {
            ansi_norm.feed(chunk, &mut norm_buf);
            if !norm_buf.is_empty() {
                parser.process(&norm_buf);
            }
        });
        if self.alive {
            if let Some(Ok(Some(status))) = self.child.as_mut().map(|c| c.try_wait()) {
                let parser = &mut self.parser;
                let ansi_norm = &mut self.ansi_norm;
                self.sync_buf.flush_all(|chunk| {
                    ansi_norm.feed(chunk, &mut norm_buf);
                    if !norm_buf.is_empty() {
                        parser.process(&norm_buf);
                    }
                });
                ansi_norm.flush(&mut norm_buf);
                if !norm_buf.is_empty() {
                    parser.process(&norm_buf);
                }
                self.alive = false;
                self.exit_code = Some(status.exit_code() as i32);
            }
        }
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        if !self.alive {
            return Ok(());
        }
        self.writer
            .send(bytes.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "PTY writer closed"))
    }

    pub fn has_pending_resize(&self) -> bool {
        self.pending_restore_size.is_some()
    }

    pub fn force_redraw(&mut self) {
        if !self.alive {
            return;
        }
        let mut norm_buf = Vec::new();
        let parser = &mut self.parser;
        let ansi_norm = &mut self.ansi_norm;
        self.sync_buf.flush_all(|chunk| {
            ansi_norm.feed(chunk, &mut norm_buf);
            if !norm_buf.is_empty() {
                parser.process(&norm_buf);
            }
        });
        ansi_norm.flush(&mut norm_buf);
        if !norm_buf.is_empty() {
            parser.process(&norm_buf);
        }
        parser.screen_mut().set_scrollback(0);
        let (rows, cols) = if let Some((r, c, _)) = self.pending_restore_size {
            (r, c)
        } else {
            let (r, c) = parser.screen().size();
            (r.get(), c.get())
        };
        // Nudge by 1 column and restore 60ms later so TUIs receive a real SIGWINCH redraw.
        self.apply_size(rows, nudged_cols(cols));
        self.pending_restore_size = Some((rows, cols, Instant::now() + Duration::from_millis(60)));
    }

    fn apply_size(&mut self, rows: u16, cols: u16) {
        let r = nz(rows);
        let c = nz(cols);
        let current = self.parser.screen().size();
        if current == (r, c) {
            return;
        }
        self.parser.screen_mut().set_size(r, c);
        let _ = self.master.resize(PtySize {
            rows: r.get(),
            cols: c.get(),
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        if let Some((tr, tc, _)) = self.pending_restore_size.as_mut() {
            *tr = rows;
            *tc = cols;
            return;
        }
        self.apply_size(rows, cols);
    }
}

fn nudged_cols(cols: u16) -> u16 {
    if cols > 20 {
        cols - 1
    } else {
        cols.saturating_add(1)
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        // The shell is the PTY session leader, so its pid is the process-group id: hang up the
        // whole group so agent subprocesses die too, not just the shell.
        #[cfg(unix)]
        if let Some(pid) = child.process_id() {
            unsafe {
                libc::killpg(pid as libc::pid_t, libc::SIGHUP);
            }
        }
        // portable-pty's kill() polls/sleeps up to ~200ms; keep that off the UI thread.
        std::thread::spawn(move || {
            let _ = child.kill();
            // SIGKILL stragglers that ignore SIGHUP; safe before wait() since the unreaped
            // shell keeps its pid/pgid from being reused.
            #[cfg(unix)]
            if let Some(pid) = child.process_id() {
                unsafe {
                    libc::killpg(pid as libc::pid_t, libc::SIGKILL);
                }
            }
            let _ = child.wait();
        });
    }
}

impl TerminalManager {
    pub fn spawn_session(
        &mut self,
        project_id: i64,
        project_name: &str,
        project_path: &Path,
        agent_id: &str,
        ctx: Option<egui::Context>,
    ) -> io::Result<u64> {
        self.spawn_session_with_resume(
            project_id,
            project_name,
            project_path,
            agent_id,
            false,
            None,
            ctx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_session_with_resume(
        &mut self,
        project_id: i64,
        project_name: &str,
        project_path: &Path,
        agent_id: &str,
        resume: bool,
        resume_session_id: Option<&str>,
        ctx: Option<egui::Context>,
    ) -> io::Result<u64> {
        self.next_id += 1;
        let id = self.next_id;
        let session = TerminalSession::spawn(
            id,
            project_id,
            project_name,
            project_path,
            agent_id,
            resume,
            resume_session_id,
            ctx,
        )?;
        self.sessions.push(session);
        Ok(id)
    }

    pub fn detect_new_session_ids(&mut self) -> bool {
        let Some(root) = agy_cli_root() else {
            return false;
        };
        self.detect_new_session_ids_at(
            &root.join("conversations"),
            &root.join("conversation_summaries.db"),
        )
    }

    fn detect_new_session_ids_at(&mut self, conv_dir: &Path, summaries_db: &Path) -> bool {
        let mut agy_counts: HashMap<i64, usize> = HashMap::new();
        for s in &self.sessions {
            if s.alive && s.agent_id == "agy" {
                *agy_counts.entry(s.project_id).or_default() += 1;
            }
        }
        let mut claimed: HashSet<String> = self
            .sessions
            .iter()
            .filter_map(|s| s.external_session_id.clone())
            .collect();
        let mut changed = false;
        for sess in &mut self.sessions {
            if !sess.alive || sess.agent_id != "agy" {
                continue;
            }
            let can_rebind = sess.external_session_id.is_some()
                && sess.agent_state == Some(AgentActivity::Idle)
                && agy_counts.get(&sess.project_id).copied() == Some(1);
            if sess.external_session_id.is_some() && !can_rebind {
                continue;
            }
            if let Some(found) = detect_new_agy_conversation_id(
                conv_dir,
                summaries_db,
                &sess.known_agy_ids,
                &claimed,
                &sess.project_path,
            ) {
                if let Some(old) = sess.external_session_id.replace(found.clone()) {
                    sess.known_agy_ids.insert(old);
                    sess.agent_state = None;
                }
                claimed.insert(found);
                changed = true;
            }
        }
        changed
    }

    pub fn refresh_agent_statuses(&mut self) -> bool {
        let agy_ids: Vec<String> = self
            .sessions
            .iter()
            .filter(|s| s.alive && s.agent_id == "agy")
            .filter_map(|s| s.external_session_id.clone())
            .collect();
        if agy_ids.is_empty() {
            return false;
        }
        let Some(root) = agy_cli_root() else {
            return false;
        };
        let refs: Vec<&str> = agy_ids.iter().map(String::as_str).collect();
        let status_map = read_agy_status_map(&root.join("conversation_summaries.db"), &refs);
        let mut session_id_cleared = false;
        for sess in &mut self.sessions {
            if sess.alive && sess.agent_id == "agy" {
                if let Some(sid) = sess.external_session_id.as_deref() {
                    if let Some(&status) = status_map.get(sid) {
                        match status {
                            AgySessionStatus::Busy => {
                                sess.agent_state = Some(AgentActivity::Running);
                            }
                            AgySessionStatus::Waiting => {
                                sess.agent_state = Some(AgentActivity::Waiting);
                            }
                            AgySessionStatus::Idle => {
                                sess.agent_state = Some(AgentActivity::Idle);
                            }
                            AgySessionStatus::InvalidSubagent => {
                                // Heal tabs that previously latched onto a subagent conversation DB.
                                sess.external_session_id = None;
                                sess.agent_state = None;
                                session_id_cleared = true;
                            }
                        }
                    }
                }
            }
        }
        session_id_cleared
    }

    pub fn poll_all(&mut self) {
        for session in &mut self.sessions {
            session.poll();
        }
    }

    pub fn get(&self, id: u64) -> Option<&TerminalSession> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut TerminalSession> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn count_live_for_project(&self, project_id: i64) -> usize {
        self.sessions
            .iter()
            .filter(|s| s.project_id == project_id && s.alive)
            .count()
    }

    pub fn project_run_state(&self, project_id: i64, now: Instant) -> ProjectRunState {
        let mut any_running = false;
        let mut any_done_or_exited = false;
        for s in &self.sessions {
            if s.project_id != project_id {
                continue;
            }
            if !s.alive {
                any_done_or_exited = true;
                continue;
            }
            match s.agent_state {
                Some(AgentActivity::Waiting) => return ProjectRunState::Waiting,
                Some(AgentActivity::Running) => {
                    any_running = true;
                }
                Some(AgentActivity::Idle) => {
                    any_done_or_exited = true;
                }
                None => {
                    if let Some(last) = s.last_output_at {
                        let elapsed = now.duration_since(last);
                        if elapsed >= Duration::from_secs(2)
                            && s.agent_id != "shell"
                            && screen_looks_waiting_for_input(&s.parser.screen().contents())
                        {
                            return ProjectRunState::Waiting;
                        }
                        if elapsed < RUNNING_QUIET_WINDOW {
                            any_running = true;
                        } else {
                            any_done_or_exited = true;
                        }
                    }
                }
            }
        }
        if any_running {
            ProjectRunState::Running
        } else if any_done_or_exited {
            ProjectRunState::Done
        } else {
            ProjectRunState::None
        }
    }

    pub fn project_run_states(&self, now: Instant) -> Vec<(i64, ProjectRunState)> {
        let mut out = Vec::new();
        for (i, s) in self.sessions.iter().enumerate() {
            if self.sessions[..i]
                .iter()
                .any(|p| p.project_id == s.project_id)
            {
                continue;
            }
            out.push((s.project_id, self.project_run_state(s.project_id, now)));
        }
        out
    }

    pub fn dock_status(&self, now: Instant) -> DockStatus {
        let mut any_running = false;
        let mut any_done = false;
        for (i, s) in self.sessions.iter().enumerate() {
            if self.sessions[..i]
                .iter()
                .any(|p| p.project_id == s.project_id)
            {
                continue;
            }
            match self.project_run_state(s.project_id, now) {
                ProjectRunState::Waiting => return DockStatus::Waiting,
                ProjectRunState::Running => any_running = true,
                ProjectRunState::Done => any_done = true,
                ProjectRunState::None => {}
            }
        }
        if any_running {
            DockStatus::Running
        } else if any_done {
            DockStatus::AllDone
        } else {
            DockStatus::None
        }
    }

    pub fn close(&mut self, id: u64) {
        self.sessions.retain(|s| s.id != id);
    }
}

pub fn open_external_terminal(project_path: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-a", "Terminal"])
            .arg(project_path)
            .spawn()?;
        Ok(())
    }
    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/C", "start", "", "/D"])
            .arg(project_path)
            .arg("cmd.exe")
            .spawn()?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for bin in ["x-terminal-emulator", "gnome-terminal", "xterm"] {
            if Command::new(bin).current_dir(project_path).spawn().is_ok() {
                return Ok(());
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "No supported terminal emulator found",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn meaningful_output_ignores_ansi_ticks_and_whitespace() {
        assert!(!is_meaningful_terminal_output(b"\x1b[?25l\x1b[?25h"));
        assert!(!is_meaningful_terminal_output(b"\x1b]0;title\x07  \r\n"));
        assert!(is_meaningful_terminal_output(b"ok"));
        assert!(is_meaningful_terminal_output(
            "\x1b[32mเสร็จ\x1b[0m".as_bytes()
        ));
    }

    #[test]
    fn spawns_shell_pty_reads_output_and_resizes() {
        let mut mgr = TerminalManager::default();
        let cwd = std::env::temp_dir();
        let id = mgr
            .spawn_session(1, "tmp", &cwd, "shell", None)
            .expect("pty spawn should succeed");
        let session = mgr.get_mut(id).unwrap();
        session.resize(24, 80);
        assert_eq!(session.parser.screen().size().0.get(), 24);
        assert_eq!(session.parser.screen().size().1.get(), 80);

        session.write_bytes(b"echo repodeck-pty-ok\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut saw_marker = false;
        while Instant::now() < deadline {
            session.poll();
            if session
                .parser
                .screen()
                .contents()
                .contains("repodeck-pty-ok")
            {
                saw_marker = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(saw_marker, "expected PTY output marker in vt100 screen");
        mgr.close(id);
        assert!(mgr.sessions.is_empty());
    }

    #[test]
    fn force_redraw_nudges_pty_size_and_restores_after_delay() {
        let mut mgr = TerminalManager::default();
        let cwd = std::env::temp_dir();
        let id = mgr
            .spawn_session(1, "tmp", &cwd, "shell", None)
            .expect("pty spawn should succeed");
        let session = mgr.get_mut(id).unwrap();
        session.resize(24, 80);
        assert_eq!(session.parser.screen().size().1.get(), 80);

        session.force_redraw();
        assert_eq!(session.parser.screen().size().0.get(), 24);
        assert_eq!(session.parser.screen().size().1.get(), 79);
        assert!(session.has_pending_resize());

        // Per-frame layout resize while pending must update target without cancelling the nudge.
        session.resize(24, 80);
        assert_eq!(session.parser.screen().size().1.get(), 79);

        std::thread::sleep(Duration::from_millis(70));
        session.poll();
        assert_eq!(session.parser.screen().size().0.get(), 24);
        assert_eq!(session.parser.screen().size().1.get(), 80);
        assert!(!session.has_pending_resize());

        mgr.close(id);
    }

    #[test]
    fn resume_shell_command_supports_explicit_session_id_and_fallbacks() {
        let cwd = Path::new("/tmp");
        let agy = resolve_agent("agy");
        let sid = "37bb058d-9b7b-4b2c-a3bb-2e332c8083ce";
        let argv_str = |cmd: CommandBuilder| {
            cmd.get_argv()
                .iter()
                .map(|a| a.to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join(" ")
        };

        let resumed_by_id = argv_str(build_shell_command(
            cwd,
            agy.id,
            agy.command,
            agy.resume_args,
            Some(sid),
            true,
        ));
        assert!(
            resumed_by_id.contains(&format!("--resume {sid}")),
            "expected --resume <id>: {resumed_by_id}"
        );
        assert!(
            resumed_by_id.contains("--continue"),
            "expected fallback --continue: {resumed_by_id}"
        );

        let claude = resolve_agent("claude");
        let resumed_claude = argv_str(build_shell_command(
            cwd,
            claude.id,
            claude.command,
            claude.resume_args,
            Some(sid),
            true,
        ));
        assert!(
            resumed_claude.contains(&format!("--resume {sid}"))
                && resumed_claude.contains(&format!("--session-id {sid}"))
                && !resumed_claude.contains("--continue"),
            "claude fallback must restart same id, never --continue: {resumed_claude}"
        );

        let fresh_claude = argv_str(build_shell_command(
            cwd,
            claude.id,
            claude.command,
            claude.resume_args,
            Some(sid),
            false,
        ));
        assert!(
            fresh_claude.contains(&format!("--session-id {sid}")),
            "expected --session-id for fresh claude: {fresh_claude}"
        );

        let opencode = resolve_agent("opencode");
        let resumed_opencode = argv_str(build_shell_command(
            cwd,
            opencode.id,
            opencode.command,
            opencode.resume_args,
            Some("ses_abc123"),
            true,
        ));
        assert!(
            resumed_opencode.contains("--session ses_abc123"),
            "expected --session for opencode resume: {resumed_opencode}"
        );

        let fresh_agy = argv_str(build_shell_command(
            cwd,
            agy.id,
            agy.command,
            agy.resume_args,
            None,
            false,
        ));
        assert!(
            !fresh_agy.contains("--continue") && !fresh_agy.contains("--resume"),
            "fresh agy should not pass resume flags: {fresh_agy}"
        );

        let u1 = generate_uuid_v4();
        let u2 = generate_uuid_v4();
        assert_eq!(u1.len(), 36);
        assert_ne!(u1, u2);
    }

    #[test]
    fn detects_new_unclaimed_top_level_agy_conversation_matching_project() {
        let dir = tempfile::tempdir().unwrap();
        let conv_dir = dir.path().join("conversations");
        let proj = dir.path().join("my-repo");
        std::fs::create_dir_all(&conv_dir).unwrap();
        std::fs::create_dir_all(&proj).unwrap();

        let old_id = "00000000-0000-4000-8000-000000000001";
        let sub_id = "00000000-0000-4000-8000-000000000002";
        let target_id = "00000000-0000-4000-8000-000000000003";
        for id in [old_id, sub_id, target_id] {
            std::fs::write(conv_dir.join(format!("{id}.db")), b"").unwrap();
        }
        let summaries = dir.path().join("conversation_summaries.db");
        let conn = Connection::open(&summaries).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                workspace_uris TEXT NOT NULL,
                parent_conversation_id TEXT NOT NULL,
                non_top_level INTEGER NOT NULL
            );",
        )
        .unwrap();
        let uri = format!("file://{}", proj.to_string_lossy());
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![sub_id, uri, old_id, 1i64],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![target_id, uri, "", 0i64],
        )
        .unwrap();

        let known = HashSet::from([old_id.to_string()]);
        let claimed = HashSet::new();
        let found = detect_new_agy_conversation_id(&conv_dir, &summaries, &known, &claimed, &proj);
        assert_eq!(found.as_deref(), Some(target_id));

        // A brand-new .db without a summary row yet must NOT be claimed (could be a subagent).
        let ghost_id = "00000000-0000-4000-8000-000000000004";
        std::fs::write(conv_dir.join(format!("{ghost_id}.db")), b"").unwrap();
        let known_with_target = HashSet::from([old_id.to_string(), target_id.to_string()]);
        assert_eq!(
            detect_new_agy_conversation_id(
                &conv_dir,
                &summaries,
                &known_with_target,
                &claimed,
                &proj
            ),
            None
        );
    }

    #[test]
    fn project_run_state_tracks_running_and_done_transitions() {
        let dir = tempfile::tempdir().unwrap();
        let mut mgr = TerminalManager::default();
        let now = Instant::now();
        assert_eq!(mgr.project_run_state(1, now), ProjectRunState::None);

        let sid = mgr
            .spawn_session(1, "demo", dir.path(), "shell", None)
            .unwrap();
        assert_eq!(mgr.project_run_state(1, now), ProjectRunState::None);

        mgr.get_mut(sid).unwrap().last_output_at = Some(now);
        assert_eq!(mgr.project_run_state(1, now), ProjectRunState::Running);
        assert_eq!(
            mgr.project_run_state(1, now + RUNNING_QUIET_WINDOW),
            ProjectRunState::Done
        );

        let sess = mgr.get_mut(sid).unwrap();
        sess.last_output_at = None;
        sess.agent_state = Some(AgentActivity::Running);
        assert_eq!(mgr.project_run_state(1, now), ProjectRunState::Running);

        let sess = mgr.get_mut(sid).unwrap();
        sess.agent_state = Some(AgentActivity::Waiting);
        assert_eq!(mgr.project_run_state(1, now), ProjectRunState::Waiting);

        let sess = mgr.get_mut(sid).unwrap();
        sess.last_output_at = Some(now);
        sess.agent_state = Some(AgentActivity::Idle);
        assert_eq!(mgr.project_run_state(1, now), ProjectRunState::Done);

        let sess = mgr.get_mut(sid).unwrap();
        sess.last_output_at = None;
        sess.agent_state = None;
        sess.alive = false;
        assert_eq!(mgr.project_run_state(1, now), ProjectRunState::Done);
        mgr.close(sid);
    }

    #[test]
    fn dock_status_reports_running_or_all_done_across_projects() {
        let dir = tempfile::tempdir().unwrap();
        let mut mgr = TerminalManager::default();
        let now = Instant::now();
        assert_eq!(mgr.dock_status(now), DockStatus::None);

        let p1 = mgr
            .spawn_session(1, "alpha", dir.path(), "shell", None)
            .unwrap();
        let p2 = mgr
            .spawn_session(2, "beta", dir.path(), "shell", None)
            .unwrap();
        assert_eq!(mgr.dock_status(now), DockStatus::None);

        mgr.get_mut(p1).unwrap().agent_state = Some(AgentActivity::Idle);
        assert_eq!(mgr.dock_status(now), DockStatus::AllDone);

        // Any running project keeps the dock icon in Running even when others are Done.
        mgr.get_mut(p2).unwrap().agent_state = Some(AgentActivity::Running);
        assert_eq!(mgr.dock_status(now), DockStatus::Running);

        // Waiting takes priority over Running and Done.
        mgr.get_mut(p1).unwrap().agent_state = Some(AgentActivity::Waiting);
        assert_eq!(mgr.dock_status(now), DockStatus::Waiting);

        mgr.get_mut(p1).unwrap().agent_state = Some(AgentActivity::Idle);
        mgr.get_mut(p2).unwrap().agent_state = Some(AgentActivity::Idle);
        assert_eq!(mgr.dock_status(now), DockStatus::AllDone);

        mgr.close(p1);
        mgr.close(p2);
        assert_eq!(mgr.dock_status(now), DockStatus::None);
    }

    #[test]
    fn detects_cli_waiting_prompts_without_false_positives() {
        assert!(screen_looks_waiting_for_input(
            "Running command...\nDo you want to proceed?\n> 1. Yes  2. No"
        ));
        assert!(screen_looks_waiting_for_input(
            "Allow once / Allow always / Esc to cancel"
        ));
        assert!(screen_looks_waiting_for_input("Continue? [y/N]"));
        assert!(!screen_looks_waiting_for_input(
            "cargo build finished successfully\nuser@host ~ $"
        ));
    }

    #[test]
    fn reads_agy_busy_state_from_conversation_summaries_db() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("conversation_summaries.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                status TEXT NOT NULL,
                not_fully_idle INTEGER NOT NULL,
                has_waiting_steps INTEGER NOT NULL,
                killed INTEGER NOT NULL,
                parent_conversation_id TEXT NOT NULL,
                non_top_level INTEGER NOT NULL
            );
            INSERT INTO conversation_summaries VALUES ('run', 'CASCADE_RUN_STATUS_RUNNING', 1, 0, 0, '', 0);
            INSERT INTO conversation_summaries VALUES ('wait', 'CASCADE_RUN_STATUS_IDLE', 0, 1, 0, '', 0);
            INSERT INTO conversation_summaries VALUES ('idle_sub', 'CASCADE_RUN_STATUS_IDLE', 1, 0, 0, '', 0);
            INSERT INTO conversation_summaries VALUES ('dead', 'CASCADE_RUN_STATUS_RUNNING', 1, 0, 1, '', 0);
            INSERT INTO conversation_summaries VALUES ('sub', 'CASCADE_RUN_STATUS_RUNNING', 1, 0, 0, 'parent', 1);
            INSERT INTO conversation_summaries VALUES ('parent_wait', 'CASCADE_RUN_STATUS_IDLE', 1, 0, 0, '', 0);
            INSERT INTO conversation_summaries VALUES ('mid_idle', 'CASCADE_RUN_STATUS_IDLE', 1, 0, 0, 'parent_wait', 1);
            INSERT INTO conversation_summaries VALUES ('grandchild_run', 'CASCADE_RUN_STATUS_RUNNING', 1, 0, 0, 'mid_idle', 1);
            INSERT INTO conversation_summaries VALUES ('parent_waiting_child', 'CASCADE_RUN_STATUS_RUNNING', 1, 0, 0, '', 0);
            INSERT INTO conversation_summaries VALUES ('child_waiting', 'CASCADE_RUN_STATUS_RUNNING', 1, 1, 0, 'parent_waiting_child', 1);
            INSERT INTO conversation_summaries VALUES ('parent_dead_child', 'CASCADE_RUN_STATUS_IDLE', 1, 0, 0, '', 0);
            INSERT INTO conversation_summaries VALUES ('child_dead', 'CASCADE_RUN_STATUS_RUNNING', 1, 0, 1, 'parent_dead_child', 1);",
        )
        .unwrap();
        let map = read_agy_status_map(
            &db,
            &[
                "run",
                "wait",
                "idle_sub",
                "dead",
                "sub",
                "parent_wait",
                "parent_waiting_child",
                "parent_dead_child",
                "missing",
            ],
        );
        assert_eq!(map.get("run"), Some(&AgySessionStatus::Busy));
        assert_eq!(map.get("wait"), Some(&AgySessionStatus::Waiting));
        assert_eq!(map.get("idle_sub"), Some(&AgySessionStatus::Idle));
        assert_eq!(map.get("dead"), Some(&AgySessionStatus::Idle));
        assert_eq!(map.get("sub"), Some(&AgySessionStatus::InvalidSubagent));
        assert_eq!(map.get("parent_wait"), Some(&AgySessionStatus::Busy));
        assert_eq!(
            map.get("parent_waiting_child"),
            Some(&AgySessionStatus::Waiting)
        );
        assert_eq!(map.get("parent_dead_child"), Some(&AgySessionStatus::Idle));
        assert_eq!(map.get("missing"), None);
    }

    #[test]
    fn rebinds_idle_single_agy_tab_to_new_conversation_without_stealing() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("proj");
        let conv_dir = dir.path().join("conversations");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&conv_dir).unwrap();
        let old_id = "00000000-0000-4000-8000-000000000010";
        let new_id = "00000000-0000-4000-8000-000000000011";
        std::fs::write(conv_dir.join(format!("{old_id}.db")), b"").unwrap();
        std::fs::write(conv_dir.join(format!("{new_id}.db")), b"").unwrap();
        let summaries = dir.path().join("conversation_summaries.db");
        let conn = Connection::open(&summaries).unwrap();
        let uri = format!("file://{}", proj.to_string_lossy());
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                workspace_uris TEXT NOT NULL,
                parent_conversation_id TEXT NOT NULL,
                non_top_level INTEGER NOT NULL
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, '', 0)",
            rusqlite::params![old_id, uri],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, '', 0)",
            rusqlite::params![new_id, uri],
        )
        .unwrap();

        // Older pre-existing DB already in known_agy_ids must never hijack a resumed idle tab.
        let older_id = "00000000-0000-4000-8000-000000000009";
        std::fs::write(conv_dir.join(format!("{older_id}.db")), b"").unwrap();
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, '', 0)",
            rusqlite::params![older_id, uri],
        )
        .unwrap();

        let mut mgr = TerminalManager::default();
        let s1 = mgr.spawn_session(1, "proj", &proj, "shell", None).unwrap();
        {
            let sess = mgr.get_mut(s1).unwrap();
            sess.agent_id = "agy".into();
            sess.external_session_id = Some(old_id.into());
            sess.known_agy_ids = HashSet::from([old_id.into(), older_id.into()]);
            sess.agent_state = Some(AgentActivity::Running);
        }

        // Busy tab must stay bound to the active conversation.
        assert!(!mgr.detect_new_session_ids_at(&conv_dir, &summaries));
        assert_eq!(
            mgr.get(s1).unwrap().external_session_id.as_deref(),
            Some(old_id)
        );

        // Two agy tabs on the same project must not steal a new conversation from each other.
        let s2 = mgr.spawn_session(1, "proj", &proj, "shell", None).unwrap();
        mgr.get_mut(s1).unwrap().agent_state = Some(AgentActivity::Idle);
        {
            let sess2 = mgr.get_mut(s2).unwrap();
            sess2.agent_id = "agy".into();
            sess2.external_session_id = Some("other-id".into());
            sess2.agent_state = Some(AgentActivity::Idle);
        }
        assert!(!mgr.detect_new_session_ids_at(&conv_dir, &summaries));
        mgr.close(s2);

        // Idle single agy tab rebinds cleanly and resets agent_state for immediate re-read.
        assert!(mgr.detect_new_session_ids_at(&conv_dir, &summaries));
        let sess = mgr.get(s1).unwrap();
        assert_eq!(sess.external_session_id.as_deref(), Some(new_id));
        assert_eq!(sess.agent_state, None);
        assert!(sess.known_agy_ids.contains(old_id));
        mgr.close(s1);
    }

    #[test]
    fn sync_update_buffer_holds_mid_frame_redraws_and_handles_splits() {
        let mut sync = SyncUpdateBuffer::default();
        let t0 = Instant::now();
        let mut out = Vec::new();

        // Split BEGIN across two chunks; partial frame must stay buffered until END arrives.
        sync.feed(b"pre\x1b[?20", t0, |c| out.extend_from_slice(c));
        assert_eq!(out, b"pre");
        sync.feed(b"26hmid_cursor_jump\x1b[?20", t0, |c| {
            out.extend_from_slice(c)
        });
        assert_eq!(out, b"pre", "incomplete sync frame must not flush early");
        assert!(sync.in_sync);

        sync.feed(b"26lpost", t0, |c| out.extend_from_slice(c));
        assert_eq!(out, b"premid_cursor_jumppost");
        assert!(!sync.in_sync);

        // Stale sync frame flushes after SYNC_MAX_AGE so a broken CLI cannot freeze output.
        out.clear();
        sync.feed(b"\x1b[?2026hstuck", t0, |c| out.extend_from_slice(c));
        assert!(out.is_empty());
        sync.flush_if_stale(t0 + SYNC_MAX_AGE, |c| out.extend_from_slice(c));
        assert_eq!(out, b"stuck");
        assert!(!sync.in_sync);

        // Normal ANSI SGR escapes pass straight through with zero buffering.
        out.clear();
        sync.feed(b"\x1b[32mgreen\x1b[0m", t0, |c| out.extend_from_slice(c));
        assert_eq!(out, b"\x1b[32mgreen\x1b[0m");
    }

    #[test]
    fn ansi_normalizer_rewrites_bare_csi_s_and_u_across_chunk_boundaries() {
        let mut norm = AnsiNormalizer::default();
        let mut buf = Vec::new();
        let mut out = Vec::new();

        norm.feed(b"a\x1b[", &mut buf);
        out.extend_from_slice(&buf);
        norm.feed(b"sline1\r\nline2\r\nline3\x1b", &mut buf);
        out.extend_from_slice(&buf);
        norm.feed(b"[u!\x1b[1;2s\x1b[13;2u", &mut buf);
        out.extend_from_slice(&buf);
        norm.flush(&mut buf);
        out.extend_from_slice(&buf);

        assert_eq!(out, b"a\x1b7line1\r\nline2\r\nline3\x1b8!\x1b[1;2s\x1b[13;2u");

        let mut parser = vt100::Parser::new(nz(10), nz(40), 0);
        parser.process(&out);
        assert_eq!(parser.screen().cursor_position(), (0, 2));
        assert_eq!(parser.screen().cell(0, 1).unwrap().contents(), "!");
    }

    #[test]
    fn vt100_callbacks_respond_to_dsr_cursor_position_query() {
        let (tx, rx) = mpsc::channel();
        let mut parser =
            vt100::Parser::new_with_callbacks(nz(10), nz(40), 0, TerminalCallbacks { writer: tx });
        parser.process(b"\x1b[3;5H\x1b[6n");
        assert_eq!(rx.try_recv().unwrap(), b"\x1b[3;5R");

        parser.process(b"\x1b[5n\x1b[c");
        assert_eq!(rx.try_recv().unwrap(), b"\x1b[0n");
        assert_eq!(rx.try_recv().unwrap(), b"\x1b[?62;22c");
    }
}

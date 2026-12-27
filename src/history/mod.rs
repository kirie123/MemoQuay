mod transcript;

use crate::{
    catalog::{open_db, stamp},
    document::{digest, short},
    error,
    files::{absolute, home, no_link},
    search::{tokens, Terms},
    Result, Store,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub(crate) use transcript::redact;

const STABLE_REFS:&str="ALTER TABLE files ADD COLUMN handle TEXT NOT NULL DEFAULT ''; UPDATE files SET handle=id; CREATE UNIQUE INDEX files_handle ON files(handle);";

const SCHEMA:&str="
CREATE TABLE sources(id TEXT PRIMARY KEY,provider TEXT NOT NULL,root TEXT NOT NULL,project TEXT NOT NULL);
CREATE TABLE files(id TEXT PRIMARY KEY,source TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,stamp TEXT NOT NULL,offset INTEGER NOT NULL,lines INTEGER NOT NULL,check_hash TEXT NOT NULL,cwd TEXT NOT NULL,session TEXT NOT NULL);
CREATE INDEX files_source ON files(source);
CREATE TABLE messages(id INTEGER PRIMARY KEY,file TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE,line INTEGER NOT NULL,session TEXT NOT NULL,project TEXT NOT NULL,role TEXT NOT NULL,timestamp TEXT NOT NULL,body TEXT NOT NULL,category TEXT NOT NULL,UNIQUE(file,line));
CREATE INDEX messages_when ON messages(timestamp DESC);
CREATE INDEX messages_category ON messages(category,role);
CREATE VIRTUAL TABLE message_terms USING fts5(body,tokenize='unicode61 remove_diacritics 0',content='',contentless_delete=1);
";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub provider: String,
    pub root: PathBuf,
    pub project: String,
    pub messages: usize,
    pub sessions: usize,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Link {
    pub provider: String,
    pub root: Option<PathBuf>,
    pub project: String,
}

#[derive(Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub sources: Vec<Source>,
    pub files_read: usize,
    pub bytes_read: u64,
    pub added: usize,
    pub skipped: usize,
    pub removed: usize,
    pub warnings: Vec<String>,
}

#[derive(Default, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryQuery {
    pub query: Option<String>,
    pub provider: Option<String>,
    pub project: Option<String>,
    pub role: Option<String>,
    pub around: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub session: String,
    pub project: String,
    pub provider: String,
    pub line: usize,
    pub role: String,
    pub timestamp: String,
    pub text: String,
    pub excerpt: bool,
    pub category: String,
}

#[derive(Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub items: Vec<Message>,
    pub next_offset: Option<usize>,
    pub warnings: Vec<String>,
}

const SELECT: &str =
    "f.handle,m.line,m.session,m.project,s.provider,m.role,m.timestamp,m.body,m.category";
const JOIN: &str = "messages m JOIN files f ON m.file=f.id JOIN sources s ON s.id=f.source";

fn message(row: &rusqlite::Row) -> rusqlite::Result<Message> {
    let file: String = row.get(0)?;
    let line: usize = row.get(1)?;
    Ok(Message {
        id: format!("{file}:{line}"),
        line,
        session: row.get(2)?,
        project: row.get(3)?,
        provider: row.get(4)?,
        role: row.get(5)?,
        timestamp: row.get(6)?,
        text: row.get(7)?,
        excerpt: false,
        category: row.get(8)?,
    })
}

pub(crate) fn key(project: &str) -> String {
    let text = project
        .trim()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    if text.as_bytes().get(1) == Some(&b':') {
        text.trim_end_matches('/').to_lowercase()
    } else {
        text.trim_end_matches('/').to_string()
    }
}

fn sources(db: &Connection) -> Result<Vec<Source>> {
    let mut stmt=db.prepare("SELECT s.id,s.provider,s.root,s.project,count(m.id),count(DISTINCT m.file) FROM sources s LEFT JOIN files f ON f.source=s.id LEFT JOIN messages m ON m.file=f.id GROUP BY s.id ORDER BY s.provider,s.project").map_err(error)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Source {
                id: r.get(0)?,
                provider: r.get(1)?,
                root: r.get::<_, String>(2)?.into(),
                project: r.get(3)?,
                messages: r.get(4)?,
                sessions: r.get(5)?,
            })
        })
        .map_err(error)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(error)
}

fn enumerate(p: &Path, depth: usize, paths: &mut Vec<PathBuf>) -> Result<()> {
    no_link(p)?;
    if depth > 10 {
        return Ok(());
    }
    for entry in fs::read_dir(p).map_err(error)? {
        let path = entry.map_err(error)?.path();
        if no_link(&path).is_err() {
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with('.') || name == "subagents" || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            enumerate(&path, depth + 1, paths)?;
        } else if name.ends_with(".jsonl") {
            if paths.len() >= 50000 {
                return Err("会话文件超过 5 万，请缩小范围".into());
            }
            paths.push(path);
        }
    }
    Ok(())
}

fn clear_file(db: &Connection, id: &str, report: &mut SyncReport) -> Result<()> {
    report.removed += db
        .execute(
            "DELETE FROM message_terms WHERE rowid IN (SELECT id FROM messages WHERE file=?)",
            [id],
        )
        .map_err(error)?;
    db.execute("DELETE FROM files WHERE id=?", [id])
        .map_err(error)?;
    Ok(())
}

fn fingerprint(f: &mut File, offset: u64) -> Result<String> {
    let mut bytes = Vec::new();
    for pos in [0, offset.saturating_sub(4096)] {
        f.seek(SeekFrom::Start(pos)).map_err(error)?;
        (&mut *f)
            .take(4096.min(offset - pos))
            .read_to_end(&mut bytes)
            .map_err(error)?;
    }
    Ok(digest(&bytes))
}

#[derive(Default)]
struct Checkpoint {
    stamp: String,
    offset: u64,
    lines: usize,
    hash: String,
    cwd: String,
    session: String,
}

fn index_file(
    db: &Connection,
    s: &Source,
    path: &Path,
    id: &str,
    report: &mut SyncReport,
) -> Result<()> {
    no_link(path)?;
    let meta = path.metadata().map_err(error)?;
    let current = stamp(&meta)?;
    let mut saved = db
        .query_row(
            "SELECT stamp,offset,lines,check_hash,cwd,session FROM files WHERE id=?",
            [id],
            |r| {
                Ok(Checkpoint {
                    stamp: r.get(0)?,
                    offset: r.get(1)?,
                    lines: r.get(2)?,
                    hash: r.get(3)?,
                    cwd: r.get(4)?,
                    session: r.get(5)?,
                })
            },
        )
        .optional()
        .map_err(error)?
        .unwrap_or_default();
    if current == saved.stamp {
        return Ok(());
    }
    let mut f = File::open(path).map_err(error)?;
    let prev_len = saved
        .stamp
        .split_once(':')
        .and_then(|(n, _)| n.parse::<u64>().ok())
        .unwrap_or(0);
    if saved.offset == 0
        || meta.len() <= prev_len
        || saved.offset > meta.len()
        || fingerprint(&mut f, saved.offset)? != saved.hash
    {
        clear_file(db, id, report)?;
        saved = Checkpoint::default();
    }
    if saved.offset > 0 {
        f.seek(SeekFrom::Start(saved.offset - 1)).map_err(error)?;
        let mut bytes = [0u8; 3];
        let n = f.read(&mut bytes).map_err(error)?;
        if bytes[0] != b'\n' {
            if n >= 2 && bytes[1] == b'\n' {
                saved.offset += 1;
                report.bytes_read += 1;
            } else if n == 3 && &bytes[1..] == b"\r\n" {
                saved.offset += 2;
                report.bytes_read += 2;
            } else {
                clear_file(db, id, report)?;
                saved = Checkpoint::default();
            }
        }
    }
    db.execute(
        "INSERT OR IGNORE INTO files VALUES(?,?,'',0,0,'','','',lower(hex(randomblob(12))))",
        params![id, s.id],
    )
    .map_err(error)?;
    f.seek(SeekFrom::Start(saved.offset)).map_err(error)?;
    let mut reader = BufReader::with_capacity(64 * 1024, (&mut f).take(meta.len() - saved.offset));
    let mut buf = Vec::new();
    let mut insert=db.prepare_cached("INSERT INTO messages(file,line,session,project,role,timestamp,body,category) VALUES(?,?,?,?,?,?,?,?)").map_err(error)?;
    let mut fts = db
        .prepare_cached("INSERT INTO message_terms(rowid,body) VALUES(?,?)")
        .map_err(error)?;
    report.files_read += 1;
    let filter = key(&s.project);
    while let Some((count, overflow)) = transcript::line(&mut reader, &mut buf)? {
        saved.offset += count as u64;
        report.bytes_read += count as u64;
        saved.lines += 1;
        if overflow {
            report.skipped += 1;
            continue;
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(
            buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf),
        ) else {
            report.skipped += 1;
            continue;
        };
        let turn = transcript::turn(&s.provider, &v, &mut saved.cwd, &mut saved.session);
        if s.provider == "codex"
            && v["type"] == "session_meta"
            && filter != "*"
            && key(&saved.cwd) != filter
        {
            saved.offset = meta.len();
            saved.cwd.clear();
            break;
        }
        let Some(turn) = turn else {
            continue;
        };
        if filter != "*" && key(&saved.cwd) != filter {
            continue;
        }
        let session = if saved.session.is_empty() {
            id.to_string()
        } else {
            short(&saved.session, 140)
        };
        insert
            .execute(params![
                id,
                saved.lines,
                session,
                short(&saved.cwd, 1024),
                turn.role,
                turn.timestamp,
                turn.text,
                turn.category
            ])
            .map_err(error)?;
        fts.execute(params![db.last_insert_rowid(), tokens(&turn.text)])
            .map_err(error)?;
        report.added += 1;
    }
    drop(reader);
    let hash = fingerprint(&mut f, saved.offset)?;
    db.execute(
        "UPDATE files SET stamp=?,offset=?,lines=?,check_hash=?,cwd=?,session=? WHERE id=?",
        params![
            current,
            saved.offset,
            saved.lines,
            hash,
            saved.cwd,
            saved.session,
            id
        ],
    )
    .map_err(error)?;
    Ok(())
}

fn update(db: &Connection, source: &Source, remove: bool, report: &mut SyncReport) -> Result<()> {
    let mut stmt = db
        .prepare("SELECT id FROM files WHERE source=?")
        .map_err(error)?;
    let mut stale = stmt
        .query_map([&source.id], |r| r.get(0))
        .map_err(error)?
        .collect::<rusqlite::Result<BTreeSet<String>>>()
        .map_err(error)?;
    if !remove {
        let mut paths = Vec::new();
        if !source.root.is_dir() || no_link(&source.root).is_err() {
            report
                .warnings
                .push(format!("{} 来源不可用，已移除其缓存", source.provider));
        } else {
            enumerate(&source.root, 0, &mut paths)?;
            paths.sort();
            for path in paths {
                let key = format!("{}:{}", source.id, path.to_string_lossy());
                let file = digest(key.as_bytes())[..24].to_string();
                index_file(db, source, &path, &file, report)?;
                stale.remove(&file);
            }
        }
    }
    for file in stale {
        clear_file(db, &file, report)?;
    }
    if remove {
        db.execute("DELETE FROM sources WHERE id=?", [&source.id])
            .map_err(error)?;
    }
    Ok(())
}

impl Store {
    pub(crate) fn history_db(&self) -> Result<Connection> {
        open_db(
            &self.root.join(".history.sqlite"),
            0x4b4d4831,
            SCHEMA,
            Some(STABLE_REFS),
        )
    }

    pub(crate) fn history_enabled(&self) -> Result<bool> {
        if !self
            .root
            .join(".history.sqlite")
            .try_exists()
            .map_err(error)?
        {
            return Ok(false);
        }
        self.history_db()?
            .query_row("SELECT EXISTS(SELECT 1 FROM sources)", [], |r| r.get(0))
            .map_err(error)
    }

    pub fn sources(&self) -> Result<Vec<Source>> {
        let _lock = self.lock()?;
        if !self.history_enabled()? {
            return Ok(vec![]);
        }
        sources(&self.history_db()?)
    }

    pub fn sync(&self, add: Option<Link>, remove: Option<&str>) -> Result<SyncReport> {
        let (mut report, changed) = self.update_sources(add, remove)?;
        if changed {
            let refreshed = (|| -> Result<()> {
                let _lock = self.lock()?;
                let mut catalog = self.db()?;
                report.warnings.extend(self.refresh(&mut catalog, false)?);
                report.warnings.extend(self.publish_or_warn(&catalog));
                Ok(())
            })();
            if let Err(e) = refreshed {
                report.warnings.push(format!("请重建知识库：{e}"));
            }
        }
        Ok(report)
    }

    pub(crate) fn update_sources(
        &self,
        add: Option<Link>,
        remove: Option<&str>,
    ) -> Result<(SyncReport, bool)> {
        if add.is_some() && remove.is_some() {
            return Err("不能同时添加和撤销来源".into());
        }
        let _history_lock = self.history_lock()?;
        let mut db = self.history_db()?;
        let tx = db.transaction().map_err(error)?;
        let mut report = SyncReport::default();
        let mut only = None;
        if let Some(link) = add {
            let (folder, env, sub) = match link.provider.as_str() {
                "codex" => (".codex", "CODEX_HOME", "sessions"),
                "claude" => (".claude", "CLAUDE_CONFIG_DIR", "projects"),
                _ => return Err("请选择 codex 或 claude".into()),
            };
            let root = match link.root {
                Some(p) => p,
                None => match std::env::var_os(env).filter(|v| !v.is_empty()) {
                    Some(base) => PathBuf::from(base),
                    None => home()?.join(folder),
                }
                .join(sub),
            };
            absolute(&root)?;
            no_link(&root)?;
            if !root.is_dir() {
                return Err(format!("找不到会话目录 {}", root.display()));
            }
            if link.project != "*" {
                absolute(Path::new(&link.project))?;
            }
            let root = fs::canonicalize(root).map_err(error)?;
            let id = digest(
                format!(
                    "{}|{}|{}",
                    link.provider,
                    root.display(),
                    key(&link.project)
                )
                .as_bytes(),
            )[..20]
                .to_string();
            for s in sources(&tx)? {
                if s.id != id
                    && s.provider == link.provider
                    && (root.starts_with(&s.root) || s.root.starts_with(&root))
                    && (link.project == "*"
                        || s.project == "*"
                        || key(&s.project) == key(&link.project))
                {
                    return Err("来源范围与已授权目录重叠，请先移除原授权".into());
                }
            }
            tx.execute(
                "INSERT OR IGNORE INTO sources VALUES(?,?,?,?)",
                params![id, link.provider, root.to_string_lossy(), link.project],
            )
            .map_err(error)?;
            only = Some(id);
        }
        let list = sources(&tx)?;
        if remove.is_some_and(|id| !list.iter().any(|s| s.id == id)) {
            return Err("未找到已授权来源".into());
        }
        for s in &list {
            if only.as_deref().or(remove).is_some_and(|id| id != s.id) {
                continue;
            }
            update(&tx, s, remove.is_some(), &mut report)?;
        }
        self.available()?;
        tx.commit().map_err(error)?;
        let changed = report.added > 0 || report.removed > 0 || only.is_some() || remove.is_some();
        report.sources = if changed { sources(&db)? } else { list };
        Ok((report, changed))
    }

    pub fn history(&self, q: &HistoryQuery) -> Result<Vec<Message>> {
        Ok(self.history_page(q)?.items)
    }

    pub fn history_page(&self, q: &HistoryQuery) -> Result<HistoryPage> {
        let limit = q.limit.unwrap_or(10);
        let offset = q.offset.unwrap_or(0);
        if !(1..=50).contains(&limit) {
            return Err("会话查询每页应为 1 到 50 条".into());
        }
        if q.provider
            .as_deref()
            .is_some_and(|s| !matches!(s, "codex" | "claude"))
            || q.role
                .as_deref()
                .is_some_and(|s| !matches!(s, "user" | "assistant"))
        {
            return Err("无效的会话来源或角色".into());
        }
        if q.around.is_some()
            && (offset != 0
                || q.role.is_some()
                || q.query.as_deref().is_some_and(|s| !s.is_empty()))
        {
            return Err("around 用于回查上下文，请移除 query、role 和 offset".into());
        }
        let terms = Terms::new(q.query.as_deref().unwrap_or_default())?;
        self.available()?;
        if !self.history_enabled()? {
            return Ok(HistoryPage::default());
        }
        let report = self.sync(None, None)?;
        let db = self.history_db()?;
        let mut result = Vec::new();
        if let Some(id) = &q.around {
            let (handle, line) = id.split_once(':').ok_or("无效会话消息标识")?;
            let line = line.parse::<usize>().map_err(error)?;
            let (file,session, project,provider): (String,String, String,String) = db
                .query_row(
                    "SELECT m.file,m.session,m.project,s.provider FROM messages m JOIN files f ON f.id=m.file JOIN sources s ON f.source=s.id WHERE f.handle=? AND m.line=?",
                    params![handle, line],
                    |r| Ok((r.get(0)?, r.get(1)?,r.get(2)?,r.get(3)?)),
                )
                .map_err(|_| "消息已失效，请重新搜索")?;
            if q.project
                .as_ref()
                .is_some_and(|p| !p.is_empty() && key(p) != key(&project))
                || q.provider
                    .as_ref()
                    .is_some_and(|v| !v.is_empty() && v != &provider)
            {
                return Err("消息不属于选择的项目或来源".into());
            }
            let sql=format!("SELECT {SELECT} FROM {JOIN} WHERE m.file=?1 AND m.session=?2 AND m.line IN (SELECT line FROM (SELECT line FROM messages WHERE file=?1 AND session=?2 AND project=?6 AND line<?3 ORDER BY line DESC LIMIT ?4) UNION ALL SELECT line FROM (SELECT line FROM messages WHERE file=?1 AND session=?2 AND project=?6 AND line>=?3 ORDER BY line LIMIT ?5)) ORDER BY m.line");
            let mut stmt = db.prepare(&sql).map_err(error)?;
            for row in stmt
                .query_map(
                    params![file, session, line, limit / 2, limit - limit / 2, project],
                    message,
                )
                .map_err(error)?
            {
                let mut m = row.map_err(error)?;
                if limit > 1 {
                    let excerpt = short(&m.text, 2400);
                    m.excerpt = excerpt != m.text;
                    m.text = excerpt;
                }
                result.push(m);
            }
        } else {
            let sql = if terms.scan {
                format!("SELECT {SELECT} FROM {JOIN} WHERE ?1 IS NOT NULL")
            } else {
                format!("SELECT {SELECT} FROM {JOIN} JOIN message_terms ON message_terms.rowid=m.id WHERE message_terms MATCH ?1")
            };
            let order = if terms.scan {
                "m.timestamp DESC,m.id DESC"
            } else {
                "bm25(message_terms),m.timestamp DESC,m.id DESC"
            };
            let sql = format!(
                "{sql} AND (?2='' OR s.provider=?2) AND (?3='' OR m.role=?3) ORDER BY {order}"
            );
            let mut stmt = db.prepare(&sql).map_err(error)?;
            let mut skipped = 0;
            for row in stmt
                .query_map(
                    params![
                        terms.expr,
                        q.provider.as_deref().unwrap_or(""),
                        q.role.as_deref().unwrap_or("")
                    ],
                    message,
                )
                .map_err(error)?
            {
                let mut m = row.map_err(error)?;
                if q.project
                    .as_deref()
                    .is_some_and(|p| !p.is_empty() && key(p) != key(&m.project))
                {
                    continue;
                }
                if !terms.words.is_empty()
                    && !terms.accepts(&[&crate::document::normalize(&m.text)])
                {
                    continue;
                }
                if skipped < offset {
                    skipped += 1;
                    continue;
                }
                let excerpt = terms.excerpt(&m.text);
                m.excerpt = excerpt != m.text;
                m.text = excerpt;
                result.push(m);
                if result.len() > limit {
                    break;
                }
            }
        }
        let next_offset = (result.len() > limit).then(|| offset.saturating_add(limit));
        result.truncate(limit);
        Ok(HistoryPage {
            items: result,
            next_offset,
            warnings: report.warnings,
        })
    }
}

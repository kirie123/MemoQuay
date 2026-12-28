use crate::{
    document::*,
    error,
    files::{check_metadata, no_link},
    search::{chunks, tokens},
    Result, Store,
};
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::{collections::HashMap, fs, path::Path, time::UNIX_EPOCH};

const CATALOG:&str="
CREATE TABLE docs(slug TEXT PRIMARY KEY,slug_key TEXT NOT NULL, stamp TEXT NOT NULL, meta TEXT NOT NULL,kind TEXT NOT NULL,project TEXT NOT NULL,category TEXT NOT NULL,pinned INTEGER NOT NULL,updated TEXT NOT NULL);
CREATE INDEX doc_key ON docs(slug_key);
CREATE INDEX recent ON docs(pinned DESC,updated DESC,slug);
CREATE TABLE parts(id INTEGER PRIMARY KEY,slug TEXT NOT NULL,seq INTEGER NOT NULL,body TEXT NOT NULL);
CREATE INDEX by_slug ON parts(slug);
CREATE VIRTUAL TABLE terms USING fts5(title,tags,body,tokenize='unicode61 remove_diacritics 0',content='',contentless_delete=1);
CREATE TABLE invalid(slug TEXT PRIMARY KEY, stamp TEXT NOT NULL, issue TEXT NOT NULL);
";

// macOS puts temporary data under aliases such as /var/folders. SQLite's
// NOFOLLOW also checks ancestors. Resolve only the two known system aliases,
// leaving every user-controlled component for SQLite to check.
#[cfg(target_os = "macos")]
fn macos_db_path(path: &Path) -> Result<std::path::PathBuf> {
    for (alias, target) in [("/var", "/private/var"), ("/tmp", "/private/tmp")] {
        if let Ok(rest) = path.strip_prefix(alias) {
            let resolved = fs::canonicalize(alias).map_err(error)?;
            if resolved == Path::new(target) {
                return Ok(resolved.join(rest));
            }
        }
    }
    Ok(path.to_owned())
}

pub(crate) fn open_db(
    path: &Path,
    id: i32,
    schema: &str,
    upgrade: Option<&str>,
) -> Result<Connection> {
    #[cfg(target_os = "macos")]
    let path = macos_db_path(path)?;
    #[cfg(target_os = "macos")]
    let path = path.as_path();

    for suffix in ["", "-journal", "-wal", "-shm"] {
        no_link(&path.with_file_name(format!(
            "{}{suffix}",
            path.file_name().unwrap_or_default().to_string_lossy()
        )))?;
    }
    #[cfg(unix)]
    if !path.try_exists().map_err(error)? {
        use std::os::unix::fs::OpenOptionsExt;
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
        {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(error(e)),
        }
    }
    let fresh = !path.try_exists().map_err(error)? || path.metadata().map_err(error)?.len() == 0;
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(error)?;
    if fresh {
        db.execute_batch(&format!(
            "BEGIN; PRAGMA application_id={id}; PRAGMA user_version=1; {schema} COMMIT;"
        ))
        .map_err(error)?;
    } else {
        let (actual, version): (i32, i32) = db
            .query_row(
                "SELECT application_id,user_version FROM pragma_application_id,pragma_user_version",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|e| format!("索引损坏，请先保留现场并重建：{e}"))?;
        if actual != id || !(version == 1 || (version == 2 && upgrade.is_some())) {
            return Err("索引不是本服务支持的数据库，请保留原文件后检查版本".into());
        }
    }
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA busy_timeout=4000; PRAGMA cache_size=-4096; PRAGMA secure_delete=ON;").map_err(error)?;
    if let Some(ddl) = upgrade {
        let version: i64 = db
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(error)?;
        if version == 1 {
            db.pragma_update(None, "journal_mode", "WAL")
                .map_err(error)?;
            db.execute_batch("BEGIN IMMEDIATE").map_err(error)?;
            let current: i64 = db
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .map_err(error)?;
            if current == 1 {
                db.execute_batch(ddl).map_err(error)?;
                db.pragma_update(None, "user_version", 2).map_err(error)?;
            }
            db.execute_batch("COMMIT").map_err(error)?;
        }
    }
    Ok(db)
}

pub(crate) fn stamp(meta: &fs::Metadata) -> Result<String> {
    let modified = meta
        .modified()
        .map_err(error)?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    Ok(format!("{}:{modified}", meta.len()))
}

fn erase(db: &Connection, slug: &str) -> Result<()> {
    db.execute(
        "DELETE FROM terms WHERE rowid IN (SELECT id FROM parts WHERE slug=?)",
        [slug],
    )
    .map_err(error)?;
    for sql in [
        "DELETE FROM parts WHERE slug=?",
        "DELETE FROM docs WHERE slug=?",
        "DELETE FROM invalid WHERE slug=?",
    ] {
        db.execute(sql, [slug]).map_err(error)?;
    }
    Ok(())
}

fn upsert(db: &Connection, entry: &Entry, stamp: &str) -> Result<()> {
    let m = &entry.meta;
    erase(db, &m.slug)?;
    db.execute(
        "INSERT INTO docs VALUES(?,?,?,?,?,?,?,?,?)",
        params![
            m.slug,
            normalize(&m.slug),
            stamp,
            serde_json::to_string(m).map_err(error)?,
            m.kind,
            normalize(&m.project),
            m.category,
            m.pinned,
            m.updated
        ],
    )
    .map_err(error)?;
    let title = tokens(&m.title);
    let tags = tokens(&format!(
        "{} {} {} {} {}",
        m.tags.join(" "),
        m.project,
        m.source,
        m.asset
            .as_ref()
            .map(|a| a.filename.as_str())
            .unwrap_or_default(),
        m.category
    ));
    let mut insert = db
        .prepare_cached("INSERT INTO parts(slug,seq,body) VALUES(?,?,?)")
        .map_err(error)?;
    let mut fts = db
        .prepare_cached("INSERT INTO terms(rowid,title,tags,body) VALUES(?,?,?,?)")
        .map_err(error)?;
    for (seq, part) in chunks(&entry.content).enumerate() {
        insert.execute(params![m.slug, seq, part]).map_err(error)?;
        fts.execute(params![
            db.last_insert_rowid(),
            if seq == 0 { &title } else { "" },
            if seq == 0 { &tags } else { "" },
            tokens(part)
        ])
        .map_err(error)?;
    }
    Ok(())
}

#[derive(Serialize, Debug)]
pub struct Inspection {
    pub memories: usize,
    pub segments: usize,
    pub warnings: Vec<String>,
}

impl Store {
    pub(crate) fn db(&self) -> Result<Connection> {
        use rusqlite::functions::FunctionFlags;
        let db = open_db(
            &self.root.join(".catalog.sqlite"),
            0x4b4d4431,
            CATALOG,
            None,
        )?;
        db.create_scalar_function(
            "memoquay_normalize",
            1,
            FunctionFlags::SQLITE_UTF8
                | FunctionFlags::SQLITE_DETERMINISTIC
                | FunctionFlags::SQLITE_INNOCUOUS,
            |ctx| Ok(normalize(ctx.get_raw(0).as_str()?)),
        )
        .map_err(error)?;
        Ok(db)
    }
    pub(crate) fn index_one(&self, db: &mut Connection, entry: &Entry, p: &Path) -> Result<()> {
        let tx = db.transaction().map_err(error)?;
        upsert(&tx, entry, &stamp(&p.metadata().map_err(error)?)?)?;
        tx.commit().map_err(error)
    }
    pub(crate) fn remove_doc(&self, db: &mut Connection, slug: &str) -> Result<()> {
        let tx = db.transaction().map_err(error)?;
        erase(&tx, slug)?;
        tx.commit().map_err(error)
    }
    pub(crate) fn refresh(&self, db: &mut Connection, force: bool) -> Result<Vec<String>> {
        let mut known = db
            .prepare("SELECT slug,stamp FROM docs UNION ALL SELECT slug,stamp FROM invalid")
            .map_err(error)?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(error)?
            .collect::<rusqlite::Result<HashMap<_, _>>>()
            .map_err(error)?;
        let mut warnings = Vec::new();
        let tx = db.transaction().map_err(error)?;
        for item in fs::read_dir(&self.root).map_err(error)? {
            let item = item.map_err(error)?;
            let name = item.file_name();
            let Some(slug) = name.to_str().and_then(|s| s.strip_suffix(".md")) else {
                continue;
            };
            let meta = item.metadata().map_err(error)?;
            if let Err(e) = validate_slug(slug).and_then(|_| check_metadata(&meta, &item.path())) {
                warnings.push(format!("{slug}：{e}"));
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let current = stamp(&meta)?;
            if known.remove(slug).as_ref() == Some(&current) && !force {
                continue;
            }
            match self.load(slug) {
                Ok(entry) => upsert(&tx, &entry, &current)?,
                Err(issue) => {
                    erase(&tx, slug)?;
                    tx.execute(
                        "INSERT INTO invalid VALUES(?,?,?)",
                        params![slug, current, issue],
                    )
                    .map_err(error)?;
                }
            }
        }
        for slug in known.keys() {
            erase(&tx, slug)?;
        }
        tx.commit().map_err(error)?;
        let mut issues = db
            .prepare("SELECT slug,issue FROM invalid ORDER BY slug LIMIT 20")
            .map_err(error)?;
        for row in issues
            .query_map([], |r| {
                Ok(format!(
                    "{}：{}",
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?
                ))
            })
            .map_err(error)?
        {
            warnings.push(row.map_err(error)?);
        }
        Ok(warnings)
    }

    pub fn inspect(&self, rebuild: bool) -> Result<Inspection> {
        let _lock = self.lock()?;
        let mut db = self.db()?;
        let mut warnings = self.refresh(&mut db, rebuild)?;
        if rebuild {
            warnings.extend(self.publish_or_warn(&db));
        }
        let (memories, segments) = db
            .query_row(
                "SELECT (SELECT count(*) FROM docs),(SELECT count(*) FROM parts)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(error)?;
        Ok(Inspection {
            memories,
            segments,
            warnings,
        })
    }
}

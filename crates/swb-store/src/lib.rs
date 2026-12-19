//! Project store: projects as trees of files in one SQLite database, with an internal commit for
//! every change. File contents are content-addressed blobs shared by all revisions and projects.
//!
//! Nothing here touches host paths: files enter and leave through the API and through archives.

mod archive;

pub use archive::Format;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

pub const MAX_FILE: usize = 4 << 20;
pub const MAX_FILES: usize = 4000;
pub const MAX_ARCHIVE: usize = 64 << 20;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("already exists: {0}")]
    Exists(String),
    #[error("conflict on {path}: it changed since it was read")]
    Conflict { path: String, current: Option<String>, base: Option<String> },
    #[error("invalid {0}")]
    Invalid(String),
    #[error("too large: {0}")]
    TooLarge(String),
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug, Clone, Serialize)]
pub struct Project {
    pub name: String,
    pub head: i64,
    pub created: i64,
    pub updated: i64,
    pub files: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FileMeta {
    pub path: String,
    pub sha256: String,
    pub size: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Revision {
    pub id: i64,
    pub parent: Option<i64>,
    pub time: i64,
    pub message: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Debug, Clone, Serialize)]
pub struct Changed {
    pub path: String,
    pub kind: ChangeKind,
}

/// What a write expects to find (optimistic concurrency).
#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    /// Write regardless.
    Any,
    /// The file must not exist yet.
    Absent,
    /// The file must currently have this sha-256.
    Sha(String),
}

#[derive(Debug, Clone)]
pub enum Change {
    Put { path: String, data: Vec<u8>, expect: Expect },
    Delete { path: String, expect: Expect },
    Move { from: String, to: String },
}

pub fn sha256(data: &[u8]) -> String {
    let d = Sha256::digest(data);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Project names: letters, digits, `-`, `_`; 1–64 characters.
pub fn validate_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 64 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(StoreError::Invalid(format!("project name `{name}` (use letters, digits, - and _)")));
    }
    Ok(())
}

/// File paths: relative, `/`-separated, no `.`/`..` parts, letters, digits and ` ._-`.
pub fn validate_path(path: &str) -> Result<()> {
    let bad = |why: &str| Err(StoreError::Invalid(format!("path `{path}`: {why}")));
    if path.is_empty() || path.len() > 240 {
        return bad("empty or longer than 240 characters");
    }
    if path.starts_with('/') || path.ends_with('/') {
        return bad("must be relative and name a file");
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return bad("empty, `.` or `..` component");
        }
        if !part.chars().all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c)) {
            return bad("use letters, digits, space, `.`, `_` and `-`");
        }
    }
    Ok(())
}

pub struct Store {
    db: Mutex<Connection>,
}

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS blobs (
    sha256 TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    data BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS projects (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    head INTEGER,
    created INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS revisions (
    id INTEGER PRIMARY KEY,
    project INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    parent INTEGER,
    time INTEGER NOT NULL,
    message TEXT NOT NULL,
    source TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS revisions_project ON revisions(project, id);
CREATE TABLE IF NOT EXISTS entries (
    revision INTEGER NOT NULL REFERENCES revisions(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    sha256 TEXT NOT NULL REFERENCES blobs(sha256),
    PRIMARY KEY (revision, path)
);
CREATE TABLE IF NOT EXISTS builds (
    id INTEGER PRIMARY KEY,
    project INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    time INTEGER NOT NULL,
    ok INTEGER NOT NULL,
    toolchain TEXT NOT NULL,
    report TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS builds_project ON builds(project, id);
CREATE TABLE IF NOT EXISTS build_files (
    build INTEGER NOT NULL REFERENCES builds(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    sha256 TEXT NOT NULL REFERENCES blobs(sha256),
    PRIMARY KEY (build, path)
);
";

/// Builds kept per project; older ones are dropped.
pub const KEEP_BUILDS: i64 = 20;

const GC_BLOBS: &str = "DELETE FROM blobs WHERE sha256 NOT IN (SELECT sha256 FROM entries UNION SELECT sha256 FROM build_files)";

#[derive(Debug, Clone, Serialize)]
pub struct Build {
    pub id: i64,
    pub revision: i64,
    pub time: i64,
    pub ok: bool,
    /// Compiler + catalog identity the build was made with.
    pub toolchain: String,
}

pub const DEFAULT_MANIFEST: &str = "# swb project manifest\n\n[sim]\nground = 0.0\n";

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Store> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store { db: Mutex::new(conn) })
    }

    pub fn open_in_memory() -> Result<Store> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store { db: Mutex::new(conn) })
    }

    fn project_id(db: &Connection, name: &str) -> Result<(i64, Option<i64>)> {
        db.query_row("SELECT id, head FROM projects WHERE name = ?1", [name], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("project {name}")))
    }

    fn tree(db: &Connection, revision: Option<i64>) -> Result<BTreeMap<String, String>> {
        let Some(rev) = revision else { return Ok(BTreeMap::new()) };
        let mut st = db.prepare_cached("SELECT path, sha256 FROM entries WHERE revision = ?1")?;
        let rows = st.query_map([rev], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn check_revision(db: &Connection, project: i64, rev: i64) -> Result<()> {
        let ok: Option<i64> = db.query_row("SELECT id FROM revisions WHERE id = ?1 AND project = ?2", [rev, project], |r| r.get(0)).optional()?;
        ok.map(|_| ()).ok_or_else(|| StoreError::NotFound(format!("revision {rev}")))
    }

    /// Creates a project with a default `swb.toml`.
    pub fn create_project(&self, name: &str) -> Result<Project> {
        validate_name(name)?;
        {
            let db = self.db.lock().unwrap();
            if Self::project_id(&db, name).is_ok() {
                return Err(StoreError::Exists(format!("project {name}")));
            }
            db.execute("INSERT INTO projects (name, created) VALUES (?1, ?2)", params![name, now()])?;
        }
        let manifest = format!("name = \"{name}\"\n\n[sim]\nground = 0.0\n");
        self.commit(name, vec![Change::Put { path: "swb.toml".into(), data: manifest.into_bytes(), expect: Expect::Any }], "create project", "server")?;
        self.project(name)
    }

    pub fn delete_project(&self, name: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        let (id, _) = Self::project_id(&db, name)?;
        db.execute("DELETE FROM projects WHERE id = ?1", [id])?;
        // Blobs no longer referenced by any revision or build.
        db.execute(GC_BLOBS, [])?;
        Ok(())
    }

    /// Renames a project; history and builds stay with it.
    pub fn rename_project(&self, name: &str, to: &str) -> Result<Project> {
        validate_name(to)?;
        {
            let db = self.db.lock().unwrap();
            let (id, _) = Self::project_id(&db, name)?;
            if Self::project_id(&db, to).is_ok() {
                return Err(StoreError::Exists(format!("project {to}")));
            }
            db.execute("UPDATE projects SET name = ?1 WHERE id = ?2", params![to, id])?;
        }
        self.project(to)
    }

    /// A new project with the files of `name` at `revision` (default head), as one commit.
    pub fn copy_project(&self, name: &str, revision: Option<i64>, to: &str, source: &str) -> Result<Project> {
        validate_name(to)?;
        let files = self.files(name, revision)?;
        {
            let db = self.db.lock().unwrap();
            if Self::project_id(&db, to).is_ok() {
                return Err(StoreError::Exists(format!("project {to}")));
            }
            db.execute("INSERT INTO projects (name, created) VALUES (?1, ?2)", params![to, now()])?;
        }
        let changes = files
            .iter()
            .map(|f| Ok(Change::Put { path: f.path.clone(), data: self.read(name, &f.path, revision)?.0, expect: Expect::Any }))
            .collect::<Result<Vec<_>>>()?;
        self.commit(to, changes, &format!("copy of {name}"), source)?;
        self.project(to)
    }

    /// Content of a blob by its sha-256.
    pub fn blob(&self, sha: &str) -> Result<Vec<u8>> {
        let db = self.db.lock().unwrap();
        db.query_row("SELECT data FROM blobs WHERE sha256 = ?1", [sha], |r| r.get(0)).optional()?.ok_or_else(|| StoreError::NotFound(format!("blob {sha}")))
    }

    /// Records a build of `revision` with its output files; prunes old builds.
    pub fn save_build(&self, name: &str, revision: i64, ok: bool, toolchain: &str, report: &str, files: &[(String, Vec<u8>)]) -> Result<Build> {
        self.save_build_with(name, revision, ok, toolchain, report, files, |_, files| Ok(files.to_vec()))
    }

    /// Records a build, letting `stamp` transform its artifacts with the new id before anything
    /// becomes visible to another reader. Used for revision/build labels on vehicle parts.
    pub fn save_build_with<F>(
        &self,
        name: &str,
        revision: i64,
        ok: bool,
        toolchain: &str,
        report: &str,
        files: &[(String, Vec<u8>)],
        stamp: F,
    ) -> Result<Build>
    where
        F: FnOnce(i64, &[(String, Vec<u8>)]) -> Result<Vec<(String, Vec<u8>)>>,
    {
        let mut db = self.db.lock().unwrap();
        let (pid, _) = Self::project_id(&db, name)?;
        Self::check_revision(&db, pid, revision)?;
        let time = now();
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO builds (project, revision, time, ok, toolchain, report) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![pid, revision, time, ok, toolchain, report],
        )?;
        let id = tx.last_insert_rowid();
        let files = stamp(id, files)?;
        for (path, data) in &files {
            let sha = sha256(data);
            tx.execute("INSERT OR IGNORE INTO blobs (sha256, size, data) VALUES (?1, ?2, ?3)", params![sha, data.len() as i64, data])?;
            tx.execute("INSERT INTO build_files (build, path, sha256) VALUES (?1, ?2, ?3)", params![id, path, sha])?;
        }
        let pruned = tx.execute(
            "DELETE FROM builds WHERE project = ?1 AND id NOT IN (SELECT id FROM builds WHERE project = ?1 ORDER BY id DESC LIMIT ?2)",
            params![pid, KEEP_BUILDS],
        )?;
        if pruned > 0 {
            tx.execute(GC_BLOBS, [])?;
        }
        tx.commit()?;
        Ok(Build { id, revision, time, ok, toolchain: toolchain.into() })
    }

    fn build_row(r: &rusqlite::Row) -> rusqlite::Result<Build> {
        Ok(Build { id: r.get(0)?, revision: r.get(1)?, time: r.get(2)?, ok: r.get(3)?, toolchain: r.get(4)? })
    }

    /// Newest first.
    pub fn builds(&self, name: &str, limit: usize) -> Result<Vec<Build>> {
        let db = self.db.lock().unwrap();
        let (pid, _) = Self::project_id(&db, name)?;
        let mut st = db.prepare("SELECT id, revision, time, ok, toolchain FROM builds WHERE project = ?1 ORDER BY id DESC LIMIT ?2")?;
        let rows = st.query_map(params![pid, limit as i64], Self::build_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A build, its report and its files. `id` None = the newest.
    pub fn build(&self, name: &str, id: Option<i64>) -> Result<(Build, String, Vec<FileMeta>)> {
        let db = self.db.lock().unwrap();
        let (pid, _) = Self::project_id(&db, name)?;
        let row = |r: &rusqlite::Row| Ok((Self::build_row(r)?, r.get::<_, String>(5)?));
        let q = "SELECT id, revision, time, ok, toolchain, report FROM builds WHERE project = ?1";
        let found = match id {
            Some(id) => db.query_row(&format!("{q} AND id = ?2"), params![pid, id], row).optional()?,
            None => db.query_row(&format!("{q} ORDER BY id DESC LIMIT 1"), params![pid], row).optional()?,
        };
        let (b, report) = found.ok_or_else(|| StoreError::NotFound(match id {
            Some(i) => format!("build {i}"),
            None => format!("no builds of {name}"),
        }))?;
        let mut st = db.prepare("SELECT f.path, f.sha256, b.size FROM build_files f JOIN blobs b ON b.sha256 = f.sha256 WHERE f.build = ?1 ORDER BY f.path")?;
        let files = st
            .query_map([b.id], |r| Ok(FileMeta { path: r.get(0)?, sha256: r.get(1)?, size: r.get::<_, i64>(2)? as usize }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok((b, report, files))
    }

    /// One output file of a build.
    pub fn build_file(&self, name: &str, id: Option<i64>, path: &str) -> Result<Vec<u8>> {
        let (_, _, files) = self.build(name, id)?;
        let f = files.iter().find(|f| f.path == path).ok_or_else(|| StoreError::NotFound(path.to_string()))?;
        self.blob(&f.sha256)
    }

    /// A build's outputs as an archive laid out like the game's data folder.
    pub fn export_build(&self, name: &str, id: Option<i64>, format: Format) -> Result<(Build, Vec<u8>)> {
        let (b, _, files) = self.build(name, id)?;
        let files: Vec<(String, Vec<u8>)> = files.into_iter().map(|f| Ok((f.path, self.blob(&f.sha256)?))).collect::<Result<_>>()?;
        Ok((b, archive::write(format, &files).map_err(|e| StoreError::Other(e.to_string()))?))
    }

    pub fn project(&self, name: &str) -> Result<Project> {
        let db = self.db.lock().unwrap();
        let (id, head) = Self::project_id(&db, name)?;
        let (created,): (i64,) = db.query_row("SELECT created FROM projects WHERE id = ?1", [id], |r| Ok((r.get(0)?,)))?;
        let updated: i64 = match head {
            Some(h) => db.query_row("SELECT time FROM revisions WHERE id = ?1", [h], |r| r.get(0))?,
            None => created,
        };
        let files = Self::tree(&db, head)?.len();
        Ok(Project { name: name.to_string(), head: head.unwrap_or(0), created, updated, files })
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        let names: Vec<String> = {
            let db = self.db.lock().unwrap();
            let mut st = db.prepare("SELECT name FROM projects ORDER BY name")?;
            st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        names.iter().map(|n| self.project(n)).collect()
    }

    /// Files of a revision (default: head).
    pub fn files(&self, name: &str, revision: Option<i64>) -> Result<Vec<FileMeta>> {
        let db = self.db.lock().unwrap();
        let (id, head) = Self::project_id(&db, name)?;
        if let Some(r) = revision {
            Self::check_revision(&db, id, r)?;
        }
        let tree = Self::tree(&db, revision.or(head))?;
        let mut st = db.prepare_cached("SELECT size FROM blobs WHERE sha256 = ?1")?;
        tree.into_iter()
            .map(|(path, sha)| {
                let size: i64 = st.query_row([&sha], |r| r.get(0))?;
                Ok(FileMeta { path, sha256: sha, size: size as usize })
            })
            .collect()
    }

    /// File content and its sha-256 (default: head).
    pub fn read(&self, name: &str, path: &str, revision: Option<i64>) -> Result<(Vec<u8>, String)> {
        let db = self.db.lock().unwrap();
        let (id, head) = Self::project_id(&db, name)?;
        let rev = match revision {
            Some(r) => {
                Self::check_revision(&db, id, r)?;
                r
            }
            None => head.ok_or_else(|| StoreError::NotFound(path.to_string()))?,
        };
        let sha: String = db
            .query_row("SELECT sha256 FROM entries WHERE revision = ?1 AND path = ?2", params![rev, path], |r| r.get(0))
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("{name}/{path}")))?;
        let data: Vec<u8> = db.query_row("SELECT data FROM blobs WHERE sha256 = ?1", [&sha], |r| r.get(0))?;
        Ok((data, sha))
    }

    /// Applies changes atomically as one revision. Returns the new head (or the old one if
    /// nothing changed).
    pub fn commit(&self, name: &str, changes: Vec<Change>, message: &str, source: &str) -> Result<Revision> {
        let mut db = self.db.lock().unwrap();
        let (id, head) = Self::project_id(&db, name)?;
        let mut tree = Self::tree(&db, head)?;
        let before = tree.clone();
        let mut new_blobs: Vec<(String, Vec<u8>)> = vec![];
        let check = |tree: &BTreeMap<String, String>, path: &str, expect: &Expect| -> Result<()> {
            let cur = tree.get(path);
            let ok = match expect {
                Expect::Any => true,
                Expect::Absent => cur.is_none(),
                Expect::Sha(s) => cur == Some(s),
            };
            if ok {
                Ok(())
            } else {
                Err(StoreError::Conflict {
                    path: path.to_string(),
                    current: cur.cloned(),
                    base: match expect {
                        Expect::Sha(s) => Some(s.clone()),
                        _ => None,
                    },
                })
            }
        };
        for ch in changes {
            match ch {
                Change::Put { path, data, expect } => {
                    validate_path(&path)?;
                    if data.len() > MAX_FILE {
                        return Err(StoreError::TooLarge(format!("{path} is {} bytes (max {MAX_FILE})", data.len())));
                    }
                    check(&tree, &path, &expect)?;
                    let sha = sha256(&data);
                    tree.insert(path, sha.clone());
                    new_blobs.push((sha, data));
                }
                Change::Delete { path, expect } => {
                    if !tree.contains_key(&path) {
                        return Err(StoreError::NotFound(format!("{name}/{path}")));
                    }
                    check(&tree, &path, &expect)?;
                    tree.remove(&path);
                }
                Change::Move { from, to } => {
                    validate_path(&to)?;
                    let sha = tree.remove(&from).ok_or_else(|| StoreError::NotFound(format!("{name}/{from}")))?;
                    if tree.contains_key(&to) {
                        return Err(StoreError::Exists(format!("{name}/{to}")));
                    }
                    tree.insert(to, sha);
                }
            }
        }
        if tree.len() > MAX_FILES {
            return Err(StoreError::TooLarge(format!("{} files (max {MAX_FILES})", tree.len())));
        }
        if head.is_some() && tree == before {
            drop(db);
            return self.revision(name, head.unwrap());
        }
        let tx = db.transaction()?;
        for (sha, data) in &new_blobs {
            tx.execute("INSERT OR IGNORE INTO blobs (sha256, size, data) VALUES (?1, ?2, ?3)", params![sha, data.len() as i64, data])?;
        }
        let time = now();
        tx.execute(
            "INSERT INTO revisions (project, parent, time, message, source) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, head, time, message, source],
        )?;
        let rev = tx.last_insert_rowid();
        {
            let mut st = tx.prepare_cached("INSERT INTO entries (revision, path, sha256) VALUES (?1, ?2, ?3)")?;
            for (p, s) in &tree {
                st.execute(params![rev, p, s])?;
            }
        }
        tx.execute("UPDATE projects SET head = ?1 WHERE id = ?2", [rev, id])?;
        tx.commit()?;
        Ok(Revision { id: rev, parent: head, time, message: message.to_string(), source: source.to_string() })
    }

    pub fn revision(&self, name: &str, rev: i64) -> Result<Revision> {
        let db = self.db.lock().unwrap();
        let (id, _) = Self::project_id(&db, name)?;
        db.query_row(
            "SELECT id, parent, time, message, source FROM revisions WHERE id = ?1 AND project = ?2",
            [rev, id],
            |r| Ok(Revision { id: r.get(0)?, parent: r.get(1)?, time: r.get(2)?, message: r.get(3)?, source: r.get(4)? }),
        )
        .optional()?
        .ok_or_else(|| StoreError::NotFound(format!("revision {rev}")))
    }

    /// Revisions, newest first.
    pub fn history(&self, name: &str, limit: usize) -> Result<Vec<Revision>> {
        let db = self.db.lock().unwrap();
        let (id, _) = Self::project_id(&db, name)?;
        let mut st = db.prepare("SELECT id, parent, time, message, source FROM revisions WHERE project = ?1 ORDER BY id DESC LIMIT ?2")?;
        let rows = st.query_map(params![id, limit as i64], |r| {
            Ok(Revision { id: r.get(0)?, parent: r.get(1)?, time: r.get(2)?, message: r.get(3)?, source: r.get(4)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Paths changed between two revisions (`from` = None: everything in `to` is added).
    pub fn diff(&self, name: &str, from: Option<i64>, to: i64) -> Result<Vec<Changed>> {
        let db = self.db.lock().unwrap();
        let (id, _) = Self::project_id(&db, name)?;
        Self::check_revision(&db, id, to)?;
        if let Some(f) = from {
            Self::check_revision(&db, id, f)?;
        }
        let (a, b) = (Self::tree(&db, from)?, Self::tree(&db, Some(to))?);
        let mut out = vec![];
        for (p, s) in &b {
            match a.get(p) {
                None => out.push(Changed { path: p.clone(), kind: ChangeKind::Added }),
                Some(s0) if s0 != s => out.push(Changed { path: p.clone(), kind: ChangeKind::Modified }),
                _ => {}
            }
        }
        for p in a.keys().filter(|p| !b.contains_key(*p)) {
            out.push(Changed { path: p.clone(), kind: ChangeKind::Deleted });
        }
        out.sort_by(|x, y| x.path.cmp(&y.path));
        Ok(out)
    }

    /// Changes made by one revision.
    pub fn changes(&self, name: &str, rev: i64) -> Result<Vec<Changed>> {
        let r = self.revision(name, rev)?;
        self.diff(name, r.parent, rev)
    }

    /// A new revision whose tree is that of `rev`.
    pub fn restore(&self, name: &str, rev: i64, source: &str) -> Result<Revision> {
        let target: Vec<(String, Vec<u8>)> = self.files(name, Some(rev))?.into_iter().map(|f| {
            let (d, _) = self.read(name, &f.path, Some(rev)).unwrap();
            (f.path, d)
        }).collect();
        let current: Vec<String> = self.files(name, None)?.into_iter().map(|f| f.path).collect();
        let keep: std::collections::HashSet<&String> = target.iter().map(|(p, _)| p).collect();
        let mut changes: Vec<Change> =
            current.iter().filter(|p| !keep.contains(p)).map(|p| Change::Delete { path: p.clone(), expect: Expect::Any }).collect();
        changes.extend(target.into_iter().map(|(path, data)| Change::Put { path, data, expect: Expect::Any }));
        self.commit(name, changes, &format!("restore revision {rev}"), source)
    }

    /// Which local files must be uploaded (missing or different here), and which server files
    /// the client does not have.
    pub fn sync_plan(&self, name: &str, local: &BTreeMap<String, String>) -> Result<SyncPlan> {
        let files = self.files(name, None)?;
        let server: BTreeMap<&str, &str> = files.iter().map(|f| (f.path.as_str(), f.sha256.as_str())).collect();
        let upload = local.iter().filter(|(p, s)| server.get(p.as_str()) != Some(&s.as_str())).map(|(p, _)| p.clone()).collect();
        let only_server = server.keys().filter(|p| !local.contains_key(**p)).map(|p| p.to_string()).collect();
        let head = self.project(name)?.head;
        Ok(SyncPlan { head, upload, only_server })
    }

    /// The whole tree of a revision as an archive.
    pub fn export(&self, name: &str, revision: Option<i64>, format: Format) -> Result<Vec<u8>> {
        let files: Vec<(String, Vec<u8>)> =
            self.files(name, revision)?.into_iter().map(|f| Ok((f.path.clone(), self.read(name, &f.path, revision)?.0))).collect::<Result<_>>()?;
        archive::write(format, &files).map_err(|e| StoreError::Other(e.to_string()))
    }

    /// Imports an archive as one revision. `replace`: the project becomes exactly the archive's
    /// files; otherwise they are added or updated and other files stay.
    pub fn import(&self, name: &str, bytes: &[u8], format: Format, replace: bool, message: &str, source: &str) -> Result<Revision> {
        if bytes.len() > MAX_ARCHIVE {
            return Err(StoreError::TooLarge(format!("archive is {} bytes (max {MAX_ARCHIVE})", bytes.len())));
        }
        let files = archive::read(format, bytes, MAX_FILE, MAX_FILES).map_err(|e| StoreError::Invalid(format!("archive: {e}")))?;
        let mut changes = vec![];
        if replace {
            let incoming: std::collections::HashSet<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
            for f in self.files(name, None)? {
                if !incoming.contains(f.path.as_str()) {
                    changes.push(Change::Delete { path: f.path, expect: Expect::Any });
                }
            }
        }
        changes.extend(files.into_iter().map(|(path, data)| Change::Put { path, data, expect: Expect::Any }));
        self.commit(name, changes, message, source)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncPlan {
    pub head: i64,
    /// Local files the server lacks or has different.
    pub upload: Vec<String>,
    /// Server files the client does not have.
    pub only_server: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_rename_copy() {
        let s = Store::open_in_memory().unwrap();
        s.create_project("a").unwrap();
        let head = s.project("a").unwrap().head;
        let b = s.save_build("a", head, true, "t1", "{}", &[("vehicles/x.xml".into(), b"<v/>".to_vec())]).unwrap();
        assert_eq!(s.build("a", None).unwrap().0.id, b.id);
        assert_eq!(s.build_file("a", Some(b.id), "vehicles/x.xml").unwrap(), b"<v/>");
        for _ in 0..KEEP_BUILDS + 3 {
            s.save_build("a", head, true, "t1", "{}", &[("vehicles/x.xml".into(), b"<v/>".to_vec())]).unwrap();
        }
        assert_eq!(s.builds("a", 100).unwrap().len(), KEEP_BUILDS as usize);
        s.rename_project("a", "b").unwrap();
        assert!(s.project("a").is_err());
        assert_eq!(s.builds("b", 1).unwrap().len(), 1);
        s.copy_project("b", None, "c", "web").unwrap();
        assert_eq!(s.files("c", None).unwrap(), s.files("b", None).unwrap());
        assert!(matches!(s.copy_project("b", None, "c", "web"), Err(StoreError::Exists(_))));
        s.delete_project("b").unwrap();
        // Blobs still used by c survive.
        assert!(s.read("c", "swb.toml", None).is_ok());
    }

    fn put(p: &str, d: &str) -> Change {
        Change::Put { path: p.into(), data: d.as_bytes().to_vec(), expect: Expect::Any }
    }

    #[test]
    fn commits_history_and_restore() {
        let s = Store::open_in_memory().unwrap();
        s.create_project("copters").unwrap();
        let r1 = s.commit("copters", vec![put("src/quad.swbl", "vehicle \"q\" {}"), put("lua/brain.lua", "x=1")], "add", "cli").unwrap();
        let r2 = s.commit("copters", vec![put("lua/brain.lua", "x=2")], "edit", "web").unwrap();
        assert_eq!(s.read("copters", "lua/brain.lua", None).unwrap().0, b"x=2");
        assert_eq!(s.read("copters", "lua/brain.lua", Some(r1.id)).unwrap().0, b"x=1");
        let ch = s.changes("copters", r2.id).unwrap();
        assert_eq!(ch.len(), 1);
        assert_eq!(ch[0].kind, ChangeKind::Modified);
        // No-op commit keeps the head.
        assert_eq!(s.commit("copters", vec![put("lua/brain.lua", "x=2")], "same", "web").unwrap().id, r2.id);
        let r3 = s.restore("copters", r1.id, "web").unwrap();
        assert_eq!(s.read("copters", "lua/brain.lua", None).unwrap().0, b"x=1");
        assert_eq!(s.history("copters", 10).unwrap()[0].id, r3.id);
        assert_eq!(s.history("copters", 10).unwrap().len(), 4); // create, add, edit, restore
    }

    #[test]
    fn optimistic_concurrency() {
        let s = Store::open_in_memory().unwrap();
        s.create_project("p").unwrap();
        s.commit("p", vec![put("a.lua", "1")], "m", "cli").unwrap();
        let (_, sha) = s.read("p", "a.lua", None).unwrap();
        // The web UI saves on top of what it read: fine.
        s.commit("p", vec![Change::Put { path: "a.lua".into(), data: b"2".to_vec(), expect: Expect::Sha(sha.clone()) }], "m", "web").unwrap();
        // The CLI still has the old sha: conflict, nothing written.
        let e = s.commit("p", vec![Change::Put { path: "a.lua".into(), data: b"3".to_vec(), expect: Expect::Sha(sha) }], "m", "cli");
        assert!(matches!(e, Err(StoreError::Conflict { .. })));
        assert_eq!(s.read("p", "a.lua", None).unwrap().0, b"2");
        let e = s.commit("p", vec![Change::Put { path: "a.lua".into(), data: b"4".to_vec(), expect: Expect::Absent }], "m", "cli");
        assert!(matches!(e, Err(StoreError::Conflict { .. })));
    }

    #[test]
    fn paths_and_names_are_validated() {
        for bad in ["../x", "/etc/passwd", "a//b", "a/./b", "a\\b", "", "a/", "c:x"] {
            assert!(validate_path(bad).is_err(), "{bad}");
        }
        for good in ["swb.toml", "src/quad.swbl", "lua/my brain-v2.lua", ".swbignore"] {
            assert!(validate_path(good).is_ok(), "{good}");
        }
        assert!(validate_name("my-copters_2").is_ok());
        assert!(validate_name("../x").is_err());
    }

    #[test]
    fn archives_round_trip_and_sync_plan() {
        let s = Store::open_in_memory().unwrap();
        s.create_project("p").unwrap();
        s.commit("p", vec![put("src/a.swbl", "A"), put("lua/b.lua", "B")], "m", "cli").unwrap();
        for f in [Format::Zip, Format::TarGz] {
            let bytes = s.export("p", None, f).unwrap();
            s.create_project("q").unwrap();
            s.import("q", &bytes, f, true, "import", "cli").unwrap();
            assert_eq!(s.files("p", None).unwrap(), s.files("q", None).unwrap());
            s.delete_project("q").unwrap();
        }
        let mut local = BTreeMap::new();
        local.insert("src/a.swbl".to_string(), sha256(b"A"));
        local.insert("lua/b.lua".to_string(), sha256(b"changed"));
        local.insert("lua/new.lua".to_string(), sha256(b"N"));
        let plan = s.sync_plan("p", &local).unwrap();
        assert_eq!(plan.upload, vec!["lua/b.lua".to_string(), "lua/new.lua".to_string()]);
        assert_eq!(plan.only_server, vec!["swb.toml".to_string()]);
    }

    #[test]
    fn persists_on_disk() {
        let dir = std::env::temp_dir().join(format!("swb-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("ws.db");
        {
            let s = Store::open(&db).unwrap();
            s.create_project("p").unwrap();
            s.commit("p", vec![put("a.lua", "1")], "m", "cli").unwrap();
        }
        let s = Store::open(&db).unwrap();
        assert_eq!(s.read("p", "a.lua", None).unwrap().0, b"1");
        std::fs::remove_dir_all(&dir).ok();
    }
}

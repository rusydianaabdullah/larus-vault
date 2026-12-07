use rusqlite::{params, Connection, OptionalExtension};

use crate::{fatal, util, App, Config};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY,
  username TEXT NOT NULL UNIQUE COLLATE NOCASE,
  email TEXT NOT NULL DEFAULT '',
  is_root INTEGER NOT NULL DEFAULT 0,
  kdf_salt TEXT NOT NULL DEFAULT '',
  kdf_iter INTEGER NOT NULL DEFAULT 0,
  auth_hash TEXT NOT NULL DEFAULT '',
  protected_key TEXT NOT NULL DEFAULT '',
  recovery_key TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
  id TEXT PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  token_hash TEXT NOT NULL UNIQUE,
  device TEXT NOT NULL,
  ip TEXT NOT NULL,
  remember INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  last_used_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions(user_id);
CREATE TABLE IF NOT EXISTS tokens (
  token_hash TEXT PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS folders (
  id INTEGER PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name_enc TEXT NOT NULL,
  color TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_folders_user ON folders(user_id);
CREATE TABLE IF NOT EXISTS vaults (
  id INTEGER PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  folder_id INTEGER REFERENCES folders(id) ON DELETE SET NULL,
  data_enc TEXT NOT NULL,
  archived INTEGER NOT NULL DEFAULT 0,
  deleted_at INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_vaults_user ON vaults(user_id);
CREATE TABLE IF NOT EXISTS audit (
  id INTEGER PRIMARY KEY,
  user_id INTEGER,
  username TEXT NOT NULL,
  action TEXT NOT NULL,
  ip TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audit_user ON audit(user_id, created_at);
";

pub fn open(cfg: &Config) -> Connection {
    if let Some(dir) = std::path::Path::new(&cfg.db_path).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let conn = Connection::open(&cfg.db_path).unwrap_or_else(|e| fatal(&format!("open database: {e}")));
    // Raw 256-bit SQLCipher key; db_key was validated as hex, so it is safe to inline.
    let setup = || -> rusqlite::Result<()> {
        conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", cfg.db_key))?;
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000; PRAGMA secure_delete = ON;")?;
        conn.execute_batch(SCHEMA)?;
        // v2: per-session key that unwraps the browser's locally stored vault key.
        let has_col = conn.prepare("SELECT client_key FROM sessions LIMIT 0").is_ok();
        if !has_col {
            conn.execute_batch("ALTER TABLE sessions ADD COLUMN client_key TEXT NOT NULL DEFAULT ''")?;
        }
        // v3: nested folders.
        if conn.prepare("SELECT parent_id FROM folders LIMIT 0").is_err() {
            conn.execute_batch("ALTER TABLE folders ADD COLUMN parent_id INTEGER REFERENCES folders(id) ON DELETE SET NULL")?;
        }
        Ok(())
    };
    if let Err(e) = setup() {
        fatal(&format!("cannot open database (wrong DB_KEY?): {e}"));
    }
    conn
}

pub fn ensure_root(app: &App) {
    let now = util::now();
    let db = app.db();
    let existing: Option<(i64, String)> = db
        .query_row("SELECT id, auth_hash FROM users WHERE is_root = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .unwrap_or_else(|e| fatal(&format!("root user: {e}")));
    let result = match &existing {
        None => db.execute(
            "INSERT INTO users (username, email, is_root, created_at, updated_at) VALUES (?1, ?2, 1, ?3, ?3)",
            params![app.cfg.root_user, app.cfg.root_email, now],
        ),
        Some((id, _)) => db.execute("UPDATE users SET username = ?1, email = ?2 WHERE id = ?3", params![app.cfg.root_user, app.cfg.root_email, id]),
    };
    if let Err(e) = result {
        fatal(&format!("root user: {e}"));
    }
    if existing.map(|(_, h)| h.is_empty()).unwrap_or(true) {
        let code = util::base32(&util::random_bytes(10));
        println!("==============================================================");
        println!(" FIRST-TIME SETUP: log in as {:?} with setup code: {code}", app.cfg.root_user);
        println!("==============================================================");
        *app.setup_code.lock().unwrap() = code;
    }
}

impl App {
    pub fn audit(&self, user_id: i64, username: &str, action: &str, ip: &str, detail: &str) {
        let uid = (user_id != 0).then_some(user_id);
        let _ = self.db().execute(
            "INSERT INTO audit (user_id, username, action, ip, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![uid, username, action, ip, detail, util::now()],
        );
    }
}

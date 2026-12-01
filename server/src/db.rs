//! SQLite access: one writer connection plus a few readers, all in WAL mode.
//!
//! SQLite allows one writer at a time anyway, so a single writer behind a
//! mutex avoids SQLITE_BUSY churn; readers run concurrently against the WAL.
//! All calls hop onto tokio's blocking pool so the async workers never stall.

use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Must stay identical to src/db/index.ts + src/db/santa-ddl.ts so the
/// existing production file opens unchanged.
pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS users (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  avatar_shape TEXT NOT NULL,
  avatar_glaze TEXT NOT NULL,
  avatar_pattern TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS users_name_idx ON users (name);
CREATE UNIQUE INDEX IF NOT EXISTS users_name_ci_uniq ON users (lower(name));

CREATE TABLE IF NOT EXISTS meetups (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  location TEXT NOT NULL,
  date TEXT NOT NULL,
  time TEXT NOT NULL,
  note TEXT,
  created_by TEXT NOT NULL REFERENCES users(id),
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS meetups_date_idx ON meetups (date);

CREATE TABLE IF NOT EXISTS rsvps (
  id TEXT PRIMARY KEY,
  meetup_id TEXT NOT NULL REFERENCES meetups(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id),
  status TEXT NOT NULL CHECK (status IN ('yes', 'no', 'maybe')),
  updated_at INTEGER NOT NULL,
  UNIQUE(meetup_id, user_id)
);
CREATE INDEX IF NOT EXISTS rsvps_meetup_id_idx ON rsvps (meetup_id);

CREATE TABLE IF NOT EXISTS comments (
  id TEXT PRIMARY KEY,
  meetup_id TEXT NOT NULL REFERENCES meetups(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id),
  body TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS comments_meetup_id_idx ON comments (meetup_id);

CREATE TABLE IF NOT EXISTS gallery_photos (
  id TEXT PRIMARY KEY,
  meetup_id TEXT NOT NULL REFERENCES meetups(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id),
  filename TEXT NOT NULL,
  caption TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS gallery_photos_meetup_id_idx ON gallery_photos (meetup_id);

CREATE TABLE IF NOT EXISTS santa_exchange (
  id TEXT PRIMARY KEY,
  year INTEGER NOT NULL,
  budget_text TEXT,
  deadline_date TEXT,
  house_rules TEXT,
  no_mutual_pairs INTEGER NOT NULL DEFAULT 0,
  draw_status TEXT NOT NULL DEFAULT 'none' CHECK (draw_status IN ('none','drawn','unsealed')),
  drawn_at INTEGER,
  unsealed_at INTEGER
);
CREATE TABLE IF NOT EXISTS santa_participants (
  user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  reveal_pin_hash TEXT,
  joined_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS santa_exclusions (
  a_id TEXT NOT NULL REFERENCES santa_participants(user_id) ON DELETE CASCADE,
  b_id TEXT NOT NULL REFERENCES santa_participants(user_id) ON DELETE CASCADE,
  note TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS santa_exclusions_pair_uniq ON santa_exclusions (a_id, b_id);
CREATE INDEX IF NOT EXISTS santa_exclusions_b_idx ON santa_exclusions (b_id);
CREATE TABLE IF NOT EXISTS santa_assignments (
  giver_id TEXT PRIMARY KEY REFERENCES santa_participants(user_id) ON DELETE CASCADE,
  receiver_id TEXT NOT NULL UNIQUE REFERENCES santa_participants(user_id) ON DELETE CASCADE,
  revealed_at INTEGER
);
CREATE TABLE IF NOT EXISTS santa_wish_items (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  url TEXT,
  price_note TEXT,
  position INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS santa_wish_items_user_idx ON santa_wish_items (user_id, position);
CREATE TABLE IF NOT EXISTS santa_audit_log (
  id TEXT PRIMARY KEY,
  actor_id TEXT REFERENCES users(id) ON DELETE SET NULL,
  action TEXT NOT NULL,
  detail TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS santa_audit_log_created_idx ON santa_audit_log (created_at);
"#;

#[derive(Clone)]
pub struct Db(Arc<Inner>);

struct Inner {
    writer: Mutex<Connection>,
    readers: Vec<Mutex<Connection>>,
    next: AtomicUsize,
}

pub type DbResult<T> = Result<T, rusqlite::Error>;

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -4000;",
    )
}

impl Db {
    pub fn open(path: &Path, readers: usize) -> rusqlite::Result<Self> {
        let writer = Connection::open(path)?;
        writer.pragma_update(None, "journal_mode", "WAL")?;
        configure(&writer)?;
        writer.execute_batch(SCHEMA)?;
        // Secret Santa's single exchange row (the old app created it lazily)
        let year = crate::ics::civil_from_days(crate::util::now_ms().div_euclid(86_400_000)).0;
        writer.execute("INSERT OR IGNORE INTO santa_exchange (id, year) VALUES ('singleton', ?1)", [year])?;
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI;
        let readers = (0..readers.max(1))
            .map(|_| {
                let c = Connection::open_with_flags(path, flags)?;
                configure(&c)?;
                Ok(Mutex::new(c))
            })
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Db(Arc::new(Inner { writer: Mutex::new(writer), readers, next: AtomicUsize::new(0) })))
    }

    /// Run a read-only closure on a reader connection.
    pub async fn read<T, F>(&self, f: F) -> DbResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> DbResult<T> + Send + 'static,
    {
        let inner = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let n = inner.readers.len();
            let start = inner.next.fetch_add(1, Ordering::Relaxed);
            // Prefer an idle reader; otherwise wait on our round-robin slot.
            for i in 0..n {
                if let Ok(conn) = inner.readers[(start + i) % n].try_lock() {
                    return f(&conn);
                }
            }
            let conn = inner.readers[start % n].lock().unwrap_or_else(|e| e.into_inner());
            f(&conn)
        })
        .await
        .expect("db task panicked")
    }

    /// Run a closure on the single writer connection (reads see its own writes).
    pub async fn write<T, F>(&self, f: F) -> DbResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> DbResult<T> + Send + 'static,
    {
        let inner = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = inner.writer.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut conn)
        })
        .await
        .expect("db task panicked")
    }

    /// `write` for closures that produce user-facing API errors themselves.
    pub async fn write_api<T, F>(&self, f: F) -> crate::ApiResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> crate::ApiResult<T> + Send + 'static,
    {
        let inner = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = inner.writer.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut conn)
        })
        .await
        .expect("db task panicked")
    }
}

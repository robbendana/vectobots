//! SQLite WAL connection pool: one serialized writer plus bounded concurrent read-only connections.

use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

/// Default maximum number of concurrent read-only connections per file-backed database.
pub const DEFAULT_READERS: usize = 4;
const MAX_CACHED_POOLS: usize = 12;

/// A serialized writer plus an optional pool of concurrent read-only connections.
/// `:memory:` databases use single-connection fallback (`readers: None`) because separate
/// in-memory opens create isolated empty databases.
pub struct WalPool {
    writer: Mutex<Connection>,
    readers: Option<ReaderPool>,
}

struct ReaderState {
    idle: Vec<Connection>,
    open: usize,
    max: usize,
}

struct ReaderPool {
    path: PathBuf,
    state: Mutex<ReaderState>,
    avail: Condvar,
}

struct ReaderGuard<'a> {
    conn: Option<Connection>,
    pool: &'a ReaderPool,
}

impl Drop for ReaderGuard<'_> {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            let mut st = self.pool.state.lock().unwrap_or_else(|e| e.into_inner());
            st.idle.push(conn);
            self.pool.avail.notify_one();
        }
    }
}

fn open_reader(path: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let c = Connection::open_with_flags(path, flags)?;
    c.execute_batch(
        "PRAGMA busy_timeout = 5000;
         PRAGMA query_only = ON;",
    )?;
    Ok(c)
}

impl ReaderPool {
    fn new(path: PathBuf, max: usize) -> Self {
        Self {
            path,
            state: Mutex::new(ReaderState {
                idle: Vec::new(),
                open: 0,
                max: max.max(1),
            }),
            avail: Condvar::new(),
        }
    }

    fn checkout(&self) -> rusqlite::Result<ReaderGuard<'_>> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(conn) = st.idle.pop() {
                return Ok(ReaderGuard {
                    conn: Some(conn),
                    pool: self,
                });
            }
            if st.open < st.max {
                st.open += 1;
                drop(st);
                match open_reader(&self.path) {
                    Ok(conn) => {
                        return Ok(ReaderGuard {
                            conn: Some(conn),
                            pool: self,
                        });
                    }
                    Err(e) => {
                        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                        st.open = st.open.saturating_sub(1);
                        self.avail.notify_one();
                        return Err(e);
                    }
                }
            }
            st = self.avail.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }
}

fn is_memory_path(path: &Path) -> bool {
    path == Path::new(":memory:") || path.as_os_str().is_empty()
}

#[cfg(unix)]
fn set_mode_0600(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_mode_0600(_path: &Path) {}

fn restrict_sidecars(path: &Path) {
    set_mode_0600(path);
    for suffix in ["-wal", "-shm"] {
        let mut s = path.as_os_str().to_os_string();
        s.push(suffix);
        let sidecar = PathBuf::from(s);
        if sidecar.exists() {
            set_mode_0600(&sidecar);
        }
    }
}

fn configure_writer(c: &Connection, memory: bool) -> rusqlite::Result<()> {
    c.execute_batch("PRAGMA busy_timeout = 5000;")?;
    if !memory {
        c.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )?;
    }
    c.execute_batch("PRAGMA foreign_keys = ON;")
}

impl WalPool {
    /// Opens `path`, runs `init` on the serialized writer, and configures lazy bounded
    /// concurrent `query_only` readers for file-backed databases.
    pub fn open(
        path: &Path,
        reader_count: usize,
        chmod_0600: bool,
        init: impl FnOnce(&Connection) -> rusqlite::Result<()>,
    ) -> rusqlite::Result<Self> {
        let memory = is_memory_path(path);
        let writer = Connection::open(path)?;
        if chmod_0600 && !memory {
            set_mode_0600(path);
        }
        configure_writer(&writer, memory)?;
        init(&writer)?;
        if chmod_0600 && !memory {
            restrict_sidecars(path);
        }
        let readers = if memory {
            None
        } else {
            // Verify one read-only connection can open now, keeping zero idle reader FDs until read load demands it.
            let pool = ReaderPool::new(path.to_path_buf(), reader_count);
            drop(pool.checkout()?);
            Some(pool)
        };
        Ok(Self {
            writer: Mutex::new(writer),
            readers,
        })
    }

    /// Runs `f` with exclusive access to the serialized writer connection.
    pub fn write<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        let guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    pub(crate) fn lock_writer(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `f` on a pooled read-only connection (or the writer for `:memory:` DBs).
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        if let Some(pool) = &self.readers {
            if let Ok(guard) = pool.checkout() {
                return f(guard.conn.as_ref().expect("checked-out reader connection"));
            }
        }
        self.write(f)
    }
}

/// Path-keyed bounded cache of open `WalPool`s. Evicts deleted paths and oldest unused pools
/// so parallel tests never accumulate unbounded SQLite file descriptors.
pub struct PoolRegistry {
    pools: Mutex<Vec<(PathBuf, Arc<WalPool>)>>,
}

impl PoolRegistry {
    pub fn new() -> Self {
        Self {
            pools: Mutex::new(Vec::new()),
        }
    }

    pub fn get_or_open(
        &self,
        path: &Path,
        reader_count: usize,
        chmod_0600: bool,
        init: impl FnOnce(&Connection) -> rusqlite::Result<()>,
    ) -> rusqlite::Result<Arc<WalPool>> {
        let key = path.to_path_buf();
        let mut list = self.pools.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|(p, _)| p.exists() || *p == key);
        if let Some(pos) = list.iter().position(|(p, _)| *p == key) {
            let entry = list.remove(pos);
            let cloned = Arc::clone(&entry.1);
            list.push(entry);
            return Ok(cloned);
        }
        let pool = Arc::new(WalPool::open(path, reader_count, chmod_0600, init)?);
        if list.len() >= MAX_CACHED_POOLS {
            list.remove(0);
        }
        list.push((key, Arc::clone(&pool)));
        Ok(pool)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    fn temp_db(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("superbot-pool-{name}-{}-{}", std::process::id(), crate::short_id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("test.sqlite");
        (dir, db)
    }

    fn init_table(c: &Connection) -> rusqlite::Result<()> {
        c.execute_batch("CREATE TABLE IF NOT EXISTS items (id INTEGER PRIMARY KEY AUTOINCREMENT, v INTEGER NOT NULL);")
    }

    #[test]
    fn concurrent_readers_overlap_without_blocking() {
        let (dir, db) = temp_db("overlap");
        let pool = Arc::new(WalPool::open(&db, 4, false, init_table).unwrap());
        pool.write(|c| c.execute("INSERT INTO items (v) VALUES (42)", []).unwrap());

        let barrier = Arc::new(Barrier::new(2));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let p = Arc::clone(&pool);
            let b = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                p.read(|c| {
                    let v: i64 = c.query_row("SELECT v FROM items LIMIT 1", [], |r| r.get(0)).unwrap();
                    b.wait();
                    v
                })
            }));
        }
        for h in handles {
            assert_eq!(h.join().unwrap(), 42);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reader_enforces_query_only() {
        let (dir, db) = temp_db("ro");
        let pool = WalPool::open(&db, 2, true, init_table).unwrap();
        let err = pool.read(|c| c.execute("INSERT INTO items (v) VALUES (1)", [])).unwrap_err();
        assert!(err.to_string().to_lowercase().contains("readonly"), "{err}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&db).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn in_memory_fallback_shares_writer_and_reader_state() {
        let pool = WalPool::open(Path::new(":memory:"), 4, false, init_table).unwrap();
        pool.write(|c| c.execute("INSERT INTO items (v) VALUES (99)", []).unwrap());
        let got: i64 = pool.read(|c| c.query_row("SELECT v FROM items LIMIT 1", [], |r| r.get(0)).unwrap());
        assert_eq!(got, 99);
    }

    #[test]
    fn stress_readers_and_writers_without_deadlock_or_busy() {
        let (dir, db) = temp_db("stress");
        let pool = Arc::new(WalPool::open(&db, DEFAULT_READERS, false, init_table).unwrap());

        let mut writers = Vec::new();
        for w in 0..4 {
            let p = Arc::clone(&pool);
            writers.push(std::thread::spawn(move || {
                for i in 0..40 {
                    p.write(|c| {
                        c.execute("INSERT INTO items (v) VALUES (?)", [w * 100 + i]).unwrap();
                    });
                }
            }));
        }
        let mut readers = Vec::new();
        for _ in 0..8 {
            let p = Arc::clone(&pool);
            readers.push(std::thread::spawn(move || {
                for _ in 0..60 {
                    let count: i64 = p.read(|c| c.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0)).unwrap());
                    assert!(count >= 0);
                }
            }));
        }
        for h in writers {
            h.join().unwrap();
        }
        for h in readers {
            h.join().unwrap();
        }
        let final_count: i64 = pool.read(|c| c.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0)).unwrap());
        assert_eq!(final_count, 160);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reopen_is_idempotent_and_preserves_data() {
        let (dir, db) = temp_db("reopen");
        {
            let p1 = WalPool::open(&db, 2, false, init_table).unwrap();
            p1.write(|c| c.execute("INSERT INTO items (v) VALUES (7)", []).unwrap());
        }
        let p2 = WalPool::open(&db, 2, false, init_table).unwrap();
        let v: i64 = p2.read(|c| c.query_row("SELECT v FROM items LIMIT 1", [], |r| r.get(0)).unwrap());
        assert_eq!(v, 7);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

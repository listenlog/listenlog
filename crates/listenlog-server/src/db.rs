use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use listenlog_core::NoopProgressSink;
use listenlog_store_sqlite::{ConnectionProfile, SqliteStore, StoreError};
use tokio::sync::{Semaphore, mpsc, oneshot};

use crate::error::ServerError;

/// Bounded writer actor queue capacity (SPEC-ARCHITECTURE §1 & ADR-0008).
pub const WRITER_QUEUE_CAPACITY: usize = 64;

/// Number of persistent `SQLITE_OPEN_READ_ONLY` connections (`2 * 2 MiB = 4 MiB` cache).
pub const READ_POOL_SIZE: usize = 2;

type WriterJob = Box<dyn FnOnce(&mut SqliteStore) + Send + 'static>;

/// Single dedicated SQLite writer thread actor (bounded `mpsc`, `ConnectionProfile::ServerWriter`).
#[derive(Clone)]
pub struct WriterHandle {
    tx: mpsc::Sender<WriterJob>,
}

impl WriterHandle {
    /// Enqueues a write closure onto the single SQLite writer thread.
    /// Returns `503 Service Unavailable` (`Retry-After: 2`) immediately when the queue is full.
    pub async fn run<F, T>(&self, job: F) -> Result<T, ServerError>
    where
        F: FnOnce(&mut SqliteStore) -> Result<T, StoreError> + Send + 'static,
        T: Send + 'static,
    {
        let (reply_tx, reply_rx) = oneshot::channel();
        let boxed: WriterJob = Box::new(move |store| {
            let res = job(store);
            let _ = reply_tx.send(res);
        });
        self.tx.try_send(boxed).map_err(|err| match err {
            mpsc::error::TrySendError::Full(_) => ServerError::ServiceUnavailable {
                message: "database writer queue saturated; retry shortly".to_string(),
                retry_after: 2,
            },
            mpsc::error::TrySendError::Closed(_) => {
                ServerError::Internal("database writer actor stopped".to_string())
            }
        })?;
        reply_rx
            .await
            .map_err(|_| ServerError::Internal("database writer dropped reply".to_string()))?
            .map_err(ServerError::from)
    }
}

/// Bounded pool of 2 persistent `SQLITE_OPEN_READ_ONLY` connections (`ConnectionProfile::ServerReader`).
#[derive(Clone)]
pub struct ReadPool {
    sem: Arc<Semaphore>,
    conns: Arc<Mutex<Vec<SqliteStore>>>,
}

impl ReadPool {
    fn open(db_path: &Path) -> Result<Self, StoreError> {
        let mut conns = Vec::with_capacity(READ_POOL_SIZE);
        for _ in 0..READ_POOL_SIZE {
            conns.push(SqliteStore::open_read_only(db_path)?);
        }
        Ok(Self {
            sem: Arc::new(Semaphore::new(READ_POOL_SIZE)),
            conns: Arc::new(Mutex::new(conns)),
        })
    }

    /// Executes a read-only closure on a borrowed `SQLITE_OPEN_READ_ONLY` connection inside `spawn_blocking`.
    pub async fn run<F, T>(&self, job: F) -> Result<T, ServerError>
    where
        F: FnOnce(&SqliteStore) -> Result<T, StoreError> + Send + 'static,
        T: Send + 'static,
    {
        let permit = self
            .sem
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| ServerError::Internal("read pool closed".to_string()))?;
        let conns = Arc::clone(&self.conns);
        tokio::task::spawn_blocking(move || {
            let store = {
                let mut guard = conns
                    .lock()
                    .map_err(|_| StoreError::InvalidData("read pool lock poisoned".to_string()))?;
                guard
                    .pop()
                    .ok_or_else(|| StoreError::InvalidData("read pool exhausted".to_string()))?
            };
            let result = job(&store);
            if let Ok(mut guard) = conns.lock() {
                guard.push(store);
            }
            drop(permit);
            result
        })
        .await
        .map_err(|err| ServerError::Internal(format!("read task panicked: {err}")))?
        .map_err(ServerError::from)
    }
}

/// Opens and migrates the single SQLite writer connection first (marking stale running batches),
/// spawns the dedicated writer thread, and then opens the 2 persistent `SQLITE_OPEN_READ_ONLY` connections.
///
/// Heavy orphan recovery (`count_orphaned_raw_events` + `run_dedupe`) is deferred to a background
/// task via `spawn_startup_orphan_recovery` so the HTTP server binds immediately.
pub fn open_server_db(db_path: &Path) -> Result<(WriterHandle, ReadPool), StoreError> {
    let mut writer_store =
        SqliteStore::open_with_profile(db_path, ConnectionProfile::ServerWriter)?;
    let stale = writer_store.mark_stale_running_batches_failed()?;
    if stale > 0 {
        tracing::warn!(
            stale,
            "marked stale running import batches as failed on startup"
        );
    }

    let read_pool = ReadPool::open(db_path)?;

    let (tx, mut rx) = mpsc::channel::<WriterJob>(WRITER_QUEUE_CAPACITY);
    thread::Builder::new()
        .name("listenlog-sqlite-writer".to_string())
        .spawn(move || {
            while let Some(job) = rx.blocking_recv() {
                job(&mut writer_store);
            }
        })
        .map_err(|err| StoreError::InvalidData(format!("failed spawning writer thread: {err}")))?;

    Ok((WriterHandle { tx }, read_pool))
}

/// Checks for orphaned `raw_events` in the background after startup so `TcpListener::bind` never blocks.
pub fn spawn_startup_orphan_recovery(writer: WriterHandle) {
    tokio::spawn(async move {
        let _ = writer
            .run(|store| {
                let orphans = store.count_orphaned_raw_events()?;
                if orphans > 0 {
                    tracing::info!(
                        orphans,
                        "recovering orphaned raw_events via background dedupe"
                    );
                    let cfg = store.read_dedupe_config()?;
                    let _ = store.run_dedupe(cfg, false, false, 0, &NoopProgressSink)?;
                }
                Ok(())
            })
            .await;
    });
}

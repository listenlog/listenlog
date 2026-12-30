use directories::ProjectDirs;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, fmt};

/// Guard keeping the non-blocking rolling file appender flushed until process exit.
pub struct LoggingGuard {
    _file_guard: Option<WorkerGuard>,
}

/// Initializes `tracing` with:
/// - `stderr` layer (default `warn`, overridden by `RUST_LOG`; never writes to `stdout`)
/// - daily rolling file layer in OS data dir `listenlog/logs/listenlog.log` (retains 7 days, default `info`)
///
/// Logs record operational timings, counts, and errors only — never track metadata or secrets.
pub fn init_logging(verbose: bool) -> LoggingGuard {
    let default_stderr = if verbose {
        "listenlog=info,listenlog_cli=info,warn"
    } else {
        "warn"
    };
    let stderr_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_stderr));
    let stderr_layer = fmt::layer()
        .with_writer(std::io::stderr)
        .with_target(false)
        .without_time()
        .with_filter(stderr_filter);

    let (file_layer, file_guard) = build_file_layer();

    let _ = tracing_subscriber::registry()
        .with(stderr_layer)
        .with(file_layer)
        .try_init();

    LoggingGuard {
        _file_guard: file_guard,
    }
}

fn build_file_layer<S>() -> (Option<Box<dyn Layer<S> + Send + Sync>>, Option<WorkerGuard>)
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    let Some(dirs) = ProjectDirs::from("", "", "listenlog") else {
        return (None, None);
    };
    let log_dir = dirs.data_dir().join("logs");
    if std::fs::create_dir_all(&log_dir).is_err() {
        return (None, None);
    }

    let Ok(appender) = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("listenlog.log")
        .max_log_files(7)
        .build(&log_dir)
    else {
        return (None, None);
    };

    let (non_blocking, guard) = tracing_appender::non_blocking(appender);
    let file_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("listenlog=info,listenlog_cli=info"));
    let layer = fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_target(true)
        .with_filter(file_filter);

    (Some(Box::new(layer)), Some(guard))
}

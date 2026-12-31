use serde::{Deserialize, Serialize};

/// Uniform progress telemetry shared across CLI `indicatif` bars and Phase 3 server SSE streams.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
pub enum ProgressEvent {
    StageStarted {
        stage: String,
        #[cfg_attr(feature = "ts", ts(type = "number | null"))]
        total: Option<u64>,
    },
    Progress {
        stage: String,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        current: u64,
        #[cfg_attr(feature = "ts", ts(type = "number | null"))]
        total: Option<u64>,
        message: Option<String>,
    },
    StageFinished {
        stage: String,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        processed: u64,
    },
    Warning {
        origin: String,
        message: String,
    },
    JobCompleted {
        summary: String,
    },
    JobFailed {
        error: String,
    },
}

/// Sink implemented by CLI (`indicatif`), TUI, or server SSE adapters to receive progress events.
pub trait ProgressSink: Send + Sync {
    fn emit(&self, event: ProgressEvent);
}

/// No-op sink used in tests, `--quiet`, and `--json` modes.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopProgressSink;

impl ProgressSink for NoopProgressSink {
    fn emit(&self, _event: ProgressEvent) {}
}

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use listenlog_core::{ProgressEvent, ProgressSink};

/// 2-line transient `indicatif` cockpit:
/// - Top bar: overall stage/event count + integer throughput (`events/s`)
/// - Bottom bar: active file/phase spinner
///
/// Clears cleanly on `finish_and_clear()` before the final summary is printed.
pub struct IndicatifCockpit {
    multi: MultiProgress,
    overall: ProgressBar,
    active: ProgressBar,
    state: Mutex<CockpitState>,
}

struct CockpitState {
    started: Instant,
    completed_batches: u64,
    total_events: u64,
}

impl IndicatifCockpit {
    #[must_use]
    pub fn new() -> Self {
        let multi = MultiProgress::new();

        let overall = multi.add(ProgressBar::new_spinner());
        if let Ok(style) = ProgressStyle::with_template("{spinner:.cyan} [{elapsed_precise}] {msg}")
        {
            overall.set_style(style);
        }
        overall.enable_steady_tick(Duration::from_millis(120));
        overall.set_message("Starting...");

        let active = multi.add(ProgressBar::new_spinner());
        if let Ok(style) = ProgressStyle::with_template("  {spinner:.green} {msg}") {
            active.set_style(style);
        }
        active.enable_steady_tick(Duration::from_millis(120));

        Self {
            multi,
            overall,
            active,
            state: Mutex::new(CockpitState {
                started: Instant::now(),
                completed_batches: 0,
                total_events: 0,
            }),
        }
    }

    /// Clears both transient progress bars so subsequent stdout output is spotless.
    pub fn finish_and_clear(&self) {
        self.active.finish_and_clear();
        self.overall.finish_and_clear();
        let _ = self.multi.clear();
    }

    fn refresh_overall(&self, state: &CockpitState, label: &str) {
        let elapsed = state.started.elapsed().as_secs_f64();
        let rate = if elapsed > 0.05 {
            (state.total_events as f64 / elapsed).round() as u64
        } else {
            state.total_events
        };
        self.overall.set_message(format!(
            "{label} | {} batch(es) | {} events ({rate}/s)",
            state.completed_batches, state.total_events
        ));
    }
}

impl ProgressSink for IndicatifCockpit {
    fn emit(&self, event: ProgressEvent) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };

        match event {
            ProgressEvent::StageStarted { stage, total } => {
                let (verb, label) = format_stage(&stage);
                if let Some(n) = total {
                    self.active.set_message(format!("{verb} {label} (0/{n})"));
                } else {
                    self.active.set_message(format!("{verb} {label}..."));
                }
                self.refresh_overall(&state, verb);
            }
            ProgressEvent::Progress {
                stage,
                current,
                total,
                message,
            } => {
                let (verb, label) = format_stage(&stage);
                if let Some(msg) = message {
                    self.active.set_message(msg);
                } else if let Some(len) = total {
                    self.active
                        .set_message(format!("{verb} {label} ({current}/{len})"));
                } else {
                    self.active
                        .set_message(format!("{verb} {label} ({current})"));
                }
            }
            ProgressEvent::StageFinished { stage, processed } => {
                let (verb, _) = format_stage(&stage);
                if stage.starts_with("import:") {
                    state.completed_batches += 1;
                    state.total_events += processed;
                } else if stage == "dedupe" || stage.starts_with("export:") {
                    state.total_events = state.total_events.max(processed);
                }
                self.refresh_overall(&state, verb);
            }
            ProgressEvent::Warning { origin, message } => {
                tracing::warn!(origin = %origin, "{message}");
            }
        }
    }
}

/// CLI progress sink wrapper supporting clean clearing before printing final output.
pub enum CliProgress {
    Interactive(IndicatifCockpit),
    Silent,
}

impl CliProgress {
    #[must_use]
    pub fn new(interactive: bool) -> Self {
        if interactive {
            Self::Interactive(IndicatifCockpit::new())
        } else {
            Self::Silent
        }
    }

    pub fn clear(&self) {
        if let Self::Interactive(cockpit) = self {
            cockpit.finish_and_clear();
        }
    }
}

impl ProgressSink for CliProgress {
    fn emit(&self, event: ProgressEvent) {
        if let Self::Interactive(cockpit) = self {
            cockpit.emit(event);
        }
    }
}

fn format_stage(stage: &str) -> (&'static str, String) {
    if let Some(rest) = stage.strip_prefix("parse:") {
        ("Parsing", short_origin(rest))
    } else if let Some(rest) = stage.strip_prefix("import:") {
        ("Importing", short_origin(rest))
    } else if let Some(rest) = stage.strip_prefix("export:") {
        ("Exporting", rest.to_string())
    } else if stage == "dedupe" {
        ("Deduplicating", "canonical listens".to_string())
    } else {
        ("Working", stage.to_string())
    }
}

fn short_origin(origin: &str) -> String {
    let target = origin.rsplit("::").next().unwrap_or(origin);
    Path::new(target)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(target)
        .to_string()
}

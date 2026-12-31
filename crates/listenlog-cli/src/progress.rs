use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use listenlog_core::{ProgressEvent, ProgressSink};

use crate::commands::fmt_count;

/// Lazy 2-line transient `indicatif` cockpit:
/// - Does NOT render anything until the first `ProgressEvent` arrives (so instant read-only
///   commands like `query`, `stats`, and `doctor` never flash a spinner).
/// - Default mode: warm, human-readable progress ("Saving plays to library... (142,300 plays)")
/// - Verbose mode: full technical counters, batch counts, and throughput (`events/s`)
///
/// Clears cleanly on `finish_and_clear()` before the final summary is printed.
pub struct IndicatifCockpit {
    verbose: bool,
    state: Mutex<CockpitState>,
}

struct ActiveBars {
    multi: MultiProgress,
    overall: ProgressBar,
    active: ProgressBar,
}

struct CockpitState {
    bars: Option<ActiveBars>,
    started: Instant,
    completed_batches: u64,
    total_events: u64,
}

impl IndicatifCockpit {
    #[must_use]
    pub fn new(verbose: bool) -> Self {
        Self {
            verbose,
            state: Mutex::new(CockpitState {
                bars: None,
                started: Instant::now(),
                completed_batches: 0,
                total_events: 0,
            }),
        }
    }

    /// Clears both transient progress bars so subsequent stdout output is spotless.
    pub fn finish_and_clear(&self) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if let Some(bars) = state.bars.take() {
            bars.active.finish_and_clear();
            bars.overall.finish_and_clear();
            let _ = bars.multi.clear();
        }
    }

    fn ensure_bars<'a>(&self, state: &'a mut CockpitState) -> &'a ActiveBars {
        state.bars.get_or_insert_with(|| {
            state.started = Instant::now();
            let multi = MultiProgress::new();

            let overall = multi.add(ProgressBar::new_spinner());
            let overall_tpl = if self.verbose {
                "{spinner:.cyan} [{elapsed_precise}] {msg}"
            } else {
                "{spinner:.cyan} {msg}"
            };
            if let Ok(style) = ProgressStyle::with_template(overall_tpl) {
                overall.set_style(style);
            }
            overall.enable_steady_tick(Duration::from_millis(120));

            let active = multi.add(ProgressBar::new_spinner());
            if let Ok(style) = ProgressStyle::with_template("  {msg:.dim}") {
                active.set_style(style);
            }
            active.enable_steady_tick(Duration::from_millis(120));

            ActiveBars {
                multi,
                overall,
                active,
            }
        })
    }

    fn refresh_overall(&self, state: &CockpitState, stage: &str) {
        let Some(ref bars) = state.bars else {
            return;
        };
        if self.verbose {
            let elapsed = state.started.elapsed().as_secs_f64();
            let rate = if elapsed > 0.05 {
                (state.total_events as f64 / elapsed).round() as u64
            } else {
                state.total_events
            };
            let (verb, _) = format_stage_verbose(stage);
            bars.overall.set_message(format!(
                "{verb} | {} batch(es) | {} events ({}/s)",
                state.completed_batches,
                fmt_count(state.total_events),
                fmt_count(rate)
            ));
        } else {
            let phrase = friendly_phase(stage);
            if state.total_events > 0 {
                bars.overall.set_message(format!(
                    "{phrase} ({} plays)",
                    fmt_count(state.total_events)
                ));
            } else {
                bars.overall.set_message(phrase.to_string());
            }
        }
    }
}

impl ProgressSink for IndicatifCockpit {
    fn emit(&self, event: ProgressEvent) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };

        match event {
            ProgressEvent::StageStarted { stage, total } => {
                let msg = if self.verbose {
                    let (verb, label) = format_stage_verbose(&stage);
                    if let Some(n) = total {
                        format!("{verb} {label} (0/{n})")
                    } else {
                        format!("{verb} {label}...")
                    }
                } else {
                    friendly_detail(&stage)
                };
                self.ensure_bars(&mut state).active.set_message(msg);
                self.refresh_overall(&state, &stage);
            }
            ProgressEvent::Progress {
                stage,
                current,
                total,
                message,
            } => {
                let msg = if self.verbose {
                    let (verb, label) = format_stage_verbose(&stage);
                    if let Some(m) = message {
                        Some(m)
                    } else if let Some(len) = total {
                        Some(format!("{verb} {label} ({current}/{len})"))
                    } else {
                        Some(format!("{verb} {label} ({current})"))
                    }
                } else if let Some(len) = total {
                    let detail = friendly_detail(&stage);
                    Some(format!(
                        "{detail} ({} / {})",
                        fmt_count(current),
                        fmt_count(len)
                    ))
                } else {
                    message
                };
                if let Some(m) = msg {
                    self.ensure_bars(&mut state).active.set_message(m);
                }
            }
            ProgressEvent::StageFinished { stage, processed } => {
                if stage.starts_with("import:") {
                    state.completed_batches += 1;
                    state.total_events += processed;
                } else if stage == "dedupe" || stage.starts_with("export:") {
                    state.total_events = state.total_events.max(processed);
                }
                self.refresh_overall(&state, &stage);
            }
            ProgressEvent::Warning { origin, message } => {
                tracing::warn!(origin = %origin, "{message}");
            }
            ProgressEvent::JobCompleted { summary } => {
                self.ensure_bars(&mut state).active.set_message(summary);
            }
            ProgressEvent::JobFailed { error } => {
                tracing::error!(error = %error, "background job failed");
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
    pub fn new(interactive: bool, verbose: bool) -> Self {
        if interactive {
            Self::Interactive(IndicatifCockpit::new(verbose))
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

fn friendly_phase(stage: &str) -> &'static str {
    if stage.starts_with("parse:") {
        "Reading listening history..."
    } else if stage.starts_with("import:") {
        "Saving plays to library..."
    } else if stage == "dedupe" {
        "Removing duplicates..."
    } else if stage.starts_with("export:") {
        "Exporting archive..."
    } else if stage.starts_with("sync:") {
        "Syncing listening history..."
    } else {
        "Working..."
    }
}

fn friendly_detail(stage: &str) -> String {
    if let Some(rest) = stage
        .strip_prefix("parse:")
        .or_else(|| stage.strip_prefix("import:"))
    {
        short_origin(rest)
    } else if stage == "dedupe" {
        "Matching overlapping plays across sources".to_string()
    } else if let Some(fmt) = stage.strip_prefix("export:") {
        format!("Writing {fmt} output")
    } else if let Some(rest) = stage.strip_prefix("sync:") {
        format!("Connecting to {rest}")
    } else {
        stage.to_string()
    }
}

fn format_stage_verbose(stage: &str) -> (&'static str, String) {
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

use std::collections::HashMap;
use std::sync::Mutex;

use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use listenlog_core::{ProgressEvent, ProgressSink};

/// `indicatif::MultiProgress` adapter implementing `listenlog_core::ProgressSink`.
pub struct IndicatifSink {
    multi: MultiProgress,
    bars: Mutex<HashMap<String, ProgressBar>>,
}

impl IndicatifSink {
    #[must_use]
    pub fn new() -> Self {
        Self {
            multi: MultiProgress::new(),
            bars: Mutex::new(HashMap::new()),
        }
    }
}

impl ProgressSink for IndicatifSink {
    fn emit(&self, event: ProgressEvent) {
        let Ok(mut bars) = self.bars.lock() else {
            return;
        };

        match event {
            ProgressEvent::StageStarted { stage, total } => {
                let pb = match total {
                    Some(len) => {
                        let pb = self.multi.add(ProgressBar::new(len));
                        if let Ok(style) = ProgressStyle::with_template(
                            "{spinner:.green} [{elapsed_precise}] [{bar:28.cyan/blue}] {pos}/{len} ({per_sec}) {msg}",
                        ) {
                            pb.set_style(style.progress_chars("#>-"));
                        }
                        pb
                    }
                    None => {
                        let pb = self.multi.add(ProgressBar::new_spinner());
                        if let Ok(style) = ProgressStyle::with_template(
                            "{spinner:.green} [{elapsed_precise}] {msg}",
                        ) {
                            pb.set_style(style);
                        }
                        pb
                    }
                };
                pb.set_message(stage.clone());
                bars.insert(stage, pb);
            }
            ProgressEvent::Progress {
                stage,
                current,
                total,
                message,
            } => {
                if let Some(pb) = bars.get(&stage) {
                    if let Some(len) = total {
                        pb.set_length(len);
                    }
                    pb.set_position(current);
                    if let Some(msg) = message {
                        pb.set_message(msg);
                    }
                }
            }
            ProgressEvent::StageFinished { stage, processed } => {
                if let Some(pb) = bars.remove(&stage) {
                    pb.finish_with_message(format!("{stage} ({processed} events)"));
                }
            }
            ProgressEvent::Warning { origin, message } => {
                let _ = self.multi.println(format!("warn [{origin}]: {message}"));
            }
        }
    }
}

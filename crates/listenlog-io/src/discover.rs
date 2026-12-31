use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use listenlog_core::parsers::{ParseOutcome, parse_reader};
use listenlog_core::{ProgressEvent, ProgressSink, SourceKind};
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::detect::{SourceHint, is_zip_noise_entry, resolve_format};
use crate::error::IoError;

/// Parsed events and provenance metadata produced from a single file or ZIP entry.
#[derive(Debug, Clone)]
pub struct ParsedFileBatch {
    pub origin: String,
    pub source: SourceKind,
    pub outcome: ParseOutcome,
}

/// Expands input file and directory paths into a deterministic sorted list of candidate files.
pub fn discover_input_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, IoError> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut dir_files = Vec::new();
            for entry in WalkDir::new(path).into_iter() {
                let entry = entry?;
                if entry.file_type().is_file() && is_supported_file(entry.path()) {
                    dir_files.push(entry.into_path());
                }
            }
            dir_files.sort();
            files.extend(dir_files);
        } else {
            files.push(path.clone());
        }
    }
    Ok(files)
}

/// Parses a single standalone file or multi-entry `.zip` archive into one or more batches.
pub fn parse_input_path(
    path: &Path,
    hint: SourceHint,
    progress: &dyn ProgressSink,
) -> Result<Vec<ParsedFileBatch>, IoError> {
    if is_zip_path(path) {
        parse_zip_file(path, hint, progress)
    } else {
        parse_standalone_file(path, hint, progress).map(|batch| vec![batch])
    }
}

fn parse_standalone_file(
    path: &Path,
    hint: SourceHint,
    progress: &dyn ProgressSink,
) -> Result<ParsedFileBatch, IoError> {
    let origin = path.display().to_string();
    progress.emit(ProgressEvent::StageStarted {
        stage: format!("parse:{origin}"),
        total: None,
    });

    let bytes = std::fs::read(path)?;
    let sample_len = bytes.len().min(8192);
    let Some(format) = resolve_format(hint, &origin, &bytes[..sample_len]) else {
        return Err(IoError::UnrecognizedFormat(origin));
    };

    let outcome = parse_reader(format, &origin, Cursor::new(&bytes))?;
    let processed = outcome.events.len() as u64;
    progress.emit(ProgressEvent::StageFinished {
        stage: format!("parse:{origin}"),
        processed,
    });

    let batch_source = outcome
        .events
        .first()
        .map(|e| e.source)
        .unwrap_or_else(|| format.source_kind());
    Ok(ParsedFileBatch {
        origin,
        source: batch_source,
        outcome,
    })
}

fn parse_zip_file(
    path: &Path,
    hint: SourceHint,
    progress: &dyn ProgressSink,
) -> Result<Vec<ParsedFileBatch>, IoError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut names: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            archive
                .by_index(i)
                .ok()
                .and_then(|e| e.name().ok().map(|n| n.into_owned()))
        })
        .collect();
    names.sort();

    let mut batches = Vec::new();
    let mut skipped_noise: u64 = 0;

    for entry_name in names {
        if is_zip_noise_entry(&entry_name) {
            skipped_noise += 1;
            continue;
        }

        let mut entry = archive.by_name(&entry_name)?;
        if entry.is_dir() {
            continue;
        }

        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        let sample_len = bytes.len().min(8192);

        let Some(format) = resolve_format(hint, &entry_name, &bytes[..sample_len]) else {
            // Unrecognized entries inside ZIPs are silently skipped (SPEC-ARCHITECTURE §4).
            skipped_noise += 1;
            continue;
        };

        let origin = format!("{}::{entry_name}", path.display());
        progress.emit(ProgressEvent::StageStarted {
            stage: format!("parse:{origin}"),
            total: None,
        });

        let outcome = parse_reader(format, &origin, Cursor::new(&bytes))?;

        let processed = outcome.events.len() as u64;
        progress.emit(ProgressEvent::StageFinished {
            stage: format!("parse:{origin}"),
            processed,
        });

        let batch_source = outcome
            .events
            .first()
            .map(|e| e.source)
            .unwrap_or_else(|| format.source_kind());
        batches.push(ParsedFileBatch {
            origin,
            source: batch_source,
            outcome,
        });
    }

    if let Some(first) = batches.first_mut()
        && skipped_noise > 0
    {
        first.outcome.skipped = first.outcome.skipped.saturating_add(skipped_noise);
    }

    if batches.is_empty() {
        return Err(IoError::UnrecognizedFormat(format!(
            "{} (no supported listening history entries found in ZIP)",
            path.display()
        )));
    }

    Ok(batches)
}

fn is_zip_path(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

fn is_supported_file(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "zip" | "json" | "jsonl" | "listens" | "csv"
            )
        })
}

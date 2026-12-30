use std::path::Path;

use listenlog_core::parsers::{InputFormat, sniff_format};

/// User-specified or automatic input format selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceHint {
    Auto,
    Explicit(InputFormat),
}

/// Filename-based detection per SPEC-ARCHITECTURE §4 (`--source auto`).
#[must_use]
pub fn detect_from_filename(name: &str) -> Option<InputFormat> {
    let base = Path::new(name).file_name()?.to_str()?;

    if base.starts_with("Streaming_History_Audio_") && base.ends_with(".json") {
        return Some(InputFormat::SpotifyExtended);
    }
    if base.starts_with("StreamingHistory_music_") && base.ends_with(".json") {
        return Some(InputFormat::SpotifyStandard);
    }
    if base.eq_ignore_ascii_case("watch-history.json") {
        return Some(InputFormat::YtMusic);
    }
    if base.ends_with(".listens") {
        return Some(InputFormat::Listenbrainz);
    }
    None
}

/// Returns `true` for known non-music/noise entries inside export ZIPs (SPEC-ARCHITECTURE §4).
#[must_use]
pub fn is_zip_noise_entry(entry_name: &str) -> bool {
    if entry_name.ends_with('/') || entry_name.starts_with("__MACOSX/") {
        return true;
    }
    let Some(base) = Path::new(entry_name).file_name().and_then(|s| s.to_str()) else {
        return true;
    };
    if base.starts_with('.')
        || base.starts_with("Streaming_History_Video_")
        || base.starts_with("StreamingHistory_podcast_")
    {
        return true;
    }
    let lower = base.to_ascii_lowercase();
    !(lower.ends_with(".json")
        || lower.ends_with(".jsonl")
        || lower.ends_with(".listens")
        || lower.ends_with(".csv"))
}

/// Resolves the concrete `InputFormat` from an explicit hint, filename heuristic, or content sniff.
#[must_use]
pub fn resolve_format(hint: SourceHint, filename: &str, sample: &[u8]) -> Option<InputFormat> {
    match hint {
        SourceHint::Explicit(fmt) => Some(fmt),
        SourceHint::Auto => {
            if let Some(fmt) = detect_from_filename(filename) {
                return Some(fmt);
            }
            sniff_format(sample)
        }
    }
}

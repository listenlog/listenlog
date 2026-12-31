use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use listenlog_core::dto::{CanonicalListen, ExportConfig, ExportReport};
use listenlog_core::exporters::{
    SPOTIFY_CHUNK_SIZE, build_spotify_extended_rows, write_csv, write_json,
    write_listenbrainz_jsonl, write_spotify_extended_chunk,
};
use listenlog_core::{ExportFormat, ProgressEvent, ProgressSink};
use tempfile::NamedTempFile;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::IoError;

/// Spools a keyset-paginated Aurral / Spotify Extended ZIP export into an auto-cleaned
/// `NamedTempFile` so HTTP downloads never hold long-lived SQLite WAL snapshots.
pub fn spool_export_zip_pages<F>(
    config: &ExportConfig,
    mut next_page: F,
) -> Result<(NamedTempFile, u64), IoError>
where
    F: FnMut(Option<(i64, i64)>) -> Result<Vec<CanonicalListen>, IoError>,
{
    let mut rows = Vec::new();
    let mut after: Option<(i64, i64)> = None;
    loop {
        let page = next_page(after)?;
        if page.is_empty() {
            break;
        }
        after = page.last().map(|l| (l.started_at_utc, l.id));
        rows.extend(build_spotify_extended_rows(&page, config));
    }
    rows.sort_by(|a, b| a.ts.cmp(&b.ts));

    let total = rows.len() as u64;
    let mut tmp = NamedTempFile::new()?;
    {
        let mut zip = ZipWriter::new(BufWriter::new(tmp.as_file_mut()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let chunks: Vec<&[_]> = if rows.is_empty() {
            vec![&rows[..]]
        } else {
            rows.chunks(SPOTIFY_CHUNK_SIZE).collect()
        };
        for (idx, chunk) in chunks.iter().enumerate() {
            let entry_name =
                format!("Spotify Extended Streaming History/Streaming_History_Audio_{idx}.json");
            zip.start_file(entry_name, options)?;
            write_spotify_extended_chunk(chunk, &mut zip)?;
        }
        zip.finish()?;
    }
    Ok((tmp, total))
}

/// Atomically writes an export archive or flat file to `output_path` via `<output>.tmp` rename.
///
/// Refuses to overwrite an existing `output_path` unless `force` is `true`.
pub fn write_export_file(
    listens: &[CanonicalListen],
    config: &ExportConfig,
    output_path: &Path,
    force: bool,
    progress: &dyn ProgressSink,
) -> Result<ExportReport, IoError> {
    if output_path.exists() && !force {
        return Err(IoError::OutputExists(output_path.to_path_buf()));
    }

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    let tmp_path = temp_path_for(output_path);
    progress.emit(ProgressEvent::StageStarted {
        stage: format!("export:{}", config.format),
        total: Some(listens.len() as u64),
    });

    let write_res = write_to_temp(&tmp_path, output_path, listens, config);
    match write_res {
        Ok((listens_exported, chunks_written)) => {
            std::fs::rename(&tmp_path, output_path)?;
            progress.emit(ProgressEvent::StageFinished {
                stage: format!("export:{}", config.format),
                processed: listens_exported,
            });
            Ok(ExportReport {
                format: config.format,
                output_path: output_path.display().to_string(),
                listens_exported,
                chunks_written,
            })
        }
        Err(err) => {
            let _ = std::fs::remove_file(&tmp_path);
            Err(err)
        }
    }
}

fn write_to_temp(
    tmp_path: &Path,
    final_path: &Path,
    listens: &[CanonicalListen],
    config: &ExportConfig,
) -> Result<(u64, u64), IoError> {
    match config.format {
        ExportFormat::Aurral | ExportFormat::SpotifyExtended => {
            write_spotify_zip(tmp_path, listens, config)
        }
        ExportFormat::Listenbrainz | ExportFormat::Koito => {
            if is_zip_extension(final_path) {
                write_listenbrainz_zip(tmp_path, listens, config)
            } else {
                let file = File::create(tmp_path)?;
                let count = write_listenbrainz_jsonl(listens, config, BufWriter::new(file))?;
                Ok((count, 1))
            }
        }
        ExportFormat::Csv => {
            let file = File::create(tmp_path)?;
            let count = write_csv(listens, config, BufWriter::new(file))?;
            Ok((count, 1))
        }
        ExportFormat::Json => {
            let file = File::create(tmp_path)?;
            let count = write_json(listens, config, BufWriter::new(file))?;
            Ok((count, 1))
        }
    }
}

fn write_spotify_zip(
    tmp_path: &Path,
    listens: &[CanonicalListen],
    config: &ExportConfig,
) -> Result<(u64, u64), IoError> {
    let rows = build_spotify_extended_rows(listens, config);
    let total = rows.len() as u64;

    let file = File::create(tmp_path)?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let chunks: Vec<&[_]> = if rows.is_empty() {
        vec![&rows[..]]
    } else {
        rows.chunks(SPOTIFY_CHUNK_SIZE).collect()
    };

    for (idx, chunk) in chunks.iter().enumerate() {
        let entry_name =
            format!("Spotify Extended Streaming History/Streaming_History_Audio_{idx}.json");
        zip.start_file(entry_name, options)?;
        write_spotify_extended_chunk(chunk, &mut zip)?;
    }

    zip.finish()?;
    Ok((total, chunks.len() as u64))
}

fn write_listenbrainz_zip(
    tmp_path: &Path,
    listens: &[CanonicalListen],
    config: &ExportConfig,
) -> Result<(u64, u64), IoError> {
    let file = File::create(tmp_path)?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("listens.jsonl", options)?;
    let count = write_listenbrainz_jsonl(listens, config, &mut zip)?;
    zip.finish()?;
    Ok((count, 1))
}

fn temp_path_for(output_path: &Path) -> PathBuf {
    let mut os = output_path.as_os_str().to_os_string();
    os.push(".tmp");
    PathBuf::from(os)
}

fn is_zip_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

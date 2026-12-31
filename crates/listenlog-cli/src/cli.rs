use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use listenlog_core::parsers::InputFormat;
use listenlog_core::{ExportFormat, SourceKind};
use listenlog_io::SourceHint;

#[derive(Debug, Parser)]
#[command(
    name = "listenlog",
    version,
    about = "Canonical listening history hub, normalizer, and converter"
)]
pub struct Cli {
    /// Path to SQLite database (defaults to OS data dir listenlog/listenlog.sqlite)
    #[arg(long, env = "LISTENLOG_DB", global = true)]
    pub db: Option<PathBuf>,

    /// Emit exactly one structured JSON object to stdout; disable progress bars
    #[arg(long, global = true)]
    pub json: bool,

    /// Suppress progress bars and informational output
    #[arg(short, long, global = true)]
    pub quiet: bool,

    /// Show full technical details (counters, throughput, and info-level stderr logs)
    #[arg(short, long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Ingest one or more local export files (.zip, .json, .jsonl, .csv) or directories
    Import(ImportArgs),
    /// Rebuild or inspect canonical listens from immutable raw_events
    Dedupe(DedupeArgs),
    /// Emit a clean archive from canonical listens
    Export(ExportArgs),
    /// Display library counts, dedupe ratio, source breakdown, and top artists/tracks
    Stats(StatsArgs),
    /// Pull listening history incrementally from Last.fm, ListenBrainz, or Koito
    Sync(SyncArgs),
    /// Authenticate with a remote provider (e.g. Last.fm session key for private profiles)
    Auth(AuthArgs),
    /// Search canonical listens by artist, track, source, or date range
    Query(QueryArgs),
    /// Check SQLite integrity, WAL size, orphaned raw events, and stale batches
    Doctor,
    /// Launch the interactive terminal UI
    Tui,
    /// Launch the self-hosted HTTP/SSE server, live scrobbler, and CAD Web Console
    Serve(crate::commands::serve::ServeArgs),
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliSourceArg {
    Auto,
    SpotifyExtended,
    SpotifyStandard,
    YtMusic,
    LastfmCsv,
    LastfmJson,
    Listenbrainz,
    Koito,
}

impl From<CliSourceArg> for SourceHint {
    fn from(value: CliSourceArg) -> Self {
        match value {
            CliSourceArg::Auto => Self::Auto,
            CliSourceArg::SpotifyExtended => Self::Explicit(InputFormat::SpotifyExtended),
            CliSourceArg::SpotifyStandard => Self::Explicit(InputFormat::SpotifyStandard),
            CliSourceArg::YtMusic => Self::Explicit(InputFormat::YtMusic),
            CliSourceArg::LastfmCsv => Self::Explicit(InputFormat::LastfmCsv),
            CliSourceArg::LastfmJson => Self::Explicit(InputFormat::LastfmJson),
            CliSourceArg::Listenbrainz => Self::Explicit(InputFormat::Listenbrainz),
            CliSourceArg::Koito => Self::Explicit(InputFormat::Koito),
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliExportFormat {
    Aurral,
    SpotifyExtended,
    Listenbrainz,
    Koito,
    Csv,
    Json,
}

impl From<CliExportFormat> for ExportFormat {
    fn from(value: CliExportFormat) -> Self {
        match value {
            CliExportFormat::Aurral => Self::Aurral,
            CliExportFormat::SpotifyExtended => Self::SpotifyExtended,
            CliExportFormat::Listenbrainz => Self::Listenbrainz,
            CliExportFormat::Koito => Self::Koito,
            CliExportFormat::Csv => Self::Csv,
            CliExportFormat::Json => Self::Json,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliSourceFilter {
    SpotifyExtended,
    SpotifyStandard,
    YtMusic,
    Lastfm,
    Listenbrainz,
    Koito,
    ScrobbleApi,
}

impl From<CliSourceFilter> for SourceKind {
    fn from(value: CliSourceFilter) -> Self {
        match value {
            CliSourceFilter::SpotifyExtended => Self::SpotifyExtended,
            CliSourceFilter::SpotifyStandard => Self::SpotifyStandard,
            CliSourceFilter::YtMusic => Self::YtMusic,
            CliSourceFilter::Lastfm => Self::Lastfm,
            CliSourceFilter::Listenbrainz => Self::Listenbrainz,
            CliSourceFilter::Koito => Self::Koito,
            CliSourceFilter::ScrobbleApi => Self::ScrobbleApi,
        }
    }
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    /// Export files (.zip, .json, .jsonl, .csv) or directories to ingest
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,

    /// Source format override (defaults to auto-detection)
    #[arg(long, value_enum, default_value_t = CliSourceArg::Auto)]
    pub source: CliSourceArg,

    /// Skip automatic deduplication rebuild after import
    #[arg(long)]
    pub no_dedupe: bool,

    /// Parse and report counts without creating or mutating SQLite
    #[arg(long)]
    pub dry_run: bool,

    /// Abort on first malformed file instead of continuing remaining files
    #[arg(long)]
    pub fail_fast: bool,
}

#[derive(Debug, Args)]
pub struct DedupeArgs {
    /// Point-to-point complete-linkage window in seconds
    #[arg(long)]
    pub window_secs: Option<i64>,

    /// Interval-to-point grace margin in seconds
    #[arg(long)]
    pub grace_secs: Option<i64>,

    /// Same-source double-scrobble guard in seconds
    #[arg(long)]
    pub same_source_secs: Option<i64>,

    /// Optional max pause gap (secs) to coalesce consecutive same-source split plays (0 = off)
    #[arg(long)]
    pub coalesce_paused_secs: Option<i64>,

    /// Enable opt-in Jaro-Winkler fuzzy track title matching within the same artist_norm
    #[arg(long)]
    pub fuzzy: bool,

    /// Jaro-Winkler similarity threshold in [0.0, 1.0] when --fuzzy is enabled (default: 0.88)
    #[arg(long)]
    pub fuzzy_threshold: Option<f64>,

    /// Persist the resolved threshold flags to db_meta as defaults for future runs
    #[arg(long)]
    pub save_defaults: bool,

    /// Compute and display merge report without mutating listens
    #[arg(long)]
    pub dry_run: bool,

    /// Number of merged pairs to display for inspection
    #[arg(long, default_value_t = 10)]
    pub show_samples: usize,

    /// Optional override management subcommand (`override merge|split|list|remove`)
    #[command(subcommand)]
    pub action: Option<DedupeSubcommand>,
}

#[derive(Debug, Subcommand)]
pub enum DedupeSubcommand {
    /// Manage durable force_merge / force_split deduplication overrides
    Override(DedupeOverrideArgs),
}

#[derive(Debug, Args)]
pub struct DedupeOverrideArgs {
    #[command(subcommand)]
    pub command: OverrideCommand,
}

#[derive(Debug, Subcommand)]
pub enum OverrideCommand {
    /// Force two raw events to merge into the same canonical listen
    Merge {
        raw_event_id_a: i64,
        raw_event_id_b: i64,
    },
    /// Force two raw events to remain separate canonical listens
    Split {
        raw_event_id_a: i64,
        raw_event_id_b: i64,
    },
    /// List all saved manual deduplication overrides
    List,
    /// Remove a saved manual deduplication override
    Remove {
        raw_event_id_a: i64,
        raw_event_id_b: i64,
    },
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Target export format
    #[arg(long, value_enum)]
    pub format: CliExportFormat,

    /// Destination output path
    #[arg(short = 'o', long = "output")]
    pub output: PathBuf,

    /// Inclusive start date (YYYY-MM-DD -> 00:00:00Z, or RFC3339)
    #[arg(long)]
    pub from: Option<String>,

    /// Inclusive end date (YYYY-MM-DD -> 23:59:59Z, or RFC3339)
    #[arg(long)]
    pub to: Option<String>,

    /// Restrict to listens with provenance in specified source(s)
    #[arg(long = "source", value_enum)]
    pub sources: Vec<CliSourceFilter>,

    /// Minimum duration threshold in ms (COALESCE(ms_played, default_ms) >= min_ms)
    #[arg(long)]
    pub min_ms: Option<i64>,

    /// Fallback duration in ms for durationless plays (defaults to 180000 for aurral)
    #[arg(long)]
    pub default_ms: Option<i64>,

    /// Exclude listens where skipped == 1
    #[arg(long)]
    pub exclude_skipped: bool,

    /// Overwrite existing output file
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct StatsArgs {
    /// Inclusive start date (YYYY-MM-DD -> 00:00:00Z, or RFC3339)
    #[arg(long)]
    pub from: Option<String>,

    /// Inclusive end date (YYYY-MM-DD -> 23:59:59Z, or RFC3339)
    #[arg(long)]
    pub to: Option<String>,

    /// Number of top artists and tracks to display
    #[arg(long, default_value_t = 10)]
    pub top: usize,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliSyncProvider {
    Lastfm,
    Listenbrainz,
    Koito,
}

#[derive(Debug, Args)]
pub struct SyncArgs {
    /// Remote scrobble provider
    #[arg(value_enum)]
    pub provider: CliSyncProvider,

    /// Account username
    #[arg(long)]
    pub user: String,

    /// Last.fm API key (env: LASTFM_API_KEY)
    #[arg(long, env = "LASTFM_API_KEY")]
    pub api_key: Option<String>,

    /// Last.fm shared secret for signed/private profile sync (env: LASTFM_API_SECRET)
    #[arg(long, env = "LASTFM_API_SECRET")]
    pub api_secret: Option<String>,

    /// Last.fm session key for private profiles (env: LASTFM_SESSION_KEY)
    #[arg(long, env = "LASTFM_SESSION_KEY")]
    pub session_key: Option<String>,

    /// ListenBrainz or Koito user token (env: LISTENBRAINZ_TOKEN / KOITO_TOKEN)
    #[arg(long)]
    pub token: Option<String>,

    /// Custom API base URL (required for Koito; defaults to https://api.listenbrainz.org for ListenBrainz)
    #[arg(long)]
    pub base_url: Option<String>,

    /// Optional lower-bound UTC timestamp or YYYY-MM-DD date
    #[arg(long)]
    pub from: Option<String>,

    /// Minimum delay between API requests in ms (default: 400 for Last.fm, 0 for ListenBrainz/Koito)
    #[arg(long)]
    pub request_interval_ms: Option<u64>,

    /// Reset cursor and re-scan full history (idempotent via source_event_hash)
    #[arg(long)]
    pub full: bool,

    /// Skip automatic deduplication rebuild after sync
    #[arg(long)]
    pub no_dedupe: bool,
}

#[derive(Debug, Args)]
pub struct QueryArgs {
    #[command(subcommand)]
    pub command: QueryCommand,
}

#[derive(Debug, Subcommand)]
pub enum QueryCommand {
    /// Chronological play log (newest first)
    Plays(QueryPlaysArgs),
    /// Unique songs ranked by play count and listening time
    Tracks(QueryTracksArgs),
    /// Unique artists ranked by play count, unique tracks, and listening time
    Artists(QueryArtistsArgs),
    /// Show the raw source records merged into a single play
    Sources {
        /// Canonical listen ID (shown with `query plays -v` or `--json`)
        listen_id: i64,
    },
}

#[derive(Debug, Args)]
pub struct QueryPlaysArgs {
    /// Case-insensitive artist substring filter
    #[arg(long)]
    pub artist: Option<String>,

    /// Case-insensitive track substring filter
    #[arg(long)]
    pub track: Option<String>,

    /// Restrict to listens with provenance in specified source
    #[arg(long, value_enum)]
    pub source: Option<CliSourceFilter>,

    /// Inclusive start date (YYYY-MM-DD -> 00:00:00Z, or RFC3339)
    #[arg(long)]
    pub from: Option<String>,

    /// Inclusive end date (YYYY-MM-DD -> 23:59:59Z, or RFC3339)
    #[arg(long)]
    pub to: Option<String>,

    /// Maximum number of plays to return
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
}

#[derive(Debug, Args)]
pub struct QueryTracksArgs {
    /// Case-insensitive artist substring filter
    #[arg(long)]
    pub artist: Option<String>,

    /// Case-insensitive track substring filter
    #[arg(long)]
    pub track: Option<String>,

    /// Restrict to listens with provenance in specified source
    #[arg(long, value_enum)]
    pub source: Option<CliSourceFilter>,

    /// Inclusive start date (YYYY-MM-DD -> 00:00:00Z, or RFC3339)
    #[arg(long)]
    pub from: Option<String>,

    /// Inclusive end date (YYYY-MM-DD -> 23:59:59Z, or RFC3339)
    #[arg(long)]
    pub to: Option<String>,

    /// Maximum number of tracks to return
    #[arg(long, default_value_t = 25)]
    pub limit: usize,
}

#[derive(Debug, Args)]
pub struct QueryArtistsArgs {
    /// Case-insensitive artist substring filter
    #[arg(long)]
    pub artist: Option<String>,

    /// Restrict to listens with provenance in specified source
    #[arg(long, value_enum)]
    pub source: Option<CliSourceFilter>,

    /// Inclusive start date (YYYY-MM-DD -> 00:00:00Z, or RFC3339)
    #[arg(long)]
    pub from: Option<String>,

    /// Inclusive end date (YYYY-MM-DD -> 23:59:59Z, or RFC3339)
    #[arg(long)]
    pub to: Option<String>,

    /// Maximum number of artists to return
    #[arg(long, default_value_t = 25)]
    pub limit: usize,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliAuthProvider {
    Lastfm,
}

#[derive(Debug, Args)]
pub struct AuthArgs {
    /// Provider to authenticate with
    #[arg(value_enum)]
    pub provider: CliAuthProvider,

    /// Last.fm API key (env: LASTFM_API_KEY)
    #[arg(long, env = "LASTFM_API_KEY")]
    pub api_key: Option<String>,

    /// Last.fm shared secret (env: LASTFM_API_SECRET)
    #[arg(long, env = "LASTFM_API_SECRET")]
    pub api_secret: Option<String>,

    /// Optional custom Last.fm API base URL
    #[arg(long)]
    pub base_url: Option<String>,
}

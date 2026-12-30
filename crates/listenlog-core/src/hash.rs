use blake3::Hasher;

/// Current version prefix for canonical `source_event_hash` preimages.
pub const HASH_VERSION_V1: &str = "v1";

/// Typed canonical raw-field tuples hashed for `raw_events.source_event_hash` (SPEC-ARCHITECTURE §3).
///
/// Only raw, immutable source fields are included — never normalized strings or optional
/// enrichment fields that differ between CSV and API representations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashInput<'a> {
    SpotifyExtended {
        ended_at_utc: i64,
        ms_played: i64,
        track_raw: &'a str,
        artist_raw: &'a str,
        album_raw: Option<&'a str>,
        spotify_uri: Option<&'a str>,
    },
    SpotifyStandard {
        ended_at_utc: i64,
        ms_played: i64,
        track_raw: &'a str,
        artist_raw: &'a str,
        intra_minute_seq: u32,
    },
    YtMusic {
        started_at_utc: i64,
        track_raw: &'a str,
        artist_raw: &'a str,
        yt_video_id: Option<&'a str>,
    },
    Lastfm {
        started_at_utc: i64,
        track_raw: &'a str,
        artist_raw: &'a str,
    },
    Listenbrainz {
        started_at_utc: i64,
        track_raw: &'a str,
        artist_raw: &'a str,
        album_raw: Option<&'a str>,
    },
    Koito {
        started_at_utc: i64,
        track_raw: &'a str,
        artist_raw: &'a str,
        album_raw: Option<&'a str>,
    },
    ScrobbleApi {
        started_at_utc: i64,
        track_raw: &'a str,
        artist_raw: &'a str,
        album_raw: Option<&'a str>,
    },
}

/// Computes the lowercase 64-character BLAKE3 hex digest using `"v1\0" || f1 || "\0" || f2 ...` framing.
#[must_use]
pub fn compute_source_event_hash(input: &HashInput<'_>) -> String {
    let mut hasher = Hasher::new();
    hasher.update(HASH_VERSION_V1.as_bytes());

    match *input {
        HashInput::SpotifyExtended {
            ended_at_utc,
            ms_played,
            track_raw,
            artist_raw,
            album_raw,
            spotify_uri,
        } => {
            feed_i64(&mut hasher, ended_at_utc);
            feed_i64(&mut hasher, ms_played);
            feed_str(&mut hasher, track_raw);
            feed_str(&mut hasher, artist_raw);
            feed_opt(&mut hasher, album_raw);
            feed_opt(&mut hasher, spotify_uri);
        }
        HashInput::SpotifyStandard {
            ended_at_utc,
            ms_played,
            track_raw,
            artist_raw,
            intra_minute_seq,
        } => {
            feed_i64(&mut hasher, ended_at_utc);
            feed_i64(&mut hasher, ms_played);
            feed_str(&mut hasher, track_raw);
            feed_str(&mut hasher, artist_raw);
            feed_u32(&mut hasher, intra_minute_seq);
        }
        HashInput::YtMusic {
            started_at_utc,
            track_raw,
            artist_raw,
            yt_video_id,
        } => {
            feed_i64(&mut hasher, started_at_utc);
            feed_str(&mut hasher, track_raw);
            feed_str(&mut hasher, artist_raw);
            feed_opt(&mut hasher, yt_video_id);
        }
        HashInput::Lastfm {
            started_at_utc,
            track_raw,
            artist_raw,
        } => {
            feed_i64(&mut hasher, started_at_utc);
            feed_str(&mut hasher, track_raw);
            feed_str(&mut hasher, artist_raw);
        }
        HashInput::Listenbrainz {
            started_at_utc,
            track_raw,
            artist_raw,
            album_raw,
        }
        | HashInput::Koito {
            started_at_utc,
            track_raw,
            artist_raw,
            album_raw,
        }
        | HashInput::ScrobbleApi {
            started_at_utc,
            track_raw,
            artist_raw,
            album_raw,
        } => {
            feed_i64(&mut hasher, started_at_utc);
            feed_str(&mut hasher, track_raw);
            feed_str(&mut hasher, artist_raw);
            feed_opt(&mut hasher, album_raw);
        }
    }

    hasher.finalize().to_hex().to_string()
}

fn feed_str(hasher: &mut Hasher, value: &str) {
    hasher.update(b"\0");
    hasher.update(value.as_bytes());
}

fn feed_opt(hasher: &mut Hasher, value: Option<&str>) {
    feed_str(hasher, value.unwrap_or(""));
}

fn feed_i64(hasher: &mut Hasher, value: i64) {
    let mut buf = value.to_string();
    feed_str(hasher, &buf);
    buf.clear();
}

fn feed_u32(hasher: &mut Hasher, value: u32) {
    let buf = value.to_string();
    feed_str(hasher, &buf);
}

#[cfg(test)]
mod tests {
    use super::{HashInput, compute_source_event_hash};

    #[test]
    fn hash_is_64_char_lowercase_hex_and_deterministic() {
        let input = HashInput::SpotifyExtended {
            ended_at_utc: 1_700_000_000,
            ms_played: 210_000,
            track_raw: "Time",
            artist_raw: "Pink Floyd",
            album_raw: Some("The Dark Side of the Moon"),
            spotify_uri: Some("spotify:track:3TO7bbrUKrOSPGRTB5MeCz"),
        };

        let h1 = compute_source_event_hash(&input);
        let h2 = compute_source_event_hash(&input);

        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64);
        assert!(
            h1.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_uppercase())
        );
    }

    #[test]
    fn spotify_standard_intra_minute_seq_disambiguates_collisions() {
        let first = compute_source_event_hash(&HashInput::SpotifyStandard {
            ended_at_utc: 1_700_000_000,
            ms_played: 25_000,
            track_raw: "Short Song",
            artist_raw: "Artist",
            intra_minute_seq: 0,
        });
        let second = compute_source_event_hash(&HashInput::SpotifyStandard {
            ended_at_utc: 1_700_000_000,
            ms_played: 25_000,
            track_raw: "Short Song",
            artist_raw: "Artist",
            intra_minute_seq: 1,
        });
        assert_ne!(first, second);
    }

    #[test]
    fn lastfm_hash_depends_only_on_timestamp_track_artist() {
        let csv_hash = compute_source_event_hash(&HashInput::Lastfm {
            started_at_utc: 1_700_000_120,
            track_raw: "Paranoid Android",
            artist_raw: "Radiohead",
        });
        let api_hash = compute_source_event_hash(&HashInput::Lastfm {
            started_at_utc: 1_700_000_120,
            track_raw: "Paranoid Android",
            artist_raw: "Radiohead",
        });
        assert_eq!(csv_hash, api_hash);
    }

    #[test]
    fn null_framing_prevents_concatenation_collisions() {
        let a = compute_source_event_hash(&HashInput::Lastfm {
            started_at_utc: 100,
            track_raw: "ab",
            artist_raw: "c",
        });
        let b = compute_source_event_hash(&HashInput::Lastfm {
            started_at_utc: 100,
            track_raw: "a",
            artist_raw: "bc",
        });
        assert_ne!(a, b);
    }
}

use unicode_normalization::UnicodeNormalization;

/// Current normalization algorithm version stored in `db_meta.normalization_version`.
pub const NORMALIZATION_VERSION: u32 = 1;

const FEATURED_MARKERS: &[&str] = &[" feat. ", " feat ", " ft. ", " ft ", " featuring "];

const YOUTUBE_ARTIFACTS: &[&str] = &[
    " - topic",
    "[official video]",
    "(official video)",
    "(official audio)",
    "[official audio]",
    "(lyric video)",
    "[lyric video]",
    "(official music video)",
    "[official music video]",
];

/// Normalizes an artist or track display string into a deterministic matching key (`v1`).
///
/// Follows SPEC-ARCHITECTURE §5:
/// 1. Unicode NFKC + lowercase
/// 2. Typography normalization (`’`/`‘` -> `'`, `–`/`—` -> `-`)
/// 3. Strip YouTube Music artifacts (` - topic`, `[official video]`, etc.)
/// 4. Strip edition & featured-artist parenthetical/bracketed clauses
/// 5. Strip trailing inline featured-artist clauses (` feat. ...`, ` ft. ...`, ` featuring ...`)
///    without ever splitting or truncating on `&`, `,`, or `;`
/// 6. Collapse remaining punctuation and whitespace to single ASCII spaces, trimmed
#[must_use]
pub fn normalize_key(raw: &str) -> String {
    let mut s: String = raw
        .nfkc()
        .map(|c| match c {
            '’' | '‘' | '`' => '\'',
            '–' | '—' => '-',
            other => other,
        })
        .collect::<String>()
        .to_lowercase();

    for artifact in YOUTUBE_ARTIFACTS {
        if s.contains(artifact) {
            s = s.replace(artifact, " ");
        }
    }

    s = strip_noisy_brackets(&s, '(', ')');
    s = strip_noisy_brackets(&s, '[', ']');
    s = strip_inline_featured(&s);
    collapse_punctuation(&s)
}

fn strip_noisy_brackets(input: &str, open: char, close: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + open.len_utf8()..];
        if let Some(end) = after_open.find(close) {
            let inner = after_open[..end].trim();
            if is_edition_or_featured_clause(inner) {
                out.push(' ');
            } else {
                out.push(open);
                out.push_str(inner);
                out.push(close);
            }
            rest = &after_open[end + close.len_utf8()..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

fn is_edition_or_featured_clause(inner: &str) -> bool {
    let cleaned = inner.trim();
    if cleaned.is_empty() {
        return true;
    }

    if cleaned.starts_with("feat.")
        || cleaned.starts_with("feat ")
        || cleaned.starts_with("ft.")
        || cleaned.starts_with("ft ")
        || cleaned.starts_with("featuring ")
    {
        return true;
    }

    let exact_or_prefix = [
        "remaster",
        "remastered",
        "deluxe",
        "deluxe edition",
        "bonus track",
        "radio edit",
        "mono",
        "stereo",
        "explicit",
        "clean",
        "official video",
        "official audio",
        "lyric video",
        "official music video",
    ];

    if exact_or_prefix.contains(&cleaned) {
        return true;
    }

    // Match patterns like "2011 remaster", "2011 remastered", "remastered 2011",
    // "2011 remastered version", "deluxe edition", etc.
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    if tokens
        .iter()
        .any(|t| *t == "remaster" || *t == "remastered")
    {
        return true;
    }
    if tokens.contains(&"deluxe") && (tokens.len() == 1 || tokens.contains(&"edition")) {
        return true;
    }
    if cleaned.contains("bonus track") || cleaned.contains("radio edit") {
        return true;
    }

    false
}

fn strip_inline_featured(input: &str) -> String {
    let mut cut_at = input.len();
    for marker in FEATURED_MARKERS {
        if let Some(idx) = input.find(marker) {
            cut_at = cut_at.min(idx);
        }
    }
    input[..cut_at].to_string()
}

fn collapse_punctuation(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_was_space = true;

    for ch in input.chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            last_was_space = false;
        } else if !last_was_space {
            out.push(' ');
            last_was_space = true;
        }
    }

    if out.ends_with(' ') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::normalize_key;

    #[test]
    fn preserves_compound_artist_names_with_ampersand_and_comma() {
        assert_eq!(normalize_key("Simon & Garfunkel"), "simon garfunkel");
        assert_eq!(normalize_key("Tyler, The Creator"), "tyler the creator");
        assert_eq!(normalize_key("Earth, Wind & Fire"), "earth wind fire");
    }

    #[test]
    fn strips_youtube_music_artifacts_and_editions() {
        assert_eq!(normalize_key("Pink Floyd - Topic"), "pink floyd");
        assert_eq!(
            normalize_key("Time (2011 Remastered Version) [Official Video]"),
            "time"
        );
        assert_eq!(normalize_key("Money (Remastered 2011)"), "money");
        assert_eq!(normalize_key("Dreams (Deluxe Edition)"), "dreams");
        assert_eq!(normalize_key("Song (Radio Edit)"), "song");
    }

    #[test]
    fn strips_featured_artist_clauses_only() {
        assert_eq!(normalize_key("Track (feat. Guest Artist)"), "track");
        assert_eq!(normalize_key("Track [ft. Someone]"), "track");
        assert_eq!(normalize_key("Track featuring Guest"), "track");
        assert_eq!(
            normalize_key("Track (Live at Wembley)"),
            "track live at wembley"
        );
    }

    #[test]
    fn handles_unicode_nfkc_and_typography() {
        assert_eq!(
            normalize_key("Don’t Stop — Believin‘"),
            "don t stop believin"
        );
        assert_eq!(normalize_key("Ｃａｆé"), "café");
    }
}

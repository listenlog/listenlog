use crate::error::StoreError;

/// Allowed deterministic sort orders for `GET /api/v1/listens`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ListenSortOrder {
    #[default]
    StartedAtDesc,
    StartedAtAsc,
}

/// Opaque keyset pagination cursor `(started_at_utc, id)` encoded as base64url.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeysetCursor {
    pub started_at_utc: i64,
    pub id: i64,
}

impl KeysetCursor {
    #[must_use]
    pub fn encode(self) -> String {
        let raw = format!("{}:{}", self.started_at_utc, self.id);
        base64url_encode(raw.as_bytes())
    }

    pub fn decode(encoded: &str) -> Result<Self, StoreError> {
        let bytes = base64url_decode(encoded)
            .ok_or_else(|| StoreError::InvalidData("invalid base64url cursor".to_string()))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| StoreError::InvalidData("non-utf8 cursor".to_string()))?;
        let (ts_str, id_str) = text
            .split_once(':')
            .ok_or_else(|| StoreError::InvalidData("malformed cursor separator".to_string()))?;
        let started_at_utc = ts_str
            .parse::<i64>()
            .map_err(|_| StoreError::InvalidData("invalid cursor timestamp".to_string()))?;
        let id = id_str
            .parse::<i64>()
            .map_err(|_| StoreError::InvalidData("invalid cursor id".to_string()))?;
        Ok(Self { started_at_utc, id })
    }
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_TABLE[((n >> 18) & 63) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[(n & 63) as usize] as char);
        }
    }
    out
}

fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            b'=' => continue,
            _ => return None,
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity((vals.len() * 3) / 4);
    for chunk in vals.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let n0 = u32::from(chunk[0]);
        let n1 = u32::from(chunk[1]);
        out.push(((n0 << 2) | (n1 >> 4)) as u8);
        if chunk.len() > 2 {
            let n2 = u32::from(chunk[2]);
            out.push((((n1 & 0x0f) << 4) | (n2 >> 2)) as u8);
            if chunk.len() > 3 {
                let n3 = u32::from(chunk[3]);
                out.push((((n2 & 0x03) << 6) | n3) as u8);
            }
        }
    }
    Some(out)
}

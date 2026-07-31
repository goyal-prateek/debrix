//! Content-addressed payload blob store for conversation bodies.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use sha2::{Digest, Sha256};

/// Default hard cap: ~200 MiB uncompressed.
pub const DEFAULT_MAX_PAYLOAD_BYTES: u64 = 209_715_200;

/// Truncation marker appended to shortened message content.
pub const TRUNCATION_MARKER_PREFIX: &str = "\n…[TRUNCATED by Debrix; original ";
pub const TRUNCATION_MARKER_SUFFIX: &str = " chars]";

#[derive(Debug, Clone)]
pub struct BlobStore {
    root: PathBuf,
    max_bytes: u64,
}

impl BlobStore {
    pub fn open(root: PathBuf, max_bytes: u64) -> std::io::Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self { root, max_bytes })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    pub fn path_for_sha(&self, sha_hex: &str) -> PathBuf {
        self.root.join(format!("{sha_hex}.json.gz"))
    }

    pub fn exists(&self, sha_hex: &str) -> bool {
        self.path_for_sha(sha_hex).is_file()
    }

    /// Store uncompressed bytes under their SHA-256. Returns (sha_hex, uncompressed_len).
    pub fn put_uncompressed(&self, data: &[u8]) -> Result<(String, u64), String> {
        let len = data.len() as u64;
        if len > self.max_bytes {
            return Err(format!(
                "payload exceeds max size ({len} > {} bytes)",
                self.max_bytes
            ));
        }
        let sha_hex = sha256_hex(data);
        let dest = self.path_for_sha(&sha_hex);
        if dest.is_file() {
            return Ok((sha_hex, len));
        }
        let tmp = self.root.join(format!(".{sha_hex}.tmp"));
        {
            let file = File::create(&tmp).map_err(|e| e.to_string())?;
            let mut enc = GzEncoder::new(file, Compression::default());
            enc.write_all(data).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())?;
        }
        fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
        Ok((sha_hex, len))
    }

    /// Verify client-provided sha against body (optionally gzip-encoded on the wire).
    pub fn put_with_claimed_sha(
        &self,
        wire_bytes: &[u8],
        gzip_encoded: bool,
        claimed_sha_hex: &str,
    ) -> Result<(String, u64), String> {
        let uncompressed = if gzip_encoded {
            gunzip(wire_bytes)?
        } else {
            wire_bytes.to_vec()
        };
        let actual = sha256_hex(&uncompressed);
        if actual != claimed_sha_hex.to_ascii_lowercase() {
            return Err(format!(
                "sha256 mismatch: claimed {claimed_sha_hex}, actual {actual}"
            ));
        }
        self.put_uncompressed(&uncompressed)
    }

    pub fn read_uncompressed(&self, sha_hex: &str) -> Result<Vec<u8>, String> {
        let path = self.path_for_sha(sha_hex);
        if !path.is_file() {
            return Err(format!("payload not found: {sha_hex}"));
        }
        let file = File::open(&path).map_err(|e| e.to_string())?;
        let mut dec = GzDecoder::new(file);
        let mut out = Vec::new();
        dec.read_to_end(&mut out).map_err(|e| e.to_string())?;
        Ok(out)
    }

    pub fn verify(&self, sha_hex: &str) -> Result<(), String> {
        let bytes = self
            .read_uncompressed(sha_hex)
            .map_err(|_| "PAYLOAD_OBJECT_UNAVAILABLE".to_string())?;
        if sha256_hex(&bytes) != sha_hex.to_ascii_lowercase() {
            return Err("PAYLOAD_HASH_MISMATCH".to_string());
        }
        Ok(())
    }

    pub fn read_chunk(&self, sha_hex: &str, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        let data = self.read_uncompressed(sha_hex)?;
        let start = offset as usize;
        if start >= data.len() {
            return Ok(Vec::new());
        }
        let end = std::cmp::min(data.len(), start + len as usize);
        Ok(data[start..end].to_vec())
    }

    pub fn delete_file(&self, sha_hex: &str) -> Result<(), String> {
        let path = self.path_for_sha(sha_hex);
        if path.is_file() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn total_bytes_on_disk(&self) -> u64 {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return 0;
        };
        let mut total = 0u64;
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total = total.saturating_add(meta.len());
                }
            }
        }
        total
    }

    /// Remove completed content-addressed files that no longer have a database row.
    /// Temporary and unrecognized files are left untouched.
    pub fn sweep_orphans(&self, referenced_shas: &[String]) -> Result<usize, String> {
        let referenced: HashSet<&str> = referenced_shas.iter().map(String::as_str).collect();
        let entries = fs::read_dir(&self.root).map_err(|e| e.to_string())?;
        let mut removed = 0usize;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Some(sha) = name.strip_suffix(".json.gz") else {
                continue;
            };
            if sha.len() != 64
                || !sha
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
                || referenced.contains(sha)
            {
                continue;
            }
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
            removed += 1;
        }
        Ok(removed)
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

pub fn gunzip(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut dec = GzDecoder::new(data);
    let mut out = Vec::new();
    dec.read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Truncate each message `content` string; keep roles. Non-recursive (caller scopes).
pub fn truncate_messages_json(data: &[u8], max_chars: usize) -> Result<Vec<u8>, String> {
    let value: serde_json::Value =
        serde_json::from_slice(data).map_err(|e| format!("invalid messages JSON: {e}"))?;
    let arr = value
        .as_array()
        .ok_or_else(|| "messages payload must be a JSON array".to_string())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let mut obj = item
            .as_object()
            .cloned()
            .ok_or_else(|| "each message must be an object".to_string())?;
        if let Some(content_val) = obj.get("content").cloned() {
            if let Some(content) = content_val.as_str() {
                let original_len = content.chars().count();
                if original_len > max_chars {
                    let shortened: String = content.chars().take(max_chars).collect();
                    let marked = format!(
                        "{shortened}{TRUNCATION_MARKER_PREFIX}{original_len}{TRUNCATION_MARKER_SUFFIX}"
                    );
                    obj.insert("content".into(), serde_json::Value::String(marked));
                }
            }
        }
        out.push(serde_json::Value::Object(obj));
    }
    serde_json::to_vec(&out).map_err(|e| e.to_string())
}

/// Truncate string fields in a response object (content primarily).
pub fn truncate_response_json(data: &[u8], max_chars: usize) -> Result<Vec<u8>, String> {
    let mut value: serde_json::Value =
        serde_json::from_slice(data).map_err(|e| format!("invalid response JSON: {e}"))?;
    if let Some(obj) = value.as_object_mut() {
        if let Some(content_val) = obj.get("content").cloned() {
            if let Some(content) = content_val.as_str() {
                let original_len = content.chars().count();
                if original_len > max_chars {
                    let shortened: String = content.chars().take(max_chars).collect();
                    let marked = format!(
                        "{shortened}{TRUNCATION_MARKER_PREFIX}{original_len}{TRUNCATION_MARKER_SUFFIX}"
                    );
                    obj.insert("content".into(), serde_json::Value::String(marked));
                }
            }
        }
    }
    serde_json::to_vec(&value).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn put_and_read_roundtrip() {
        let dir = env::temp_dir().join(format!("debrix-blob-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = BlobStore::open(dir.clone(), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let body = br#"[{"role":"user","content":"hi"}]"#;
        let (sha, len) = store.put_uncompressed(body).unwrap();
        assert_eq!(len, body.len() as u64);
        assert_eq!(store.read_uncompressed(&sha).unwrap(), body);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn truncate_messages_adds_marker() {
        let body = serde_json::json!([
            {"role": "system", "content": "abcdefghij"},
            {"role": "user", "content": "ok"}
        ]);
        let bytes = serde_json::to_vec(&body).unwrap();
        let out = truncate_messages_json(&bytes, 4).unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&out).unwrap();
        let content = parsed[0]["content"].as_str().unwrap();
        assert!(content.starts_with("abcd"));
        assert!(content.contains("TRUNCATED by Debrix"));
        assert_eq!(parsed[1]["content"], "ok");
    }

    #[test]
    fn orphan_sweep_only_removes_unreferenced_content_blobs() {
        let dir = env::temp_dir().join(format!("debrix-blob-sweep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = BlobStore::open(dir.clone(), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let (kept, _) = store.put_uncompressed(b"kept").unwrap();
        let (orphaned, _) = store.put_uncompressed(b"orphaned").unwrap();
        fs::write(dir.join("notes.txt"), b"leave me").unwrap();

        assert_eq!(store.sweep_orphans(std::slice::from_ref(&kept)).unwrap(), 1);
        assert!(store.exists(&kept));
        assert!(!store.exists(&orphaned));
        assert!(dir.join("notes.txt").exists());
        assert_eq!(store.sweep_orphans(&[kept]).unwrap(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn payload_verification_distinguishes_missing_and_tampered_objects() {
        let dir = env::temp_dir().join(format!(
            "debrix-blob-verify-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let store = BlobStore::open(dir.clone(), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let (actual_sha, _) = store.put_uncompressed(b"actual payload").unwrap();
        let claimed_sha = "b".repeat(64);
        fs::copy(
            store.path_for_sha(&actual_sha),
            store.path_for_sha(&claimed_sha),
        )
        .unwrap();

        assert_eq!(
            store.verify(&claimed_sha).unwrap_err(),
            "PAYLOAD_HASH_MISMATCH"
        );
        assert_eq!(
            store.verify(&"c".repeat(64)).unwrap_err(),
            "PAYLOAD_OBJECT_UNAVAILABLE"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

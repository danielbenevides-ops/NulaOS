//! Cryptographic utilities for xbps-dgraph

use sha2::{Sha256, Digest};

/// Compute SHA256 digest of data
pub fn sha256_digest(data: &[u8]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().to_vec()
}

/// Compute SHA256 hex string of data
pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(sha256_digest(data))
}

/// Verify SHA256 checksum
pub fn verify_sha256(data: &[u8], expected_hex: &str) -> bool {
    let actual = sha256_hex(data);
    actual.eq_ignore_ascii_case(expected_hex)
}
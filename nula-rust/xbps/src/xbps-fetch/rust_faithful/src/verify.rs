//! SHA256 and signature verification

use crate::error::{Result, XbpsFetchError};
use base64::{engine::general_purpose, Engine as _};
use ring::digest::{Context, Digest, SHA256};
use ring::signature::{UnparsedPublicKey, ED25519, RSA_PKCS1_2048_8192_SHA256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Buffer size for reading files
const READ_BUFFER_SIZE: usize = 8192;

/// Compute SHA256 hash of a file
pub fn sha256_file(path: &Path) -> Result<String> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut context = Context::new(&SHA256);
    let mut buffer = [0u8; READ_BUFFER_SIZE];

    loop {
        let bytes_read = reader.read(&mut buffer)?;
        if bytes_read == 0 {
            break;
        }
        context.update(&buffer[..bytes_read]);
    }

    let digest: Digest = context.finish();
    Ok(hex::encode(digest.as_ref()))
}

/// Compute SHA256 hash of data
pub fn sha256_data(data: &[u8]) -> String {
    let digest = ring::digest::digest(&SHA256, data);
    hex::encode(digest.as_ref())
}

/// Verify SHA256 checksum of a file
pub fn verify_sha256(path: &Path, expected: &str) -> Result<()> {
    let actual = sha256_file(path)?;
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(XbpsFetchError::ChecksumMismatch {
            expected: expected.to_string(),
            actual,
        })
    }
}

/// Verify signature of a file using Ed25519 public key
pub fn verify_ed25519_signature(file_path: &Path, sig_path: &Path, pubkey_pem: &str) -> Result<()> {
    // Read signature file (base64 encoded)
    let sig_data = std::fs::read(sig_path)?;
    let sig_b64 = String::from_utf8(sig_data)?;
    let signature = general_purpose::STANDARD.decode(sig_b64.trim())?;

    // Read file content
    let file_data = std::fs::read(file_path)?;

    // Parse public key from PEM
    let pubkey_der = pem_to_der(pubkey_pem, "PUBLIC KEY")?;
    
    // Ed25519 public key is 32 bytes
    if pubkey_der.len() != 32 {
        return Err(XbpsFetchError::Crypto("Invalid Ed25519 public key length".to_string()));
    }

    let public_key = UnparsedPublicKey::new(&ED25519, pubkey_der);
    public_key.verify(&file_data, &signature)
        .map_err(|_| XbpsFetchError::SignatureVerification("Ed25519 signature verification failed".to_string()))
}

/// Verify signature of a file using RSA public key (PKCS1v15 with SHA256)
pub fn verify_rsa_signature(file_path: &Path, sig_path: &Path, pubkey_pem: &str) -> Result<()> {
    // Read signature file (base64 encoded)
    let sig_data = std::fs::read(sig_path)?;
    let sig_b64 = String::from_utf8(sig_data)?;
    let signature = general_purpose::STANDARD.decode(sig_b64.trim())?;

    // Read file content
    let file_data = std::fs::read(file_path)?;

    // Parse public key from PEM
    let pubkey_der = pem_to_der(pubkey_pem, "PUBLIC KEY")?;
    
    let public_key = UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, pubkey_der);
    public_key.verify(&file_data, &signature)
        .map_err(|_| XbpsFetchError::SignatureVerification("RSA signature verification failed".to_string()))
}

/// Convert PEM to DER
fn pem_to_der(pem: &str, label: &str) -> Result<Vec<u8>> {
    let pem = pem.trim();
    let begin_marker = format!("-----BEGIN {}-----", label);
    let end_marker = format!("-----END {}-----", label);
    
    let start = pem.find(&begin_marker)
        .ok_or_else(|| XbpsFetchError::Crypto(format!("Missing BEGIN {} marker", label)))?;
    let start = start + begin_marker.len();
    
    let end = pem[start..].find(&end_marker)
        .ok_or_else(|| XbpsFetchError::Crypto(format!("Missing END {} marker", label)))?;
    let end = start + end;
    
    let b64_data = &pem[start..end].replace('\n', "").replace('\r', "");
    general_purpose::STANDARD.decode(b64_data)
        .map_err(|e| XbpsFetchError::Crypto(format!("Base64 decode error: {}", e)))
}

/// Load public key from file
pub fn load_public_key(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .map_err(|e| XbpsFetchError::Crypto(format!("Failed to read public key: {}", e)))
}

/// Verify package signature based on signature type
pub fn verify_package_signature(
    file_path: &Path,
    sig_path: &Path,
    pubkey_pem: &str,
    sig_type: &str,
) -> Result<()> {
    match sig_type {
        "ed25519" => verify_ed25519_signature(file_path, sig_path, pubkey_pem),
        "rsa" | "rsa-sha256" | "rsa-pkcs1-sha256" => verify_rsa_signature(file_path, sig_path, pubkey_pem),
        _ => Err(XbpsFetchError::InvalidArgument(format!("Unknown signature type: {}", sig_type))),
    }
}

/// Verify repodata signature
pub fn verify_repodata_signature(repodata_path: &Path, sig_path: &Path, pubkey_pem: &str) -> Result<()> {
    // Repodata is typically signed with the same mechanism as packages
    verify_ed25519_signature(repodata_path, sig_path, pubkey_pem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_sha256_data() {
        let data = b"hello world";
        let hash = sha256_data(data);
        assert_eq!(hash, "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9");
    }

    #[test]
    fn test_sha256_file() {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"test content").unwrap();
        file.flush().unwrap();
        
        let hash = sha256_file(file.path()).unwrap();
        let expected = sha256_data(b"test content");
        assert_eq!(hash, expected);
    }

    #[test]
    fn test_verify_sha256() {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"test content").unwrap();
        file.flush().unwrap();
        
        let expected = sha256_data(b"test content");
        verify_sha256(file.path(), &expected).unwrap();
        
        // Wrong checksum should fail
        assert!(verify_sha256(file.path(), "0000000000000000000000000000000000000000000000000000000000000000").is_err());
    }

    #[test]
    fn test_pem_to_der() {
        let pem = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VuAyEASbOj5dZm6W7Q8vK9XzY3vJ9pL2mN1qR4sT5uV6wX8yA=\n-----END PUBLIC KEY-----";
        let der = pem_to_der(pem, "PUBLIC KEY").unwrap();
        // The test key decodes to 44 bytes (not a valid Ed25519 key, just test data)
        assert_eq!(der.len(), 44);
    }
}
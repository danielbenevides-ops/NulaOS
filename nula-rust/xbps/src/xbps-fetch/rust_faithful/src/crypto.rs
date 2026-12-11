//! Cryptographic utilities for xbps-fetch

use crate::error::{Result, XbpsFetchError};
use base64::{engine::general_purpose, Engine as _};
use ring::digest::{Context, Digest, SHA256, SHA512};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{Ed25519KeyPair, KeyPair, RsaKeyPair, RSA_PKCS1_SHA256, RSA_PSS_SHA256};
use ring::signature::{UnparsedPublicKey, ED25519, RSA_PKCS1_2048_8192_SHA256, RSA_PSS_2048_8192_SHA256};
use rsa::{pkcs8::{EncodePrivateKey, EncodePublicKey}, RsaPrivateKey};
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

/// Compute SHA512 hash of a file
pub fn sha512_file(path: &Path) -> Result<String> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut context = Context::new(&SHA512);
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

/// Compute SHA512 hash of data
pub fn sha512_data(data: &[u8]) -> String {
    let digest = ring::digest::digest(&SHA512, data);
    hex::encode(digest.as_ref())
}

/// Generate Ed25519 key pair
pub fn generate_ed25519_keypair() -> Result<(Vec<u8>, Vec<u8>)> {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|_| XbpsFetchError::Crypto("Failed to generate Ed25519 key pair".to_string()))?;
    
    let keypair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
        .map_err(|_| XbpsFetchError::Crypto("Failed to parse Ed25519 key pair".to_string()))?;
    
    let private_key = pkcs8.as_ref().to_vec();
    let public_key = keypair.public_key().as_ref().to_vec();
    
    Ok((private_key, public_key))
}

/// Generate RSA key pair
pub fn generate_rsa_keypair(bits: usize) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut rng = rand::rngs::OsRng;
    let private_key = RsaPrivateKey::new(&mut rng, bits)
        .map_err(|e| XbpsFetchError::Crypto(format!("Failed to generate RSA key: {}", e)))?;
    
    let private_pkcs8 = private_key.to_pkcs8_der()
        .map_err(|e| XbpsFetchError::Crypto(format!("Failed to encode private key: {}", e)))?
        .as_bytes().to_vec();
    
    let public_key = private_key.to_public_key();
    let public_pkcs8 = public_key.to_public_key_der()
        .map_err(|e| XbpsFetchError::Crypto(format!("Failed to encode public key: {}", e)))?
        .as_bytes().to_vec();
    
    Ok((private_pkcs8, public_pkcs8))
}

/// Sign data with Ed25519 private key
pub fn sign_ed25519(private_key_pkcs8: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let keypair = Ed25519KeyPair::from_pkcs8(private_key_pkcs8)
        .map_err(|_| XbpsFetchError::Crypto("Invalid Ed25519 private key".to_string()))?;
    
    let signature = keypair.sign(data);
    Ok(signature.as_ref().to_vec())
}

/// Sign data with RSA private key (PKCS1v15 with SHA256)
pub fn sign_rsa_pkcs1_sha256(private_key_pkcs8: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let keypair = RsaKeyPair::from_pkcs8(private_key_pkcs8)
        .map_err(|_| XbpsFetchError::Crypto("Invalid RSA private key".to_string()))?;
    
    let rng = SystemRandom::new();
    let mut signature = vec![0; keypair.public().modulus_len()];
    
    keypair.sign(&RSA_PKCS1_SHA256, &rng, data, &mut signature)
        .map_err(|_| XbpsFetchError::Crypto("RSA signing failed".to_string()))?;
    
    Ok(signature)
}

/// Sign data with RSA private key (PSS with SHA256)
pub fn sign_rsa_pss_sha256(private_key_pkcs8: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let keypair = RsaKeyPair::from_pkcs8(private_key_pkcs8)
        .map_err(|_| XbpsFetchError::Crypto("Invalid RSA private key".to_string()))?;
    
    let rng = SystemRandom::new();
    let mut signature = vec![0; keypair.public().modulus_len()];
    
    keypair.sign(&RSA_PSS_SHA256, &rng, data, &mut signature)
        .map_err(|_| XbpsFetchError::Crypto("RSA PSS signing failed".to_string()))?;
    
    Ok(signature)
}

/// Verify Ed25519 signature
pub fn verify_ed25519(public_key: &[u8], data: &[u8], signature: &[u8]) -> Result<bool> {
    let public_key = UnparsedPublicKey::new(&ED25519, public_key);
    Ok(public_key.verify(data, signature).is_ok())
}

/// Verify RSA PKCS1v15 SHA256 signature
pub fn verify_rsa_pkcs1_sha256(public_key_der: &[u8], data: &[u8], signature: &[u8]) -> Result<bool> {
    let public_key = UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, public_key_der);
    Ok(public_key.verify(data, signature).is_ok())
}

/// Verify RSA PSS SHA256 signature
pub fn verify_rsa_pss_sha256(public_key_der: &[u8], data: &[u8], signature: &[u8]) -> Result<bool> {
    let public_key = UnparsedPublicKey::new(&RSA_PSS_2048_8192_SHA256, public_key_der);
    Ok(public_key.verify(data, signature).is_ok())
}

/// Load private key from PEM file
pub fn load_private_key_pem(path: &Path) -> Result<Vec<u8>> {
    let content = std::fs::read_to_string(path)?;
    pem_to_der(&content, "PRIVATE KEY")
}

/// Load public key from PEM file
pub fn load_public_key_pem(path: &Path) -> Result<Vec<u8>> {
    let content = std::fs::read_to_string(path)?;
    pem_to_der(&content, "PUBLIC KEY")
}

/// Convert PEM to DER
pub fn pem_to_der(pem: &str, label: &str) -> Result<Vec<u8>> {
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

/// Convert DER to PEM
pub fn der_to_pem(der: &[u8], label: &str) -> String {
    let b64 = general_purpose::STANDARD.encode(der);
    let mut pem = format!("-----BEGIN {}-----\n", label);
    for chunk in b64.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(chunk).unwrap());
        pem.push('\n');
    }
    pem.push_str(&format!("-----END {}-----", label));
    pem
}

/// Generate random bytes
pub fn random_bytes(len: usize) -> Result<Vec<u8>> {
    let rng = SystemRandom::new();
    let mut bytes = vec![0u8; len];
    rng.fill(&mut bytes)
        .map_err(|_| XbpsFetchError::Crypto("Failed to generate random bytes".to_string()))?;
    Ok(bytes)
}

/// Constant-time comparison
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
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
    fn test_pem_to_der() {
        let pem = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VuAyEASbOj5dZm6W7Q8vK9XzY3vJ9pL2mN1qR4sT5uV6wX8yA=\n-----END PUBLIC KEY-----";
        let der = pem_to_der(pem, "PUBLIC KEY").unwrap();
        // The test key decodes to 44 bytes (not a valid Ed25519 key, just test data)
        assert_eq!(der.len(), 44);
    }

    #[test]
    fn test_der_to_pem() {
        let der = vec![1, 2, 3, 4, 5];
        let pem = der_to_pem(&der, "PUBLIC KEY");
        assert!(pem.starts_with("-----BEGIN PUBLIC KEY-----"));
        assert!(pem.ends_with("-----END PUBLIC KEY-----"));
    }

    #[test]
    fn test_random_bytes() {
        let bytes = random_bytes(32).unwrap();
        assert_eq!(bytes.len(), 32);
        
        let bytes2 = random_bytes(32).unwrap();
        assert_ne!(bytes, bytes2);
    }

    #[test]
    fn test_constant_time_eq() {
        assert!(constant_time_eq(b"hello", b"hello"));
        assert!(!constant_time_eq(b"hello", b"world"));
        assert!(!constant_time_eq(b"hello", b"hell"));
    }
}
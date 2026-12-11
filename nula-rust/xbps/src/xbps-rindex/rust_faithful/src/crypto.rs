//! Cryptographic operations for xbps-rindex using ring (pure Rust crypto)
//!
//! This module replaces OpenSSL with ring for pure Rust cryptographic operations.
//! Provides RSA signing/verification and SHA256 hashing.

use crate::error::{Result, XbpsRindexError};
use ring::signature::{self, KeyPair, RsaKeyPair, RsaEncoding, UnparsedPublicKey, VerificationAlgorithm};
use ring::digest::{self, SHA256};
use base64;
use std::fs;
use std::path::Path;
use std::io::{BufReader, Read};
use sha2::Digest;

/// Load RSA private key from PEM file
pub fn load_rsa_privkey(path: &Path) -> Result<RsaKeyPair> {
    let pem = fs::read_to_string(path)
        .map_err(|e| XbpsRindexError::CryptoError(format!("failed to read private key {}: {}", path.display(), e)))?;

    // Parse PEM to get DER-encoded PKCS#8 private key
    let pem_blocks = pem_parser::parse(&pem)
        .map_err(|e| XbpsRindexError::CryptoError(format!("failed to parse PEM: {}", e)))?;
    
    // Find the private key block
    let private_key_block = pem_blocks.iter()
        .find(|b| b.label == "PRIVATE KEY" || b.label == "RSA PRIVATE KEY")
        .ok_or_else(|| XbpsRindexError::CryptoError("no private key found in PEM".to_string()))?;

    // Parse PKCS#8 private key
    let key_pair = RsaKeyPair::from_pkcs8(private_key_block.bytes.as_slice())
        .map_err(|e| XbpsRindexError::CryptoError(format!("failed to parse PKCS#8 key: {}", e)))?;

    Ok(key_pair)
}

/// Extract public key from private key as PEM string
pub fn pubkey_from_privkey(key_pair: &RsaKeyPair) -> Result<String> {
    // Get the public key in SPKI format (DER encoded SubjectPublicKeyInfo)
    let public_key_der = key_pair.public_key();
    
    let public_key_b64 = base64::encode(public_key_der.as_ref());
    
    // Create a simple PEM-like representation
    Ok(format!("-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----", public_key_b64))
}

/// Sign a file with RSA private key using SHA256
pub fn rsa_sign_file(key_pair: &RsaKeyPair, file_path: &Path) -> Result<(Vec<u8>, u32)> {
    // Compute SHA256 digest of file
    let digest = sha256_file(file_path)?;
    
    // Sign the digest using RSA with PKCS#1 v1.5 padding and SHA256
    let rng = ring::rand::SystemRandom::new();
    let mut signature = vec![0u8; 256]; // RSA-2048 signature size
    key_pair.sign(&signature::RSA_PKCS1_SHA256, &rng, &digest, &mut signature)
        .map_err(|e| XbpsRindexError::CryptoError(format!("failed to sign: {}", e)))?;
    
    // The signature is written to the buffer, we need to determine actual length
    // For RSA-2048, signature is 256 bytes
    Ok((signature, 256))
}

/// Verify a file signature with RSA public key using SHA256
pub fn rsa_verify_file(key_pair: &RsaKeyPair, file_path: &Path, signature: &[u8]) -> Result<bool> {
    let digest = sha256_file(file_path)?;
    
    // Get the public key in SPKI format
    let public_key_der = key_pair.public_key();
    
    // Create public key from SPKI DER using RSA-PKCS1 verification algorithm
    // Using 2048-8192 bit key size range with SHA-256
    let public_key = UnparsedPublicKey::new(&signature::RSA_PKCS1_2048_8192_SHA256, public_key_der.as_ref());
    
    public_key.verify(&digest, signature)
        .map(|_| true)
        .map_err(|e| XbpsRindexError::CryptoError(format!("verification failed: {}", e)))
}

/// Compute SHA256 hash of a file
fn sha256_file(path: &Path) -> Result<Vec<u8>> {
    let file = fs::File::open(path)
        .map_err(|e| XbpsRindexError::IoError(e))?;
    let mut reader = BufReader::new(file);
    let mut hasher = sha2::Sha256::new();
    let mut buffer = [0u8; 8192];
    
    loop {
        let bytes_read = reader.read(&mut buffer)
            .map_err(|e| XbpsRindexError::IoError(e))?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }
    
    Ok(hasher.finalize().to_vec())
}

/// Compute SHA256 digest of data
pub fn sha256_digest(data: &[u8]) -> Vec<u8> {
    let digest = digest::digest(&SHA256, data);
    digest.as_ref().to_vec()
}

/// RSA components structure
pub struct RsaComponents {
    pub modulus: Vec<u8>,
    pub public_exponent: Vec<u8>,
}

/// Get RSA components from key pair
/// Note: ring doesn't expose modulus/exponent directly, so we return the SPKI DER
pub fn get_rsa_components(key_pair: &RsaKeyPair) -> Result<RsaComponents> {
    let spki = key_pair.public_key().as_ref().to_vec();
    // For compatibility, we store SPKI as modulus and empty exponent
    // Real implementation would parse SPKI to extract modulus/exponent
    Ok(RsaComponents { 
        modulus: spki, 
        public_exponent: vec![] 
    })
}

/// Load RSA key (with default fallback to ~/.ssh/id_rsa)
pub fn load_rsa_key(privkey: Option<std::path::PathBuf>) -> Result<RsaKeyPair> {
    let key_path = if let Some(p) = privkey {
        p
    } else {
        let home = std::env::var("HOME")
            .map_err(|_| XbpsRindexError::MissingArgument("HOME not set".to_string()))?;
        std::path::PathBuf::from(home).join(".ssh/id_rsa")
    };

    load_rsa_privkey(&key_path)
}

// Need to add pem_parser as a dependency for PEM parsing
// For now, implement a simple PEM parser inline
mod pem_parser {
    #[derive(Debug)]
    pub struct PemBlock {
        pub label: String,
        pub bytes: Vec<u8>,
    }

    pub fn parse(pem: &str) -> Result<Vec<PemBlock>, String> {
        let mut blocks = Vec::new();
        let mut lines = pem.lines().peekable();
        
        while let Some(line) = lines.next() {
            if line.starts_with("-----BEGIN ") && line.ends_with("-----") {
                let label = line[11..line.len()-5].to_string();
                let mut data = String::new();
                
                for line in lines.by_ref() {
                    if line.starts_with("-----END ") && line.ends_with("-----") {
                        let end_label = line[9..line.len()-5].to_string();
                        if end_label != label {
                            return Err(format!("PEM label mismatch: {} vs {}", label, end_label));
                        }
                        break;
                    }
                    data.push_str(line);
                }
                
                // Decode base64
                let bytes = base64::decode(&data)
                    .map_err(|e| format!("Base64 decode error: {}", e))?;
                
                blocks.push(PemBlock { label, bytes });
            }
        }
        
        Ok(blocks)
    }
}

// RSA signing/verification algorithm constants
// Use the ring constant directly - it implements both RsaEncoding and VerificationAlgorithm

// Types are already imported above, no need to re-export
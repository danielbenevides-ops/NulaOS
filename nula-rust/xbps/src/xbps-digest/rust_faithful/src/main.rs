//! xbps-digest - XBPS SHA256 digest utility
//!
//! Faithful Rust reconstruction of the C implementation from void-linux/xbps.
//! Preserves all behavior, interfaces, and error semantics.


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use clap::{Parser, CommandFactory};
use log::error;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process;

mod cli;
mod error;
mod xbps;

use crate::error::{Result, XbpsDigestError};
use crate::cli::{Cli, DigestMode};

const PROGRAM_NAME: &str = "xbps-digest";

fn main() {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));

    let cli = Cli::parse();

    if cli.version {
        println!("{}", env!("CARGO_PKG_VERSION"));
        process::exit(0);
    }

    if cli.help {
        Cli::command().print_help().unwrap();
        println!();
        process::exit(0);
    }

    // Validate mode (only sha256 supported)
    if !matches!(cli.mode, DigestMode::Sha256) {
        error!("unsupported digest mode");
        process::exit(1);
    }

    let result: Result<()> = if cli.files.is_empty() {
        // Read from stdin
        let mut buffer = Vec::new();
        if let Err(e) = io::stdin().read_to_end(&mut buffer) {
            error!("failed to read stdin: {}", e);
            process::exit(1);
        }
        let hash = sha256_hash(&buffer);
        println!("{}", hash);
        Ok(())
    } else {
        // Process each file
        for file in &cli.files {
            let hash = match sha256_file(file) {
                Ok(h) => h,
                Err(e) => {
                    error!("couldn't get hash for {} ({})", file.display(), e);
                    process::exit(1);
                }
            };
            println!("{}", hash);
        }
        Ok(())
    };

    if let Err(e) = result {
        error!("{}", e);
        process::exit(1);
    }
}

fn sha256_hash(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn sha256_file(path: &PathBuf) -> std::io::Result<String> {
    let data = std::fs::read(path)?;
    Ok(sha256_hash(&data))
}
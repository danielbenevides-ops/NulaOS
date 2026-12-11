//! xbps-fetch - XBPS file fetcher
//! 
//! Faithful Rust reconstruction of the XBPS file fetcher tool.
//! Provides HTTP/HTTPS/FTP fetching with resume, SHA256 verification, and signature verification.


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use xbps_fetch::{Cli, Fetcher, create_download_tasks, FetchResult};
use clap::Parser;
use log::{info, warn};
use std::collections::HashMap;
use std::process;

fn main() {
    let cli = Cli::parse();

    if cli.version {
        println!("xbps-fetch {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if cli.repository.is_empty() {
        eprintln!("Error: Repository URL is required");
        print_usage();
        process::exit(1);
    }

    if let Err(e) = run(cli) {
        eprintln!("Error: {}", e);
        process::exit(1);
    }
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    if cli.verbose {
        env_logger::Builder::new()
            .filter_level(log::LevelFilter::Debug)
            .init();
    } else if !cli.quiet {
        env_logger::Builder::new()
            .filter_level(log::LevelFilter::Info)
            .init();
    }

    // Create fetcher
    let fetcher = Fetcher::new(&cli)?;

    // Fetch repodata from repository
    let mut repodata_map = HashMap::new();
    let repo_url = &cli.repository;
    info!("Fetching repodata from {}", repo_url);
    match fetcher.fetch_repodata(repo_url) {
        Ok(repodata) => {
            info!("Found {} packages in {}", repodata.packages.len(), repo_url);
            repodata_map.insert(repo_url.clone(), repodata);
        }
        Err(e) => {
            warn!("Failed to fetch repodata from {}: {}", repo_url, e);
            return Err(e.into());
        }
    }

    if repodata_map.is_empty() {
        return Err("No valid repositories found".into());
    }

    // If no packages specified, list available packages
    if cli.packages.is_empty() {
        list_packages(&repodata_map, &cli);
        return Ok(());
    }

    // Create download tasks
    let repos = vec![cli.repository.clone()];
    let tasks = create_download_tasks(
        &cli.packages,
        &repos,
        &repodata_map,
        &cli.rootdir,
        cli.output_dir.as_deref(),
    );

    if tasks.is_empty() {
        warn!("No matching packages found");
        return Ok(());
    }

    info!("Downloading {} packages with {} parallel jobs", tasks.len(), cli.jobs);

    // Download packages
    let results = fetcher.fetch_packages(tasks);

    // Print results
    let mut success = 0;
    let mut failed = 0;
    let mut skipped = 0;

    for result in results {
        match result {
            Ok(FetchResult { package, local_path, status, bytes_downloaded, resumed }) => {
                match status {
                    xbps_fetch::xbps_impl::XbpsFetchStatus::Success => {
                        if cli.output_format == xbps_fetch::cli::OutputFormat::Json {
                            println!("{{\"package\":\"{}\",\"status\":\"success\",\"path\":\"{}\",\"bytes\":{},\"resumed\":{}}}",
                                package.pkgname, local_path.display(), bytes_downloaded, resumed);
                        } else if !cli.quiet {
                            if resumed {
                                println!("Resumed and downloaded: {} -> {} ({} bytes)", package.pkgname, local_path.display(), bytes_downloaded);
                            } else {
                                println!("Downloaded: {} -> {} ({} bytes)", package.pkgname, local_path.display(), bytes_downloaded);
                            }
                        }
                        success += 1;
                    }
                    xbps_fetch::xbps_impl::XbpsFetchStatus::Exists => {
                        if cli.output_format == xbps_fetch::cli::OutputFormat::Json {
                            println!("{{\"package\":\"{}\",\"status\":\"exists\",\"path\":\"{}\"}}", package.pkgname, local_path.display());
                        } else if !cli.quiet {
                            println!("Already exists: {} -> {}", package.pkgname, local_path.display());
                        }
                        skipped += 1;
                    }
                    _ => {
                        if cli.output_format == xbps_fetch::cli::OutputFormat::Json {
                            println!("{{\"package\":\"{}\",\"status\":\"failed\"}}", package.pkgname);
                        } else {
                            eprintln!("Failed: {}", package.pkgname);
                        }
                        failed += 1;
                    }
                }
            }
            Err(e) => {
                if cli.output_format == xbps_fetch::cli::OutputFormat::Json {
                    println!("{{\"status\":\"error\",\"message\":\"{}\"}}", e);
                } else {
                    eprintln!("Error: {}", e);
                }
                failed += 1;
            }
        }
    }

    if !cli.quiet && cli.output_format == xbps_fetch::cli::OutputFormat::Default {
        println!("\nSummary: {} downloaded, {} skipped, {} failed", success, skipped, failed);
    }

    if failed > 0 {
        process::exit(1);
    }

    Ok(())
}

fn list_packages(repodata_map: &HashMap<String, xbps_fetch::xbps::Repodata>, cli: &Cli) {
    for (repo_url, repodata) in repodata_map {
        println!("Repository: {}", repo_url);
        for (_, pkg) in &repodata.packages {
            if cli.output_format == xbps_fetch::cli::OutputFormat::Json {
                println!("{{\"pkgname\":\"{}\",\"version\":\"{}\",\"revision\":\"{}\",\"arch\":\"{}\",\"size\":{},\"sha256\":\"{}\"}}",
                    pkg.pkgname, pkg.version, pkg.revision, pkg.architecture, pkg.size, pkg.sha256);
            } else {
                println!("  {}-{}-{} ({}) - {} bytes", pkg.pkgname, pkg.version, pkg.revision, pkg.architecture, pkg.size);
            }
        }
    }
}

fn print_usage() {
    println!("Usage: xbps-fetch [OPTIONS] REPOSITORY [PACKAGE...]");
    println!();
    println!("Fetch binary packages from XBPS repositories");
    println!();
    println!("Options:");
    println!("  -r, --rootdir DIR       Cache root directory (default: /var/cache/xbps)");
    println!("  -o, --output DIR        Output directory for downloaded packages");
    println!("  -j, --jobs N            Number of parallel downloads (default: 4)");
    println!("  -f, --force             Force download even if file exists");
    println!("  --verify-sha256         Verify SHA256 checksums (default: true)");
    println!("  --verify-signature      Verify signatures (default: true)");
    println!("  -p, --progress          Show progress bar (default: true)");
    println!("  -q, --quiet             Quiet mode (no progress)");
    println!("  -v, --verbose           Verbose output");
    println!("  --dry-run               Don't actually download");
    println!("  -c, --continue          Resume partial downloads (default: true)");
    println!("  --timeout SECS          Timeout in seconds (default: 300)");
    println!("  --max-size BYTES        Maximum file size");
    println!("  --output-format FMT     Output format: default, json, quiet");
    println!("  --pubkey FILE           Public key for signature verification");
    println!("  --ca-bundle FILE        Trusted CA bundle");
    println!("  --insecure              Disable TLS verification");
    println!("  --user-agent STRING     User agent string");
    println!("  -V, --version           Print version");
}
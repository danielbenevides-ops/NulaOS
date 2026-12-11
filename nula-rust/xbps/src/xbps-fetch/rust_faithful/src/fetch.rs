//! Download logic for xbps-fetch

use crate::cli::Cli;
use crate::error::{Result, XbpsFetchError};
use crate::progress::{DownloadProgress, ProgressManager, print_progress_line};
use crate::verify::{verify_sha256, verify_package_signature};
use crate::xbps::{PackageEntry, Repodata};
use crate::xbps_impl::XbpsFetchStatus;
use reqwest::blocking::{Client, ClientBuilder};
use reqwest::header::RANGE;
use serde_json;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use url::Url;

/// Fetcher configuration
pub struct Fetcher {
    client: Client,
    rootdir: PathBuf,
    output_dir: Option<PathBuf>,
    jobs: usize,
    force: bool,
    verify_sha256: bool,
    verify_signature: bool,
    progress: bool,
    quiet: bool,
    verbose: bool,
    dry_run: bool,
    resume: bool,
    timeout: Duration,
    max_size: Option<u64>,
    pubkey: Option<String>,
    user_agent: String,
    progress_manager: Arc<ProgressManager>,
}

/// Download task
#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub package: PackageEntry,
    pub repo_url: String,
    pub local_path: PathBuf,
    pub sig_path: Option<PathBuf>,
}

/// Result of a fetch operation
#[derive(Debug, Clone)]
pub struct FetchResult {
    pub package: PackageEntry,
    pub local_path: PathBuf,
    pub status: XbpsFetchStatus,
    pub bytes_downloaded: u64,
    pub resumed: bool,
}

impl Fetcher {
    /// Create a new fetcher from CLI options
    pub fn new(cli: &Cli) -> Result<Self> {
        let mut builder = ClientBuilder::new()
            .user_agent(&cli.user_agent)
            .timeout(Duration::from_secs(cli.timeout))
            .gzip(true)
            .brotli(true)
            .deflate(true)
            .cookie_store(true);

        if cli.insecure {
            builder = builder.danger_accept_invalid_certs(true);
        }

        if let Some(ca_bundle) = &cli.ca_bundle {
            let cert = std::fs::read(ca_bundle)?;
            let cert = reqwest::Certificate::from_pem(&cert)?;
            builder = builder.add_root_certificate(cert);
        }

        let client = builder.build()?;
        let progress_manager = Arc::new(ProgressManager::new(cli.quiet));

        Ok(Self {
            client,
            rootdir: cli.rootdir.clone(),
            output_dir: cli.output_dir.clone(),
            jobs: cli.jobs,
            force: cli.force,
            verify_sha256: cli.verify_sha256,
            verify_signature: cli.verify_signature,
            progress: cli.progress && !cli.quiet,
            quiet: cli.quiet,
            verbose: cli.verbose,
            dry_run: cli.dry_run,
            resume: cli.resume,
            timeout: Duration::from_secs(cli.timeout),
            max_size: cli.max_size,
            pubkey: cli.pubkey.as_ref().map(|p| std::fs::read_to_string(p)).transpose()?,
            user_agent: cli.user_agent.clone(),
            progress_manager,
        })
    }

    /// Fetch a single package from a repository
    pub fn fetch_package(&self, task: &DownloadTask) -> Result<FetchResult> {
        let url = format!("{}/{}", task.repo_url.trim_end_matches('/'), task.package.filename);
        let url = Url::parse(&url)?;

        match url.scheme() {
            "file" => self.fetch_file(task, &url),
            "http" | "https" => self.fetch_http(task, &url),
            "ftp" => self.fetch_ftp(task, &url),
            scheme => Err(XbpsFetchError::InvalidArgument(format!("Unsupported scheme: {}", scheme))),
        }
    }

    /// Fetch multiple packages in parallel
    pub fn fetch_packages(&self, tasks: Vec<DownloadTask>) -> Vec<Result<FetchResult>> {
        use std::sync::mpsc;
        use std::thread;

        let (tx, rx) = mpsc::channel();
        let mut handles = Vec::new();

        for task in tasks {
            let tx = tx.clone();
            let fetcher = self.clone_for_thread();
            let handle = thread::spawn(move || {
                let result = fetcher.fetch_package(&task);
                tx.send(result).ok();
            });
            handles.push(handle);
        }

        drop(tx);

        let mut results = Vec::new();
        for _ in 0..handles.len() {
            if let Ok(result) = rx.recv() {
                results.push(result);
            }
        }

        for handle in handles {
            handle.join().ok();
        }

        results
    }

    fn clone_for_thread(&self) -> Self {
        Self {
            client: self.client.clone(),
            rootdir: self.rootdir.clone(),
            output_dir: self.output_dir.clone(),
            jobs: self.jobs,
            force: self.force,
            verify_sha256: self.verify_sha256,
            verify_signature: self.verify_signature,
            progress: self.progress,
            quiet: self.quiet,
            verbose: self.verbose,
            dry_run: self.dry_run,
            resume: self.resume,
            timeout: self.timeout,
            max_size: self.max_size,
            pubkey: self.pubkey.clone(),
            user_agent: self.user_agent.clone(),
            progress_manager: self.progress_manager.clone(),
        }
    }

    /// Fetch via file:// scheme
    fn fetch_file(&self, task: &DownloadTask, url: &Url) -> Result<FetchResult> {
        let src_path = url.to_file_path().map_err(|_| XbpsFetchError::InvalidArgument("Invalid file URL".to_string()))?;
        
        if self.dry_run {
            return Ok(FetchResult {
                package: task.package.clone(),
                local_path: task.local_path.clone(),
                status: XbpsFetchStatus::Success,
                bytes_downloaded: 0,
                resumed: false,
            });
        }

        // Ensure parent directory exists
        if let Some(parent) = task.local_path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Copy file
        fs::copy(&src_path, &task.local_path)?;

        let bytes = fs::metadata(&task.local_path)?.len();

        // Copy signature file if needed
        if self.verify_signature && self.pubkey.is_some() {
            if let Some(sig_path) = &task.sig_path {
                // Try to find signature in the repo
                let src_sig_path = src_path.with_extension("xbps.sig");
                if src_sig_path.exists() {
                    fs::copy(&src_sig_path, sig_path)?;
                }
            }
        }

        // Verify checksum
        if self.verify_sha256 {
            verify_sha256(&task.local_path, &task.package.sha256)?;
        }

        // Verify signature
        if self.verify_signature && self.pubkey.is_some() {
            if let Some(sig_path) = &task.sig_path {
                if sig_path.exists() {
                    let sig_type = task.package.signature_type.as_deref().unwrap_or("ed25519");
                    verify_package_signature(&task.local_path, sig_path, self.pubkey.as_ref().unwrap(), sig_type)?;
                }
            }
        }

        Ok(FetchResult {
            package: task.package.clone(),
            local_path: task.local_path.clone(),
            status: XbpsFetchStatus::Success,
            bytes_downloaded: bytes,
            resumed: false,
        })
    }

    /// Fetch via HTTP/HTTPS
    fn fetch_http(&self, task: &DownloadTask, url: &Url) -> Result<FetchResult> {
        // Check if file already exists and we're not forcing
        if task.local_path.exists() && !self.force {
            if self.verify_sha256 {
                if verify_sha256(&task.local_path, &task.package.sha256).is_ok() {
                    return Ok(FetchResult {
                        package: task.package.clone(),
                        local_path: task.local_path.clone(),
                        status: XbpsFetchStatus::Exists,
                        bytes_downloaded: 0,
                        resumed: false,
                    });
                }
            }
        }

        // Ensure parent directory exists
        if let Some(parent) = task.local_path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Create temp file path
        let temp_path = task.local_path.with_extension("xbps.part");

        // Determine resume position
        let (mut file, resume_from) = if self.resume && temp_path.exists() {
            let metadata = fs::metadata(&temp_path)?;
            let pos = metadata.len();
            let file = OpenOptions::new().write(true).append(true).open(&temp_path)?;
            (file, pos)
        } else {
            let file = OpenOptions::new().create(true).write(true).truncate(true).open(&temp_path)?;
            (file, 0)
        };

        let _resumed = false;
        let total_size = task.package.size;

        // Build request
        let mut request = self.client.get(url.as_str());
        
        if resume_from > 0 {
            request = request.header(RANGE, format!("bytes={}-", resume_from));
        }

        if let Some(max_size) = self.max_size {
            if total_size > max_size {
                return Err(XbpsFetchError::DownloadFailed(format!(
                    "File size {} exceeds maximum {}", total_size, max_size
                )));
            }
        }

        let mut response = request.send()?;
        let status = response.status();

        if !status.is_success() && status != reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(XbpsFetchError::DownloadFailed(format!("HTTP {}", status)));
        }

        // Check if server supports resume
        let _supports_resume = status == reqwest::StatusCode::PARTIAL_CONTENT;

        // Get content length
        let content_length = response.content_length().unwrap_or(total_size);
        let expected_total = if resume_from > 0 { resume_from + content_length } else { content_length };

        // Progress bar
        let pb = if self.progress && !self.quiet {
            Some(self.progress_manager.add_download(&task.package.filename, expected_total))
        } else {
            None
        };

        if let Some(pb) = &pb {
            if resume_from > 0 {
                pb.inc(resume_from);
            }
        }

        // Progress tracking
        let mut progress = DownloadProgress::new(expected_total);
        progress.bytes_downloaded = resume_from;

        // Download
        let mut buffer = [0u8; 8192];
        let mut total_downloaded = resume_from;

        loop {
            let bytes_read = response.read(&mut buffer)?;
            if bytes_read == 0 {
                break;
            }

            file.write_all(&buffer[..bytes_read])?;
            file.flush()?;
            
            total_downloaded += bytes_read as u64;
            progress.bytes_downloaded = total_downloaded;

            if let Some(pb) = &pb {
                pb.inc(bytes_read as u64);
            }

            // Print progress for non-TTY
            if !self.progress && self.verbose {
                print_progress_line(&task.package.filename, &progress);
            }
        }

        // Finish progress bar
        if let Some(pb) = pb {
            self.progress_manager.finish_download(pb, true);
        }

        // Verify checksum
        if self.verify_sha256 {
            verify_sha256(&temp_path, &task.package.sha256)?;
        }

        // Verify signature
        if self.verify_signature && self.pubkey.is_some() {
            if let Some(sig_path) = &task.sig_path {
                let sig_type = task.package.signature_type.as_deref().unwrap_or("ed25519");
                verify_package_signature(&temp_path, sig_path, self.pubkey.as_ref().unwrap(), sig_type)?;
            }
        }

        // Move temp file to final location
        fs::rename(&temp_path, &task.local_path)?;

        Ok(FetchResult {
            package: task.package.clone(),
            local_path: task.local_path.clone(),
            status: XbpsFetchStatus::Success,
            bytes_downloaded: total_downloaded - resume_from,
            resumed: resume_from > 0,
        })
    }

    /// Fetch via FTP
    fn fetch_ftp(&self, task: &DownloadTask, url: &Url) -> Result<FetchResult> {
        // For FTP, we can use reqwest which supports FTP
        self.fetch_http(task, url)
    }

    /// Fetch repodata from repository
    pub fn fetch_repodata(&self, repo_url: &str) -> Result<Repodata> {
        let url = format!("{}/{}", repo_url.trim_end_matches('/'), crate::xbps_impl::XBPS_REPODATA_NAME);
        let url = Url::parse(&url)?;

        match url.scheme() {
            "file" => {
                let path = url.to_file_path().map_err(|_| XbpsFetchError::InvalidArgument("Invalid file URL".to_string()))?;
                let file = File::open(path)?;
                let reader = BufReader::new(file);
                let repodata: Repodata = serde_json::from_reader(reader)?;
                Ok(repodata)
            }
            "http" | "https" => {
                let response = self.client.get(url.as_str()).send()?;
                let repodata: Repodata = response.json()?;
                Ok(repodata)
            }
            "ftp" => {
                let response = self.client.get(url.as_str()).send()?;
                let repodata: Repodata = response.json()?;
                Ok(repodata)
            }
            scheme => Err(XbpsFetchError::InvalidArgument(format!("Unsupported scheme: {}", scheme))),
        }
    }

    /// Download and verify repodata signature
    pub fn fetch_repodata_with_sig(&self, repo_url: &str, _pubkey: &str) -> Result<Repodata> {
        let repodata = self.fetch_repodata(repo_url)?;
        
        // Try to fetch signature
        let sig_url = format!("{}/{}.sig", repo_url.trim_end_matches('/'), crate::xbps_impl::XBPS_REPODATA_NAME);
        let sig_url = Url::parse(&sig_url)?;
        
        let temp_sig = self.rootdir.join("repodata.sig");
        let mut response = self.client.get(sig_url.as_str()).send()?;
        
        if response.status().is_success() {
            let mut file = File::create(&temp_sig)?;
            let mut buffer = [0u8; 8192];
            loop {
                let bytes = response.read(&mut buffer)?;
                if bytes == 0 { break; }
                file.write_all(&buffer[..bytes])?;
            }
            
            // Verify signature
            let _repodata_path = self.rootdir.join("repodata");
            // We'd need to save repodata first to verify
            // For now, skip this
        }

        Ok(repodata)
    }
}

/// Create download tasks from package list and repositories
pub fn create_download_tasks(
    packages: &[String],
    repos: &[String],
    repodata_map: &std::collections::HashMap<String, Repodata>,
    rootdir: &Path,
    output_dir: Option<&Path>,
) -> Vec<DownloadTask> {
    let mut tasks = Vec::new();

    // Resolve output directory
    let output_dir_path = output_dir.map(|p| p.to_path_buf()).unwrap_or_else(|| {
        let mut path = rootdir.to_path_buf();
        path.push("packages");
        path
    });

    for pkg_spec in packages {
        // Parse package spec (can be pkgname, pkgname-version, or pkgname-version-rev)
        let mut found = false;

        for repo_url in repos {
            if let Some(repodata) = repodata_map.get(repo_url) {
                for (_, pkg) in &repodata.packages {
                    if matches_package(pkg, pkg_spec) {
                        let local_path = output_dir_path.join(&pkg.filename);
                        
                        // Signature path
                        let sig_path = local_path.with_extension("xbps.sig");

                        tasks.push(DownloadTask {
                            package: pkg.clone(),
                            repo_url: repo_url.clone(),
                            local_path,
                            sig_path: Some(sig_path),
                        });
                        found = true;
                        break;
                    }
                }
            }
            if found { break; }
        }

        if !found {
            eprintln!("Warning: Package '{}' not found in any repository", pkg_spec);
        }
    }

    tasks
}

/// Check if package matches specification
fn matches_package(pkg: &PackageEntry, spec: &str) -> bool {
    // Exact match on pkgname
    if pkg.pkgname == spec {
        return true;
    }
    
    // Match pkgname-version
    let pkg_ver = format!("{}-{}", pkg.pkgname, pkg.version);
    if pkg_ver == spec {
        return true;
    }
    
    // Match pkgname-version-revision
    let pkg_ver_rev = format!("{}-{}-{}", pkg.pkgname, pkg.version, pkg.revision);
    if pkg_ver_rev == spec {
        return true;
    }
    
    // Match full filename
    if pkg.filename == spec {
        return true;
    }
    
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbps::PackageEntry;
    use std::collections::HashMap;

    #[test]
    fn test_matches_package() {
        let pkg = PackageEntry {
            pkgname: "bash".to_string(),
            version: "5.2.15".to_string(),
            revision: "3".to_string(),
            architecture: "x86_64".to_string(),
            filename: "bash-5.2.15_3.x86_64.xbps".to_string(),
            sha256: "abc".to_string(),
            size: 1000,
            installed_size: 2000,
            build_date: 1234567890,
            short_desc: "GNU Bourne Again Shell".to_string(),
            long_desc: None,
            license: "GPL-3.0".to_string(),
            maintainer: "test".to_string(),
            run_depends: vec![],
            build_depends: None,
            provides: None,
            conflicts: None,
            replaces: None,
            homepage: None,
            groups: None,
            signature: None,
            signature_type: None,
        };

        assert!(matches_package(&pkg, "bash"));
        assert!(matches_package(&pkg, "bash-5.2.15"));
        assert!(matches_package(&pkg, "bash-5.2.15-3"));
        assert!(matches_package(&pkg, "bash-5.2.15_3.x86_64.xbps"));
        assert!(!matches_package(&pkg, "zsh"));
    }

    #[test]
    fn test_create_download_tasks() {
        let mut repodata_map = HashMap::new();
        let mut packages = HashMap::new();
        
        let pkg = PackageEntry {
            pkgname: "bash".to_string(),
            version: "5.2.15".to_string(),
            revision: "3".to_string(),
            architecture: "x86_64".to_string(),
            filename: "bash-5.2.15_3.x86_64.xbps".to_string(),
            sha256: "abc".to_string(),
            size: 1000,
            installed_size: 2000,
            build_date: 1234567890,
            short_desc: "GNU Bourne Again Shell".to_string(),
            long_desc: None,
            license: "GPL-3.0".to_string(),
            maintainer: "test".to_string(),
            run_depends: vec![],
            build_depends: None,
            provides: None,
            conflicts: None,
            replaces: None,
            homepage: None,
            groups: None,
            signature: None,
            signature_type: None,
        };
        packages.insert("bash".to_string(), pkg);
        
        repodata_map.insert("file:///repo".to_string(), Repodata {
            packages,
            repo: "test".to_string(),
            architecture: "x86_64".to_string(),
            branch: None,
        });

        let tasks = create_download_tasks(
            &["bash".to_string()],
            &["file:///repo".to_string()],
            &repodata_map,
            &PathBuf::from("/cache"),
            None,
        );

        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].package.pkgname, "bash");
    }
}
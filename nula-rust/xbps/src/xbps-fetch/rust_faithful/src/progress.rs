//! Progress display for downloads

use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};
use std::time::Duration;

/// Progress manager for multiple downloads
pub struct ProgressManager {
    multi: MultiProgress,
    style: ProgressStyle,
    quiet: bool,
}

impl ProgressManager {
    pub fn new(quiet: bool) -> Self {
        let style = ProgressStyle::default_bar()
            .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({eta}) {msg}")
            .unwrap()
            .progress_chars("█▉▊▋▌▍▎▏  ");

        let multi = MultiProgress::new();
        
        if quiet {
            multi.set_draw_target(ProgressDrawTarget::hidden());
        }

        Self { multi, style, quiet }
    }

    /// Add a new progress bar for a download
    pub fn add_download(&self, name: &str, total_bytes: u64) -> ProgressBar {
        let pb = self.multi.add(ProgressBar::new(total_bytes));
        pb.set_style(self.style.clone());
        pb.set_message(name.to_string());
        pb.enable_steady_tick(Duration::from_millis(100));
        pb
    }

    /// Finish a progress bar
    pub fn finish_download(&self, pb: ProgressBar, success: bool) {
        if success {
            pb.finish_with_message("done");
        } else {
            pb.finish_with_message("failed");
        }
    }

    /// Set quiet mode
    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
        if quiet {
            self.multi.set_draw_target(ProgressDrawTarget::hidden());
        } else {
            self.multi.set_draw_target(ProgressDrawTarget::stdout());
        }
    }
}

/// Simple progress reporter for single downloads
pub struct DownloadProgress {
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub start_time: std::time::Instant,
}

impl DownloadProgress {
    pub fn new(total_bytes: u64) -> Self {
        Self {
            bytes_downloaded: 0,
            total_bytes,
            start_time: std::time::Instant::now(),
        }
    }

    pub fn update(&mut self, bytes: u64) {
        self.bytes_downloaded = bytes;
    }

    pub fn percent(&self) -> f64 {
        if self.total_bytes == 0 {
            100.0
        } else {
            (self.bytes_downloaded as f64 / self.total_bytes as f64) * 100.0
        }
    }

    pub fn speed(&self) -> f64 {
        let elapsed = self.start_time.elapsed().as_secs_f64();
        if elapsed == 0.0 {
            0.0
        } else {
            self.bytes_downloaded as f64 / elapsed
        }
    }

    pub fn eta(&self) -> Option<Duration> {
        let speed = self.speed();
        if speed == 0.0 {
            return None;
        }
        let remaining = self.total_bytes.saturating_sub(self.bytes_downloaded);
        Some(Duration::from_secs_f64(remaining as f64 / speed))
    }

    pub fn format_bytes(bytes: u64) -> String {
        const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
        let mut bytes = bytes as f64;
        let mut unit_idx = 0;
        while bytes >= 1024.0 && unit_idx < UNITS.len() - 1 {
            bytes /= 1024.0;
            unit_idx += 1;
        }
        format!("{:.1} {}", bytes, UNITS[unit_idx])
    }

    pub fn format_speed(bytes_per_sec: f64) -> String {
        Self::format_bytes(bytes_per_sec as u64) + "/s"
    }
}

/// Print progress line (for non-TTY output)
pub fn print_progress_line(name: &str, progress: &DownloadProgress) {
    let percent = progress.percent();
    let speed = DownloadProgress::format_speed(progress.speed());
    let downloaded = DownloadProgress::format_bytes(progress.bytes_downloaded);
    let total = DownloadProgress::format_bytes(progress.total_bytes);
    
    let eta_str = progress.eta()
        .map(|d| format!(" ETA: {:.0}s", d.as_secs_f64()))
        .unwrap_or_default();

    println!("[{}] {}/{} ({:.1}%) {}{}", name, downloaded, total, percent, speed, eta_str);
}
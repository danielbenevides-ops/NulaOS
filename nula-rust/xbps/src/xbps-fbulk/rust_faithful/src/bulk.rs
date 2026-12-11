//! Bulk build implementation for xbps-fbulk

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::error::{Result, XbpsFbulkError};

#[derive(Debug, Clone, PartialEq)]
enum ItemStatus {
    Waiting,
    DepFail,
    Build,
    Run,
    Done,
}

#[derive(Debug)]
struct Item {
    status: ItemStatus,
    pkgn: String,
    dcount: usize,
    deps: Vec<String>,  // packages this item depends on
    rdeps: Vec<String>, // packages that depend on this item
    xcode: i32,
    pid: Option<u32>,
}

struct BulkState {
    items: HashMap<String, Item>,
    build_list: Vec<String>,
    run_list: Vec<String>,
    n_parallel: usize,
    n_running: usize,
    n_built: usize,
    n_finished: usize,
    n_checked: usize,
    n_total: usize,
    log_dir: PathBuf,
    verbose: bool,
    void_packages: PathBuf,
}

impl BulkState {
    fn new(void_packages: PathBuf, log_dir: PathBuf, n_parallel: usize, verbose: bool) -> Self {
        Self {
            items: HashMap::new(),
            build_list: Vec::new(),
            run_list: Vec::new(),
            n_parallel,
            n_running: 0,
            n_built: 0,
            n_finished: 0,
            n_checked: 0,
            n_total: 0,
            log_dir,
            verbose,
            void_packages,
        }
    }

    fn get_or_create_item(&mut self, pkgn: &str) -> &mut Item {
        self.items.entry(pkgn.to_string()).or_insert_with(|| Item {
            status: ItemStatus::Waiting,
            pkgn: pkgn.to_string(),
            dcount: 0,
            deps: Vec::new(),
            rdeps: Vec::new(),
            xcode: 0,
            pid: None,
        })
    }

    fn add_build(&mut self, pkgn: &str) {
        self.build_list.push(pkgn.to_string());
        if let Some(item) = self.items.get_mut(pkgn) {
            item.status = ItemStatus::Build;
        }
    }

    fn process_completion(&mut self, pkgn: &str) {
        let xcode = if let Some(item) = self.items.get(pkgn) { item.xcode } else { 0 };
        
        // Process reverse dependencies
        let rdeps = if let Some(item) = self.items.get(pkgn) { item.rdeps.clone() } else { Vec::new() };
        for dep_pkgn in rdeps {
            if let Some(dep_item) = self.items.get_mut(&dep_pkgn) {
                if dep_item.dcount > 0 {
                    dep_item.dcount -= 1;
                    
                    if dep_item.status == ItemStatus::Waiting || dep_item.status == ItemStatus::DepFail {
                        if xcode == 0 {
                            if dep_item.dcount == 0 {
                                if dep_item.status == ItemStatus::Waiting {
                                    self.add_build(&dep_pkgn);
                                } else {
                                    self.process_completion(&dep_pkgn);
                                }
                            }
                        } else {
                            dep_item.xcode = xcode;
                            dep_item.status = ItemStatus::DepFail;
                            // Log dependency failure
                            let log_path = self.log_dir.join("deps").join(format!("{}.txt", dep_pkgn));
                            let file = fs::OpenOptions::new().create(true).append(true).open(&log_path).ok();
                            if let Some(mut f) = file {
                                use std::io::Write;
                                writeln!(f, "{}", pkgn).ok();
                            }
                            self.n_built += 1;
                            self.process_completion(&dep_pkgn);
                        }
                    }
                }
            }
        }
        
        // Mark as done
        if let Some(item) = self.items.get_mut(pkgn) {
            item.status = ItemStatus::Done;
        }
        self.n_finished += 1;
        println!("[{}/{}] Finished {} (RET: {})", self.n_finished, self.n_total, pkgn, xcode);
    }

    fn run_builds(&mut self) {
        while self.n_running < self.n_parallel && !self.build_list.is_empty() {
            let pkgn = self.build_list.remove(0);
            
            if let Some(item) = self.items.get_mut(&pkgn) {
                item.status = ItemStatus::Run;
            }

            // Remove any bad log from prior attempts
            for subdir in &["bad", "deps", "skipped"] {
                let log_path = self.log_dir.join(subdir).join(format!("{}.txt", pkgn));
                let _ = fs::remove_file(&log_path);
            }

            let run_log = self.log_dir.join("run").join(format!("{}.txt", pkgn));
            
            // Run xbps-src in background
            let child = Command::new("./xbps-src")
                .args(["-E", "-N", "-t", "pkg", &pkgn])
                .current_dir(&self.void_packages)
                .stdout(fs::File::create(&run_log).unwrap())
                .stderr(fs::File::create(&run_log).unwrap())
                .stdin(Stdio::null())
                .spawn();

            match child {
                Ok(child) => {
                    let pid = child.id();
                    if let Some(item) = self.items.get_mut(&pkgn) {
                        item.pid = Some(pid);
                    }
                    self.run_list.push(pkgn.clone());
                    self.n_running += 1;
                    self.n_built += 1;
                    println!("[{}/{}] Building {} (PID: {})", self.n_built, self.n_total, pkgn, pid);
                }
                Err(e) => {
                    eprintln!("xbps-fbulk: unable to fork/exec xbps-src: {}", e);
                    if let Some(item) = self.items.get_mut(&pkgn) {
                        item.xcode = -98;
                    }
                    self.process_completion(&pkgn);
                }
            }
        }

        // Process any completed builds (non-blocking)
        self.wait_running(true);
    }

    fn wait_running(&mut self, _non_blocking: bool) {
        let mut completed = Vec::new();
        
        let mut i = 0;
        while i < self.run_list.len() {
            let pkgn = &self.run_list[i];
            if let Some(item) = self.items.get(pkgn) {
                if let Some(pid) = item.pid {
                    // Check if process is still running
                    if let Ok(output) = Command::new("ps").arg("-p").arg(pid.to_string()).output() {
                        if output.status.success() && output.stdout.is_empty() {
                            // Process is gone
                            completed.push((pkgn.clone(), 0));
                        }
                    }
                }
            }
            i += 1;
        }

        for (pkgn, exit_code) in completed {
            self.run_list.retain(|p| p != &pkgn);
            self.n_running -= 1;
            
            if let Some(item) = self.items.get_mut(&pkgn) {
                item.xcode = exit_code;
            }
            self.process_completion(&pkgn);
        }
    }

    fn ordered_depends(&mut self, pkgn: &str) -> Result<()> {
        // Check if already processed
        let already_done = self.items.get(pkgn).map(|i| i.status != ItemStatus::Waiting).unwrap_or(false);
        if already_done {
            return Ok(());
        }

        // Get or create item
        self.get_or_create_item(pkgn);
        
        // Check status again after creation
        let status = self.items.get(pkgn).map(|i| i.status.clone()).unwrap_or(ItemStatus::Waiting);
        if status != ItemStatus::Waiting {
            return Ok(());
        }

        self.n_checked += 1;
        println!("[{}] Checking {}", self.n_checked, pkgn);

        // Run xbps-src show-build-deps
        let output = Command::new("./xbps-src")
            .args(["show-build-deps", pkgn])
            .current_dir(&self.void_packages)
            .output()
            .map_err(|e| XbpsFbulkError::ProcessError(format!("failed to run xbps-src: {}", e)))?;

        let deps_output = String::from_utf8_lossy(&output.stdout);
        
        // First pass: collect all dependencies
        let mut deps = Vec::new();
        for line in deps_output.lines() {
            if line.starts_with("=>") {
                continue;
            }
            
            let dep = line.trim();
            if dep.is_empty() {
                continue;
            }

            let dep_path = self.void_packages.join("srcpkgs").join(dep).join("template");
            if !dep_path.exists() {
                if self.verbose {
                    println!("{}: depends on {} (virtual/ignored)", pkgn, dep);
                }
                continue;
            }

            if self.verbose {
                println!("{}: depends on {}", pkgn, dep);
            }
            
            deps.push(dep.to_string());
        }

        // Add dependencies to current package
        if let Some(item) = self.items.get_mut(pkgn) {
            item.deps = deps.clone();
        }
        
        // Process each dependency - collect info first, then process
        let mut dep_statuses = Vec::new();
        for dep in &deps {
            // Get or create dependency item
            self.get_or_create_item(dep);
            if let Some(dep_item) = self.items.get_mut(dep) {
                dep_item.rdeps.push(pkgn.to_string());
            }
            dep_statuses.push(dep.clone());
        }

        // Now recursively process dependencies
        for dep in dep_statuses {
            if self.items.get(&dep).map(|i| i.status == ItemStatus::Waiting).unwrap_or(false) {
                self.ordered_depends(&dep)?;
            }
        }

        // Add reverse dependency counts
        for dep in &deps {
            let dep_done = self.items.get(dep).map(|i| i.status == ItemStatus::Done).unwrap_or(false);
            let dep_xcode = self.items.get(dep).map(|i| i.xcode).unwrap_or(0);
            
            if let Some(item) = self.items.get_mut(pkgn) {
                if dep_done {
                    if dep_xcode != 0 {
                        item.xcode = dep_xcode;
                        item.status = ItemStatus::DepFail;
                        let log_path = self.log_dir.join("deps").join(format!("{}.txt", pkgn));
                        let file = fs::OpenOptions::new().create(true).append(true).open(&log_path).ok();
                        if let Some(mut f) = file {
                            use std::io::Write;
                            writeln!(f, "{}", dep).ok();
                        }
                        self.n_built += 1;
                    }
                } else {
                    item.dcount += 1;
                }
            }
        }

        self.n_total += 1;

        // If no dependencies left, add to build list or process completion
        if let Some(item) = self.items.get_mut(pkgn) {
            if item.dcount == 0 {
                match item.status {
                    ItemStatus::Waiting => self.add_build(pkgn),
                    ItemStatus::DepFail => self.process_completion(pkgn),
                    _ => {}
                }
            } else if self.verbose {
                println!("Deferred package: {}", pkgn);
            }
        }

        self.run_builds();
        Ok(())
    }
}

pub fn run_bulk(
    void_packages: &PathBuf,
    log_dir: &PathBuf,
    packages: &[String],
    jobs: usize,
    verbose: bool,
    system: bool,
) -> Result<()> {
    let n_cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let n_parallel = if jobs > n_cores { n_cores } else { jobs };

    let mut state = BulkState::new(void_packages.clone(), log_dir.clone(), n_parallel, verbose);

    if system {
        eprintln!("System rebuild mode not yet implemented");
        return Ok(());
    }

    // Generate dependency tree
    let srcpkgs_dir = void_packages.join("srcpkgs");
    if srcpkgs_dir.exists() {
        for entry in fs::read_dir(&srcpkgs_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            
            if name.starts_with('.') {
                continue;
            }
            
            let template = srcpkgs_dir.join(&name).join("template");
            if !template.exists() {
                continue;
            }

            let should_build = if packages.is_empty() {
                true
            } else {
                packages.contains(&name)
            };

            if should_build {
                state.ordered_depends(&name)?;
            }
        }
    }

    // Wait for all builds to finish
    state.run_builds();
    while !state.run_list.is_empty() {
        state.wait_running(false);
        state.run_builds();
    }

    Ok(())
}
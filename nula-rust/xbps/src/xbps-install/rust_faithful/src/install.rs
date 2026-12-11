//! Main installation orchestration for xbps-install
//!
//! This module coordinates the entire installation process:
//! fetching repository data, resolving dependencies, displaying
//! transaction summary, and executing the transaction.

use crate::pkgdb::TransactionAction;
use crate::repodata::{fetch_repodata, find_latest_version, RepoData};
use crate::deps::DepResolver;
use crate::transaction::{Transaction, TransactionExecutor, dry_run_summary};
use crate::Handle;
use crate::error::Result;
use crate::xbps::{XBPS_FLAG_VERBOSE, XBPS_FLAG_DEBUG};

/// Installation options
#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub dry_run: bool,
    pub force: bool,
    pub update: bool,
    pub recursive: bool,
    pub ignore_conflicts: bool,
    pub download_only: bool,
    pub yes: bool,
    pub packages: Vec<String>,
}

/// Main installer struct
pub struct Installer {
    handle: Handle,
    options: InstallOptions,
}

impl Installer {
    /// Create a new installer
    pub fn new(handle: Handle, options: InstallOptions) -> Result<Self> {
        Ok(Self { handle, options })
    }
    
    /// Run the installation process
    pub fn run(&mut self) -> Result<()> {
        let packages = self.options.packages.clone();
        
        if packages.is_empty() && !self.options.update {
            eprintln!("No packages specified");
            return Ok(());
        }
        
        // Determine architecture
        let arch = self.get_architecture()?;
        
        // Fetch repository data
        if self.handle.flags & XBPS_FLAG_VERBOSE != 0 {
            eprintln!("Fetching repository data for {}...", arch);
        }
        
        let repo_data = fetch_repodata(&mut self.handle, &arch)?;
        
        if self.handle.flags & XBPS_FLAG_DEBUG != 0 {
            eprintln!("Repository packages: {}", repo_data.packages.len());
        }
        
        // Resolve dependencies
        let deps = if self.options.update && packages.is_empty() {
            // Update all installed packages
            Self::resolve_updates(&mut self.handle, &repo_data)?
        } else {
            // Install/Update specific packages
            let mut resolver = DepResolver::new(&mut self.handle, &repo_data);
            resolver.resolve(&packages)?
        };
        
        if self.handle.flags & XBPS_FLAG_VERBOSE != 0 {
            eprintln!("Resolved: {} to install, {} to update, {} to remove",
                deps.install.len(), deps.update.len(), deps.remove.len());
        }
        
        // Check for file conflicts
        if !self.options.ignore_conflicts {
            let conflicts = crate::deps::check_file_conflicts(&repo_data, &deps.install, &self.handle)?;
            if !conflicts.is_empty() {
                let msg = conflicts.iter()
                    .map(|(a, b, f)| format!("{} vs {}: {}", a, b, f))
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(crate::error::XbpsInstallError::FileConflict(msg));
            }
        }
        
        // Dry run mode
        if self.options.dry_run || self.options.download_only {
            dry_run_summary(&deps, &repo_data);
            return Ok(());
        }
        
        // Build and execute transaction
        let mut transaction = Transaction::from_resolved(&deps, &repo_data);
        transaction.explicit = packages.iter().map(|p| requested_name(p)).collect();
        if transaction.is_empty() {
            // C: nothing to do (packages already installed)
            for p in &packages {
                eprintln!("Package `{}' already installed.", p);
            }
            return Ok(());
        }
        transaction.print_c_summary(&self.handle.rootdir);
        
        if !transaction.confirm(self.options.yes) {
            println!("Aborting!");
            return Ok(());
        }
        
        let totals = (
            transaction.summary.install.len(),
            transaction.summary.update.len(),
            transaction.summary.remove.len(),
            transaction.summary.configure.len(),
        );
        let mut executor = TransactionExecutor::new(&mut self.handle, &repo_data, transaction);
        executor.execute()?;
        let (i, u, r, c) = totals;
        println!("\n0 downloaded, {} installed, {} updated, {} configured, {} removed, 0 on hold.",
            i, u, i + u + c, r);
        
        Ok(())
    }
    
    /// Resolve updates for all installed packages
    fn resolve_updates(handle: &mut Handle, repo_data: &RepoData) -> Result<crate::deps::ResolvedDeps> {
        let mut all_targets = Vec::new();
        
        // Get all installed packages
        let installed = handle.list_installed();
        
        for pkgver in installed {
            if let Some(name) = crate::xbps::util::pkg_name(&pkgver) {
                // Check if newer version available in repo
                if let Some(repo_pkg) = find_latest_version(repo_data, &name) {
                    if crate::xbps::util::cmpver(&repo_pkg.pkgver, &pkgver) > 0 {
                        all_targets.push(repo_pkg.pkgver.clone());
                    }
                }
            }
        }
        
        if all_targets.is_empty() {
            println!("No updates available.");
            return Ok(crate::deps::ResolvedDeps {
                install: Vec::new(),
                update: Vec::new(),
                remove: Vec::new(),
                download_size: 0,
                installed_size: 0,
            });
        }
        
        let mut resolver = DepResolver::new(handle, repo_data);
        resolver.resolve(&all_targets)
    }
    
    /// Get target architecture
    fn get_architecture(&self) -> Result<String> {
        // Check if target_arch is set
        if let Some(target) = &self.handle.target_arch {
            return Ok(target.clone());
        }
        
        // Use native architecture
        Ok(std::env::consts::ARCH.to_string())
    }
}

/// Package name from a CLI argument: "foo", "foo-1.0_1" or "foo>=1.0".
fn requested_name(arg: &str) -> String {
    let base: &str = arg.split(|c| c == '<' || c == '>' || c == '=').next().unwrap_or(arg);
    if base.len() == arg.len() {
        if let Some(n) = crate::xbps::pkg_name(arg) {
            return n;
        }
    }
    base.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_install_options() {
        let opts = InstallOptions {
            dry_run: true,
            force: false,
            update: false,
            recursive: true,
            ignore_conflicts: false,
            download_only: false,
            yes: true,
            packages: vec!["foo".into()],
        };
        assert!(opts.dry_run);
        assert!(opts.yes);
    }
}
//! Transaction management for xbps-install
//!
//! This module handles transaction summary display, dry-run mode,
//! and transaction commit/rollback.

use crate::pkgdb::{TransactionSummary, TransactionItem, TransactionAction};
use crate::Handle;
use crate::deps::ResolvedDeps;
use crate::repodata::RepoData;
use crate::xbps::util::humanize_number;
use crate::error::Result;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::fs;

/// Transaction manager
pub struct Transaction {
    pub summary: TransactionSummary,
    pub dry_run: bool,
    pub confirmed: bool,
    /// Package names the user asked for; everything else is installed
    /// as a dependency ("automatic-install").
    pub explicit: Vec<String>,
}

impl Transaction {
    pub fn new(dry_run: bool) -> Self {
        Self {
            summary: TransactionSummary::new(),
            dry_run,
            confirmed: false,
            explicit: Vec::new(),
        }
    }
    
    /// Build transaction summary from resolved dependencies
    pub fn from_resolved(deps: &ResolvedDeps, repo_data: &RepoData) -> Self {
        let mut summary = TransactionSummary::new();
        
        // Add install items
        for pkgver in &deps.install {
            if let Some(pkg) = repo_data.packages.get(pkgver) {
                summary.install.push(TransactionItem {
                    pkgver: pkgver.clone(),
                    action: TransactionAction::Install,
                    old_version: None,
                    new_version: Some(pkgver.clone()),
                    download_size: pkg.size,
                    installed_size: pkg.installed_size,
                });
                summary.total_download_size += pkg.size;
                summary.total_installed_size += pkg.installed_size;
                summary.net_installed_size += pkg.installed_size as i64;
            }
        }
        
        // Add update items
        for (old_ver, new_ver) in &deps.update {
            if let Some(pkg) = repo_data.packages.get(new_ver) {
                summary.update.push(TransactionItem {
                    pkgver: new_ver.clone(),
                    action: TransactionAction::Update,
                    old_version: Some(old_ver.clone()),
                    new_version: Some(new_ver.clone()),
                    download_size: pkg.size,
                    installed_size: pkg.installed_size,
                });
                summary.total_download_size += pkg.size;
                summary.total_installed_size += pkg.installed_size;
                summary.net_installed_size += pkg.installed_size as i64;
            }
        }
        
        // Add remove items
        for pkgver in &deps.remove {
            if let Some(pkg) = repo_data.packages.get(pkgver) {
                summary.remove.push(TransactionItem {
                    pkgver: pkgver.clone(),
                    action: TransactionAction::Remove,
                    old_version: Some(pkgver.clone()),
                    new_version: None,
                    download_size: 0,
                    installed_size: pkg.installed_size,
                });
                summary.net_installed_size -= pkg.installed_size as i64;
            }
        }
        
        Self {
            summary,
            dry_run: false,
            confirmed: false,
            explicit: Vec::new(),
        }
    }
    
    /// Print transaction summary
    pub fn print_summary(&self) {
        self.summary.print_summary();
        
        if self.dry_run {
            println!("\n*** DRY RUN - No changes will be made ***");
        }
    }
    
    /// show_transaction_sizes() of bin/xbps-install/transaction.c (list
    /// mode, as C prints it when stdout is not a terminal).
    pub fn print_c_summary(&self, rootdir: &str) {
        fn list(title: &str, pkgs: &[String]) {
            if pkgs.is_empty() {
                return;
            }
            println!("{} package{} will be {}:", pkgs.len(), if pkgs.len() == 1 { "" } else { "s" }, title);
            for p in pkgs {
                print!("\n  {} ", p);
            }
            println!();
        }
        let inst: Vec<String> = self.summary.install.iter().map(|i| i.pkgver.clone()).collect();
        let upd: Vec<String> = self.summary.update.iter().map(|i| {
            let old = i.old_version.as_deref().unwrap_or("");
            let name = crate::xbps::pkg_name(&i.pkgver).unwrap_or_else(|| i.pkgver.clone());
            format!("{} ({} -> {})", name,
                crate::xbps::pkg_version(old).unwrap_or(old),
                crate::xbps::pkg_version(&i.pkgver).unwrap_or(&i.pkgver))
        }).collect();
        let rm: Vec<String> = self.summary.remove.iter().map(|i| i.pkgver.clone()).collect();
        list("installed", &inst);
        list("updated", &upd);
        list("removed", &rm);

        let instsize = self.summary.total_installed_size;
        let free = disk_free_size(rootdir);
        if instsize > 0 || free > 0 {
            println!();
        }
        let h = |n: u64| crate::xbps::util::humanize_number(n as i64).unwrap_or_default();
        if instsize > 0 {
            println!("Size required on disk:        {:>6}", h(instsize));
        }
        if free > 0 {
            println!("Space available on disk:      {:>6}", h(free));
        }
        println!();
    }

    /// Prompt for confirmation
    pub fn confirm(&mut self, assume_yes: bool) -> bool {
        if self.dry_run || assume_yes || self.summary.is_empty() {
            self.confirmed = true;
            return true;
        }
        
        print!("Do you want to continue? [Y/n] ");
        io::stdout().flush().unwrap();
        
        let mut input = String::new();
        io::stdin().read_line(&mut input).unwrap();
        
        let input = input.trim().to_lowercase();
        self.confirmed = input.is_empty() || input == "y" || input == "yes";
        self.confirmed
    }
    
    /// Check if transaction is confirmed
    pub fn is_confirmed(&self) -> bool {
        self.confirmed || self.dry_run
    }
    
    /// Check if transaction is empty
    pub fn is_empty(&self) -> bool {
        self.summary.is_empty()
    }
    
    /// Get total packages
    pub fn total_packages(&self) -> usize {
        self.summary.total_packages()
    }
}

/// Transaction executor
pub struct TransactionExecutor<'a> {
    handle: &'a mut Handle,
    repo_data: &'a RepoData,
    transaction: Transaction,
}

impl<'a> TransactionExecutor<'a> {
    pub fn new(handle: &'a mut Handle, repo_data: &'a RepoData, transaction: Transaction) -> Self {
        Self {
            handle,
            repo_data,
            transaction,
        }
    }
    
    /// Execute the transaction in the same phases as xbps_transaction_commit():
    /// verify all packages, collect files, unpack (+ register), configure.
    pub fn execute(&mut self) -> Result<()> {
        if !self.transaction.is_confirmed() {
            return Err(crate::error::XbpsInstallError::TransactionPreparationFailed(
                "Transaction not confirmed".into()
            ));
        }
        
        if self.transaction.dry_run {
            println!("Dry run complete. No changes made.");
            return Ok(());
        }
        
        // Lock pkgdb
        let rv = self.handle.pkgdb_lock();
        if rv != 0 {
            return Err(crate::error::XbpsInstallError::LockFailed(
                crate::xbps::strerror(rv).into()
            ));
        }
        
        let install_items = self.transaction.summary.install.clone();
        let update_items = self.transaction.summary.update.clone();
        let remove_items = self.transaction.summary.remove.clone();
        // (item, is_update), in transaction order
        let mut items: Vec<(TransactionItem, bool)> = install_items.into_iter().map(|i| (i, false)).collect();
        items.extend(update_items.into_iter().map(|i| (i, true)));

        // [*] Verifying package integrity
        let mut paths = Vec::new();
        if !items.is_empty() {
            println!("\n[*] Verifying package integrity");
        }
        for (item, _) in &items {
            let pkg_path = self.download_package(&item.pkgver)?;
            println!("{}: verifying SHA256 hash...", item.pkgver);
            self.verify_checksum(&pkg_path, &item.pkgver)?;
            paths.push(pkg_path);
        }

        // [*] Collecting package files (reads files.plist and scripts)
        println!("\n[*] Collecting package files");
        let mut metas = Vec::new();
        for ((item, _), path) in items.iter().zip(&paths) {
            println!("{}: collecting files...", item.pkgver);
            metas.push(crate::unpack::read_package_meta(path)?);
        }

        // NulaOS: ganchos "antes" (ex.: ponto de volta btrfs), depois de verificar
        // os pacotes e antes de mexer em qualquer arquivo
        self.rodar_ganchos_antes(&items, &remove_items);

        // removals happen before unpacking, like in libxbps
        for item in &remove_items {
            self.process_remove(item)?;
        }

        // [*] Unpacking packages
        if !items.is_empty() {
            println!("\n[*] Unpacking packages");
        }
        let mut registered = Vec::new();
        for (((item, update), path), meta) in items.iter().zip(&paths).zip(&metas) {
            let name = crate::xbps::pkg_name(&item.pkgver).unwrap_or_else(|| item.pkgver.clone());
            let automatic = if *update {
                // keep "automatic-install" of the installed package (transaction_ops.c)
                self.handle.pkgd(&name)
                    .and_then(|d| d.get("automatic-install"))
                    .and_then(|v| v.as_boolean())
                    .unwrap_or(false)
            } else {
                !self.transaction.explicit.iter().any(|e| *e == name)
            };
            // INSTALL "pre" action runs before unpacking
            self.exec_script(meta.install_script.as_ref(), &item.pkgver, "pre", *update)?;
            if *update {
                let old = item.old_version.as_deref().unwrap_or("?");
                let newver = crate::xbps::pkg_version(&item.pkgver).unwrap_or(&item.pkgver);
                println!("{}: updating to {} ...", old, newver);
            } else {
                println!("{}: unpacking ...", item.pkgver);
            }
            let meta = crate::unpack::unpack_package(self.handle, path, &item.pkgver)?;
            let repod = self.repo_data.packages.get(&item.pkgver)
                .map(|p| p.raw.clone())
                .unwrap_or_default();
            let pkgname = self.handle.register_pkg(&repod, &self.repo_data.uri, &meta, automatic)?;
            registered.push((pkgname, meta));
        }

        // [*] Configuring unpacked packages: INSTALL "post", state=installed
        if !items.is_empty() {
            println!("\n[*] Configuring unpacked packages");
        }
        for ((item, update), (pkgname, meta)) in items.iter().zip(&registered) {
            println!("{}: configuring ...", item.pkgver);
            self.exec_script(meta.install_script.as_ref(), &item.pkgver, "post", *update)?;
            self.handle.set_pkg_state(pkgname, "installed");
            if *update {
                println!("{}: updated successfully.", item.pkgver);
            } else {
                println!("{}: installed successfully.", item.pkgver);
            }
        }

        // Commit pkgdb changes
        self.handle.transaction_commit()?;
        Ok(())
    }
    
    /// Run an install/remove script stored as raw bytes.
    fn exec_script(&self, script: Option<&Vec<u8>>, pkgver: &str, action: &str, update: bool) -> Result<()> {
        if let Some(blob) = script {
            let rv = crate::scripts::pkg_exec_buffer(self.handle, blob, pkgver, action, update);
            if rv != 0 {
                return Err(crate::error::XbpsInstallError::Internal(format!(
                    "{}: [trans] {} script failed to execute {} ACTION: {}",
                    pkgver, if action == "pre" || action == "post" { "INSTALL" } else { "REMOVE" },
                    action, crate::xbps::strerror(rv))));
            }
        }
        Ok(())
    }

    /// Process package removal
    fn process_remove(&mut self, item: &TransactionItem) -> Result<()> {
        println!("Removing {}...", item.pkgver);
        
        // Run pre-remove script
        crate::scripts::run_script(self.handle, &item.pkgver, "pre-remove", false)?;
        
        // Remove files
        crate::unpack::remove_package_files(self.handle, &item.pkgver)?;
        
        // Run post-remove script
        crate::scripts::run_script(self.handle, &item.pkgver, "post-remove", false)?;
        
        // Update pkgdb state
        self.handle.transaction_add(&item.pkgver, TransactionAction::Remove)?;
        
        println!("  Removed {}", item.pkgver);
        Ok(())
    }
    
    /// Download or locate a package file
    fn download_package(&self, pkgver: &str) -> Result<PathBuf> {
        let cachedir = PathBuf::from(&self.handle.cachedir);
        
        // Get package info from repo data to determine architecture
        let pkg_info = self.repo_data.packages.get(pkgver)
            .ok_or_else(|| crate::error::XbpsInstallError::PackageNotFound(
                format!("Package not in repository: {}", pkgver)
            ))?;
        
        let arch = &pkg_info.arch;
        let pkg_filename = format!("{}.{}.xbps", pkgver, arch);
        
        // First check cache
        let pkg_file = cachedir.join(&pkg_filename);
        if pkg_file.exists() {
            return Ok(pkg_file);
        }
        
        // For local repositories, copy from repository directory
        if !crate::xbps::repository_is_remote(&self.repo_data.uri) {
            let repo_path = if self.repo_data.uri.starts_with("file://") {
                &self.repo_data.uri[7..]
            } else {
                &self.repo_data.uri
            };
            
            // On Windows, file:// URIs may have a leading slash like /H:/path
            #[cfg(windows)]
            let repo_path = {
                let mut p = repo_path;
                if p.starts_with('/') && p.len() >= 3 && p.as_bytes()[2] == b':' {
                    p = &p[1..];
                }
                p
            };
            
            // local repos: use the binary package in place, like libxbps
            let repo_pkg_file = Path::new(repo_path).join(&pkg_filename);
            if repo_pkg_file.exists() {
                return Ok(repo_pkg_file);
            }
        }
        
        // For remote repositories, construct download URL
        // The URL pattern is: {repo_uri}/{pkg_filename}
        if crate::xbps::repository_is_remote(&self.repo_data.uri) {
            let url = format!("{}/{}", self.repo_data.uri.trim_end_matches('/'), pkg_filename);
            
            if self.handle.flags & crate::xbps::XBPS_FLAG_VERBOSE != 0 {
                eprintln!("Downloading: {}", url);
            }
            
            // TODO: Implement actual HTTP download
            // For now, return an error indicating download not implemented
            return Err(crate::error::XbpsInstallError::PackageNotFound(
                format!("Remote download not implemented: {}", pkg_filename)
            ));
        }
        
        Err(crate::error::XbpsInstallError::PackageNotFound(
            format!("Package file not found: {} (tried: {})", pkgver, pkg_filename)
        ))
    }
    
    /// Verify package checksum
    /// NulaOS: roda os executáveis de `<raiz>/usr/libexec/xbps-ganchos/antes/` em ordem.
    /// Só na raiz de verdade (`-r /`), pra não disparar dentro do masterdir do xbps-src.
    /// Gancho que falha só gera aviso: nunca impede a instalação.
    /// `NULA_VOLTA=0` desliga; `XBPS_GANCHOS=1` liga mesmo com `-r` (testes).
    fn rodar_ganchos_antes(&self, items: &[(TransactionItem, bool)], removes: &[TransactionItem]) {
        let forcar = std::env::var("XBPS_GANCHOS").as_deref() == Ok("1");
        if (self.handle.rootdir != "/" && !forcar) || std::env::var("NULA_VOLTA").as_deref() == Ok("0") {
            return;
        }
        if items.is_empty() && removes.is_empty() {
            return;
        }
        let dir = std::path::Path::new(&self.handle.rootdir).join("usr/libexec/xbps-ganchos/antes");
        let Ok(rd) = std::fs::read_dir(&dir) else { return };
        let mut ganchos: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        ganchos.sort();
        let mut resumo: Vec<String> = items.iter().map(|(i, _)| i.pkgver.clone()).collect();
        resumo.extend(removes.iter().map(|i| format!("-{}", i.pkgver)));
        let resumo = resumo.join(" ");
        for g in ganchos {
            let st = std::process::Command::new(&g)
                .env("XBPS_GANCHO_RAIZ", &self.handle.rootdir)
                .env("XBPS_GANCHO_PACOTES", &resumo)
                .status();
            match st {
                Ok(s) if s.success() => {}
                Ok(s) => eprintln!("aviso: gancho {} saiu com {s}", g.display()),
                Err(e) => eprintln!("aviso: gancho {} não rodou: {e}", g.display()),
            }
        }
    }

    fn verify_checksum(&self, pkg_path: &PathBuf, pkgver: &str) -> Result<()> {
        if let Some(pkg) = self.repo_data.packages.get(pkgver) {
            let expected = &pkg.sha256;
            let actual = crate::xbps::file_sha256(pkg_path.to_str().unwrap())?;
            
            if expected != &actual {
                return Err(crate::error::XbpsInstallError::ChecksumMismatch {
                    path: pkg_path.clone(),
                    expected: expected.clone(),
                    actual,
                });
            }
        }
        Ok(())
    }
}

/// Dry-run transaction display
pub fn dry_run_summary(deps: &ResolvedDeps, repo_data: &RepoData) {
    let transaction = Transaction::from_resolved(deps, repo_data);
    transaction.print_summary();
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_transaction_summary() {
        let mut summary = TransactionSummary::new();
        assert!(summary.is_empty());
        assert_eq!(summary.total_packages(), 0);
        
        summary.install.push(TransactionItem {
            pkgver: "foo-1.0_1".into(),
            action: TransactionAction::Install,
            old_version: None,
            new_version: Some("foo-1.0_1".into()),
            download_size: 1024,
            installed_size: 4096,
        });
        
        assert!(!summary.is_empty());
        assert_eq!(summary.total_packages(), 1);
    }
}
/// transaction_prepare.c: f_bfree * f_bsize of the rootdir filesystem.
fn disk_free_size(rootdir: &str) -> u64 {
    let Ok(c) = std::ffi::CString::new(rootdir) else { return 0 };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return 0;
    }
    (st.f_bfree as u64).saturating_mul(st.f_bsize as u64)
}

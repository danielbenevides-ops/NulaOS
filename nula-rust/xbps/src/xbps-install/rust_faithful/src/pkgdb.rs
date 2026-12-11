//! Package database integration for xbps-install
//!
//! This module provides the Handle type and pkgdb operations.

use crate::xbps::{PlistDictionary, errno_of, EEXIST, XBPS_PKGDB, XBPS_META_PATH};
use crate::xbps::{pkg_name, internalize_from_file, dict_externalize, strerror};
use crate::error::{Result, XbpsInstallError};
use std::collections::BTreeMap;
use std::path::PathBuf;
use plist::Value;

impl crate::xbps::Handle {
    /// Get the package database directory
    pub fn pkgdb_dir(&self) -> PathBuf {
        PathBuf::from(&self.metadir)
    }
    
    /// Get the package database plist path
    pub fn pkgdb_plist_path(&self) -> PathBuf {
        PathBuf::from(&self.metadir).join(XBPS_PKGDB)
    }
    
    /// Check if a package is installed
    pub fn is_installed(&mut self, pkg: &str) -> bool {
        self.pkg_is_installed(pkg) == 1
    }
    
    /// Get installed package version
    pub fn installed_version(&mut self, pkg: &str) -> Option<String> {
        let key = self.pkgdb_get_pkg(pkg)?;
        let pkgd = self.pkgd(&key)?;
        pkgd.get("pkgver").and_then(|v| v.as_string()).map(|s| s.to_string())
    }
    
    /// Get package dictionary from pkgdb
    pub fn get_pkg_dict(&mut self, pkg: &str) -> Option<&PlistDictionary> {
        let key = self.pkgdb_get_pkg(pkg)?;
        self.pkgd(&key)
    }
    
    /// Get mutable package dictionary from pkgdb
    pub fn get_pkg_dict_mut(&mut self, pkg: &str) -> Option<&mut PlistDictionary> {
        let key = self.pkgdb_get_pkg(pkg)?;
        self.pkgd_mut(&key)
    }
    
    /// List all installed packages
    pub fn list_installed(&mut self) -> Vec<String> {
        let _ = self.pkgdb_init();
        let Some(pkgdb) = &self.pkgdb else { return Vec::new() };
        
        let mut result = Vec::new();
        for (key, val) in pkgdb {
            if let Some(dict) = val.as_dictionary() {
                if dict.get("state").and_then(|v| v.as_string()) == Some("installed") {
                    if let Some(pkgver) = dict.get("pkgver").and_then(|v| v.as_string()) {
                        result.push(pkgver.to_string());
                    }
                }
            }
        }
        result
    }
    
    /// Add a package to the transaction
    pub fn transaction_add(&mut self, pkgver: &str, action: TransactionAction) -> Result<()> {
        let _ = self.pkgdb_init();
        let _ = self.pkgdb_lock();
        
        let pkgdb = self.pkgdb.as_mut().ok_or_else(|| XbpsInstallError::Internal("pkgdb not initialized".into()))?;
        
        // Check if package exists in pkgdb (by package name)
        let pkg_name_str = pkg_name(pkgver).unwrap_or_else(|| pkgver.to_string());
        let Some(pkgd) = pkgdb.get_mut(&pkg_name_str).and_then(|v| v.as_dictionary_mut()) else {
            // Package not in pkgdb, create entry
            let mut new_pkg = PlistDictionary::new();
            new_pkg.insert("pkgver".into(), Value::String(pkgver.to_string()));
            let pkg_name_str = pkg_name(pkgver).unwrap_or_else(|| pkgver.to_string());
            new_pkg.insert("pkgname".into(), Value::String(pkg_name_str.clone()));
            new_pkg.insert("state".into(), Value::String(match action {
                TransactionAction::Install => "unpacked",
                TransactionAction::Update => "unpacked",
                TransactionAction::Remove => "half-removed",
                TransactionAction::Configure => "unpacked",
            }.to_string()));
            // Use package name as key (not pkgver) for pkgdb lookup compatibility
            pkgdb.insert(pkg_name_str, Value::Dictionary(new_pkg));
            return Ok(());
        };
        
        // Update state based on action
        let state = match action {
            TransactionAction::Install => "unpacked",
            TransactionAction::Update => "unpacked",
            TransactionAction::Remove => "half-removed",
            TransactionAction::Configure => "installed",
        };
        pkgd.insert("state".into(), Value::String(state.to_string()));
        
        Ok(())
    }
    
    /// Register an unpacked package in pkgdb (port of package_register.c +
    /// the metafile write in package_unpack.c).
    ///
    /// `repod` is the package dictionary from the repository index; the
    /// files.plist from the binary package is stored verbatim as
    /// `<metadir>/.<pkgname>-files.plist`.
    pub fn register_pkg(
        &mut self,
        repod: &PlistDictionary,
        repository: &str,
        meta: &crate::unpack::PkgMeta,
        automatic: bool,
    ) -> Result<String> {
        let _ = self.pkgdb_init();
        let pkgver = repod.get("pkgver").and_then(|v| v.as_string())
            .ok_or_else(|| XbpsInstallError::Internal("package without pkgver".into()))?
            .to_string();
        let pkgname = pkg_name(&pkgver).unwrap_or_else(|| pkgver.clone());

        std::fs::create_dir_all(&self.metadir)?;
        let metafile = format!("{}/.{}-files.plist", self.metadir, pkgname);
        if let Some(files) = &meta.files_plist {
            std::fs::write(&metafile, files)?;
        }

        let mut pkgd = repod.clone();
        if !repository.is_empty() {
            pkgd.insert("repository".into(), Value::String(repository.to_string()));
        }
        pkgd.insert("install-date".into(), Value::String(install_date()));
        if let Ok(sha) = crate::xbps::file_sha256(&metafile) {
            pkgd.insert("metafile-sha256".into(), Value::String(sha));
        }
        if automatic {
            pkgd.insert("automatic-install".into(), Value::Boolean(true));
        }
        if let Some(script) = &meta.install_script {
            pkgd.insert("install-script".into(), Value::Data(script.clone()));
        }
        if let Some(script) = &meta.remove_script {
            pkgd.insert("remove-script".into(), Value::Data(script.clone()));
        }
        // Remove self replacement when applicable.
        let self_repl = format!("{}>=0", pkgname);
        let mut drop_replaces = false;
        if let Some(Value::Array(a)) = pkgd.get_mut("replaces") {
            a.retain(|v| v.as_string() != Some(self_repl.as_str()));
            drop_replaces = a.is_empty();
        }
        if drop_replaces {
            pkgd.remove("replaces");
        }
        for k in ["download", "remove-and-update", "transaction", "skip-obsoletes", "pkgname", "version"] {
            pkgd.remove(k);
        }
        pkgd.insert("state".into(), Value::String("unpacked".into()));

        let pkgdb = self.pkgdb.get_or_insert_with(PlistDictionary::new);
        if !pkgdb.contains_key("_XBPS_ALTERNATIVES_") {
            pkgdb.insert("_XBPS_ALTERNATIVES_".into(), Value::Dictionary(PlistDictionary::new()));
        }
        pkgdb.insert(pkgname.clone(), Value::Dictionary(pkgd));
        Ok(pkgname)
    }

    /// Set the "state" object of an installed package.
    pub fn set_pkg_state(&mut self, pkgname: &str, state: &str) {
        if let Some(d) = self.pkgdb.as_mut()
            .and_then(|db| db.get_mut(pkgname))
            .and_then(|v| v.as_dictionary_mut())
        {
            d.insert("state".into(), Value::String(state.to_string()));
        }
    }

    /// Commit transaction changes to pkgdb
    pub fn transaction_commit(&mut self) -> Result<()> {
        let _ = self.pkgdb_lock();
        
        let plist_path = self.pkgdb_plist_path();
        if let Some(pkgdb) = &self.pkgdb {
            dict_externalize(pkgdb, &plist_path.to_string_lossy())?;
        }
        
        Ok(())
    }
    
    /// Rollback transaction
    pub fn transaction_rollback(&mut self) -> Result<()> {
        // Reload pkgdb from disk
        self.pkgdb = None;
        let rv = self.pkgdb_update(true, true);
        if rv != 0 {
            return Err(XbpsInstallError::Internal(format!("pkgdb_update failed: {}", strerror(rv))));
        }
        let rv = self.pkgdb_map_names();
        if rv != 0 {
            return Err(XbpsInstallError::Internal(format!("pkgdb_map_names failed: {}", strerror(rv))));
        }
        self.pkgdb_map_vpkgs();
        Ok(())
    }
}

/// Transaction action types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionAction {
    Install,
    Update,
    Remove,
    Configure,
}

/// Transaction item
#[derive(Debug, Clone)]
pub struct TransactionItem {
    pub pkgver: String,
    pub action: TransactionAction,
    pub old_version: Option<String>,
    pub new_version: Option<String>,
    pub download_size: u64,
    pub installed_size: u64,
}

/// Transaction summary
#[derive(Debug, Default)]
pub struct TransactionSummary {
    pub install: Vec<TransactionItem>,
    pub update: Vec<TransactionItem>,
    pub remove: Vec<TransactionItem>,
    pub configure: Vec<TransactionItem>,
    pub total_download_size: u64,
    pub total_installed_size: u64,
    pub net_installed_size: i64,
}

impl TransactionSummary {
    pub fn new() -> Self {
        Self::default()
    }
    
    pub fn is_empty(&self) -> bool {
        self.install.is_empty() && self.update.is_empty() && 
        self.remove.is_empty() && self.configure.is_empty()
    }
    
    pub fn total_packages(&self) -> usize {
        self.install.len() + self.update.len() + self.remove.len() + self.configure.len()
    }
    
    pub fn print_summary(&self) {
        if self.is_empty() {
            println!("No packages to process.");
            return;
        }
        
        println!("Transaction Summary:");
        println!("====================");
        
        for item in &self.install {
            println!("  Install: {} ({})", item.pkgver, crate::xbps::util::humanize_number(item.installed_size as i64).unwrap_or_default());
        }
        for item in &self.update {
            println!("  Update:  {} -> {} ({})", 
                item.old_version.as_deref().unwrap_or("?"),
                item.new_version.as_deref().unwrap_or("?"),
                crate::xbps::util::humanize_number(item.installed_size as i64).unwrap_or_default());
        }
        for item in &self.remove {
            println!("  Remove:  {}", item.pkgver);
        }
        for item in &self.configure {
            println!("  Configure: {}", item.pkgver);
        }
        
        println!();
        println!("Total download size: {}", crate::xbps::util::humanize_number(self.total_download_size as i64).unwrap_or_default());
        println!("Total installed size: {}", crate::xbps::util::humanize_number(self.total_installed_size as i64).unwrap_or_default());
        println!("Net installed size change: {}", crate::xbps::util::humanize_number(self.net_installed_size).unwrap_or_default());
    }
}
/// "%F %R %Z" in local time, like package_register.c.
fn install_date() -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return String::new();
        }
        let mut buf = [0u8; 64];
        let fmt = b"%F %R %Z\0";
        let n = libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, buf.len() - 1,
                               fmt.as_ptr() as *const libc::c_char, &tm);
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

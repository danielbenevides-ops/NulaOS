use crate::error::Result;
use crate::pkgdb::PkgDb;
use crate::repo::RepoPool;
use crate::format::Formatter;
use crate::xbps::*;

pub struct ShowInfoEngine<'a> {
    pkgdb: &'a mut PkgDb,
    repo_pool: Option<&'a RepoPool>,
}

impl<'a> ShowInfoEngine<'a> {
    pub fn new(pkgdb: &'a mut PkgDb, repo_pool: Option<&'a RepoPool>) -> Self {
        ShowInfoEngine { pkgdb, repo_pool }
    }

    pub fn show_package(&mut self, pkg: &str, properties: Option<&str>, formatter: &mut Formatter) -> Result<()> {
        let pkgd = if let Some(repo_pool) = self.repo_pool {
            repo_pool.get_pkg(pkg)
                .or_else(|| repo_pool.get_virtualpkg(pkg))
                .cloned()
        } else {
            if let Some(key) = self.pkgdb.pkgdb_get_pkg(pkg) {
                self.pkgdb.pkgd(&key).cloned()
            } else if let Some(key) = self.pkgdb.pkgdb_get_virtualpkg(pkg) {
                self.pkgdb.pkgd(&key).cloned()
            } else {
                None
            }
        };

        let Some(pkgd) = pkgd else {
            return Err(crate::error::XbpsQueryError::PackageNotFound(pkg.to_string()));
        };

        if let Some(props) = properties {
            self.show_properties(&pkgd, props, formatter)?;
        } else {
            self.show_all_info(&pkgd, formatter)?;
        }

        Ok(())
    }

    pub fn show_files(&mut self, pkg: &str, formatter: &mut Formatter) -> Result<()> {
        let filesd = if let Some(repo_pool) = self.repo_pool {
            // repository mode: files.plist from the binary package
            repo_pool.get_pkg(pkg)
                .or_else(|| repo_pool.get_virtualpkg(pkg))
                .and_then(|pkgd| repo_pool.binpkg_path(pkgd))
                .and_then(|path| crate::repo::binpkg_plist(&path, "files.plist"))
        } else {
            self.pkgdb.pkgdb_get_pkg_files(pkg)
        };

        let Some(filesd) = filesd else {
            return Err(crate::error::XbpsQueryError::PackageNotFound(pkg.to_string()));
        };

        self.show_files_dict(&filesd, formatter)
    }

    fn show_all_info(&self, pkgd: &plist::Dictionary, formatter: &mut Formatter) -> Result<()> {
        let mut keys: Vec<String> = pkgd.keys().cloned().collect();
        keys.sort(); // proplib dictionaries are sorted
        for key in keys {
            if let Some(val) = pkgd.get(&key) {
                formatter.write_info_key_value(&key, val, "")?;
            }
        }
        Ok(())
    }

    fn show_properties(&self, pkgd: &plist::Dictionary, properties: &str, formatter: &mut Formatter) -> Result<()> {
        if !properties.contains(',') {
            if let Some(val) = pkgd.get(properties) {
                let raw = !matches!(val, plist::Value::Dictionary(_));
                formatter.write_info_value(properties, val, raw)?;
            }
            return Ok(());
        }

        for prop in properties.split(',') {
            let prop = prop.trim();
            if let Some(val) = pkgd.get(prop) {
                let raw = !matches!(val, plist::Value::Dictionary(_));
                formatter.write_info_value(prop, val, raw)?;
            }
        }
        Ok(())
    }

    fn show_files_dict(&self, filesd: &plist::Dictionary, formatter: &mut Formatter) -> Result<()> {
        for (key, val) in filesd {
            if !matches!(key.as_str(), "files" | "conf_files" | "links") {
                continue;
            }
            if let Some(array) = val.as_array() {
                for obj in array {
                    if let Some(file_dict) = obj.as_dictionary() {
                        if let Some(file) = file_dict.get("file").and_then(|v| v.as_string()) {
                            if let Some(target) = file_dict.get("target").and_then(|v| v.as_string()) {
                                formatter.write_file_entry(&format!("{} -> {}", file, target))?;
                            } else {
                                formatter.write_file_entry(file)?;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn cat_file(&self, pkg: &str, file: &str) -> Result<()> {
        // For now, just return an error since we don't have archive support
        Err(crate::error::XbpsQueryError::Archive(
            "cat_file not implemented in pure-Rust version".to_string(),
        ))
    }
}
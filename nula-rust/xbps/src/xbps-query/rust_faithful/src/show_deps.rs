use crate::error::Result;
use crate::pkgdb::PkgDb;
use crate::repo::RepoPool;
use crate::format::Formatter;
use crate::xbps::*;

pub struct ShowDepsEngine<'a> {
    pkgdb: &'a mut PkgDb,
    repo_pool: Option<&'a RepoPool>,
}

impl<'a> ShowDepsEngine<'a> {
    pub fn new(pkgdb: &'a mut PkgDb, repo_pool: Option<&'a RepoPool>) -> Self {
        ShowDepsEngine { pkgdb, repo_pool }
    }

    pub fn show_dependencies(&mut self, pkg: &str, full_tree: bool, formatter: &mut Formatter) -> Result<()> {
        let deps = if let Some(repo_pool) = self.repo_pool {
            if full_tree {
                repo_pool.get_pkg_fulldeptree(pkg)
            } else {
                repo_pool.get_pkg(pkg)
                    .and_then(|d| d.get("run_depends").and_then(|v| v.as_array()))
                    .map(|a| a.iter().filter_map(|v| v.as_string().map(|s| s.to_string())).collect())
            }
        } else {
            if full_tree {
                self.pkgdb.pkgdb_get_pkg_fulldeptree(pkg)
            } else {
                self.pkgdb.pkgdb_get_pkg_deps(pkg)
            }
        };

        let Some(deps) = deps else {
            return Err(crate::error::XbpsQueryError::PackageNotFound(pkg.to_string()));
        };

        for dep in deps {
            formatter.write_dependency(&dep)?;
        }

        Ok(())
    }

    pub fn show_reverse_dependencies(&mut self, pkg: &str, formatter: &mut Formatter) -> Result<()> {
        let revdeps = if let Some(repo_pool) = self.repo_pool {
            repo_pool.get_pkg_revdeps(pkg)
        } else {
            self.pkgdb.pkgdb_get_pkg_revdeps(pkg)
        };

        let Some(revdeps) = revdeps else {
            return Err(crate::error::XbpsQueryError::PackageNotFound(pkg.to_string()));
        };

        for revdep in revdeps {
            formatter.write_dependency(&revdep)?;
        }

        Ok(())
    }
}
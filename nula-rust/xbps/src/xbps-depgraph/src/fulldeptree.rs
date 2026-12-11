//! Port of libxbps `lib/package_fulldeptree.c`: the full, ordered run-time
//! dependency tree of a package (dependencies before their dependents).
//!
//! The package source (pkgdb or repository pool) is abstracted by a lookup
//! closure, so xbps-query and xbps-dgraph share one implementation.

use std::collections::{HashMap, HashSet};

/// What the algorithm needs to know about a package.
#[derive(Debug, Clone, Default)]
pub struct PkgNode {
    pub pkgname: String,
    pub pkgver: String,
    pub run_depends: Vec<String>,
    pub provides: Vec<String>,
}

/// xbps_pkg_name(): "foo-1.0_1" -> "foo" (None if not a pkgver).
pub fn pkg_name(pkgver: &str) -> Option<String> {
    let i = pkgver.rfind('-')?;
    let ver = &pkgver[i + 1..];
    let rev = ver.rfind('_')?;
    let r = &ver[rev + 1..];
    if r.is_empty() || !r.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(pkgver[..i].to_string())
}

/// xbps_pkgpattern_name() falling back to xbps_pkg_name() for a dependency.
pub fn dep_name(dep: &str) -> String {
    if let Some(i) = dep.find(|c| c == '<' || c == '>') {
        return dep[..i].to_string();
    }
    if dep.contains(|c| "*?[]".contains(c)) {
        if let Some(i) = dep.rfind('-') {
            return dep[..i].to_string();
        }
    }
    pkg_name(dep).unwrap_or_else(|| dep.to_string())
}

struct Tree<'a, F> {
    lookup: &'a F,
    /// pkgname -> (pkgver, dbase); like C's addDepn(), a dependency
    /// remembers the packages that pulled it in (newest first).
    items: HashMap<String, (String, Vec<String>)>,
    result: Vec<String>,
    missing_is_error: bool,
    visiting: HashSet<String>,
}

impl<F: Fn(&str) -> Option<PkgNode>> Tree<'_, F> {
    fn add_deps_recursive(&mut self, name: &str, first: bool) {
        let Some((pkgver, dbase)) = self.items.get(name).cloned() else { return };
        // `visiting` only guards against endless recursion on cycles
        if self.result.contains(&pkgver) || !self.visiting.insert(name.to_string()) {
            return;
        }
        for dep in &dbase {
            self.add_deps_recursive(dep, false);
        }
        self.visiting.remove(name);
        if !first {
            self.result.insert(0, pkgver);
        }
    }

    fn ordered_depends(&mut self, pkg: &PkgNode, depth: usize) -> Result<String, String> {
        if self.items.contains_key(&pkg.pkgname) {
            self.add_deps_recursive(&pkg.pkgname, depth == 0);
            return Ok(pkg.pkgname.clone());
        }
        self.items.insert(pkg.pkgname.clone(), (pkg.pkgver.clone(), Vec::new()));

        for curdep in &pkg.run_depends {
            let cur = match (self.lookup)(curdep) {
                Some(p) => p,
                // pkgdb: ignore missing local run-time deps (ignorepkg)
                None if !self.missing_is_error => continue,
                None => return Err(format!("{}: missing dependency '{}'", pkg.pkgver, curdep)),
            };
            let curdepname = dep_name(curdep);
            if pkg.provides.iter().any(|p| pkg_name(p).as_deref() == Some(curdepname.as_str())) {
                continue; // dependency already in provides
            }
            if self.items.contains_key(&curdepname) {
                self.add_deps_recursive(&curdepname, false);
                continue;
            }
            let xname = self.ordered_depends(&cur, depth + 1)?;
            if let Some(x) = self.items.get_mut(&xname) {
                x.1.insert(0, pkg.pkgname.clone());
            }
        }
        if depth > 0 && !self.result.contains(&pkg.pkgver) {
            self.result.insert(0, pkg.pkgver.clone());
        }
        Ok(pkg.pkgname.clone())
    }
}

/// xbps_get_pkg_fulldeptree(). `lookup` must resolve a dependency pattern
/// (or pkgver) to a package, including virtual packages. With
/// `missing_is_error` (repository mode) a missing dependency is an error
/// (ENODEV in C); otherwise it is skipped.
pub fn fulldeptree<F>(lookup: F, root: &PkgNode, missing_is_error: bool) -> Result<Vec<String>, String>
where
    F: Fn(&str) -> Option<PkgNode>,
{
    let mut t = Tree {
        lookup: &lookup,
        items: HashMap::new(),
        result: Vec::new(),
        missing_is_error,
        visiting: HashSet::new(),
    };
    t.ordered_depends(root, 0)?;
    Ok(t.result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, ver: &str, deps: &[&str]) -> PkgNode {
        PkgNode {
            pkgname: name.into(),
            pkgver: format!("{}-{}", name, ver),
            run_depends: deps.iter().map(|s| s.to_string()).collect(),
            provides: vec![],
        }
    }

    #[test]
    fn chain() {
        let pkgs = vec![
            node("app", "2.0_1", &["liba>=1.0_1"]),
            node("liba", "1.0_1", &["libb>=0.5_1"]),
            node("libb", "0.5_1", &[]),
        ];
        let lookup = |dep: &str| {
            pkgs.iter()
                .find(|p| crate::version::pkgpattern_match(&p.pkgver, dep) == 1 || p.pkgname == dep)
                .cloned()
        };
        let r = fulldeptree(lookup, &pkgs[0], true).unwrap();
        assert_eq!(r, vec!["liba-1.0_1", "libb-0.5_1"]);
    }
}

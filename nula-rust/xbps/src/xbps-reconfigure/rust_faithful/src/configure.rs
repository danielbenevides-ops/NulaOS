//! Port of lib/package_configure.c, lib/package_fulldeptree.c and
//! bin/xbps-reconfigure/find-deps.c.

use crate::pkgdb::*;
use crate::script::pkg_exec_script;
use crate::util::*;
use std::collections::HashMap;

/// package_configure.c: xbps_configure_packages()
pub fn configure_packages(xhp: &mut Handle, ignpkgs: &[String]) -> i32 {
    let rv = xhp.pkgdb_init();
    if rv != 0 {
        return rv;
    }
    let mut rv = 0;
    for key in sorted_keys(xhp.pkgdb.as_ref().unwrap()) {
        let Some(pkgver) = xhp.pkgd(&key).and_then(|d| gets(d, "pkgver")).map(str::to_string) else {
            continue;
        };
        if !ignpkgs.is_empty()
            && (match_string_in_array(ignpkgs, &pkgver) || match_pkgver_in_array(ignpkgs, &pkgver))
        {
            xhp.dbg(&format!("xbps_configure_packages: ignoring pkg {}\n", pkgver));
            continue;
        }
        rv = configure_pkg(xhp, &pkgver, true, false);
        if rv != 0 {
            xhp.dbg(&format!("xbps_configure_packages: failed to configure {}: {}\n", pkgver, strerror(rv)));
            break;
        }
    }
    rv
}

/// package_configure.c: xbps_configure_pkg()
/// State machine: unpacked -> (run INSTALL post) -> installed.
/// installed is a no-op unless -f; any other state is EINVAL.
pub fn configure_pkg(xhp: &mut Handle, pkgver: &str, check_state: bool, update: bool) -> i32 {
    let p = pkg_name(pkgver).unwrap_or_else(|| pkgver.to_string());
    let key = match xhp.pkgdb_get_pkg(&p) {
        Ok(k) => k,
        Err(_) => {
            xhp.dbg(&format!("[configure] cannot find {} ({}) in pkgdb\n", p, pkgver));
            return ENOENT;
        }
    };
    let st = pkg_state_dictionary(xhp.pkgd(&key).unwrap());
    let (state, rv) = match st {
        Ok(s) => (s as i32, 0),
        Err(e) => (0, e),
    };
    xhp.dbg(&format!("{}: state {} rv {}\n", pkgver, state, rv));
    if rv != 0 {
        xhp.dbg(&format!("{}: [configure] failed to get pkg state: {}\n", pkgver, strerror(rv)));
        return EINVAL;
    }
    if check_state {
        if state == PkgState::Installed as i32 {
            if xhp.flags & XBPS_FLAG_FORCE_CONFIGURE == 0 {
                return 0;
            }
        } else if state != PkgState::Unpacked as i32 {
            return EINVAL;
        }
    }

    xhp.set_cb_state(CbState::Configure, pkgver, None);

    let rv = pkg_exec_script(xhp, &key, "install-script", "post", update);
    if rv != 0 {
        xhp.set_cb_state(
            CbState::ConfigureFail,
            pkgver,
            Some(format!(
                "{}: [configure] INSTALL script failed to execute the post ACTION: {}",
                pkgver,
                strerror(rv)
            )),
        );
        return rv;
    }
    let rv = set_pkg_state_dictionary(xhp.pkgd_mut(&key).unwrap(), PkgState::Installed);
    if rv != 0 {
        xhp.set_cb_state(
            CbState::ConfigureFail,
            pkgver,
            Some(format!("{}: [configure] failed to set state to installed: {}", pkgver, strerror(rv))),
        );
        return rv;
    }
    xhp.set_cb_state(CbState::ConfigureDone, pkgver, None);
    0
}

// ------------------------------------------------------ package_fulldeptree.c

struct Item {
    pkgver: String,
    dbase: Vec<String>, // pkgnames of direct deps (prepended, like the C list)
}

struct Tree {
    items: HashMap<String, Item>,
    result: Vec<String>,
}

impl Tree {
    fn add_deps_recursive(&mut self, pkgn: &str, first: bool) {
        let (pkgver, deps) = {
            let it = &self.items[pkgn];
            (it.pkgver.clone(), it.dbase.clone())
        };
        if self.result.contains(&pkgver) {
            return;
        }
        for d in deps {
            self.add_deps_recursive(&d, false);
        }
        if first {
            return;
        }
        self.result.insert(0, pkgver);
    }

    fn ordered_depends(&mut self, xhp: &mut Handle, key: &str, depth: usize) -> Result<String, i32> {
        let pkgd = xhp.pkgd(key).unwrap().clone();
        let rdeps: Vec<String> = pkgd
            .get("run_depends")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string().map(str::to_string)).collect())
            .unwrap_or_default();
        let provides: Vec<String> = pkgd
            .get("provides")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string().map(str::to_string)).collect())
            .unwrap_or_default();
        let pkgname = gets(&pkgd, "pkgname").unwrap_or(key).to_string();
        if self.items.contains_key(&pkgname) {
            self.add_deps_recursive(&pkgname, depth == 0);
            return Ok(pkgname);
        }
        let pkgver = gets(&pkgd, "pkgver").expect("xbps_unreachable").to_string();
        self.items.insert(pkgname.clone(), Item { pkgver: pkgver.clone(), dbase: Vec::new() });

        for curdep in &rdeps {
            let curkey = match xhp.pkgdb_get_pkg(curdep) {
                Ok(k) => Some(k),
                Err(_) => xhp.pkgdb_get_virtualpkg(curdep),
            };
            // Ignore missing local runtime dependencies, because ignorepkg
            let Some(curkey) = curkey else { continue };
            let curdepname = pkgpattern_name(curdep)
                .or_else(|| pkg_name(curdep))
                .expect("xbps_unreachable");
            if !provides.is_empty() && provides.iter().any(|p| pkg_name(p).as_deref() == Some(&curdepname)) {
                xhp.dbg(&format!("{}: ignoring dependency {} already in provides\n", pkgver, curdep));
                continue;
            }
            if self.items.contains_key(&curdepname) {
                self.add_deps_recursive(&curdepname, false);
                continue;
            }
            let x = self.ordered_depends(xhp, &curkey, depth + 1)?;
            self.items.get_mut(&pkgname).unwrap().dbase.insert(0, x);
        }
        if depth > 0 && !self.result.contains(&pkgver) {
            self.result.insert(0, pkgver);
        }
        Ok(pkgname)
    }
}

/// pkgdb.c: xbps_pkgdb_get_pkg_fulldeptree()
pub fn pkgdb_get_pkg_fulldeptree(xhp: &mut Handle, pkg: &str) -> Result<Vec<String>, i32> {
    let key = match xhp.pkgdb_get_pkg(pkg) {
        Ok(k) => k,
        Err(e) => xhp.pkgdb_get_virtualpkg(pkg).ok_or(e)?,
    };
    let mut t = Tree { items: HashMap::new(), result: Vec::new() };
    t.ordered_depends(xhp, &key, 0)?;
    Ok(t.result)
}

/// find-deps.c: find_pkg_deps(). Ok(None) == run_depends absent (NULL array).
pub fn find_pkg_deps(xhp: &mut Handle, pkgname: &str, full: bool) -> Result<Option<Vec<String>>, i32> {
    let key = xhp.pkgdb_get_pkg(pkgname)?;
    if full {
        Ok(Some(pkgdb_get_pkg_fulldeptree(xhp, pkgname)?))
    } else {
        Ok(xhp.pkgd(&key).unwrap().get("run_depends").and_then(|v| v.as_array()).map(|a| {
            a.iter().filter_map(|v| v.as_string().map(str::to_string)).collect()
        }))
    }
}

use crate::error::Result;
use crate::pkgdb::PkgDb;
use crate::repo::RepoPool;
use crate::format::Formatter;
use crate::xbps::*;

pub struct ListEngine<'a> {
    pkgdb: Option<&'a mut PkgDb>,
    repo_pool: Option<&'a RepoPool>,
}

impl<'a> ListEngine<'a> {
    pub fn new(pkgdb: &'a mut PkgDb) -> Self {
        ListEngine { pkgdb: Some(pkgdb), repo_pool: None }
    }

    pub fn new_repo(repo_pool: &'a RepoPool) -> Self {
        ListEngine { pkgdb: None, repo_pool: Some(repo_pool) }
    }

    pub fn list_packages(&mut self, formatter: &mut Formatter, regex: bool) -> Result<()> {
        let mut packages = Vec::new();

        if let Some(pkgdb) = self.pkgdb.as_mut() {
            pkgdb.pkgdb_foreach_cb(|pkgd, _key| {
                let pkgver = pkgd.get("pkgver").and_then(|v| v.as_string()).unwrap_or("");
                let desc = pkgd.get("short_desc").and_then(|v| v.as_string()).unwrap_or("");
                let state = pkgd.get("state").and_then(|v| v.as_string()).unwrap_or("");

                let state_str = match state {
                    "installed" => "ii",
                    "unpacked" => "uu",
                    "half-removed" => "hr",
                    _ => "??",
                };

                packages.push((state_str.to_string(), pkgver.to_string(), desc.to_string()));
                Ok(false)
            })?;
        }

        // Find max pkgver length
        let max_len = packages.iter().map(|(_, p, _)| p.len()).max().unwrap_or(0);

        for (state, pkgver, desc) in packages {
            formatter.write_list_entry(&state, &pkgver, &desc, max_len)?;
        }

        Ok(())
    }

    pub fn list_repositories(&mut self, formatter: &mut Formatter) -> Result<()> {
        if let Some(repo_pool) = self.repo_pool {
            for repo in &repo_pool.repositories {
                let count = repo.index.len() as isize;
                let staged = if !repo.staged.is_empty() { " (Staged)" } else { "" };
                let signed = if repo.is_signed { "signed" } else { "unsigned" };
                formatter.write_repo_entry(count, &repo.uri, staged, signed)?;

                if formatter.verbose() {
                    if let Some(signed_by) = repo.meta.get("signature-by").and_then(|v| v.as_string()) {
                        formatter.write_verbose_line(&format!("      Signed-by: {}", signed_by))?;
                    }
                    if let Some(pubkey_size) = repo.meta.get("public-key-size").and_then(|v| v.as_signed_integer()) {
                        if let Some(pubkey) = repo.meta.get("public-key").and_then(|v| v.as_string()) {
                            formatter.write_verbose_line(&format!("      {} {}", pubkey_size, pubkey))?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn list_hold_packages(&mut self, formatter: &mut Formatter) -> Result<()> {
        if let Some(pkgdb) = self.pkgdb.as_mut() {
            pkgdb.pkgdb_foreach_cb(|pkgd, _key| {
                if pkgd.get("hold").is_some() {
                    if let Some(pkgver) = pkgd.get("pkgver").and_then(|v| v.as_string()) {
                        formatter.write_hold_entry(pkgver)?;
                    }
                }
                Ok(false)
            })?;
        }
        Ok(())
    }

    pub fn list_repolock_packages(&mut self, formatter: &mut Formatter) -> Result<()> {
        if let Some(pkgdb) = self.pkgdb.as_mut() {
            pkgdb.pkgdb_foreach_cb(|pkgd, _key| {
                if pkgd.get("repolock").is_some() {
                    if let Some(pkgver) = pkgd.get("pkgver").and_then(|v| v.as_string()) {
                        formatter.write_hold_entry(pkgver)?;
                    }
                }
                Ok(false)
            })?;
        }
        Ok(())
    }

    pub fn list_manual_packages(&mut self, formatter: &mut Formatter) -> Result<()> {
        if let Some(pkgdb) = self.pkgdb.as_mut() {
            pkgdb.pkgdb_foreach_cb(|pkgd, _key| {
                let automatic = pkgd.get("automatic-install").and_then(|v| v.as_boolean()).unwrap_or(false);
                if !automatic {
                    if let Some(pkgver) = pkgd.get("pkgver").and_then(|v| v.as_string()) {
                        formatter.write_hold_entry(pkgver)?;
                    }
                }
                Ok(false)
            })?;
        }
        Ok(())
    }

    /// xbps_find_pkg_orphans(xhp, NULL) (lib/package_orphans.c, automatic
    /// mode): automatically installed packages whose reverse dependencies
    /// are all orphans themselves; iterate until nothing is added.
    pub fn list_orphans(&mut self, formatter: &mut Formatter) -> Result<()> {
        let Some(pkgdb) = self.pkgdb.as_mut() else { return Ok(()) };
        let mut pkgs: Vec<(String, bool)> = Vec::new();
        pkgdb.pkgdb_foreach_cb(|pkgd, _key| {
            if let Some(pkgver) = pkgd.get("pkgver").and_then(|v| v.as_string()) {
                let auto = pkgd.get("automatic-install").and_then(|v| v.as_boolean()).unwrap_or(false);
                pkgs.push((pkgver.to_string(), auto));
            }
            Ok(false)
        })?;
        let mut orphans: Vec<String> = Vec::new();
        loop {
            let mut added = false;
            for (pkgver, auto) in &pkgs {
                if !*auto || orphans.contains(pkgver) {
                    continue;
                }
                let revdeps = pkgdb.pkgdb_get_pkg_revdeps(pkgver).unwrap_or_default();
                if revdeps.iter().all(|r| orphans.contains(r)) {
                    orphans.push(pkgver.clone());
                    added = true;
                }
            }
            if !added {
                break;
            }
        }
        for pkgver in orphans {
            formatter.write_hold_entry(&pkgver)?;
        }
        Ok(())
    }
}

mod xbps {
    pub fn pkgpattern_match(pkgver: &str, pattern: &str) -> i32 {
        if pattern == pkgver { return 1; }
        if pattern.contains(['<', '>']) { return dewey_match(pattern, pkgver); }
        if pattern.contains(['*', '?', '[', ']']) && fnmatch(pattern, pkgver) { return 1; }
        0
    }

    fn dewey_match(pattern: &str, pkg: &str) -> i32 {
        let Some(vidx) = pkg.rfind('-') else { return 0 };
        let Some(sidx) = pattern.find(['<', '>']) else { return 0 };
        if sidx != vidx || pkg.as_bytes()[..vidx] != pattern.as_bytes()[..vidx] { return 0; }
        let version = &pkg[vidx + 1..];
        let Some((op, n)) = dewey_mktest(&pattern[sidx..]) else { return 0 };
        let sep = &pattern[sidx + n..];
        let mut sep2: Option<usize> = None;
        if matches!(op, Op::Gt | Op::Ge) {
            if let Some(j) = sep.find('<') {
                let Some((op2, n2)) = dewey_mktest(&sep[j..]) else { return 0 };
                if !dewey_cmp(version, op2, &sep[j + n2..]) { return 0; }
                sep2 = Some(j);
            }
        }
        let lower = match sep2 { Some(j) => &sep[..j], None => sep };
        if dewey_cmp(version, op, lower) { 1 } else { 0 }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Op { Lt, Le, Eq, Ge, Gt, Ne }

    fn dewey_mktest(t: &str) -> Option<(Op, usize)> {
        const TESTS: &[(&str, Op)] = &[("<=", Op::Le), ("<", Op::Lt), (">=", Op::Ge), (">", Op::Gt), ("==", Op::Eq), ("!=", Op::Ne)];
        for (s, op) in TESTS {
            if t.len() >= s.len() && t[..s.len()].eq_ignore_ascii_case(s) { return Some((*op, s.len())); }
        }
        None
    }

    struct Arr { v: Vec<i32>, revision: i32 }

    fn mkversion(num: &str) -> Arr {
        const MODS: &[(&str, i32)] = &[("alpha", -3), ("beta", -2), ("pre", -1), ("rc", -1), ("pl", 0), (".", 0)];
        let b = num.as_bytes();
        let mut a = Arr { v: Vec::new(), revision: 0 };
        let mut i = 0;
        'outer: while i < b.len() {
            if b[i].is_ascii_digit() {
                let mut n: i32 = 0;
                while i < b.len() && b[i].is_ascii_digit() {
                    n = n.wrapping_mul(10).wrapping_add((b[i] - b'0') as i32);
                    i += 1;
                }
                a.v.push(n);
                continue;
            }
            for (s, t) in MODS {
                let sb = s.as_bytes();
                if b.len() - i >= sb.len() && b[i..i + sb.len()].eq_ignore_ascii_case(sb) {
                    a.v.push(*t);
                    i += sb.len();
                    continue 'outer;
                }
            }
            if b[i] == b'_' {
                i += 1;
                let mut n: i32 = 0;
                while i < b.len() && b[i].is_ascii_digit() {
                    n = n.wrapping_mul(10).wrapping_add((b[i] - b'0') as i32);
                    i += 1;
                }
                a.revision = n;
                continue;
            }
            if b[i].is_ascii_alphabetic() {
                a.v.push(0);
                a.v.push((b[i].to_ascii_lowercase() - b'a') as i32 + 1);
            }
            i += 1;
        }
        a
    }

    fn result(cmp: i32, op: Op) -> bool {
        match op { Op::Lt => cmp < 0, Op::Le => cmp <= 0, Op::Gt => cmp > 0, Op::Ge => cmp >= 0, Op::Eq => cmp == 0, Op::Ne => cmp != 0 }
    }

    fn dewey_cmp(lhs: &str, op: Op, rhs: &str) -> bool {
        let l = mkversion(lhs);
        let r = mkversion(rhs);
        let c = l.v.len().max(r.v.len());
        for i in 0..c {
            let x = l.v.get(i).copied().unwrap_or(0);
            let y = r.v.get(i).copied().unwrap_or(0);
            if x - y != 0 { return result(x - y, op); }
        }
        result(l.revision - r.revision, op)
    }

    fn fnmatch(pat: &str, s: &str) -> bool {
        fn bracket(p: &[u8], c: u8) -> Option<(bool, usize)> {
            let mut i = 0;
            let neg = i < p.len() && (p[i] == b'!' || p[i] == b'^');
            if neg { i += 1; }
            let mut matched = false;
            let mut first = true;
            while i < p.len() && (first || p[i] != b']') {
                first = false;
                let lo = p[i];
                if i + 2 < p.len() && p[i + 1] == b'-' && p[i + 2] != b']' {
                    if lo <= c && c <= p[i + 2] { matched = true; }
                    i += 3;
                } else {
                    if lo == c { matched = true; }
                    i += 1;
                }
            }
            if i >= p.len() { return None; }
            Some((matched != neg, i + 1))
        }
        fn rec(p: &[u8], s: &[u8]) -> bool {
            if p.is_empty() { return s.is_empty(); }
            match p[0] {
                b'*' => (0..=s.len()).any(|k| rec(&p[1..], &s[k..])),
                b'?' => !s.is_empty() && rec(&p[1..], &s[1..]),
                b'[' => {
                    if s.is_empty() { return false; }
                    match bracket(&p[1..], s[0]) {
                        Some((true, n)) => rec(&p[1 + n..], &s[1..]),
                        Some((false, _)) => false,
                        None => s[0] == b'[' && rec(&p[1..], &s[1..]),
                    }
                }
                b'\\' if p.len() > 1 => !s.is_empty() && s[0] == p[1] && rec(&p[2..], &s[1..]),
                c => !s.is_empty() && s[0] == c && rec(&p[1..], &s[1..]),
            }
        }
        rec(pat.as_bytes(), s.as_bytes())
    }
}
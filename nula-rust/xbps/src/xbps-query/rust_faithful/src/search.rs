use regex::Regex;
use crate::error::Result;
use crate::pkgdb::PkgDb;
use crate::repo::RepoPool;
use crate::format::Formatter;
use crate::xbps::*;

pub struct SearchEngine<'a> {
    pkgdb: &'a mut PkgDb,
    repo_pool: Option<&'a RepoPool>,
    regex_mode: bool,
}

impl<'a> SearchEngine<'a> {
    pub fn new(pkgdb: &'a mut PkgDb, repo_pool: Option<&'a RepoPool>, regex_mode: bool) -> Self {
        SearchEngine { pkgdb, repo_pool, regex_mode }
    }

    pub fn search(&mut self, pattern: &str, properties: Option<&str>, formatter: &mut Formatter) -> Result<()> {
        if let Some(props) = properties {
            self.search_prop(pattern, props, formatter)
        } else {
            self.search_packages(pattern, formatter)
        }
    }

    fn search_packages(&mut self, pattern: &str, formatter: &mut Formatter) -> Result<()> {
        let mut results: Vec<(String, String, bool, Option<String>)> = Vec::new();
        let regex = if self.regex_mode {
            Some(Regex::new(&format!("(?i){}", pattern))?)
        } else {
            None
        };

        if let Some(repo_pool) = self.repo_pool {
            // First pass: collect matching packages
            let mut matching = Vec::new();
            for repo in &repo_pool.repositories {
                for (pkgver, val) in &repo.index {
                    if let Some(pkgd) = val.as_dictionary() {
                        if Self::matches(pkgver, pkgd, pattern, regex.as_ref()) {
                            let desc = pkgd.get("short_desc").and_then(|v| v.as_string()).unwrap_or("");
                            // a package already seen in an earlier repository wins
                            if matching.iter().any(|(p, _, _): &(String, String, String)| p == pkgver) {
                                continue;
                            }
                            matching.push((pkgver.clone(), desc.to_string(), repo.uri.clone()));
                        }
                    }
                }
                for (pkgver, val) in &repo.staged {
                    if let Some(pkgd) = val.as_dictionary() {
                        if Self::matches(pkgver, pkgd, pattern, regex.as_ref()) {
                            let desc = pkgd.get("short_desc").and_then(|v| v.as_string()).unwrap_or("");
                            matching.push((pkgver.clone(), desc.to_string(), repo.uri.clone()));
                        }
                    }
                }
            }

            // Second pass: check installed status
            // (C prints no repository in search results)
            for (pkgver, desc, _repo_uri) in matching {
                let installed = self.pkgdb.pkgdb_get_pkg(&pkgver).is_some();
                results.push((pkgver, desc, installed, None));
            }
        } else {
            // First collect all matching packages
            let mut matching = Vec::new();
            self.pkgdb.pkgdb_foreach_cb(|pkgd, _key| {
                let pkgver = pkgd.get("pkgver").and_then(|v| v.as_string()).unwrap_or("");
                if Self::matches(pkgver, pkgd, pattern, regex.as_ref()) {
                    let desc = pkgd.get("short_desc").and_then(|v| v.as_string()).unwrap_or("");
                    matching.push((pkgver.to_string(), desc.to_string()));
                }
                Ok(false)
            })?;

            // Now check which are installed
            for (pkgver, desc) in matching {
                let installed = self.pkgdb.pkgdb_get_pkg(&pkgver).is_some();
                results.push((pkgver, desc, installed, None));
            }
        }

        // Find max pkgver length for alignment
        let max_len = results.iter().map(|(p, _, _, _)| p.len()).max().unwrap_or(0);

        for (pkgver, desc, installed, repo_uri) in results {
            let marker = if installed { "*" } else { "-" };
            if let Some(uri) = repo_uri {
                formatter.write_search_result(marker, &pkgver, &desc, max_len, Some(&uri))?;
            } else {
                formatter.write_search_result(marker, &pkgver, &desc, max_len, None)?;
            }
        }

        Ok(())
    }

    fn search_prop(&mut self, pattern: &str, prop: &str, formatter: &mut Formatter) -> Result<()> {
        let regex = if self.regex_mode {
            Some(Regex::new(&format!("(?i){}", pattern))?)
        } else {
            None
        };

        if let Some(repo_pool) = self.repo_pool {
            for repo in &repo_pool.repositories {
                for (pkgver, val) in &repo.index {
                    if let Some(pkgd) = val.as_dictionary() {
                        if let Some(val) = pkgd.get(prop) {
                            let s = Self::value_to_string(val);
                            if Self::match_string(&s, pattern, regex.as_ref()) {
                                formatter.write_property_result(&pkgver, &s, Some(&repo.uri))?;
                            }
                        }
                    }
                }
                for (pkgver, val) in &repo.staged {
                    if let Some(pkgd) = val.as_dictionary() {
                        if let Some(val) = pkgd.get(prop) {
                            let s = Self::value_to_string(val);
                            if Self::match_string(&s, pattern, regex.as_ref()) {
                                formatter.write_property_result(&pkgver, &s, Some(&repo.uri))?;
                            }
                        }
                    }
                }
            }
        } else {
            // Collect matching packages first to avoid borrow checker issues
            let mut matching = Vec::new();
            self.pkgdb.pkgdb_foreach_cb(|pkgd, _key| {
                let pkgver = pkgd.get("pkgver").and_then(|v| v.as_string()).unwrap_or("");
                if let Some(val) = pkgd.get(prop) {
                    let s = Self::value_to_string(val);
                    if Self::match_string(&s, pattern, regex.as_ref()) {
                        matching.push((pkgver.to_string(), s));
                    }
                }
                Ok(false)
            })?;

            for (pkgver, s) in matching {
                formatter.write_property_result(&pkgver, &s, None)?;
            }
        }

        Ok(())
    }

    fn matches(pkgver: &str, pkgd: &plist::Dictionary, pattern: &str, regex: Option<&Regex>) -> bool {
        let desc = pkgd.get("short_desc").and_then(|v| v.as_string()).unwrap_or("");

        if let Some(re) = regex {
            re.is_match(pkgver) || re.is_match(desc)
        } else {
            // Case-insensitive substring match or pkgpattern match
            pkgver.to_lowercase().contains(&pattern.to_lowercase())
                || desc.to_lowercase().contains(&pattern.to_lowercase())
                || pkgpattern_match(pkgver, pattern) != 0
        }
    }

    fn match_string(s: &str, pattern: &str, regex: Option<&Regex>) -> bool {
        if let Some(re) = regex {
            re.is_match(s)
        } else {
            s.to_lowercase().contains(&pattern.to_lowercase())
        }
    }

    fn value_to_string(val: &plist::Value) -> String {
        match val {
            plist::Value::String(s) => s.clone(),
            plist::Value::Integer(i) => i.to_string(),
            plist::Value::Real(f) => f.to_string(),
            plist::Value::Boolean(b) => if *b { "true".to_string() } else { "false".to_string() },
            plist::Value::Array(a) => {
                a.iter().map(|v| Self::value_to_string(v)).collect::<Vec<_>>().join(" ")
            }
            plist::Value::Dictionary(d) => {
                format!("{:?}", d)
            }
            plist::Value::Data(d) => format!("<data {} bytes>", d.len()),
            plist::Value::Date(dt) => format!("{:?}", dt),
            plist::Value::Uid(u) => format!("{:?}", u),
            _ => String::new(),
        }
    }
}

mod xbps {
    pub fn pkgpattern_match(pkgver: &str, pattern: &str) -> i32 {
        if pattern == pkgver {
            return 1;
        }
        if pattern.contains(['<', '>']) {
            return dewey_match(pattern, pkgver);
        }
        if pattern.contains(['*', '?', '[', ']']) && fnmatch(pattern, pkgver) {
            return 1;
        }
        0
    }

    fn dewey_match(pattern: &str, pkg: &str) -> i32 {
        let Some(vidx) = pkg.rfind('-') else { return 0 };
        let Some(sidx) = pattern.find(['<', '>']) else { return 0 };
        if sidx != vidx || pkg.as_bytes()[..vidx] != pattern.as_bytes()[..vidx] {
            return 0;
        }
        let version = &pkg[vidx + 1..];
        let Some((op, n)) = dewey_mktest(&pattern[sidx..]) else { return 0 };
        let sep = &pattern[sidx + n..];
        let mut sep2: Option<usize> = None;
        if matches!(op, Op::Gt | Op::Ge) {
            if let Some(j) = sep.find('<') {
                let Some((op2, n2)) = dewey_mktest(&sep[j..]) else { return 0 };
                if !dewey_cmp(version, op2, &sep[j + n2..]) {
                    return 0;
                }
                sep2 = Some(j);
            }
        }
        let lower = match sep2 {
            Some(j) => &sep[..j],
            None => sep,
        };
        if dewey_cmp(version, op, lower) { 1 } else { 0 }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Op { Lt, Le, Eq, Ge, Gt, Ne }

    fn dewey_mktest(t: &str) -> Option<(Op, usize)> {
        const TESTS: &[(&str, Op)] = &[
            ("<=", Op::Le), ("<", Op::Lt), (">=", Op::Ge), (">", Op::Gt), ("==", Op::Eq), ("!=", Op::Ne),
        ];
        for (s, op) in TESTS {
            if t.len() >= s.len() && t[..s.len()].eq_ignore_ascii_case(s) {
                return Some((*op, s.len()));
            }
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
        match op {
            Op::Lt => cmp < 0, Op::Le => cmp <= 0, Op::Gt => cmp > 0,
            Op::Ge => cmp >= 0, Op::Eq => cmp == 0, Op::Ne => cmp != 0,
        }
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
use regex::Regex;
use crate::error::Result;
use crate::pkgdb::PkgDb;
use crate::repo::RepoPool;
use crate::format::Formatter;
use crate::xbps::*;

pub struct OwnedByEngine<'a> {
    pkgdb: &'a mut PkgDb,
    repo_pool: Option<&'a RepoPool>,
    regex_mode: bool,
}

impl<'a> OwnedByEngine<'a> {
    pub fn new(pkgdb: &'a mut PkgDb, repo_pool: Option<&'a RepoPool>, regex_mode: bool) -> Self {
        OwnedByEngine { pkgdb, repo_pool, regex_mode }
    }

    pub fn find_owner(&mut self, pattern: &str, formatter: &mut Formatter) -> Result<()> {
        let regex = if self.regex_mode {
            Some(Regex::new(&format!("(?i){}", pattern))?)
        } else {
            None
        };

        if let Some(repo_pool) = self.repo_pool {
            self.find_in_repos(pattern, regex.as_ref(), formatter)?;
        } else {
            self.find_in_pkgdb(pattern, regex.as_ref(), formatter)?;
        }

        Ok(())
    }

    fn find_in_pkgdb(&mut self, pattern: &str, regex: Option<&Regex>, formatter: &mut Formatter) -> Result<()> {
        // First collect all pkgvers to avoid borrow checker issues
        let mut pkgvers = Vec::new();
        self.pkgdb.pkgdb_foreach_cb(|pkgd, _key| {
            if let Some(pkgver) = pkgd.get("pkgver").and_then(|v| v.as_string()) {
                pkgvers.push(pkgver.to_string());
            }
            Ok(false)
        })?;

        // Now process each package
        for pkgver in pkgvers {
            if let Some(filesd) = self.pkgdb.pkgdb_get_pkg_files(&pkgver) {
                self.match_files_in_dict(&filesd, &pkgver, pattern, regex, formatter)?;
            }
        }
        Ok(())
    }

    fn find_in_repos(&mut self, pattern: &str, regex: Option<&Regex>, formatter: &mut Formatter) -> Result<()> {
        if let Some(repo_pool) = self.repo_pool {
            for repo in &repo_pool.repositories {
                for (pkgver, val) in &repo.index {
                    if let Some(pkgd) = val.as_dictionary() {
                        self.match_files_in_repo_pkg(pkgver, pkgd, pattern, regex, &repo.uri, formatter)?;
                    }
                }
                for (pkgver, val) in &repo.staged {
                    if let Some(pkgd) = val.as_dictionary() {
                        self.match_files_in_repo_pkg(pkgver, pkgd, pattern, regex, &repo.uri, formatter)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn match_files_in_repo_pkg(&self, pkgver: &str, pkgd: &plist::Dictionary, pattern: &str, regex: Option<&Regex>, repo_uri: &str, formatter: &mut Formatter) -> Result<()> {
        if let Some(filesd) = pkgd.get("files").and_then(|v| v.as_dictionary()) {
            self.match_files_by_pattern(filesd, pkgver, pattern, regex, Some(repo_uri), formatter)?;
        }
        if let Some(conf_files) = pkgd.get("conf_files").and_then(|v| v.as_dictionary()) {
            self.match_files_by_pattern(conf_files, pkgver, pattern, regex, Some(repo_uri), formatter)?;
        }
        if let Some(links) = pkgd.get("links").and_then(|v| v.as_dictionary()) {
            self.match_files_by_pattern(links, pkgver, pattern, regex, Some(repo_uri), formatter)?;
        }
        Ok(())
    }

    fn match_files_in_dict(&self, filesd: &plist::Dictionary, pkgver: &str, pattern: &str, regex: Option<&Regex>, formatter: &mut Formatter) -> Result<()> {
        self.match_files_by_pattern(filesd, pkgver, pattern, regex, None, formatter)
    }

    fn match_files_by_pattern(
        &self,
        files_dict: &plist::Dictionary,
        pkgver: &str,
        pattern: &str,
        regex: Option<&Regex>,
        repo_uri: Option<&str>,
        formatter: &mut Formatter,
    ) -> Result<()> {
        for (key, val) in files_dict {
            let typestr = match key.as_str() {
                "files" => "regular file",
                "links" => "link",
                "conf_files" => "configuration file",
                _ => continue,
            };

            if let Some(array) = val.as_array() {
                for obj in array {
                    if let Some(file_dict) = obj.as_dictionary() {
                        if let Some(filestr) = file_dict.get("file").and_then(|v| v.as_string()) {
                            let tgt = file_dict.get("target").and_then(|v| v.as_string());

                            let matched = if let Some(re) = regex {
                                re.is_match(filestr)
                            } else {
                                fnmatch(pattern, filestr)
                            };

                            if matched {
                                formatter.write_ownedby_result(pkgver, filestr, tgt, typestr, repo_uri)?;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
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
use crate::cli::Format;
use std::io::{self, Write};

pub struct Formatter {
    format: Format,
    verbose: bool,
    max_cols: usize,
}

impl Formatter {
    pub fn new(format: Format) -> Result<Self, crate::error::XbpsQueryError> {
        let max_cols = terminal_size::terminal_size()
            .map(|(w, _)| w.0 as usize)
            .unwrap_or(80);

        Ok(Formatter {
            format,
            verbose: false,
            max_cols,
        })
    }

    pub fn verbose(&self) -> bool {
        self.verbose
    }

    pub fn set_verbose(&mut self, verbose: bool) {
        self.verbose = verbose;
    }

    pub fn write_list_entry(&mut self, state: &str, pkgver: &str, desc: &str, max_len: usize) -> Result<(), crate::error::XbpsQueryError> {
        let line = if self.max_cols > 0 {
            let mut buf = String::with_capacity(self.max_cols);
            let len = format!("{} {:<width$} {}", state, pkgver, desc, width = max_len).len();
            if len >= self.max_cols && self.max_cols > 4 {
                let trunc = self.max_cols - 4;
                buf.push_str(&format!("{} {:<width$} {}", state, pkgver, desc, width = max_len)[..trunc]);
                buf.push_str("...");
            } else {
                buf.push_str(&format!("{} {:<width$} {}", state, pkgver, desc, width = max_len));
            }
            buf
        } else {
            format!("{} {:<width$} {}", state, pkgver, desc, width = max_len)
        };
        println!("{}", line);
        Ok(())
    }

    pub fn write_search_result(&mut self, marker: &str, pkgver: &str, desc: &str, max_len: usize, repo_uri: Option<&str>) -> Result<(), crate::error::XbpsQueryError> {
        let line = if self.max_cols > 0 {
            let mut buf = String::with_capacity(self.max_cols);
            let repo_str = repo_uri.map(|u| format!(" ({})", u)).unwrap_or_default();
            let len = format!("[{}] {:<width$} {}{}", marker, pkgver, desc, repo_str, width = max_len).len();
            if len >= self.max_cols && self.max_cols > 4 {
                let trunc = self.max_cols - 4;
                buf.push_str(&format!("[{}] {:<width$} {}{}", marker, pkgver, desc, repo_str, width = max_len)[..trunc]);
                buf.push_str("...");
            } else {
                buf.push_str(&format!("[{}] {:<width$} {}{}", marker, pkgver, desc, repo_str, width = max_len));
            }
            buf
        } else {
            let repo_str = repo_uri.map(|u| format!(" ({})", u)).unwrap_or_default();
            format!("[{}] {:<width$} {}{}", marker, pkgver, desc, repo_str, width = max_len)
        };
        println!("{}", line);
        Ok(())
    }

    pub fn write_property_result(&mut self, pkgver: &str, value: &str, repo_uri: Option<&str>) -> Result<(), crate::error::XbpsQueryError> {
        if let Some(uri) = repo_uri {
            println!("{}: {} ({})", pkgver, value, uri);
        } else {
            println!("{}: {}", pkgver, value);
        }
        Ok(())
    }

    /// print_value_obj() with C's `raw` flag (single -p property).
    pub fn write_info_value(&mut self, key: &str, value: &plist::Value, raw: bool) -> Result<(), crate::error::XbpsQueryError> {
        self.print_value(key, value, "", raw)
    }

    pub fn write_info_key_value(&mut self, key: &str, value: &plist::Value, indent: &str) -> Result<(), crate::error::XbpsQueryError> {
        self.print_value(key, value, indent, false)?;
        Ok(())
    }

    fn print_value(&mut self, key: &str, value: &plist::Value, indent: &str, raw: bool) -> Result<(), crate::error::XbpsQueryError> {
        match value {
            plist::Value::String(s) => {
                if !raw {
                    println!("{}{}: {}", indent, key, s);
                } else {
                    println!("{}", s);
                }
            }
            plist::Value::Integer(i) => {
                // C: numbers are printed through xbps_humanize_number()
                let n = i.as_unsigned().map(|u| u as i64).or_else(|| i.as_signed()).unwrap_or(0);
                let s = humanize_number(n).unwrap_or_else(|| i.to_string());
                if !raw {
                    println!("{}{}: {}", indent, key, s);
                } else {
                    println!("{}", s);
                }
            }
            plist::Value::Real(f) => {
                if !raw {
                    println!("{}{}: {}", indent, key, f);
                } else {
                    println!("{}", f);
                }
            }
            plist::Value::Boolean(b) => {
                if !raw {
                    println!("{}{}: {}", indent, key, if *b { "yes" } else { "no" });
                } else {
                    println!("{}", if *b { "yes" } else { "no" });
                }
            }
            plist::Value::Array(a) => {
                if !raw {
                    println!("{}{}:", indent, key);
                }
                for item in a {
                    match item {
                        plist::Value::String(s) => {
                            println!("{}\t{}", indent, s);
                        }
                        _ => {
                            self.print_value(key, item, &format!("{}  ", indent), raw)?;
                        }
                    }
                }
            }
            plist::Value::Dictionary(d) => {
                if !raw {
                    println!("{}{}:", indent, key);
                }
                for (k, v) in d {
                    self.print_value(k, v, &format!("{}  ", indent), raw)?;
                }
                if raw {
                    println!();
                }
            }
            plist::Value::Data(d) => {
                if !raw {
                    println!("{}{}: <data {} bytes>", indent, key, d.len());
                } else {
                    io::stdout().write_all(d)?;
                    io::stdout().flush()?;
                }
            }
            plist::Value::Date(dt) => {
                if !raw {
                    println!("{}{}: {:?}", indent, key, dt);
                } else {
                    println!("{:?}", dt);
                }
            }
            plist::Value::Uid(u) => {
                if !raw {
                    println!("{}{}: {:?}", indent, key, u);
                } else {
                    println!("{:?}", u);
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn write_file_entry(&mut self, file: &str) -> Result<(), crate::error::XbpsQueryError> {
        println!("{}", file);
        Ok(())
    }

    pub fn write_ownedby_result(&mut self, pkgver: &str, file: &str, target: Option<&str>, typestr: &str, repo_uri: Option<&str>) -> Result<(), crate::error::XbpsQueryError> {
        let target_str = target.map(|t| format!(" -> {}", t)).unwrap_or_default();
        if let Some(uri) = repo_uri {
            println!("{}: {}{} ({}) [{}]", pkgver, file, target_str, typestr, uri);
        } else {
            println!("{}: {}{} ({})", pkgver, file, target_str, typestr);
        }
        Ok(())
    }

    pub fn write_dependency(&mut self, dep: &str) -> Result<(), crate::error::XbpsQueryError> {
        println!("{}", dep);
        Ok(())
    }

    pub fn write_hold_entry(&mut self, pkgver: &str) -> Result<(), crate::error::XbpsQueryError> {
        println!("{}", pkgver);
        Ok(())
    }

    pub fn write_repo_entry(&mut self, count: isize, uri: &str, staged: &str, signed: &str) -> Result<(), crate::error::XbpsQueryError> {
        println!("{:5} {}{} (RSA {})", count, uri, staged, signed);
        Ok(())
    }

    pub fn write_verbose_line(&mut self, line: &str) -> Result<(), crate::error::XbpsQueryError> {
        println!("{}", line);
        Ok(())
    }
}
/// xbps_humanize_number(): humanize_number(buf, 7, bytes, "B",
/// HN_AUTOSCALE, HN_DECIMAL|HN_NOSPACE) (same port as in xbps-install).
fn humanize_number(bytes: i64) -> Option<String> {
    const LEN: usize = 7;
    let prefixes = ["", "K", "M", "G", "T", "P", "E"];
    let (sign, mut b, mut baselen) = if bytes < 0 {
        (-1i64, (bytes as i128) * -100, 3usize)
    } else {
        (1i64, (bytes as i128) * 100, 2usize)
    };
    baselen += 1; // strlen("B")
    let mut max: i128 = 100;
    for _ in 0..(LEN - baselen) {
        max *= 10;
    }
    let mut sc = 0usize;
    while b >= max - 50 && sc < 7 {
        b /= 1024;
        sc += 1;
    }
    let s = if b < 995 && sc > 0 {
        let bb = (b as i64 + 5) / 10;
        format!("{}.{}{}B", sign * (bb / 10), bb % 10, prefixes[sc.min(6)])
    } else {
        format!("{}{}B", sign * ((b as i64 + 50) / 100), prefixes[sc.min(6)])
    };
    Some(s.chars().take(LEN - 1).collect())
}

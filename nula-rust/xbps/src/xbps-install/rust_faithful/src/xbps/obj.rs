//! Pure-Rust stand-in for proplib objects (xbps_dictionary_t & co).
//! proplib dictionaries iterate in sorted key order, hence BTreeMap.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
    Str(String),
    Bool(bool),
    UInt(u64),
    Int(i64),
    Data(Vec<u8>),
    Array(Vec<Obj>),
    Dict(Dict),
}

pub type Dict = BTreeMap<String, Obj>;

impl Obj {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Obj::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) => Some(d),
            _ => None,
        }
    }
}

pub trait DictExt {
    fn s(&self, k: &str) -> Option<&str>;
    fn u64v(&self, k: &str) -> Option<u64>;
    fn b(&self, k: &str) -> Option<bool>;
    fn has(&self, k: &str) -> bool;
    fn strs(&self, k: &str) -> Option<Vec<String>>;
    fn data(&self, k: &str) -> Option<&[u8]>;
    fn set_s(&mut self, k: &str, v: &str);
    fn set_b(&mut self, k: &str, v: bool);
    fn set_u64(&mut self, k: &str, v: u64);
}

impl DictExt for Dict {
    fn s(&self, k: &str) -> Option<&str> {
        self.get(k).and_then(|o| o.as_str())
    }
    fn u64v(&self, k: &str) -> Option<u64> {
        match self.get(k) {
            Some(Obj::UInt(v)) => Some(*v),
            Some(Obj::Int(v)) => Some(*v as u64),
            _ => None,
        }
    }
    fn b(&self, k: &str) -> Option<bool> {
        match self.get(k) {
            Some(Obj::Bool(v)) => Some(*v),
            _ => None,
        }
    }
    fn has(&self, k: &str) -> bool {
        self.contains_key(k)
    }
    fn strs(&self, k: &str) -> Option<Vec<String>> {
        match self.get(k) {
            Some(Obj::Array(a)) => Some(
                a.iter()
                    .map(|o| o.as_str().unwrap_or("").to_string())
                    .collect(),
            ),
            _ => None,
        }
    }
    fn data(&self, k: &str) -> Option<&[u8]> {
        match self.get(k) {
            Some(Obj::Data(d)) => Some(d),
            _ => None,
        }
    }
    fn set_s(&mut self, k: &str, v: &str) {
        self.insert(k.to_string(), Obj::Str(v.to_string()));
    }
    fn set_b(&mut self, k: &str, v: bool) {
        self.insert(k.to_string(), Obj::Bool(v));
    }
    fn set_u64(&mut self, k: &str, v: u64) {
        self.insert(k.to_string(), Obj::UInt(v));
    }
}

pub fn str_array(v: &[String]) -> Obj {
    Obj::Array(v.iter().map(|s| Obj::Str(s.clone())).collect())
}

// ---------------------------------------------------------------- plist I/O

fn from_plist(v: plist::Value) -> Option<Obj> {
    Some(match v {
        plist::Value::String(s) => Obj::Str(s),
        plist::Value::Boolean(b) => Obj::Bool(b),
        plist::Value::Integer(i) => {
            if let Some(u) = i.as_unsigned() {
                Obj::UInt(u)
            } else {
                Obj::Int(i.as_signed().unwrap_or(0))
            }
        }
        plist::Value::Real(r) => Obj::Int(r as i64),
        plist::Value::Data(d) => Obj::Data(d),
        plist::Value::Date(d) => Obj::Str(d.to_xml_format()),
        plist::Value::Array(a) => Obj::Array(a.into_iter().filter_map(from_plist).collect()),
        plist::Value::Dictionary(d) => {
            let mut m = Dict::new();
            for (k, v) in d {
                if let Some(o) = from_plist(v) {
                    m.insert(k, o);
                }
            }
            Obj::Dict(m)
        }
        _ => return None,
    })
}

/// xbps_dictionary_internalize()
pub fn internalize(buf: &[u8]) -> Option<Dict> {
    let v = plist::Value::from_reader(std::io::Cursor::new(buf)).ok()?;
    match from_plist(v)? {
        Obj::Dict(d) => Some(d),
        _ => None,
    }
}

/// xbps_dictionary_internalize_from_file(); Err(errno)
pub fn internalize_from_file(path: &str) -> Result<Dict, i32> {
    let buf = std::fs::read(path).map_err(|e| super::errno_of(&e))?;
    internalize(&buf).ok_or(super::EINVAL)
}

/// xbps_dictionary_internalize() returning plist::Dictionary
pub fn internalize_to_plist(buf: &[u8]) -> Option<plist::Dictionary> {
    internalize(buf).map(dict_to_plist)
}

/// xbps_dictionary_internalize_from_file() returning plist::Dictionary
pub fn internalize_from_file_to_plist(path: &str) -> Result<plist::Dictionary, i32> {
    internalize_from_file(path).map(dict_to_plist)
}

fn esc(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
}

fn b64(d: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for ch in d.chunks(3) {
        let n = (ch[0] as u32) << 16
            | (*ch.get(1).unwrap_or(&0) as u32) << 8
            | *ch.get(2).unwrap_or(&0) as u32;
        o.push(T[(n >> 18) as usize & 63] as char);
        o.push(T[(n >> 12) as usize & 63] as char);
        o.push(if ch.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if ch.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    o
}

fn ext(o: &Obj, depth: usize, out: &mut String) {
    let tabs = "\t".repeat(depth);
    match o {
        Obj::Str(s) => {
            out.push_str(&tabs);
            out.push_str("<string>");
            esc(s, out);
            out.push_str("</string>\n");
        }
        Obj::Bool(b) => {
            out.push_str(&tabs);
            out.push_str(if *b { "<true/>\n" } else { "<false/>\n" });
        }
        Obj::UInt(v) => out.push_str(&format!("{}<integer>{}</integer>\n", tabs, v)),
        Obj::Int(v) => out.push_str(&format!("{}<integer>{}</integer>\n", tabs, v)),
        Obj::Data(d) => out.push_str(&format!("{}<data>{}</data>\n", tabs, b64(d))),
        Obj::Array(a) => {
            out.push_str(&tabs);
            out.push_str("<array>\n");
            for e in a {
                ext(e, depth + 1, out);
            }
            out.push_str(&tabs);
            out.push_str("</array>\n");
        }
        Obj::Dict(d) => {
            out.push_str(&tabs);
            out.push_str("<dict>\n");
            for (k, v) in d {
                out.push_str(&tabs);
                out.push_str("\t<key>");
                esc(k, out);
                out.push_str("</key>\n");
                ext(v, depth + 1, out);
            }
            out.push_str(&tabs);
            out.push_str("</dict>\n");
        }
    }
}

/// Convert XbpsDict to plist::Dictionary for compatibility
pub fn dict_to_plist(d: Dict) -> plist::Dictionary {
    d.into_iter()
        .map(|(k, v)| (k, obj_to_plist_value(&v)))
        .collect()
}

/// Convert Obj to plist::Value
pub fn obj_to_plist_value(obj: &Obj) -> plist::Value {
    match obj {
        Obj::Str(s) => plist::Value::String(s.clone()),
        Obj::Bool(b) => plist::Value::Boolean(*b),
        Obj::UInt(v) => plist::Value::Integer(plist::Integer::from(*v)),
        Obj::Int(v) => plist::Value::Integer(plist::Integer::from(*v)),
        Obj::Data(d) => plist::Value::Data(d.clone()),
        Obj::Array(a) => plist::Value::Array(a.iter().map(obj_to_plist_value).collect()),
        Obj::Dict(d) => plist::Value::Dictionary(dict_to_plist(d.clone())),
    }
}

/// xbps_dictionary_externalize() (proplib XML layout)
pub fn externalize(d: &Dict) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple Computer//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n",
    );
    ext(&Obj::Dict(d.clone()), 0, &mut out);
    out.push_str("</plist>\n");
    out
}

pub fn externalize_to_file(d: &Dict, path: &str) -> Result<(), i32> {
    let tmp = format!("{}.tmp", path);
    std::fs::write(&tmp, externalize(d)).map_err(|e| super::errno_of(&e))?;
    std::fs::rename(&tmp, path).map_err(|e| super::errno_of(&e))
}

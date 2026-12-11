//! Minimal faithful port of the portableproplib externalizer used by libxbps
//! (`xbps_dictionary_externalize`). Only the object kinds xbps-create emits
//! are modelled. Output format mirrors lib/portableproplib/prop_object.c,
//! prop_dictionary.c, prop_array.c, prop_string.c, prop_number.c,
//! prop_bool.c and prop_data.c byte-for-byte.

use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum PObj {
    Str(String),
    Bool(bool),
    /// proplib unsigned number (externalized with PRIu64)
    U64(u64),
    Data(Vec<u8>),
    Array(Vec<PObj>),
    /// proplib dictionaries keep their keys sorted with strcmp(); a BTreeMap
    /// over `String` orders by bytes, which is identical.
    Dict(BTreeMap<String, PObj>),
}

impl PObj {
    pub fn dict() -> PObj {
        PObj::Dict(BTreeMap::new())
    }
    pub fn as_dict_mut(&mut self) -> &mut BTreeMap<String, PObj> {
        match self {
            PObj::Dict(d) => d,
            _ => panic!("not a dictionary"),
        }
    }
    pub fn as_dict(&self) -> &BTreeMap<String, PObj> {
        match self {
            PObj::Dict(d) => d,
            _ => panic!("not a dictionary"),
        }
    }
}

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple Computer//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n";

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn tabs(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push('\t');
    }
}

fn start_tag(out: &mut String, depth: usize, tag: &str) {
    tabs(out, depth);
    out.push('<');
    out.push_str(tag);
    out.push('>');
}

fn end_tag(out: &mut String, tag: &str) {
    out.push_str("</");
    out.push_str(tag);
    out.push_str(">\n");
}

fn empty_tag(out: &mut String, depth: usize, tag: &str) {
    tabs(out, depth);
    out.push('<');
    out.push_str(tag);
    out.push_str("/>\n");
}

fn encoded(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            _ => out.push(c),
        }
    }
}

fn ext(obj: &PObj, depth: usize, out: &mut String) {
    match obj {
        PObj::Str(s) => {
            if s.is_empty() {
                empty_tag(out, depth, "string");
            } else {
                start_tag(out, depth, "string");
                encoded(out, s);
                end_tag(out, "string");
            }
        }
        PObj::Bool(b) => empty_tag(out, depth, if *b { "true" } else { "false" }),
        PObj::U64(n) => {
            start_tag(out, depth, "integer");
            out.push_str(&n.to_string());
            end_tag(out, "integer");
        }
        PObj::Data(d) => {
            if d.is_empty() {
                empty_tag(out, depth, "data");
                return;
            }
            start_tag(out, depth, "data");
            let mut chunks = d.chunks_exact(3);
            for c in &mut chunks {
                out.push(B64[(c[0] >> 2) as usize] as char);
                out.push(B64[(((c[0] & 0x03) << 4) + (c[1] >> 4)) as usize] as char);
                out.push(B64[(((c[1] & 0x0f) << 2) + (c[2] >> 6)) as usize] as char);
                out.push(B64[(c[2] & 0x3f) as usize] as char);
            }
            let rem = chunks.remainder();
            if !rem.is_empty() {
                let mut i = [0u8; 3];
                i[..rem.len()].copy_from_slice(rem);
                out.push(B64[(i[0] >> 2) as usize] as char);
                out.push(B64[(((i[0] & 0x03) << 4) + (i[1] >> 4)) as usize] as char);
                if rem.len() == 1 {
                    out.push('=');
                } else {
                    out.push(B64[(((i[1] & 0x0f) << 2) + (i[2] >> 6)) as usize] as char);
                }
                out.push('=');
            }
            end_tag(out, "data");
        }
        PObj::Array(a) => {
            if a.is_empty() {
                empty_tag(out, depth, "array");
                return;
            }
            start_tag(out, depth, "array");
            out.push('\n');
            for o in a {
                ext(o, depth + 1, out);
            }
            tabs(out, depth);
            end_tag(out, "array");
        }
        PObj::Dict(d) => {
            if d.is_empty() {
                empty_tag(out, depth, "dict");
                return;
            }
            start_tag(out, depth, "dict");
            out.push('\n');
            for (k, v) in d {
                start_tag(out, depth + 1, "key");
                encoded(out, k);
                end_tag(out, "key");
                ext(v, depth + 1, out);
            }
            tabs(out, depth);
            end_tag(out, "dict");
        }
    }
}

/// xbps_dictionary_externalize(): header + `<plist version="1.0">` + object + `</plist>`.
pub fn externalize(obj: &PObj) -> String {
    let mut out = String::from(HEADER);
    start_tag(&mut out, 0, "plist version=\"1.0\"");
    out.push('\n');
    ext(obj, 0, &mut out);
    end_tag(&mut out, "plist");
    out
}

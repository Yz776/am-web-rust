// Minimal XML reader — port of src/engine/xml.ts
// Works in browser and Node without DOM.

use std::collections::HashMap;
use crate::types::*;

/// A node in the parsed XML tree.
#[derive(Debug, Clone)]
pub struct XmlNode {
    pub tag: String,
    pub attributes: HashMap<String, String>,
    pub children: Vec<XmlNode>,
    pub text: String,
}

const ENTITIES: &[(&str, char)] = &[
    ("amp;", '&'), ("lt;", '<'), ("gt;", '>'),
    ("quot;", '"'), ("apos;", '\''),
];

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'&' { out.push(bytes[i] as char); i += 1; continue; }
        let rest = &input[i+1..];
        let matched = ENTITIES.iter().find(|(name, _)| rest.starts_with(name));
        if let Some((_, ch)) = matched {
            out.push(*ch);
            i += 1 + matched.unwrap().0.len();
        } else if rest.starts_with("#x") || rest.starts_with("#X") {
            let hex: String = rest[2..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            if let Ok(code) = u32::from_str_radix(&hex, 16) {
                if let Some(ch) = char::from_u32(code) { out.push(ch); }
            }
            i += 2 + hex.len();
        } else if rest.starts_with('#') {
            let dec: String = rest[1..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(code) = dec.parse::<u32>() {
                if let Some(ch) = char::from_u32(code) { out.push(ch); }
            }
            i += 1 + dec.len();
        } else {
            out.push('&'); i += 1;
        }
    }
    out
}

fn skip_ws(s: &[u8], pos: &mut usize) {
    while *pos < s.len() && s[*pos].is_ascii_whitespace() { *pos += 1; }
}

fn read_name(s: &[u8], pos: &mut usize) -> String {
    let start = *pos;
    while *pos < s.len() && (s[*pos].is_ascii_alphanumeric() || matches!(s[*pos], b'_'|b'.'|b':'|b'-')) {
        *pos += 1;
    }
    std::str::from_utf8(&s[start..*pos]).unwrap_or("").to_string()
}

fn read_attrs(s: &[u8], pos: &mut usize) -> HashMap<String, String> {
    let mut map = HashMap::default();
    loop {
        skip_ws(s, pos);
        if *pos >= s.len() || s[*pos] == b'>' || s[*pos] == b'/' || s[*pos] == b'?' { break; }
        let name = read_name(s, pos);
        if name.is_empty() { *pos += 1; continue; }
        skip_ws(s, pos);
        if *pos < s.len() && s[*pos] == b'=' {
            *pos += 1;
            skip_ws(s, pos);
            let val = if *pos < s.len() && s[*pos] == b'"' {
                *pos += 1;
                let start = *pos;
                while *pos < s.len() && s[*pos] != b'"' { *pos += 1; }
                let end = *pos;  // snapshot before skipping the closing quote
                if *pos < s.len() { *pos += 1; }  // skip past closing quote
                decode_entities(&String::from_utf8_lossy(&s[start..end]))
            } else {
                let start = *pos;
                while *pos < s.len() && !s[*pos].is_ascii_whitespace() && s[*pos] != b'>' { *pos += 1; }
                String::from_utf8_lossy(&s[start..*pos]).into_owned()
            };
            map.insert(name, val);
        } else {
            map.insert(name, String::new());
        }
    }
    map
}

/// Parse an XML document string into a root `XmlNode`.
pub fn parse_xml(source: &str) -> Result<XmlNode, String> {
    let s = source.as_bytes();
    let mut pos = 0usize;
    // Skip XML declaration like <?xml version="1.0"?>
    if s.len() > 5 && s[0..4] == [b'<', b'?', b'x', b'm'] {
        while pos < s.len() && s[pos] != b'>' { pos += 1; }
        if pos < s.len() { pos += 1; }
        skip_ws(s, &mut pos);
    }
    eprintln!("parse_xml: len={}, pos={}, first={:?}", s.len(), pos, s.get(pos).map(|&b| b as char));
    inner_parse(s, &mut pos)
}

fn inner_parse(s: &[u8], pos: &mut usize) -> Result<XmlNode, String> {
    skip_ws(s, pos);
    eprintln!("inner_parse: pos={}, len={}, byte={:?}", pos, s.len(), s.get(*pos).map(|&b| b as char));
    if *pos >= s.len() || s[*pos] != b'<' { return Err("expected '<'".into()); }
    *pos += 1;
    let tag = read_name(s, pos);
    if tag.is_empty() { return Err("empty tag".into()); }
    let attributes = read_attrs(s, pos);
    skip_ws(s, pos);
    // self-closing?
    if *pos < s.len() && s[*pos] == b'/' {
        *pos += 1;
        if *pos < s.len() && s[*pos] == b'>' { *pos += 1; }
        return Ok(XmlNode { tag, attributes, children: Vec::new(), text: String::new() });
    }
    if *pos < s.len() && s[*pos] == b'>' { *pos += 1; }
    let mut children = Vec::new();
    let mut text_parts = Vec::new();
    loop {
        skip_ws(s, pos);
        if *pos >= s.len() { return Err(format!("unclosed tag </{}>", tag)); }
        if s[*pos] == b'<' {
            // Don't consume '<' here — inner_parse handles it
            if *pos + 1 < s.len() && s[*pos + 1] == b'/' {
                *pos += 1; // skip '<'
                *pos += 1; // skip '/'
                let close = read_name(s, pos);
                skip_ws(s, pos);
                if *pos < s.len() && s[*pos] == b'>' { *pos += 1; }
                if close != tag { return Err(format!("mismatched tags: {} vs {}", tag, close)); }
                break;
            }
            match inner_parse(s, pos) {
                Ok(child) => children.push(child),
                Err(e) => return Err(e),
            }
        } else {
            let start = *pos;
            while *pos < s.len() && s[*pos] != b'<' { *pos += 1; }
            let txt = decode_entities(&String::from_utf8_lossy(&s[start..*pos]));
            if !txt.trim().is_empty() { text_parts.push(txt); }
        }
    }
    Ok(XmlNode { tag, attributes, children, text: text_parts.concat() })
}
impl XmlNode {
    pub fn attr(&self, name: &str) -> Option<String> {
        self.attributes.get(name).cloned()
    }
    pub fn num_attr(&self, name: &str, default: f32) -> f32 {
        self.attributes.get(name).and_then(|s| s.parse::<f32>().ok()).unwrap_or(default)
    }
    pub fn child_named(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.tag == name)
    }
    pub fn children_named(&self, name: &str) -> Vec<&XmlNode> {
        self.children.iter().filter(|c| c.tag == name).collect()
    }
}

// Minimal XML reader — port of src/engine/xml.ts
use std::collections::HashMap;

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
    let b = input.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'&' {
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        let rest = &input[i + 1..];
        if let Some((_, ch)) = ENTITIES.iter().find(|(n, _)| rest.starts_with(n)) {
            out.push(*ch);
            i += 1 + ch.len_utf8();
        } else if rest.starts_with("#x") || rest.starts_with("#X") {
            let h: String = rest[2..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            if let Ok(code) = u32::from_str_radix(&h, 16) {
                if let Some(ch) = char::from_u32(code) {
                    out.push(ch);
                }
            }
            i += 2 + h.len();
        } else if rest.starts_with('#') {
            let d: String = rest[1..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(code) = d.parse::<u32>() {
                if let Some(ch) = char::from_u32(code) {
                    out.push(ch);
                }
            }
            i += 1 + d.len();
        } else {
            out.push('&');
            i += 1;
        }
    }
    out
}

fn skip_ws(s: &[u8], p: &mut usize) {
    while *p < s.len() && s[*p].is_ascii_whitespace() {
        *p += 1;
    }
}

fn read_name(s: &[u8], p: &mut usize) -> String {
    let st = *p;
    while *p < s.len() && (s[*p].is_ascii_alphanumeric() || matches!(s[*p], b'_' | b'.' | b':' | b'-')) {
        *p += 1;
    }
    std::str::from_utf8(&s[st..*p]).unwrap_or("").to_string()
}

fn read_attrs(s: &[u8], p: &mut usize) -> HashMap<String, String> {
    let mut map = HashMap::default();
    loop {
        skip_ws(s, p);
        if *p >= s.len() || s[*p] == b'>' || s[*p] == b'/' || s[*p] == b'?' {
            break;
        }
        let name = read_name(s, p);
        if name.is_empty() {
            *p += 1;
            continue;
        }
        skip_ws(s, p);
        if *p < s.len() && s[*p] == b'=' {
            *p += 1;
            skip_ws(s, p);
            let val = if *p < s.len() && s[*p] == b'"' {
                *p += 1;
                let st = *p;
                while *p < s.len() && s[*p] != b'"' {
                    *p += 1;
                }
                let end = *p;  // end points AT the closing quote
                if *p < s.len() {
                    *p += 1;  // consume closing quote
                }
                decode_entities(&String::from_utf8_lossy(&s[st..end]))
            } else {
                let st = *p;
                while *p < s.len() && !s[*p].is_ascii_whitespace() && s[*p] != b'>' {
                    *p += 1;
                }
                decode_entities(&String::from_utf8_lossy(&s[st..*p]))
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

    // Skip optional <?xml ... ?> declaration
    if s.len() > 5 && s[0..4] == [b'<', b'?', b'x', b'm'] {
        while pos < s.len() && s[pos] != b'>' {
            pos += 1;
        }
        if pos < s.len() {
            pos += 1;
        }
        skip_ws(s, &mut pos);
    }

    // Skip any leading whitespace
    skip_ws(s, &mut pos);

    // The first non-whitespace character must be '<'
    if pos >= s.len() {
        return Err("XML document is empty".into());
    }
    if s[pos] != b'<' {
        return Err(format!("expected '<' at position {}, got byte {:?}", pos, s[pos]));
    }

    inner_parse(s, &mut pos)
}

fn inner_parse(s: &[u8], pos: &mut usize) -> Result<XmlNode, String> {
    // pos should point at '<' here
    if *pos >= s.len() {
        return Err(format!("unexpected EOF at pos {}", pos));
    }
    if s[*pos] != b'<' {
        return Err(format!("expected '<' at pos {}, got {:?}", *pos, s[*pos] as char));
    }
    *pos += 1; // consume '<'

    let tag = read_name(s, pos);
    if tag.is_empty() {
        return Err("empty tag name".into());
    }

    let attrs = read_attrs(s, pos);
    skip_ws(s, pos);

    // Self-closing tag: <tag ... />
    if *pos < s.len() && s[*pos] == b'/' {
        *pos += 1;
        if *pos < s.len() && s[*pos] == b'>' {
            *pos += 1;
        }
        return Ok(XmlNode {
            tag,
            attributes: attrs,
            children: Vec::new(),
            text: String::new(),
        });
    }

    // Opening tag: <tag ...>
    if *pos < s.len() && s[*pos] == b'>' {
        *pos += 1;
    } else {
        return Err(format!("expected '>' after tag '{}'", tag));
    }

    // Read children until </tag>
    let mut children = Vec::new();
    let mut texts = Vec::new();

    loop {
        skip_ws(s, pos);
        if *pos >= s.len() {
            return Err(format!("unclosed tag </{}>", tag));
        }

        if s[*pos] == b'<' {
            *pos += 1; // consume '<'

            // Closing tag
            if *pos < s.len() && s[*pos] == b'/' {
                *pos += 1;
                let close = read_name(s, pos);
                skip_ws(s, pos);
                if *pos < s.len() && s[*pos] == b'>' {
                    *pos += 1;
                }
                if close != tag {
                    return Err(format!("mismatched tags: </{}> expected </{}>", close, tag));
                }
                break;
            }

            // Child element — rewind '<' so inner_parse sees it
            *pos -= 1;
            match inner_parse(s, pos) {
                Ok(c) => children.push(c),
                Err(e) => return Err(e),
            }
        } else {
            // Text content
            let st = *pos;
            while *pos < s.len() && s[*pos] != b'<' {
                *pos += 1;
            }
            let txt = decode_entities(&String::from_utf8_lossy(&s[st..*pos]));
            if !txt.trim().is_empty() {
                texts.push(txt);
            }
        }
    }

    Ok(XmlNode {
        tag,
        attributes: attrs,
        children,
        text: texts.concat(),
    })
}

impl XmlNode {
    #[inline]
    pub fn attr(&self, n: &str) -> Option<String> {
        self.attributes.get(n).cloned()
    }

    #[inline]
    pub fn f32_attr(&self, n: &str, d: f32) -> f32 {
        self.attributes.get(n)
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(d)
    }

    #[inline]
    pub fn child_named(&self, n: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.tag == n)
    }

    #[inline]
    pub fn children_named(&self, n: &str) -> Vec<&XmlNode> {
        self.children.iter().filter(|c| c.tag == n).collect()
    }
}
//! A small, namespace-aware XML reader for WebDAV replies (RFC 4918 §14
//! `multistatus`, RFC 4791 CalDAV): enough to read what a CalDAV server
//! answers to PROPFIND and REPORT, and nothing more.
//!
//! Every element is named by its namespace URI and local name, never by its
//! prefix (iCloud declares `xmlns='DAV:'` on each element, other servers use
//! `d:` or `D:`). A DOCTYPE is refused outright, so no entity can be defined
//! or expanded (no XXE, no "billion laughs"); only the five predefined
//! entities and character references are decoded. Depth and size are
//! bounded. Pure: tested here and through `icloud`.

/// The DAV: namespace (RFC 4918).
pub const DAV: &str = "DAV:";
/// CalDAV's namespace (RFC 4791 §4, the "C:" of its examples).
pub const CALDAV: &str = "urn:ietf:params:xml:ns:caldav";
/// CardDAV's namespace (RFC 6352 §10.1, the "C:" of its examples).
pub const CARDDAV: &str = "urn:ietf:params:xml:ns:carddav";
/// Apple's iCal namespace (`calendar-color`, `calendar-order`).
pub const APPLE_ICAL: &str = "http://apple.com/ns/ical/";

/// Deeper than this is not a WebDAV reply.
const MAX_DEPTH: usize = 64;
/// More elements than this is not a reply ASTRA asked for.
const MAX_ELEMENTS: usize = 200_000;

/// One element: its namespace and local name, its children, and its text
/// (the character data and CDATA directly inside it, joined).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    pub ns: String,
    pub name: String,
    pub children: Vec<Element>,
    pub text: String,
}

impl Element {
    pub fn is(&self, ns: &str, name: &str) -> bool {
        self.ns == ns && self.name == name
    }

    /// The first child named so.
    pub fn child(&self, ns: &str, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.is(ns, name))
    }

    /// Every child named so.
    pub fn all<'a>(&'a self, ns: &'a str, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.is(ns, name))
    }

    /// The text, trimmed.
    pub fn trimmed(&self) -> &str {
        self.text.trim()
    }
}

/// Parses a document into its root element; `None` for anything that is not
/// well-formed enough to trust (unbalanced tags, a DOCTYPE, too deep).
pub fn parse(input: &str) -> Option<Element> {
    let s = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut stack: Vec<Element> = Vec::new();
    // Prefix → URI declared on each open element (and the default, prefix "").
    let mut scopes: Vec<Vec<(String, String)>> = Vec::new();
    let mut root: Option<Element> = None;
    let mut count = 0usize;
    let mut i = 0usize;
    let b = s.as_bytes();
    while i < b.len() {
        if b[i] != b'<' {
            let end = s[i..].find('<').map_or(s.len(), |n| i + n);
            let text = &s[i..end];
            match stack.last_mut() {
                Some(top) => top.text.push_str(&decode(text)?),
                // Only white space may stand outside the root.
                None if text.trim().is_empty() => {}
                None => return None,
            }
            i = end;
            continue;
        }
        let rest = &s[i..];
        if let Some(r) = rest.strip_prefix("<?") {
            i += 2 + r.find("?>")? + 2;
        } else if let Some(r) = rest.strip_prefix("<!--") {
            i += 4 + r.find("-->")? + 3;
        } else if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let n = r.find("]]>")?;
            stack.last_mut()?.text.push_str(&r[..n]);
            i += 9 + n + 3;
        } else if rest.starts_with("<!") {
            // DOCTYPE (or anything else declared): never.
            return None;
        } else if let Some(r) = rest.strip_prefix("</") {
            let n = r.find('>')?;
            let qname = r[..n].trim();
            let el = stack.pop()?;
            let scope = scopes.pop()?;
            let (prefix, local) = split(qname);
            if local != el.name || lookup(&scopes, &scope, prefix)? != el.ns {
                return None;
            }
            match stack.last_mut() {
                Some(parent) => parent.children.push(el),
                None if root.is_none() => root = Some(el),
                None => return None,
            }
            i += 2 + n + 1;
        } else {
            let (tag, empty, len) = tag(&rest[1..])?;
            count += 1;
            if count > MAX_ELEMENTS || stack.len() >= MAX_DEPTH || (stack.is_empty() && root.is_some()) {
                return None;
            }
            let (qname, attrs) = tag;
            let mut scope = Vec::new();
            for (k, v) in &attrs {
                if *k == "xmlns" {
                    scope.push((String::new(), v.clone()));
                } else if let Some(p) = k.strip_prefix("xmlns:") {
                    scope.push((p.to_string(), v.clone()));
                }
            }
            let (prefix, local) = split(&qname);
            let ns = lookup(&scopes, &scope, prefix)?;
            let mut el = Element {
                ns,
                name: local.to_string(),
                children: Vec::new(),
                text: String::new(),
            };
            // Attributes other than namespace declarations (CalDAV's
            // `<comp name="VEVENT"/>`) are kept as children with no
            // namespace named "@name" (see [`attr`]).
            for (k, v) in attrs {
                if k != "xmlns" && !k.starts_with("xmlns:") {
                    el.children.push(Element {
                        ns: String::new(),
                        name: format!("@{k}"),
                        children: Vec::new(),
                        text: v,
                    });
                }
            }
            if empty {
                match stack.last_mut() {
                    Some(parent) => parent.children.push(el),
                    None => root = Some(el),
                }
            } else {
                stack.push(el);
                scopes.push(scope);
            }
            i += 1 + len;
        }
    }
    if !stack.is_empty() {
        return None;
    }
    root
}

/// An attribute's value (`attr(el, "name")`), when the element has it.
pub fn attr<'a>(el: &'a Element, name: &str) -> Option<&'a str> {
    el.children
        .iter()
        .find(|c| c.ns.is_empty() && c.name.strip_prefix('@') == Some(name))
        .map(|c| c.text.as_str())
}

/// `prefix:local` → (prefix, local); no colon → ("", name).
fn split(qname: &str) -> (&str, &str) {
    qname.split_once(':').unwrap_or(("", qname))
}

/// The URI a prefix stands for: the element's own declarations first, then
/// its ancestors'. An undeclared default namespace is "" (no namespace); an
/// undeclared prefix is an error (except `xml`).
fn lookup(scopes: &[Vec<(String, String)>], own: &[(String, String)], prefix: &str) -> Option<String> {
    if prefix == "xml" {
        return Some("http://www.w3.org/XML/1998/namespace".into());
    }
    let found = own
        .iter()
        .rev()
        .chain(scopes.iter().rev().flat_map(|s| s.iter().rev()))
        .find(|(p, _)| p == prefix)
        .map(|(_, uri)| uri.clone());
    match found {
        Some(uri) => Some(uri),
        None if prefix.is_empty() => Some(String::new()),
        None => None,
    }
}

type Tag = ((String, Vec<(String, String)>), bool, usize);

/// Reads a start tag after its `<`: its name, attributes, whether it closes
/// itself, and how many bytes it took (up to and including `>`).
fn tag(s: &str) -> Option<Tag> {
    let b = s.as_bytes();
    let name_end = s
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .filter(|&n| n > 0)?;
    let name = s[..name_end].to_string();
    let mut i = name_end;
    let mut attrs = Vec::new();
    loop {
        while i < b.len() && (b[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        match b.get(i)? {
            b'>' => return Some(((name, attrs), false, i + 1)),
            b'/' if b.get(i + 1) == Some(&b'>') => return Some(((name, attrs), true, i + 2)),
            _ => {}
        }
        let eq = s[i..].find('=')? + i;
        let key = s[i..eq].trim().to_string();
        if key.is_empty() || key.contains(|c: char| c.is_whitespace() || c == '>' || c == '<') {
            return None;
        }
        i = eq + 1;
        while i < b.len() && (b[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        let quote = *b.get(i)?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        let close = s[i + 1..].find(quote as char)? + i + 1;
        let value = &s[i + 1..close];
        if value.contains('<') {
            return None;
        }
        attrs.push((key, decode(value)?));
        i = close + 1;
    }
}

/// The predefined entities and character references; any other `&` is an
/// error (no entity is ever defined here).
fn decode(text: &str) -> Option<String> {
    if !text.contains('&') {
        return Some(text.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after.find(';').filter(|&n| n <= 10)?;
        let name = &after[..end];
        let ch = match name {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let n = if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16).ok()?
                } else {
                    name.strip_prefix('#')?.parse().ok()?
                };
                char::from_u32(n)?
            }
        };
        out.push(ch);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_namespaces_not_prefixes() {
        let a = parse(r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/a/</d:href></d:response></d:multistatus>"#).unwrap();
        let b = parse("<multistatus xmlns='DAV:'><response><href xmlns='DAV:'>/a/</href></response></multistatus>").unwrap();
        assert_eq!(a, b);
        assert!(a.is(DAV, "multistatus"));
        assert_eq!(a.child(DAV, "response").unwrap().child(DAV, "href").unwrap().trimmed(), "/a/");
    }

    #[test]
    fn a_default_namespace_inside_another() {
        let x = parse(
            "<multistatus xmlns='DAV:'><prop><calendar-home-set xmlns='urn:ietf:params:xml:ns:caldav'>\
             <href xmlns='DAV:'>https://p1-caldav.icloud.com/1/calendars/</href></calendar-home-set></prop></multistatus>",
        )
        .unwrap();
        let home = x.child(DAV, "prop").unwrap().child(CALDAV, "calendar-home-set").unwrap();
        assert_eq!(
            home.child(DAV, "href").unwrap().trimmed(),
            "https://p1-caldav.icloud.com/1/calendars/"
        );
    }

    #[test]
    fn text_entities_cdata_and_attributes() {
        let x = parse("<?xml version='1.0'?><!-- hi --><a xmlns='x'>A &amp; B&#13;&#x0A;<b n=\"VEVENT\"/><![CDATA[<raw>&]]></a>")
            .unwrap();
        assert_eq!(x.text, "A & B\r\n<raw>&");
        assert_eq!(attr(x.child("x", "b").unwrap(), "n"), Some("VEVENT"));
    }

    #[test]
    fn refuses_what_is_not_safe_or_well_formed() {
        for bad in [
            "<!DOCTYPE a [<!ENTITY x 'y'>]><a>&x;</a>",
            "<a>&x;</a>",
            "<a><b></a></b>",
            "<a>",
            "<p:a>undeclared</p:a>",
            "<a/><b/>",
            "text<a/>",
            "<a b=c/>",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
        let deep = "<a>".repeat(100) + &"</a>".repeat(100);
        assert!(parse(&deep).is_none());
    }
}

//! Lenient, lossless XML for Stormworks files.
//!
//! The game writes XML that strict parsers reject: attribute names that start with a digit
//! (`00="1"`) and raw newlines inside attribute values (Lua scripts). This DOM keeps every byte:
//! attribute values are stored raw (entities undecoded), along with the whitespace around
//! attributes, so `parse(s)?.to_string() == s` for any file the game writes.

use std::fmt::{self, Write as _};

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    /// Character data, raw (entities undecoded).
    Text(String),
    /// `<!-- ... -->`, inner text.
    Comment(String),
    /// `<? ... ?>` or `<! ... >`, full raw markup.
    Markup(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attr {
    pub name: String,
    /// Raw value between the quotes, entities undecoded.
    pub raw: String,
    /// Whitespace before the name.
    pub pre: String,
    /// Everything between the name and the opening quote, normally `=`.
    pub eq: String,
    pub quote: char,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<Attr>,
    pub children: Vec<Node>,
    /// Written as `<x/>` when it has no children.
    pub self_closing: bool,
    /// Whitespace before `>` or `/>` in the start tag.
    pub tail: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    /// Nodes before the root element (declaration, comments, whitespace).
    pub prolog: Vec<Node>,
    pub root: Element,
    /// Nodes after the root element.
    pub epilog: Vec<Node>,
}

#[derive(Debug, thiserror::Error)]
#[error("XML error at line {line}, column {col}: {msg}")]
pub struct Error {
    pub line: usize,
    pub col: usize,
    pub msg: String,
}

// ---------------------------------------------------------------- entities

pub fn unescape(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Escapes an attribute value for the given quote, the way the game does: `&`, `<`, `>` and
/// the quote character become entities, newlines stay raw.
pub fn escape_attr_q(v: &str, quote: char) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quote == '"' => out.push_str("&quot;"),
            '\'' if quote == '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn escape_attr(v: &str) -> String {
    escape_attr_q(v, '"')
}

/// The game quotes with `'` when the value contains `"` (Lua strings) and no `'`.
pub fn quote_for(v: &str) -> char {
    if v.contains('"') && !v.contains('\'') { '\'' } else { '"' }
}

fn new_attr(name: &str, value: &str) -> Attr {
    let quote = quote_for(value);
    Attr { name: name.into(), raw: escape_attr_q(value, quote), pre: " ".into(), eq: "=".into(), quote }
}

pub fn escape_text(v: &str) -> String {
    v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// ---------------------------------------------------------------- element API

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Element { name: name.into(), self_closing: true, ..Default::default() }
    }

    /// Decoded attribute value.
    pub fn attr(&self, name: &str) -> Option<String> {
        self.attrs.iter().find(|a| a.name == name).map(|a| unescape(&a.raw))
    }

    pub fn attr_raw(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.name == name).map(|a| a.raw.as_str())
    }

    pub fn attr_f64(&self, name: &str) -> Option<f64> {
        self.attr_raw(name).and_then(|v| v.trim().parse().ok())
    }

    pub fn attr_i64(&self, name: &str) -> Option<i64> {
        self.attr_raw(name).and_then(|v| {
            let v = v.trim();
            v.parse().ok().or_else(|| v.parse::<f64>().ok().map(|f| f as i64))
        })
    }

    /// Sets (or adds at the end) an attribute; `value` is escaped.
    pub fn set_attr(&mut self, name: &str, value: impl AsRef<str>) {
        let na = new_attr(name, value.as_ref());
        if let Some(a) = self.attrs.iter_mut().find(|a| a.name == name) {
            a.raw = na.raw;
            a.quote = na.quote;
        } else {
            self.attrs.push(na);
        }
    }

    /// Appends an attribute even if one with that name exists (the game writes duplicates).
    pub fn push_attr(&mut self, name: &str, value: impl AsRef<str>) {
        self.attrs.push(new_attr(name, value.as_ref()));
    }

    pub fn with_attr(mut self, name: &str, value: impl AsRef<str>) -> Self {
        self.set_attr(name, value);
        self
    }

    pub fn remove_attr(&mut self, name: &str) {
        self.attrs.retain(|a| a.name != name);
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.elements_mut().find(|e| e.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.elements().filter(move |e| e.name == name)
    }

    /// Path lookup: `el.path(&["a", "b"])` finds the first `a/b`.
    pub fn path(&self, names: &[&str]) -> Option<&Element> {
        let mut cur = self;
        for n in names {
            cur = cur.child(n)?;
        }
        Some(cur)
    }

    pub fn push(&mut self, child: Element) -> &mut Element {
        self.self_closing = false;
        self.children.push(Node::Element(child));
        match self.children.last_mut() {
            Some(Node::Element(e)) => e,
            _ => unreachable!(),
        }
    }

    /// Replaces the first child element with the same name, or appends.
    pub fn set_child(&mut self, child: Element) {
        let pos = self.children.iter().position(|n| matches!(n, Node::Element(e) if e.name == child.name));
        match pos {
            Some(i) => self.children[i] = Node::Element(child),
            None => {
                self.push(child);
            }
        }
    }

    /// Concatenated decoded text of direct text children.
    pub fn text(&self) -> String {
        let mut s = String::new();
        for n in &self.children {
            if let Node::Text(t) = n {
                s.push_str(&unescape(t));
            }
        }
        s
    }

    fn write_to(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for a in &self.attrs {
            out.push_str(&a.pre);
            out.push_str(&a.name);
            out.push_str(&a.eq);
            out.push(a.quote);
            out.push_str(&a.raw);
            out.push(a.quote);
        }
        out.push_str(&self.tail);
        if self.children.is_empty() && self.self_closing {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for c in &self.children {
            c.write_to(out);
        }
        let _ = write!(out, "</{}>", self.name);
    }
}

impl Node {
    fn write_to(&self, out: &mut String) {
        match self {
            Node::Element(e) => e.write_to(out),
            Node::Text(t) => out.push_str(t),
            Node::Comment(c) => {
                out.push_str("<!--");
                out.push_str(c);
                out.push_str("-->");
            }
            Node::Markup(m) => out.push_str(m),
        }
    }
}

impl fmt::Display for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::new();
        self.write_to(&mut s);
        f.write_str(&s)
    }
}

impl fmt::Display for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::new();
        for n in &self.prolog {
            n.write_to(&mut s);
        }
        self.root.write_to(&mut s);
        for n in &self.epilog {
            n.write_to(&mut s);
        }
        f.write_str(&s)
    }
}

// ---------------------------------------------------------------- parser

struct Parser<'a> {
    s: &'a str,
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn err(&self, msg: impl Into<String>) -> Error {
        let before = &self.s[..self.i.min(self.s.len())];
        let line = before.matches('\n').count() + 1;
        let col = before.len() - before.rfind('\n').map(|p| p + 1).unwrap_or(0) + 1;
        Error { line, col, msg: msg.into() }
    }

    fn starts(&self, p: &str) -> bool {
        self.b[self.i..].starts_with(p.as_bytes())
    }

    fn take_until(&mut self, end: &str) -> Result<&'a str, Error> {
        match self.s[self.i..].find(end) {
            Some(off) => {
                let r = &self.s[self.i..self.i + off];
                self.i += off + end.len();
                Ok(r)
            }
            None => Err(self.err(format!("missing `{end}`"))),
        }
    }

    fn ws(&mut self) -> &'a str {
        let st = self.i;
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
        &self.s[st..self.i]
    }

    fn name(&mut self) -> Result<&'a str, Error> {
        let st = self.i;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c.is_ascii_whitespace() || matches!(c, b'=' | b'>' | b'/' | b'<' | b'"' | b'\'') {
                break;
            }
            self.i += 1;
        }
        if st == self.i {
            return Err(self.err("expected a name"));
        }
        Ok(&self.s[st..self.i])
    }

    /// Parses nodes until `</` (or end of input when `top`).
    fn nodes(&mut self, top: bool) -> Result<Vec<Node>, Error> {
        let mut out = Vec::new();
        loop {
            if self.i >= self.b.len() {
                if top {
                    return Ok(out);
                }
                return Err(self.err("unexpected end of input"));
            }
            if self.starts("</") {
                if top {
                    return Err(self.err("unexpected closing tag"));
                }
                return Ok(out);
            }
            if self.starts("<!--") {
                self.i += 4;
                out.push(Node::Comment(self.take_until("-->")?.to_string()));
            } else if self.starts("<?") || self.starts("<!") {
                let st = self.i;
                let end = if self.starts("<?") { "?>" } else { ">" };
                self.i += 2;
                self.take_until(end)?;
                out.push(Node::Markup(self.s[st..self.i].to_string()));
            } else if self.starts("<") {
                out.push(Node::Element(self.element()?));
            } else {
                let st = self.i;
                while self.i < self.b.len() && self.b[self.i] != b'<' {
                    self.i += 1;
                }
                out.push(Node::Text(self.s[st..self.i].to_string()));
            }
        }
    }

    fn element(&mut self) -> Result<Element, Error> {
        self.i += 1; // <
        let name = self.name()?.to_string();
        let mut el = Element { name, ..Default::default() };
        loop {
            let pre = self.ws();
            if self.starts("/>") {
                el.tail = pre.to_string();
                el.self_closing = true;
                self.i += 2;
                return Ok(el);
            }
            if self.starts(">") {
                el.tail = pre.to_string();
                self.i += 1;
                break;
            }
            if pre.is_empty() && !el.attrs.is_empty() {
                return Err(self.err("expected whitespace between attributes"));
            }
            let an = self.name()?.to_string();
            let st = self.i;
            self.ws();
            if !self.starts("=") {
                return Err(self.err(format!("expected `=` after attribute `{an}`")));
            }
            self.i += 1;
            self.ws();
            let eq = self.s[st..self.i].to_string();
            let q = *self.b.get(self.i).ok_or_else(|| self.err("unexpected end of input"))?;
            if q != b'"' && q != b'\'' {
                return Err(self.err("expected a quoted attribute value"));
            }
            self.i += 1;
            let quote = q as char;
            let raw = self.take_until(if q == b'"' { "\"" } else { "'" })?.to_string();
            el.attrs.push(Attr { name: an, raw, pre: pre.to_string(), eq, quote });
        }
        el.children = self.nodes(false)?;
        self.i += 2; // </
        let close = self.name()?;
        if close != el.name {
            return Err(self.err(format!("closing tag `{close}` does not match `{}`", el.name)));
        }
        self.ws();
        if !self.starts(">") {
            return Err(self.err("expected `>`"));
        }
        self.i += 1;
        Ok(el)
    }
}

pub fn parse(s: &str) -> Result<Document, Error> {
    let s = s.strip_prefix('\u{feff}').unwrap_or(s);
    let mut p = Parser { s, b: s.as_bytes(), i: 0 };
    let nodes = p.nodes(true)?;
    let mut doc = Document::default();
    let mut seen_root = false;
    for n in nodes {
        match n {
            Node::Element(e) if !seen_root => {
                doc.root = e;
                seen_root = true;
            }
            Node::Element(_) => return Err(Error { line: 0, col: 0, msg: "more than one root element".into() }),
            other if seen_root => doc.epilog.push(other),
            other => doc.prolog.push(other),
        }
    }
    if !seen_root {
        return Err(Error { line: 0, col: 0, msg: "no root element".into() });
    }
    Ok(doc)
}

impl Document {
    /// A new document with the game's usual declaration.
    pub fn new(root: Element) -> Self {
        Document {
            prolog: vec![Node::Markup(r#"<?xml version="1.0" encoding="UTF-8"?>"#.into())],
            root,
            epilog: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_quirks() {
        let s = "<?xml version=\"1.0\"?>\n<a x=\"1\"  00=\"2\" s=\"l1\nl2 &amp; &quot;q&quot;\">\n\t<b/><c k = '3' ></c><!-- hi -->t&lt;</a>\n";
        let d = parse(s).unwrap();
        assert_eq!(d.to_string(), s);
        assert_eq!(d.root.attr("s").unwrap(), "l1\nl2 & \"q\"");
        assert_eq!(d.root.attr("00").unwrap(), "2");
        assert_eq!(d.root.child("c").unwrap().attr_i64("k"), Some(3));
    }

    #[test]
    fn set_attr_escapes() {
        let mut e = Element::new("x");
        e.set_attr("v", "a<b & \"c\"\nd");
        assert_eq!(e.to_string(), "<x v='a&lt;b &amp; \"c\"\nd'/>");
        assert_eq!(e.attr("v").unwrap(), "a<b & \"c\"\nd");
    }
}

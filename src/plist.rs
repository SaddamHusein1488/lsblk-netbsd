//! Минимальный парсер XML plist (externalize у proplib) — для DIOCGDISKINFO.
#![allow(dead_code)]

#[derive(Debug, Clone)]
pub enum P {
    Dict(Vec<(String, P)>),
    Arr(Vec<P>),
    Str(String),
    Num(i64),
    Bool(bool),
    Other,
}

impl P {
    pub fn parse(buf: &[u8]) -> Option<P> {
        let s = String::from_utf8_lossy(buf);
        let mut x = X { s: s.as_bytes(), i: 0 };
        x.prolog();
        x.value()
    }

    pub fn flatten(&self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        self.flat("", &mut v);
        v
    }
    fn flat(&self, p: &str, out: &mut Vec<(String, String)>) {
        match self {
            P::Dict(d) => for (k, v) in d {
                let np = if p.is_empty() { k.clone() } else { format!("{p}.{k}") };
                v.flat(&np, out);
            },
            P::Arr(a) => for (i, v) in a.iter().enumerate() { v.flat(&format!("{p}[{i}]"), out); },
            P::Str(s) => out.push((p.into(), s.clone())),
            P::Num(n) => out.push((p.into(), n.to_string())),
            P::Bool(b) => out.push((p.into(), b.to_string())),
            P::Other => {}
        }
    }
    pub fn num_at(&self, flat: &[(String, String)], suffix: &str) -> Option<u64> {
        flat.iter().find(|(k, _)| k == suffix || k.ends_with(&format!(".{suffix}")))
            .and_then(|(_, v)| v.parse::<u64>().ok())
    }
    pub fn str_at(&self, flat: &[(String, String)], key: &str) -> Option<String> {
        flat.iter().find(|(k, _)| k.rsplit('.').next() == Some(key))
            .map(|(_, v)| v.clone()).filter(|s| !s.is_empty())
    }
}

struct X<'a> { s: &'a [u8], i: usize }

impl<'a> X<'a> {
    fn starts(&self, t: &str) -> bool { self.s[self.i..].starts_with(t.as_bytes()) }
    fn until(&mut self, t: &str) {
        match find(&self.s[self.i..], t.as_bytes()) {
            Some(p) => self.i += p + t.len(),
            None => self.i = self.s.len(),
        }
    }
    fn trivia(&mut self) {
        loop {
            while self.i < self.s.len() && (self.s[self.i] as char).is_ascii_whitespace() { self.i += 1; }
            if self.starts("<!--") { self.until("-->"); } else { break; }
        }
    }
    fn prolog(&mut self) {
        loop {
            self.trivia();
            if self.starts("<?") { self.until("?>"); }
            else if self.starts("<!") { self.until(">"); }
            else { break; }
        }
        if self.starts("<plist") { self.until(">"); }
    }
    fn open(&mut self) -> Option<(String, bool)> {
        self.trivia();
        if !self.starts("<") || self.starts("</") { return None; }
        self.i += 1;
        let st = self.i;
        while self.i < self.s.len() {
            let c = self.s[self.i] as char;
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' { self.i += 1; } else { break; }
        }
        let name = String::from_utf8_lossy(&self.s[st..self.i]).into_owned();
        let mut quote = 0u8;
        let mut prev_slash = false;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            self.i += 1;
            if quote != 0 { if c == quote { quote = 0; } continue; }
            match c {
                34 | 39 => quote = c,
                62 => return Some((name, prev_slash)),
                47 => prev_slash = true,
                _ if !(c as char).is_ascii_whitespace() => prev_slash = false,
                _ => {}
            }
        }
        None
    }
    fn text(&mut self, tag: &str) -> String {
        let close = format!("</{tag}>");
        let st = self.i;
        self.until(&close);
        let end = self.i.saturating_sub(close.len()).max(st);
        unescape(&String::from_utf8_lossy(&self.s[st..end]))
    }
    fn value(&mut self) -> Option<P> {
        let (tag, sc) = self.open()?;
        if sc {
            return Some(match tag.as_str() {
                "true" => P::Bool(true),
                "false" => P::Bool(false),
                "dict" => P::Dict(Vec::new()),
                "array" => P::Arr(Vec::new()),
                "string" => P::Str(String::new()),
                _ => P::Other,
            });
        }
        let close = format!("</{tag}>");
        let p = match tag.as_str() {
            "dict" => {
                let mut v = Vec::new();
                loop {
                    self.trivia();
                    if self.starts(&close) { self.i += close.len(); break; }
                    let (t, s) = self.open()?;
                    if t != "key" { return None; }
                    let key = if s { String::new() } else { self.text("key") };
                    v.push((key, self.value()?));
                }
                P::Dict(v)
            }
            "array" => {
                let mut v = Vec::new();
                loop {
                    self.trivia();
                    if self.starts(&close) { self.i += close.len(); break; }
                    v.push(self.value()?);
                }
                P::Arr(v)
            }
            "string" | "date" => P::Str(self.text(&tag)),
            "integer" => P::Num(self.text(&tag).trim().parse().unwrap_or(0)),
            "real" => P::Str(self.text(&tag)),
            "true" | "false" => { self.until(&close); P::Bool(tag == "true") }
            _ => { self.until(&close); P::Other }
        };
        Some(p)
    }
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    if n.is_empty() || h.len() < n.len() { return None; }
    h.windows(n.len()).position(|w| w == n)
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '&' { out.push(c); continue; }
        let mut e = String::new();
        for c2 in it.by_ref() { if c2 == ';' { break; } e.push(c2); }
        match e.as_str() {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push(char::from(39u8)),
            x if x.starts_with("#x") || x.starts_with("#X") => {
                if let Ok(n) = u32::from_str_radix(&x[2..], 16) {
                    out.push(char::from_u32(n).unwrap_or(char::REPLACEMENT_CHARACTER));
                }
            }
            x if x.starts_with('#') => {
                if let Ok(n) = x[1..].parse::<u32>() {
                    out.push(char::from_u32(n).unwrap_or(char::REPLACEMENT_CHARACTER));
                }
            }
            _ => { out.push('&'); out.push_str(&e); out.push(';'); }
        }
    }
    out
}

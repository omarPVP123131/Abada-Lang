//! JSON mínimo (subconjunto RFC 8259, cero dependencias).
//!
//! Compartido por el LSP (M27) y el gestor de paquetes (M31): parser y
//! emisor propios — la misma decisión documentada de `--diag=json`.

// ─── JSON mínimo (subconjunto RFC 8259 suficiente para el protocolo) ────────

#[derive(Debug, Clone)]
pub enum Jv {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Jv>),
    Obj(Vec<(String, Jv)>),
}

impl Jv {
    pub fn get(&self, k: &str) -> Option<&Jv> {
        match self {
            Jv::Obj(o) => o.iter().find(|(kk, _)| kk == k).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Jv::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[Jv]> {
        match self {
            Jv::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Jv::Num(n) => Some(*n),
            _ => None,
        }
    }
}

pub fn jparse(s: &str) -> Option<Jv> {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let v = jval(&b, &mut i)?;
    jskip(&b, &mut i);
    if i == b.len() {
        Some(v)
    } else {
        None
    }
}

fn jskip(b: &[char], i: &mut usize) {
    while *i < b.len() && b[*i].is_whitespace() {
        *i += 1;
    }
}

fn jval(b: &[char], i: &mut usize) -> Option<Jv> {
    jskip(b, i);
    match *b.get(*i)? {
        '{' => {
            *i += 1;
            let mut items: Vec<(String, Jv)> = Vec::new();
            jskip(b, i);
            if b.get(*i) == Some(&'}') {
                *i += 1;
                return Some(Jv::Obj(items));
            }
            loop {
                jskip(b, i);
                let k = match jval(b, i)? {
                    Jv::Str(s) => s,
                    _ => return None,
                };
                jskip(b, i);
                if b.get(*i) != Some(&':') {
                    return None;
                }
                *i += 1;
                let v = jval(b, i)?;
                items.push((k, v));
                jskip(b, i);
                match b.get(*i) {
                    Some(',') => *i += 1,
                    Some('}') => {
                        *i += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(Jv::Obj(items))
        }
        '[' => {
            *i += 1;
            let mut items: Vec<Jv> = Vec::new();
            jskip(b, i);
            if b.get(*i) == Some(&']') {
                *i += 1;
                return Some(Jv::Arr(items));
            }
            loop {
                items.push(jval(b, i)?);
                jskip(b, i);
                match b.get(*i) {
                    Some(',') => *i += 1,
                    Some(']') => {
                        *i += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(Jv::Arr(items))
        }
        '"' => Some(Jv::Str(jstring(b, i)?)),
        't' => {
            let lit: String = b[*i..(*i + 4).min(b.len())].iter().collect();
            if lit == "true" {
                *i += 4;
                Some(Jv::Bool(true))
            } else {
                None
            }
        }
        'f' => {
            let lit: String = b[*i..(*i + 5).min(b.len())].iter().collect();
            if lit == "false" {
                *i += 5;
                Some(Jv::Bool(false))
            } else {
                None
            }
        }
        'n' => {
            let lit: String = b[*i..(*i + 4).min(b.len())].iter().collect();
            if lit == "null" {
                *i += 4;
                Some(Jv::Null)
            } else {
                None
            }
        }
        _ => {
            let start = *i;
            while *i < b.len() && (b[*i].is_ascii_digit() || matches!(b[*i], '-' | '+' | '.' | 'e' | 'E')) {
                *i += 1;
            }
            if *i == start {
                return None;
            }
            let s: String = b[start..*i].iter().collect();
            s.parse::<f64>().ok().map(Jv::Num)
        }
    }
}

fn jstring(b: &[char], i: &mut usize) -> Option<String> {
    // entra con b[*i] == '"'
    *i += 1;
    let mut out = String::new();
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            '"' => return Some(out),
            '\\' => {
                let e = *b.get(*i)?;
                *i += 1;
                match e {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'u' => {
                        let h: String = b.get(*i..*i + 4)?.iter().collect();
                        *i += 4;
                        let cp = u32::from_str_radix(&h, 16).ok()?;
                        if (0xD800..0xDC00).contains(&cp) {
                            // surrogate alta: exige el par baja \uXXXX
                            if b.get(*i) == Some(&'\\') && b.get(*i + 1) == Some(&'u') {
                                *i += 2;
                                let h2: String = b.get(*i..*i + 4)?.iter().collect();
                                *i += 4;
                                let lo = u32::from_str_radix(&h2, 16).ok()?;
                                let c = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                out.push(char::from_u32(c)?);
                            } else {
                                return None;
                            }
                        } else {
                            out.push(char::from_u32(cp)?);
                        }
                    }
                    _ => return None,
                }
            }
            _ => out.push(c),
        }
    }
}

pub fn jescape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn jrender(v: &Jv) -> String {
    match v {
        Jv::Null => "null".to_string(),
        Jv::Bool(b) => b.to_string(),
        Jv::Num(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 9e15 => {
            format!("{}", *n as i64)
        }
        Jv::Num(n) => format!("{}", n),
        Jv::Str(s) => format!("\"{}\"", jescape(s)),
        Jv::Arr(a) => format!("[{}]", a.iter().map(jrender).collect::<Vec<_>>().join(",")),
        Jv::Obj(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("\"{}\":{}", jescape(k), jrender(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}


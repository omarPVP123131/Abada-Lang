//! Lexer de Ábada v0.1 (RFC-0003 §2): tokens con spans, comentarios `--`,
//! literales decimales exactos (con `_` separador), operadores multi-carácter.
//!
//! Decisiones concretas:
//! * Un `.` seguido de dígito abre fracción decimal; `1..N` lexea como `1` `..` `N`.
//! * `.*` y `./` son tokens distintos de `.` `*` / `.` `/` (Hadamard).
//! * `->` (flecha de retorno) y `=>` (flecha de `case`) son tokens distintos.
//! * La mantisa se valida contra `i128`; overflow → E0102 con span.

use abada_domain::diag::{DiagCode, Diagnostic, Span};
use abada_lang::ast::LitNum;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kw {
    Module,
    Import,
    Unit,
    Type,
    Const,
    Function,
    /// M34: `property` — propiedad nombrada descargada por intervalos.
    Property,
    /// M34: `ensures` — cláusula de contrato en el encabezado de función.
    Ensures,
    Export,
    Var,
    Is,
    Begin,
    End,
    Let,
    For,
    In,
    Loop,
    While,
    If,
    Then,
    Elsif,
    Else,
    Case,
    When,
    Return,
    Where,
    And,
    Or,
    Not,
    True,
    False,
    /// RFC-0006 fase A: `all` — cuantificador universal acotado
    /// (enumeración exacta con presupuesto; la poda por dominio).
    All,
    /// RFC-0006 fase A: `exists` — cuantificador existencial acotado
    /// (el testigo exacto es el certificado).
    Exists,
}

impl Kw {
    fn from_str(s: &str) -> Option<Kw> {
        Some(match s {
            "module" => Kw::Module,
            "import" => Kw::Import,
            "unit" => Kw::Unit,
            "type" => Kw::Type,
            "const" => Kw::Const,
            "function" => Kw::Function,
            "property" => Kw::Property,
            "ensures" => Kw::Ensures,
            "export" => Kw::Export,
            "var" => Kw::Var,
            "is" => Kw::Is,
            "begin" => Kw::Begin,
            "end" => Kw::End,
            "let" => Kw::Let,
            "for" => Kw::For,
            "in" => Kw::In,
            "loop" => Kw::Loop,
            "while" => Kw::While,
            "if" => Kw::If,
            "then" => Kw::Then,
            "elsif" => Kw::Elsif,
            "else" => Kw::Else,
            "case" => Kw::Case,
            "when" => Kw::When,
            "return" => Kw::Return,
            "where" => Kw::Where,
            "and" => Kw::And,
            "or" => Kw::Or,
            "not" => Kw::Not,
            "true" => Kw::True,
            "false" => Kw::False,
            "all" => Kw::All,
            "exists" => Kw::Exists,
            _ => return None,
        })
    }

    pub fn display(&self) -> &'static str {
        match self {
            Kw::Module => "module",
            Kw::Import => "import",
            Kw::Unit => "unit",
            Kw::Type => "type",
            Kw::Const => "const",
            Kw::Function => "function",
            Kw::Property => "property",
            Kw::Ensures => "ensures",
            Kw::Export => "export",
            Kw::Var => "var",
            Kw::Is => "is",
            Kw::Begin => "begin",
            Kw::End => "end",
            Kw::Let => "let",
            Kw::For => "for",
            Kw::In => "in",
            Kw::Loop => "loop",
            Kw::While => "while",
            Kw::If => "if",
            Kw::Then => "then",
            Kw::Elsif => "elsif",
            Kw::Else => "else",
            Kw::Case => "case",
            Kw::When => "when",
            Kw::Return => "return",
            Kw::Where => "where",
            Kw::And => "and",
            Kw::Or => "or",
            Kw::Not => "not",
            Kw::True => "true",
            Kw::False => "false",
            Kw::All => "all",
            Kw::Exists => "exists",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Plus,
    Minus,
    Star,
    Slash,
    DotMul,
    DotDiv,
    Caret,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    DotDot,
    Assign,
    Question,
    ThinArrow,
    FatArrow,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Semi,
    Dot,
    Tick,
    Colon,
}

impl Op {
    pub fn display(&self) -> &'static str {
        match self {
            Op::Plus => "+",
            Op::Minus => "-",
            Op::Star => "*",
            Op::Slash => "/",
            Op::DotMul => ".*",
            Op::DotDiv => "./",
            Op::Caret => "^",
            Op::Eq => "=",
            Op::Ne => "/=",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::DotDot => "..",
            Op::Assign => ":=",
            Op::Question => "?",
            Op::ThinArrow => "->",
            Op::FatArrow => "=>",
            Op::LParen => "(",
            Op::RParen => ")",
            Op::LBracket => "[",
            Op::RBracket => "]",
            Op::Comma => ",",
            Op::Semi => ";",
            Op::Dot => ".",
            Op::Tick => "'",
            Op::Colon => ":",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    /// Literal de cadena `"…"` (M12, O-5): escapes `\"`, `\\`, `\n`, `\t`.
    Str(String),
    /// M50: literal de carácter `#c` — UN byte exacto de la frontera
    /// (0..255, solo ASCII; escapes `\"`, `\\`, `\n`, `\t`; NUL prohibido).
    Char(u8),
    Num(LitNum),
    /// Literal flotante IEEE (universo `Approx`, RFC-0002 §2.6): valor + ancho
    /// (32|64). El sufijo `f32`/`f64` es OBLIGATORIO; `1e5` sin sufijo es
    /// error de sintaxis (ningún flotante estilo C en el fuente).
    FNum(f64, u8),
    Kw(Kw),
    Op(Op),
    Eof,
}

impl Tok {
    pub fn display(&self) -> String {
        match self {
            Tok::Ident(s) => format!("`{}`", s),
            Tok::Str(s) => format!("\"{}\"", s),
            Tok::Char(b) => format!("#{}", match *b {
                b'"' => "\\\"".to_string(),
                b'\\' => "\\\\".to_string(),
                10 => "\\n".to_string(),
                9 => "\\t".to_string(),
                c => (c as char).to_string(),
            }),
            Tok::Num(n) => format!("`{}`", abada_domain::decimal::fmt_val(n.m, n.s)),
            Tok::FNum(v, w) => format!("`{}f{}`", v, w),
            Tok::Kw(k) => format!("`{}`", k.display()),
            Tok::Op(o) => format!("`{}`", o.display()),
            Tok::Eof => "fin de archivo".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

/// Lexea el fuente completo. Error → E0900 con span del carácter offending
/// (o E0102 si un literal excede la mantisa `i128`).
/// M48: una línea de comentario `-- …` preservada como TRIVIA del lexer —
/// posición 1-based (la misma convención de Span) y el texto tras `--`
/// (recortado en los bordes; el formatter lo re-emite como `-- {text}`).
#[derive(Debug, Clone)]
pub struct Comentario {
    pub line: u32,
    pub col: u32,
    pub text: String,
}

pub fn lex(src: &str) -> Result<Vec<Token>, Diagnostic> {
    lex_inner(src).map(|(t, _)| t)
}

/// M48: lex + la trivia de comentarios en el ORDEN del fuente — la materia
/// prima del formateador que conserva comentarios (fmt_file) y del LSP.
pub fn lex_trivia(src: &str) -> Result<(Vec<Token>, Vec<Comentario>), Diagnostic> {
    lex_inner(src)
}

fn lex_inner(src: &str) -> Result<(Vec<Token>, Vec<Comentario>), Diagnostic> {
    let mut coms: Vec<Comentario> = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0usize;
    let mut line = 1u32;
    let mut col = 1u32;

    let syntax_err = |msg: String, span: Span| {
        Diagnostic::new(DiagCode::E0900, msg).with_span(span).with_context("lexer")
    };

    while i < chars.len() {
        let c = chars[i];
        let span = Span::new(line, col);

        // Saltos de línea y espacios.
        if c == '\n' {
            line += 1;
            col = 1;
            i += 1;
            continue;
        }
        if c == ' ' || c == '\t' || c == '\r' {
            col += 1;
            i += 1;
            continue;
        }

        // Comentario `--` hasta fin de línea — preservado como trivia (M48).
        if c == '-' && chars.get(i + 1) == Some(&'-') {
            let (cl, ccol) = (line, col);
            let start = i + 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
                col += 1;
            }
            let text: String = chars[start..i].iter().collect();
            coms.push(Comentario { line: cl, col: ccol, text: text.trim().to_string() });
            continue;
        }

        // Literal numérico (decimales exactos, con `_`).
        if c.is_ascii_digit() {
            let start = i;
            let mut saw_dot = false;
            while i < chars.len() {
                let d = chars[i];
                if d.is_ascii_digit() || d == '_' {
                    i += 1;
                    col += 1;
                } else if d == '.' && !saw_dot && chars.get(i + 1).map(|x| x.is_ascii_digit()).unwrap_or(false) {
                    saw_dot = true;
                    i += 1;
                    col += 1;
                } else {
                    break;
                }
            }
            // Sufijo flotante opcional: `e[+-]?dígitos` + `f32`/`f64`
            // (RFC-0002 §2.6: los literales Approx usan sufijo explícito).
            let mut fwidth: Option<u8> = None;
            let mut exp_end = i;
            let mut body_end = i; // fin del cuerpo numérico (antes del sufijo f32/f64)
            if chars.get(i) == Some(&'e') || chars.get(i) == Some(&'E') {
                let mut j = i + 1;
                if chars.get(j) == Some(&'+') || chars.get(j) == Some(&'-') {
                    j += 1;
                }
                if chars.get(j).map(|x| x.is_ascii_digit()).unwrap_or(false) {
                    while chars.get(j).map(|x| x.is_ascii_digit()).unwrap_or(false) {
                        j += 1;
                    }
                    exp_end = j;
                    body_end = j;
                }
            }
            for (suffix, w) in [("f64", 64u8), ("f32", 32u8)] {
                let n = suffix.len();
                if chars.len() >= exp_end + n && chars[exp_end..exp_end + n].iter().collect::<String>() == suffix {
                    // No debe ser un identificador más largo (p. ej. 1e5f64x).
                    if !chars.get(exp_end + n).map(|x| x.is_alphanumeric() || *x == '_').unwrap_or(false) {
                        fwidth = Some(w);
                        exp_end += n;
                        break;
                    }
                }
            }
            if fwidth.is_some() || (exp_end > i && (chars[i] == 'e' || chars[i] == 'E')) {
                if fwidth.is_none() {
                    return Err(syntax_err(
                        "literal flotante estilo C prohibido: el universo Exact es decimal exacto; añade el sufijo f32 o f64 para Approx (RFC-0002 §2.6)".to_string(),
                        span,
                    ));
                }
                let raw: String = chars[start..body_end].iter().filter(|x| **x != '_').collect();
                let v: f64 = raw
                    .parse()
                    .map_err(|_| syntax_err(format!("literal flotante inválido: {}", raw), span))?;
                if !v.is_finite() {
                    return Err(syntax_err("literal flotante fuera de rango".to_string(), span));
                }
                toks.push(Token { tok: Tok::FNum(v, fwidth.unwrap()), span });
                i = exp_end;
                col += (exp_end - start) as u32;
                continue;
            }
            let raw: String = chars[start..i].iter().filter(|x| **x != '_').collect();
            let (int_part, frac_part) = match raw.split_once('.') {
                Some((a, b)) => (a, b),
                None => (raw.as_str(), ""),
            };
            let scale = frac_part.len() as u8;
            if scale > 38 {
                return Err(syntax_err(
                    format!("literal con escala {} > 38", scale),
                    span,
                ));
            }
            let mut digits = format!("{}{}", int_part, frac_part);
            if digits.is_empty() {
                digits.push('0');
            }
            let m: i128 = digits.parse().map_err(|_| {
                Diagnostic::new(
                    DiagCode::E0102,
                    "el literal excede la mantisa i128 (presupuesto de 38 dígitos)",
                )
                .with_span(span)
                .with_context("lexer")
            })?;
            toks.push(Token { tok: Tok::Num(LitNum::new(m, scale)), span });
            continue;
        }

        // M12 (O-5): literal de cadena "…" — la frontera habla el catálogo.
        if c == '"' {
            i += 1;
            col += 1;
            let mut s = String::new();
            loop {
                let ch = chars.get(i).copied().ok_or_else(|| {
                    syntax_err("cadena sin cerrar (falta \" final)".to_string(), span)
                })?;
                i += 1;
                col += 1;
                match ch {
                    '"' => break,
                    '\\' => {
                        let esc = chars.get(i).copied().ok_or_else(|| {
                            syntax_err("escape sin carácter al final de la cadena".to_string(), span)
                        })?;
                        i += 1;
                        col += 1;
                        match esc {
                            '"' => s.push('"'),
                            '\\' => s.push('\\'),
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            other => {
                                return Err(syntax_err(
                                    format!("escape desconocido `\\{}` (válidos: \" \\ \n \t)", other),
                                    span,
                                ))
                            }
                        }
                    }
                    other if other == '\0' => {
                        return Err(syntax_err(
                            "el byte NUL no existe en la frontera (rompería el espejo strlen/strcmp de C)".to_string(),
                            span,
                        ))
                    }
                    other => s.push(other),
                }
            }
            toks.push(Token { tok: Tok::Str(s), span });
            continue;
        }

        // M50: literal de carácter `#c` — UN byte exacto de la frontera
        // (0..255). Escapes idénticos a la cadena; solo ASCII (`#á` son DOS
        // bytes UTF-8 y el byte es INDIVISIBLE); NUL prohibido (rompería el
        // espejo strlen/strcmp con C).
        if c == '#' {
            i += 1;
            col += 1;
            let ch = chars.get(i).copied().ok_or_else(|| {
                syntax_err("literal de carácter sin byte (falta el carácter tras #)".to_string(), span)
            })?;
            i += 1;
            col += 1;
            let byte: u8 = match ch {
                '\\' => {
                    let esc = chars.get(i).copied().ok_or_else(|| {
                        syntax_err("escape sin carácter al final del literal de carácter".to_string(), span)
                    })?;
                    i += 1;
                    col += 1;
                    match esc {
                        '"' => b'"',
                        '\\' => b'\\',
                        'n' => b'\n',
                        't' => b'\t',
                        other => {
                            return Err(syntax_err(
                                format!("escape desconocido `\\{}` (válidos: \" \\ n t)", other),
                                span,
                            ))
                        }
                    }
                }
                other if other == '\0' => {
                    return Err(syntax_err(
                        "el byte NUL no existe en la frontera (rompería el espejo strlen/strcmp de C)".to_string(),
                        span,
                    ))
                }
                other if (other as u32) > 127 => {
                    return Err(syntax_err(
                        format!(
                            "el literal de carácter es UN byte ASCII (0..127); `{}` son {} bytes UTF-8 — usa la cadena \"…\" o char(n) para los bytes",
                            other,
                            other.len_utf8()
                        ),
                        span,
                    ))
                }
                other => other as u8,
            };
            toks.push(Token { tok: Tok::Char(byte), span });
            continue;
        }

        // Identificador o palabra clave (Unicode: á, ñ, μ permitidos).
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
                col += 1;
            }
            let s: String = chars[start..i].iter().collect();
            let tok = match Kw::from_str(&s) {
                Some(k) => Tok::Kw(k),
                None => Tok::Ident(s),
            };
            toks.push(Token { tok, span });
            continue;
        }

        // Operadores multi-carácter.
        let next = chars.get(i + 1).copied();
        let two: Option<(Op, usize)> = match (c, next) {
            ('.', Some('*')) => Some((Op::DotMul, 2)),
            ('.', Some('/')) => Some((Op::DotDiv, 2)),
            ('.', Some('.')) => Some((Op::DotDot, 2)),
            (':', Some('=')) => Some((Op::Assign, 2)),
            ('/', Some('=')) => Some((Op::Ne, 2)),
            ('<', Some('=')) => Some((Op::Le, 2)),
            ('>', Some('=')) => Some((Op::Ge, 2)),
            ('=', Some('>')) => Some((Op::FatArrow, 2)),
            ('-', Some('>')) => Some((Op::ThinArrow, 2)),
            _ => None,
        };
        if let Some((op, len)) = two {
            toks.push(Token { tok: Tok::Op(op), span });
            i += len;
            col += len as u32;
            continue;
        }

        // Operadores de un carácter.
        let one: Option<Op> = match c {
            '+' => Some(Op::Plus),
            '-' => Some(Op::Minus),
            '*' => Some(Op::Star),
            '/' => Some(Op::Slash),
            '^' => Some(Op::Caret),
            '=' => Some(Op::Eq),
            '<' => Some(Op::Lt),
            '>' => Some(Op::Gt),
            '?' => Some(Op::Question),
            '(' => Some(Op::LParen),
            ')' => Some(Op::RParen),
            '[' => Some(Op::LBracket),
            ']' => Some(Op::RBracket),
            ',' => Some(Op::Comma),
            ';' => Some(Op::Semi),
            ':' => Some(Op::Colon),
            '.' => Some(Op::Dot),
            '\'' => Some(Op::Tick),
            _ => None,
        };
        if let Some(op) = one {
            toks.push(Token { tok: Tok::Op(op), span });
            i += 1;
            col += 1;
            continue;
        }

        return Err(syntax_err(format!("carácter inesperado `{}`", c), span));
    }

    toks.push(Token { tok: Tok::Eof, span: Span::new(line, col) });
    Ok((toks, coms))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn numeros_decimales_y_separador() {
        let t = kinds("0.16 1_000_000.00 42 1..N");
        assert_eq!(t[0], Tok::Num(LitNum::new(16, 2)));
        assert_eq!(t[1], Tok::Num(LitNum::new(100000000, 2)));
        assert_eq!(t[2], Tok::Num(LitNum::new(42, 0)));
        assert_eq!(t[3], Tok::Num(LitNum::new(1, 0)));
        assert_eq!(t[4], Tok::Op(Op::DotDot));
        assert_eq!(t[5], Tok::Ident("N".to_string()));
    }

    #[test]
    fn operadores_multi_caracter() {
        let t = kinds(".* ./ := .. /= <= >= => -> ? ' ( ) [ ] , ; .");
        assert_eq!(t[0], Tok::Op(Op::DotMul));
        assert_eq!(t[1], Tok::Op(Op::DotDiv));
        assert_eq!(t[2], Tok::Op(Op::Assign));
        assert_eq!(t[3], Tok::Op(Op::DotDot));
        assert_eq!(t[4], Tok::Op(Op::Ne));
        assert_eq!(t[5], Tok::Op(Op::Le));
        assert_eq!(t[6], Tok::Op(Op::Ge));
        assert_eq!(t[7], Tok::Op(Op::FatArrow));
        assert_eq!(t[8], Tok::Op(Op::ThinArrow));
        assert_eq!(t[9], Tok::Op(Op::Question));
        assert_eq!(t[10], Tok::Op(Op::Tick));
        assert_eq!(t[11], Tok::Op(Op::LParen));
        assert_eq!(t[12], Tok::Op(Op::RParen));
        assert_eq!(t[13], Tok::Op(Op::LBracket));
        assert_eq!(t[14], Tok::Op(Op::RBracket));
        assert_eq!(t[15], Tok::Op(Op::Comma));
        assert_eq!(t[16], Tok::Op(Op::Semi));
        assert_eq!(t[17], Tok::Op(Op::Dot));
    }

    #[test]
    fn comentarios_y_keywords() {
        let t = kinds("-- esto se ignora\nmodule m; -- y esto también\nexport function f is begin end f;");
        assert_eq!(t[0], Tok::Kw(Kw::Module));
        assert_eq!(t[1], Tok::Ident("m".to_string()));
        assert_eq!(t[2], Tok::Op(Op::Semi));
        assert_eq!(t[3], Tok::Kw(Kw::Export));
        assert_eq!(t[4], Tok::Kw(Kw::Function));
    }

    #[test]
    fn identificadores_unicode() {
        let t = kinds("área μ_total ñoño_2");
        assert_eq!(t[0], Tok::Ident("área".to_string()));
        assert_eq!(t[1], Tok::Ident("μ_total".to_string()));
        assert_eq!(t[2], Tok::Ident("ñoño_2".to_string()));
    }

    #[test]
    fn spans_linea_columna() {
        let toks = lex("let x = 1;\n  y := 2;").unwrap();
        assert_eq!(toks[0].span, Span::new(1, 1)); // `let`
        assert_eq!(toks[3].span, Span::new(1, 9)); // `1`
        assert_eq!(toks[5].span, Span::new(2, 3)); // `y`
        assert_eq!(toks[6].span, Span::new(2, 5)); // `:=`
    }

    #[test]
    fn error_caracter_inesperado() {
        let d = lex("let x = @;").unwrap_err();
        assert_eq!(d.code, DiagCode::E0900);
        assert_eq!(d.span, Some(Span::new(1, 9)));
    }

    #[test]
    fn overflow_de_mantisa() {
        let big = "9".repeat(40);
        let d = lex(&big).unwrap_err();
        assert_eq!(d.code, DiagCode::E0102);
    }
}

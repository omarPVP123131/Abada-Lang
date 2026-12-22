//! Diagnósticos como objetos de valor (RFC-0002 §10, Apéndice B).
//!
//! El diagnóstico ES parte del producto: código estable, span (línea:columna),
//! contexto jerárquico (`módulo > función > sentencia`), notas con los valores
//! que el solver conocía y sugerencia de corrección. M1 añade spans reales del
//! lexer y salida `--diag=json` (sin dependencias: serialización manual).

/// Posición en el código fuente (1-based; `line = 0` = sintético, sin parser).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Span {
    pub line: u32,
    pub col: u32,
}

impl Span {
    pub fn new(line: u32, col: u32) -> Self {
        Self { line, col }
    }

    /// Span sintético (AST construido a mano — corpus M0).
    pub fn synthetic() -> Self {
        Self { line: 0, col: 0 }
    }

    pub fn is_real(&self) -> bool {
        self.line > 0
    }
}

/// Códigos de error estables (RFC-0002 Apéndice B + RFC-0003 v0.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiagCode {
    /// Error de linking multi-módulo (M6): ciclo de imports, nombre de
    /// módulo que no cuadra con el archivo, profundidad excedida.
    E0100,
    /// Tipo `Decimal` imposible: `F > D` o `D > 38`.
    E0101,
    /// Presupuesto de dígitos excedido en una subexpresión.
    E0102,
    /// Literal no ajustable al destino sin redondeo explícito.
    E0201,
    /// Estrechamiento de escala implícito (falta `'round`).
    E0203,
    /// Orden de estrechamiento incorrecto (`checked` antes de `'round`).
    E0204,
    /// Aserción de tipo no verificada (anotación `let` que difiere de la inferencia).
    E0205,
    /// M34: `ensures` referencia una `property` que no existe en el módulo.
    E0206,
    /// M34: la instanciación `ensures P(…)` pasa una aridad distinta a la
    /// declarada por la propiedad.
    E0207,
    /// M34: el cuerpo de una `property` no es UNA comparación lineal
    /// (las propiedades se descargan por intervalos exactos — decidible).
    E0208,
    /// M34: un call site viola la propiedad `ensures` del callee —
    /// contraejemplo por intervalos exactos con los argumentos actuales.
    E0209,
    /// M34: propiedad duplicada (dos `property` con el mismo nombre).
    E0210,
    /// M49: la cláusula `ensures` refiere `resultado` pero el retorno de la
    /// función no es un escalar Exact (Decimal/Int) — la postcondición solo
    /// se descarga sobre valores con intervalos.
    E0211,
    /// Unidades incompatibles (vectores de exponentes distintos).
    E0301,
    /// Dimensiones no unificables (con contraejemplo).
    E0401,
    /// Dimensión fuera de la gramática lineal v0.1 / cota requerida ausente.
    E0402,
    /// Índice literal fuera del rango base 1 (`1..R` / `1..C`).
    E0403,
    /// Intervalo fuera del rango del destino sin `saturate`/`checked`/`assume`.
    E0501,
    /// Divisor posiblemente nulo sin `checked`.
    E0601,
    /// M17: raíz `'sqrt` sobre valor posiblemente negativo.
    E0602,
    /// Mezcla implícita de universos (Exact/Approx).
    E0701,
    /// Presupuesto de memoria estática excedido.
    E0801,
    /// M30: I/O de datos estructurada — el archivo externo no cuadra
    /// (ausente, dims distintas, celda no ajustable o fuera de presupuesto).
    E0802,
    /// M43: intervalo imposible — el extremo izquierdo excede al derecho
    /// (`lo > hi`; estático con literales, runtime con valores).
    E0803,
    /// M43: división de intervalos con denominador que contiene al cero.
    E0804,
    /// M43: división de intervalos sin escala explícita (falta `r1'div(r2, F)`).
    E0805,
    /// M45: el cuerpo de la función no es un modelo derivable (único
    /// `return expr;` escalar) o tiene parámetros no-Decimal.
    E0806,
    /// M45: 'deriv mal dirigida — el parámetro no existe o la aridad de la
    /// llamada no coincide con la del modelo.
    E0807,
    /// M45: operación no derivable simbólicamente en v1 ('sqrt, llamadas,
    /// matrices, idents ajenos al modelo).
    E0808,
    /// Error de sintaxis (familia E09xx, introducida con el parser de M1).
    E0900,
    /// M49: los operandos de `and`/`or`/`not` deben ser booleanos (sin
    /// coerción, R5).
    E0902,
    /// M50: `char(n)` exige el byte exacto 0..255 (cota estática del
    /// intervalo del argumento fuera de rango).
    E0903,
    /// RFC-0006 fase A: el cuantificador acotado agotó el presupuesto de
    /// enumeración sin veredicto (la frontera honesta — ni demostrado ni
    /// refutado; la región alcanzada se declara en el mensaje).
    E0904,
    /// RFC-0006 fase A: el cuantificador está mal formado (el dominio
    /// refiere algo que no es un binder anterior, o el cuerpo no es
    /// booleano).
    E0905,
    /// Interno: operación definida en la spec pero no implementada en el prototipo.
    E9990,
}

impl DiagCode {
    /// Identificador textual del código.
    pub fn id(&self) -> &'static str {
        match self {
            Self::E0100 => "E0100",
            Self::E0101 => "E0101",
            Self::E0102 => "E0102",
            Self::E0201 => "E0201",
            Self::E0203 => "E0203",
            Self::E0204 => "E0204",
            Self::E0205 => "E0205",
            Self::E0206 => "E0206",
            Self::E0207 => "E0207",
            Self::E0208 => "E0208",
            Self::E0209 => "E0209",
            Self::E0210 => "E0210",
            Self::E0211 => "E0211",
            Self::E0301 => "E0301",
            Self::E0401 => "E0401",
            Self::E0402 => "E0402",
            Self::E0403 => "E0403",
            Self::E0501 => "E0501",
            Self::E0601 => "E0601",
            Self::E0602 => "E0602",
            Self::E0701 => "E0701",
            Self::E0801 => "E0801",
            Self::E0802 => "E0802",
            Self::E0803 => "E0803",
            Self::E0804 => "E0804",
            Self::E0805 => "E0805",
            Self::E0806 => "E0806",
            Self::E0807 => "E0807",
            Self::E0808 => "E0808",
            Self::E0900 => "E0900",
            Self::E0902 => "E0902",
            Self::E0903 => "E0903",
            Self::E0904 => "E0904",
            Self::E0905 => "E0905",
            Self::E9990 => "E9990",
        }
    }

    /// Número del código tal como viaja en `aba_res.err` del C emitido.
    pub fn num(&self) -> i64 {
        match self {
            Self::E0100 => 100,
            Self::E0101 => 101,
            Self::E0102 => 102,
            Self::E0201 => 201,
            Self::E0203 => 203,
            Self::E0204 => 204,
            Self::E0205 => 205,
            Self::E0206 => 206,
            Self::E0207 => 207,
            Self::E0208 => 208,
            Self::E0209 => 209,
            Self::E0210 => 210,
            Self::E0211 => 211,
            Self::E0301 => 301,
            Self::E0401 => 401,
            Self::E0402 => 402,
            Self::E0403 => 403,
            Self::E0501 => 501,
            Self::E0601 => 601,
            Self::E0602 => 602,
            Self::E0701 => 701,
            Self::E0801 => 801,
            Self::E0802 => 802,
            Self::E0803 => 803,
            Self::E0804 => 804,
            Self::E0805 => 805,
            Self::E0806 => 806,
            Self::E0807 => 807,
            Self::E0808 => 808,
            Self::E0900 => 900,
            Self::E0902 => 902,
            Self::E0903 => 903,
            Self::E0904 => 904,
            Self::E0905 => 905,
            Self::E9990 => 9990,
        }
    }

    /// Título canónico por NÚMERO de código (fuente de la tabla
    /// `aba_error_message` del C emitido — M12, O-5).
    pub fn title_for(num: i64) -> Option<&'static str> {
        Some(match num {
            100 => "error de linking del proyecto",
            101 => "tipo Decimal imposible",
            102 => "presupuesto de dígitos excedido",
            201 => "literal no ajustable al destino",
            203 => "estrechamiento de escala implícito",
            204 => "orden de estrechamiento incorrecto",
            205 => "aserción de tipo no verificada",
            301 => "unidades incompatibles",
            401 => "dimensiones no unificables",
            402 => "dimensión fuera del alcance lineal v0.1",
            403 => "índice fuera de rango (base 1)",
            501 => "intervalo fuera del rango del destino",
            601 => "divisor posiblemente nulo",
            701 => "mezcla implícita de universos",
            702 => "no representable en el destino",
            710 => "obligación assume incumplida",
            801 => "presupuesto de memoria estática excedido",
            900 => "error de sintaxis",
            9990 => "no implementado en el prototipo",
            _ => return None,
        })
    }

    /// Catálogo completo (número, título) — para la tabla del backend C.
    /// Incluye los códigos SOLO-RUNTIME (E0702/E0710) que no tienen
    /// variante en tiempo de verificación (RtErr los produce directo).
    pub fn catalog() -> Vec<(i64, &'static str)> {
        use DiagCode::*;
        let mut v: Vec<(i64, &'static str)> = [
            E0100, E0101, E0102, E0201, E0203, E0204, E0205, E0301, E0401, E0402, E0403, E0501,
            E0601, E0602, E0701, E0801, E0802, E0803, E0804, E0805, E0806, E0807, E0808, E0900, E9990,
        ]
        .iter()
        .map(|c| (c.num(), c.title()))
        .collect();
        // Códigos del RUNTIME (RFC-0002 Apéndice B, sin variante de check).
        v.push((702, "no representable en el destino"));
        v.push((710, "obligación assume incumplida"));
        v.sort_by_key(|(n, _)| *n);
        v
    }

    /// M41 (§5 del destilado de Lean): la SUGERENCIA CANÓNICA por código —
    /// "cada E0xxx sugiere la corrección". El render la usa como RESPALDO
    /// cuando el sitio emisor no aportó una ayuda más específica: ningún
    /// diagnóstico llega al usuario sin decirle cómo corregirlo.
    pub fn sugerencia(&self) -> &'static str {
        match self {
            Self::E0100 => "revisa los imports: el ciclo, el nombre del módulo o la profundidad — cada módulo vive en su propio archivo con el nombre que declara",
            Self::E0101 => "Decimal<D, F> exige 0 ≤ F ≤ D ≤ 38 — redefine D o F del tipo imposible",
            Self::E0102 => "estrecha los intermedios con 'round o redefine los tipos (el D de un producto es D_a + D_b)",
            Self::E0201 => "redondea el literal con 'round(F, modo) o amplía el destino",
            Self::E0203 => "declara el redondeo explícito: x'round(F, half_even) (R1: solo lo exacto es implícito)",
            Self::E0204 => "el orden normativo es checked después de 'round — reordena o ajusta la escala del destino",
            Self::E0205 => "corrige la anotación del let para que coincida con la inferida o elimínala",
            Self::E0206 => "declara la property en el módulo antes del ensures que la referencia",
            Self::E0207 => "pasa exactamente los argumentos que declara la property",
            Self::E0208 => "el cuerpo de una property es UNA comparación lineal (las propiedades se descargan por intervalos exactos)",
            Self::E0209 => "ajusta el call site a la propiedad del callee (el contraejemplo señala el argumento violador)",
            Self::E0210 => "borra o renombra la property duplicada",
            Self::E0211 => "retorna Decimal (o elimina `resultado` de la cláusula): la postcondición solo se descarga sobre escalares Exact",
            Self::E0902 => "reescribe los operandos para que ambos sean Boolean (sin coerción entre universos)",
            Self::E0903 => "el byte exacto es 0..255 — usa char(n) con n demostrado en ese rango, o codigo(c) para leer el byte de un Char",
            Self::E0904 => "sube el presupuesto (o estrecha el dominio): la región no barrida se declara — la frontera es honesta, no un fallo",
            Self::E0905 => "los dominios finitos admiten literales enteros o binders ANTERIORES (con desplazamiento `- n`), y el cuerpo debe ser booleano",
            Self::E0301 => "corrige la fórmula o introduce la unidad compuesta correcta (el álgebra de unidades es parte del contrato)",
            Self::E0401 => "unifica las dimensiones declaradas de la matriz (revisa N×M en la firma)",
            Self::E0402 => "acota el genérico con `: Dim in 1..K` (la cota alimenta el intervalo del conteo)",
            Self::E0403 => "los índices son base 1: 1..R y 1..C",
            Self::E0501 => "aplica checked(...), saturate(...) o assume(...) de forma explícita (R2)",
            Self::E0601 => "usa checked(x'div(y, F, modo)) para convertir el riesgo en Result",
            Self::E0602 => "demuestra x ≥ 0 por tipo/cota ('abs, cuadrados) o usa el universo Approx (sqrt)",
            Self::E0701 => "la frontera es única: convierte con approx(e) o exact_checked<P, F>(e)",
            Self::E0801 => "reduce D de los tipos globales o mueve el dato al cuerpo de una función",
            Self::E0802 => "alinea el archivo externo con la firma: dims, escala y rango de las celdas",
            Self::E0803 => "el extremo izquierdo debe ser \u{2264} al derecho: corrige o intercambia los límites (el intervalo 5..2 no describe ningún conjunto)",
            Self::E0804 => "acota el denominador lejos del cero (la incertidumbre no puede cruzar el 0: el cociente se dispara)",
            Self::E0805 => "usa la división explícita r1'div(r2, F) — la escala del cociente es parte del contrato exacto",
            Self::E0806 => "un modelo para 'deriv es una función cuyo cuerpo es un ÚNICO return de expresión escalar Decimal (sin let/for/while/if ni parámetros no-Decimal)",
            Self::E0807 => "f'deriv(p, v1, …, vn): p es el nombre de un parámetro de f y los vᵢ son TODOS los parámetros del modelo en orden",
            Self::E0808 => "v1 deriva literales, parámetros, + − ·, 'div (heredando F y modo), −x, ^entero y checked: saca la operación del modelo o derívala a mano",
            Self::E0900 => "revisa la gramática v0.3 en la tarjeta de referencia (docs/REFERENCIA-SINTAXIS)",
            Self::E9990 => "la operación existe en la spec pero no en el prototipo: consulta el estado del hito en los RFC",
        }
    }

    /// Título en español (idioma de diagnósticos — RFC-0003 v0.3, decisión O-1).
    pub fn title(&self) -> &'static str {
        match self {
            Self::E0100 => "error de linking del proyecto",
            Self::E0101 => "tipo Decimal imposible",
            Self::E0102 => "presupuesto de dígitos excedido",
            Self::E0201 => "literal no ajustable al destino",
            Self::E0203 => "estrechamiento de escala implícito",
            Self::E0204 => "orden de estrechamiento incorrecto",
            Self::E0205 => "aserción de tipo no verificada",
            Self::E0206 => "propiedad desconocida en ensures",
            Self::E0207 => "aridad incorrecta en la instanciación ensures",
            Self::E0208 => "el cuerpo de la propiedad no es una comparación",
            Self::E0209 => "call site viola la propiedad ensures",
            Self::E0210 => "propiedad duplicada",
            Self::E0211 => "`resultado` sobre un retorno no descargable",
            Self::E0902 => "operandos booleanos requeridos",
            Self::E0903 => "código de carácter fuera de rango",
            Self::E0904 => "presupuesto de enumeración agotado",
            Self::E0905 => "cuantificador mal formado",
            Self::E0301 => "unidades incompatibles",
            Self::E0401 => "dimensiones no unificables",
            Self::E0402 => "dimensión fuera del alcance lineal v0.1",
            Self::E0403 => "índice fuera de rango (base 1)",
            Self::E0501 => "intervalo fuera del rango del destino",
            Self::E0601 => "divisor posiblemente nulo",
            Self::E0602 => "raíz de posiblemente negativo",
            Self::E0701 => "mezcla implícita de universos",
            Self::E0801 => "presupuesto de memoria estática excedido",
            Self::E0802 => "datos externos incompatibles",
            Self::E0803 => "intervalo imposible (lo > hi)",
            Self::E0804 => "el denominador del intervalo contiene al cero",
            Self::E0805 => "división de intervalos sin escala explícita",
            Self::E0806 => "el modelo no es derivable",
            Self::E0807 => "la derivada apunta fuera del modelo",
            Self::E0808 => "operación no derivable simbólicamente",
            Self::E0900 => "error de sintaxis",
            Self::E9990 => "no implementado en el prototipo",
        }
    }
}

/// Diagnóstico estructurado: código + span + contexto + detalle + notas + ayuda.
#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub code: DiagCode,
    pub span: Option<Span>,
    pub context: String,
    pub detail: String,
    pub notes: Vec<String>,
    pub help: Option<String>,
}

impl Diagnostic {
    /// Construye un diagnóstico mínimo (contexto se enriquece por el llamador).
    pub fn new(code: DiagCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            span: None,
            context: String::new(),
            detail: detail.into(),
            notes: Vec::new(),
            help: None,
        }
    }

    /// Añade contexto jerárquico (módulo > función > sentencia).
    pub fn with_context(mut self, ctx: impl Into<String>) -> Self {
        self.context = ctx.into();
        self
    }

    /// Fija el span (fuerza: diagnóstico emitido directamente por el parser).
    pub fn with_span(mut self, s: Span) -> Self {
        self.span = Some(s);
        self
    }

    /// Adjunta el span del nodo si el diagnóstico aún no tiene uno (M1:
    /// cada error semántico hereda el span de su expresión/sentencia).
    pub fn with_span_if_none(mut self, s: Span) -> Self {
        if s.is_real() && self.span.is_none() {
            self.span = Some(s);
        }
        self
    }

    /// Encadena una nota (lo que el solver sabía).
    pub fn note(mut self, n: impl Into<String>) -> Self {
        self.notes.push(n.into());
        self
    }

    /// Fija la sugerencia de corrección.
    pub fn help(mut self, h: impl Into<String>) -> Self {
        self.help = Some(h.into());
        self
    }

    /// Render en el formato de RFC-0002 §10.
    pub fn render(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("error[{}]: {}\n", self.code.id(), self.code.title()));
        match self.span {
            Some(sp) if sp.is_real() => {
                s.push_str(&format!("  --> {}:{}:{}\n", self.context, sp.line, sp.col));
            }
            _ => {
                s.push_str(&format!("  --> {}\n", self.context));
            }
        }
        s.push_str("   |\n");
        s.push_str(&format!("   | {}\n", self.detail));
        for n in &self.notes {
            s.push_str(&format!("   nota: {}\n", n));
        }
        // M41: la ayuda específica MANDA; si el sitio no la aportó, la
        // sugerencia canónica del código entra siempre — ningún error
        // llega al usuario sin su corrección (§5 del destilado de Lean).
        let h = self.help.as_deref().unwrap_or(self.code.sugerencia());
        s.push_str(&format!("   ayuda: {}\n", h));
        s
    }

    /// Serialización JSON mínima (cero dependencias) para `--diag=json`.
    pub fn json(&self) -> String {
        let notes: Vec<String> = self.notes.iter().map(|n| format!("\"{}\"", json_escape(n))).collect();
        let help = format!("\"{}\"", json_escape(self.help.as_deref().unwrap_or(self.code.sugerencia())));
        let (line, col) = match self.span {
            Some(sp) if sp.is_real() => (sp.line.to_string(), sp.col.to_string()),
            _ => ("null".to_string(), "null".to_string()),
        };
        format!(
            "{{\"code\":\"{}\",\"title\":\"{}\",\"context\":\"{}\",\"line\":{},\"col\":{},\"detail\":\"{}\",\"notes\":[{}],\"help\":{}}}",
            self.code.id(),
            json_escape(self.code.title()),
            json_escape(&self.context),
            line,
            col,
            json_escape(&self.detail),
            notes.join(","),
            help
        )
    }
}

/// Escape JSON mínimo (cero dependencias).
pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_formato_rfc_con_span() {
        let d = Diagnostic::new(DiagCode::E0301, "unidades [m] ≠ [m/s] en la suma")
            .with_context("fusion.exa > let x")
            .with_span(Span::new(8, 20))
            .note("pos: (m: 1)")
            .note("vel: (m: 1, s: -1)")
            .help("usa `pos + vel * dt` con dt: Decimal<_,_>[s]");
        let r = d.render();
        assert!(r.starts_with("error[E0301]: unidades incompatibles"));
        assert!(r.contains("--> fusion.exa > let x:8:20"));
        assert!(r.contains("ayuda:"));
    }

    #[test]
    fn span_sintetico_no_se_muestra() {
        let d = Diagnostic::new(DiagCode::E0501, "no cabe").with_context("m > fn f");
        assert!(d.render().contains("--> m > fn f\n"));
        assert!(!d.render().contains(":0:0"));
    }

    #[test]
    fn json_escapa_y_estructura() {
        let d = Diagnostic::new(DiagCode::E0900, "se esperaba \";\"")
            .with_context("mod > fn")
            .with_span(Span::new(3, 7))
            .note("nota \"con comillas\"");
        let j = d.json();
        assert!(j.starts_with("{\"code\":\"E0900\""));
        assert!(j.contains("\"line\":3"));
        assert!(j.contains("\"col\":7"));
        assert!(j.contains("se esperaba \\\";\\\""));
        assert!(j.contains("nota \\\"con comillas\\\""));
    }

    #[test]
    fn m41_toda_variante_tiene_sugerencia_y_render_lleva_ayuda() {
        // el registro es EXHAUSTIVO (el match compila completo) y no hay
        // sugerencia vacía: cada código sabe sugerir su corrección
        let todos = [
            DiagCode::E0100, DiagCode::E0101, DiagCode::E0102, DiagCode::E0201,
            DiagCode::E0203, DiagCode::E0204, DiagCode::E0205, DiagCode::E0206,
            DiagCode::E0207, DiagCode::E0208, DiagCode::E0209, DiagCode::E0210,
            DiagCode::E0301, DiagCode::E0401, DiagCode::E0402, DiagCode::E0403,
            DiagCode::E0501, DiagCode::E0601, DiagCode::E0602, DiagCode::E0701,
            DiagCode::E0801, DiagCode::E0802, DiagCode::E0900, DiagCode::E9990,
        ];
        for c in todos {
            let sug = c.sugerencia();
            assert!(!sug.is_empty(), "{} sin sugerencia", c.id());
            let d = Diagnostic::new(c, "detalle mínimo");
            let r = d.render();
            assert!(r.contains("ayuda:"), "{} sin ayuda en el render", c.id());
            assert!(r.contains(sug), "{}: el render no porta la sugerencia", c.id());
            assert!(d.json().contains("\"help\""), "{} sin help en json", c.id());
        }
    }

    #[test]
    fn m41_la_ayuda_especifica_manda_sobre_la_canonica() {
        let d = Diagnostic::new(DiagCode::E0601, "divisor").help("ayuda específica del sitio");
        assert!(d.render().contains("ayuda: ayuda específica del sitio"));
        let d2 = Diagnostic::new(DiagCode::E0601, "divisor");
        assert!(d2.render().contains("checked(x'div(y, F, modo))"));
    }

    #[test]
    fn with_span_if_none_no_pisa() {
        let d = Diagnostic::new(DiagCode::E0900, "parser").with_span(Span::new(1, 1));
        let d2 = d.clone().with_span_if_none(Span::new(9, 9));
        assert_eq!(d2.span, Some(Span::new(1, 1)));
        let d3 = Diagnostic::new(DiagCode::E0501, "semántico").with_span_if_none(Span::new(5, 2));
        assert_eq!(d3.span, Some(Span::new(5, 2)));
    }
}

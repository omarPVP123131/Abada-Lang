# RFC-0003: Especificación de Sintaxis y Gramática — Ábada (`.aba`) v1.0

**Autor:** Omar Palomares Velasco (`@omarPVP123131`)
**Estado:** **CONGELADA — v1.0.0-rc.1 (M56, 2026-12-05).** La EBNF de este documento es la GRAMÁTICA DE LA 1.0: todo cambio sintáctico posterior es un RFC de compatibilidad (migración documentada, nunca una edición silenciosa). M0–M56 implementados y verdes; esta versión cierra el ciclo v0.9 (M52…M55) y abre el freeze.
**Depende de:** RFC-0001, RFC-0002
**Cierra:** D5 y todas las decisiones de sintaxis (Rondas 1, 2 y 3)
**Fecha:** 2026-11-27

---

## 0. Decisiones Registradas por el Autor del Proyecto (vinculantes)

### Ronda 1 — Identidad

| Eje | Decisión | Consecuencia |
|---|---|---|
| **Estilo de sintaxis** | Híbrido **Ada/Pascal/COBOL + científico** | Bloques `is … begin … end nombre;`, terminadores por sentencia, literales matriciales compactos, operadores vectorizados |
| **Objetivo del lenguaje** | **Todo lo relacionado a números** | Un solo lenguaje de dominio numérico; lo no numérico (I/O, UI, red) se delega al anfitrión vía ABI C |
| **Filosofía de rigor** | **Máximo rigor: nada implícito** | Toda pérdida de información es sintácticamente explícita; solo lo exacto puede ser implícito (y queda registrado) |
| **Nombre y extensión** | **Ábada** (`.aba`) | Honra la herencia COBOL del cómputo decimal exacto; D5 cerrada |

### Ronda 2 — Sintaxis propia

| Eje | Decisión | Consecuencia |
|---|---|---|
| **Idioma de keywords (O-1)** | **Inglés** | Identificadores Unicode (español permitido); diagnósticos del compilador en español |
| **Indexación** | **Base 1** (`M[1, 1]` es el primer elemento) | Rangos `a..b` inclusivos; índice literal fuera de rango = `E0403` |
| **Unidades en literales** | **Sufijo permitido**: `-9.807[m/s^2]` | El sufijo fija el tipo completo del literal; P3 refinada |
| **Exportación FFI** | **Modificador `export` por función** | Solo lo marcado cruza la frontera ABI C (R9) |

### Ronda 3 — Pulido hacia la sintaxis más limpia

| Eje | Decisión | Consecuencia |
|---|---|---|
| **Nombre del tipo exacto** | **`Decimal<D, F>`** (antes `Fixed`) | Alineado con Ada.Decimal; elimina la confusión con el fixed-point *binario* que Ábada explícitamente no usa. Renombrado global; RFC-0002 actualizado en v0.3.1 (§8) |
| **Acumulador mutable** | **`var`** — única binding mutable; `:=` solo opera sobre `var` | `loop` queda exclusivamente para bucles; la mutabilidad es visible al primer vistazo (herencia Pascal); la anotación de `var` es el *presupuesto* del acumulador |
| **Operaciones de precisión** | **Atributos Ada**: `x'round(2, half_even)`, `x'div(y, 4, floor)`, `x'abs`, `A'transpose` | `<>` queda reservado **solo** para genéricos del usuario (`f<8>(…)`); cierra O-3; una sola regla mental: *atributos para precisión y matemática incorporada, genéricos para tus funciones* |
| **Cuerpo de función** | **Se conserva `is begin`** | Ancla visual del auditor (herencia COBOL); fiel a Ada, donde if/for/case tampoco llevan `begin` |

**Posicionamiento:** Ábada es *el* lenguaje de dominio para cómputo numérico certificado. El binario resultante es una librería estática con ABI de C que LÚMEN, Zaphyr, Rust o Python enlazan como coprocesador matemático (RFC-0001 §5.3).

---

## 1. Principios de Diseño Sintáctico

* **P1 — Legibilidad auditable:** todo bloque se cierra con marcador nominal (`end calcular_dinamica;`). Un auditor verifica visualmente dónde empieza y termina cada unidad de cómputo, sin un IDE.
* **P2 — Explicitud de pérdida (rigor máximo):** cualquier operación que pueda perder información debe aparecer en el código como forma explícita (`'round`, `'div`, `checked`, `saturate`, `assume`, `approx`). Solo las conversiones exactas (widening con padding de ceros, alineación de escalas) pueden ser implícitas, y cada una queda registrada en el manifiesto.
* **P3 — Unidades en tipos y literales:** las unidades viven entre corchetes: en los **tipos** (`Decimal<10, 2>[USD]`) declaran la dimensión; en los **literales** (`100000.00[USD]`) fijan el tipo completo. Un literal sin sufijo (incluido el cero, `0[J]`) se adapta exactamente al contexto. Nunca se mezclan unidades dentro de la aritmética de expresión: el checker las verifica (E0301).
* **P4 — Literalidad decimal:** todo literal numérico es un decimal exacto (RFC-0002 §3.2). No existe sintaxis de literal flotante en universo `Exact`.
* **P5 — Azúcar científica solo donde es exacta:** los operadores matriciales (`*`, `.*`, `./`), los literales de matriz y el sufijo de unidad se expanden a las reglas formales de RFC-0002 §3/§7 sin añadir semántica nueva.
* **P6 — Mutabilidad visible, inferencia honesta (v0.3):** la única binding mutable es `var` (con anotación obligatoria: es el presupuesto); los enlaces `let` son inmutables y su anotación es **opcional** — si se escribe, es una **aserción verificada** contra la inferencia (si difiere, error `E0205`). Restatement innecesario es ruido; lo que el compilador sabe no se reescribe.

---

## 2. Léxico (v0.3)

* **Codificación:** UTF-8. **Identificadores:** letras Unicode (`á`, `ñ`, `μ`), dígitos y `_`; comienzan con letra o `_`.
* **Comentarios:** `--` hasta fin de línea.
* **Palabras clave (28, en inglés, reservadas):**
  `module, import, unit, type, const, function, export, var, is, begin, end, let, for, in, while, if, then, elsif, else, case, when, return, where, and, or, not, true, false`
  (La keyword `loop` de v0.2 desaparece como declarador; sobrevive solo como parte fija de `for … loop … end loop` y `while … loop … end loop`.)
* **Constructores de tipo reservados:** `Decimal, Matrix, Result, Dim, Boolean`.
* **No reservadas (biblioteca estándar):** `checked, saturate, assume, approx, exact_checked, sum, sum_axis, dot, map`. *(Las operaciones de precisión pasaron a atributos: `'round`, `'div`, `'abs`, `'transpose`.)*
* **Literales numéricos:** `dígito { (dígito | "_") } [ "." dígito { (dígito | "_") } ]` — p. ej. `0.16`, `1_000_000.00`. Siempre decimales exactos; el signo es operador unario.
* **Sufijo de unidad:** un literal puede ir seguido de `[unit_expr]` — `-9.807[m/s^2]`, `100000.00[USD]`, `0[J]`.
* **Atributo:** apóstrofo `'` seguido de identificador y argumentos opcionales entre paréntesis — `x'round(2, half_even)`, `A'transpose`, `x'abs`. (El apóstrofo es inequívoco — no hay caracteres; M12 añade el literal de cadena `"…"`, SOLO para el tipo de frontera `CStr`, §4.2.)
* **Operadores y delimitadores:**
  `+  -  *  /  .*  ./  ^  =  /=  <  <=  >  >=  ..  :=  ?  =>  '  (  )  [  ]  ,  ;  .`
* **Rangos:** `a..b` **inclusivo en ambos extremos**.

---

## 3. Estructura de Módulo y Declaraciones

```text
module facturacion;              -- encabezado obligatorio; el archivo delimita el módulo
module std.money;                -- M7: nombres punteados SOLO para la stdlib embebida

import std.money.*;              -- importación (con o sin wildcard)

unit USD;                        -- unidad base
unit N = kg * m / s^2;           -- unidad derivada (álgebra de exponentes)

type PrecioUSD = Decimal<10, 2>[USD] where 0.00 .. 1000000.00;   -- tipo exacto + unidad + rango
type Impuesto  = Decimal<3, 2>       where 0.00 .. 1.00;         -- adimensional

const IVA_FRONTERA : Impuesto = 0.16;                            -- constante verificada

export function aplicar_iva(subtotal : Decimal<20, 2>[USD], tasa : Impuesto) -> Result<PrecioUSD> is
begin
    ...
end aplicar_iva;
```

* **`export`:** solo las funciones marcadas generan envoltorio FFI con validación de frontera (RFC-0002 §6) y entran en la superficie de auditoría (R9).
* **Parámetros genéricos dimensionales:** `<N : Dim>` o acotados `<N : Dim in 1..1024>`.
* **Instanciación genérica:** `calcular_dinamica<8>(masas, gravedad)` — `<>` queda reservado para esto; la precisión va en atributos.

---

## 4. Gramática Núcleo (EBNF v0.3)

```ebnf
(* ===== Programa ===== *)
program        = "module" ident { "." ident } ";" { top_decl } ;   -- punteado para std.* (M7)
top_decl       = import_decl | unit_decl | type_decl | const_decl | property_decl | function_decl ;  -- property_decl (M34)

import_decl    = "import" ident { "." ident } [ ".*" ] ";" ;

(* ===== Unidades ===== *)
unit_decl      = "unit" ident ";" | "unit" ident "=" unit_expr ";" ;
unit_expr      = unit_term { ( "*" | "/" ) unit_term } ;
unit_term      = ident [ "^" integer ] | "(" unit_expr ")" ;

(* ===== Tipos ===== *)
type_decl      = "type" ident "=" type_expr [ "where" signed_number ".." signed_number ] ";" ;
type_expr      = decimal_type | matrix_type | result_type | generic_type | ident ;
decimal_type   = "Decimal" "<" integer "," integer ">" [ "[" unit_expr "]" ] ;
matrix_type    = "Matrix" "<" dim_expr "," dim_expr "," ident ">" ;
result_type    = "Result" "<" type_expr ">" ;
generic_type   = ident "<" type_expr { "," type_expr } ">" ;
dim_expr       = integer | ident | dim_expr ( "+" | "-" ) integer ;
   (* restricción: lineal (QF-LIA, RFC-0002 §2.1); las cotas viven en los parámetros genéricos *)

const_decl     = "const" ident ":" ident "=" number ";" ;

(* ===== Funciones ===== *)
function_decl  = [ "export" ] "function" ident [ generic_params ] "(" [ params ] ")"
                 "->" type_expr { ensures_clause } "is" block "end" ident ";" ;
ensures_clause = "ensures" ident "(" [ expr { "," expr } ] ")" ";" ;   -- M34: instancia una property del módulo
property_decl  = "property" ident "(" [ params ] ")" ":" cmp_expr ";" ;  -- M34: UNA comparación lineal (E0208 si no)
generic_params = "<" gen_param { "," gen_param } ">" ;
gen_param      = ident ":" "Dim" [ "in" signed_number ".." signed_number ] ;
params         = param { "," param } ;
param          = ident ":" type_expr ;

block          = "begin" { statement } "end" ;

(* ===== Sentencias ===== *)
statement      = simple_stmt ";" | compound_stmt ;
simple_stmt    = "let" ident [ ":" type_expr ] "=" expr     (* inmutable; anotación = aserción verificada (E0205) *)
               | "var" ident ":" type_expr "=" expr         (* ÚNICA binding mutable; anotación obligatoria *)
               | ident ":=" expr                            (* SOLO válido sobre var en alcance *)
               | ident "[" expr "," expr "]" ":=" expr      (* M15: escritura a elemento — matriz var con buffer LOCAL (literal de matriz) *)
               | "return" [ expr ] ;
compound_stmt  = if_stmt | case_stmt | for_stmt | while_stmt ;
if_stmt        = "if" expr "then" { statement }
                 { "elsif" expr "then" { statement } }
                 [ "else" { statement } ] "end" "if" ;
case_stmt      = "case" expr "is" { case_alt } "end" "case" ;
case_alt       = "when" ( "Ok" "(" ident ")" | "Err" "(" ident ")" ) "=>" { statement } ;
for_stmt       = "for" ident "in" signed_number ".." ( number | ident )
                 "loop" { statement } "end" "loop" ;
while_stmt     = "while" expr "loop" { statement } "end" "loop" ;

(* ===== Expresiones ===== *)
expr           = bool_expr [ "?" ] ;                             (* "?" = propagación de Result *)
bool_expr      = comparison [ ( "and" | "or" ) bool_expr ] ;
comparison     = additive [ comp_op additive ] ;                 (* no encadenable: a < b < c es error *)
comp_op        = "=" | "/=" | "<" | "<=" | ">" | ">=" ;
additive       = multiplicative { ( "+" | "-" ) multiplicative } ;
multiplicative = power { ( "*" | ".*" | "/" | "./" ) power } ;
power          = unary [ "^" integer ] ;
unary          = [ "-" | "not" ] postfix ;
postfix        = primary { call | index | generic_call | attribute } ;
call           = "(" [ args ] ")" ;
index          = "[" args "]" ;                                  (* base 1: fila 1..R, columna 1..C *)
generic_call   = "<" integer { "," integer } ">" "(" [ args ] ")" ;
attribute      = "'" ident [ "(" args ")" ] ;                    (* 'round, 'div, 'abs, 'transpose, 'mod (M13/O-4) *)
primary        = number [ unit_suffix ]
               | "true" | "false" | ident | matrix_lit | "(" expr ")" ;
unit_suffix    = "[" unit_expr "]" ;
matrix_lit     = "[" row { ";" row } "]" ;                       (* columnas con ",", filas con ";" *)
row            = expr { "," expr } ;
args           = expr { "," expr } ;
number         = digit { ( digit | "_" ) } [ "." digit { ( digit | "_" ) } ] ;
```

Notas de la gramática:

1. `let` crea enlaces **inmutables** (SSA de superficie). La única asignación es `:=`, restringida a `var` con tipado fijo; el IR la convierte en φ-node. **Anotaciones:** en `let` son opcionales y se verifican contra la inferencia (`E0205` si difieren); en `var` son obligatorias porque definen el presupuesto del acumulador.
2. Los corchetes cumplen tres papeles no ambiguos por contexto: unidades en tipos y sufijos de literal, indexación base 1, literales de matriz (con `;` de fila).
3. `<` y `>` en tipos/genéricos se resuelven por contexto; la comparación nunca aparece en esos contextos.
4. **Tipado del sufijo:** `n[U]` tiene tipo `Decimal<D_min, F_min>[U]`; en contexto tipado se adapta por widening exacto. Unidad que difiere de la esperada → `E0301`; escala que no cabe → `E0201`.
5. **Indexación base 1:** para `Matrix<R, C, T>` los índices válidos son fila `1..R`, columna `1..C`. Índice literal fuera de rango → `E0403`; índices simbólicos se verifican contra las cotas de los `for`.
6. **Atributos (v0.3):** `x'attr(...)` opera sobre el postfix inmediatamente anterior, con precedencia de postfix (nivel 1). Primer lote: `'round(F, modo)`, `'div(y, F, modo)`, `'abs`, `'transpose`, `'mod(m)` (M13 — módulo Ada exacto, cierra O-4) — todos preservan la familia del tipo. `checked`, `saturate`, `assume`, `approx` permanecen como **llamadas** porque cambian la forma del tipo (`Result`, universo) — la distinción es estructural: *el atributo transforma el valor; la estrategia transforma el contrato*.
7. Las cotas de dimensión viven en los parámetros genéricos (Punto Abierto O-7 documenta la alternativa inline).

### 4.1 Extensiones v0.4 — universo Approx (M4)

Sobre la EBNF v0.3 se añade el subconjunto flotante (RFC-0002 §2.6):

```ebnf
FNum        = dígitos [ "." dígitos ] [ exponente ] ( "f32" | "f64" ) ;
(* el sufijo es OBLIGATORIO; la forma C-style sin sufijo es E0900 en el lexer *)

TipoApprox  = "Approx64" [ "[" Unidad "]" ] | "Approx32" [ "[" Unidad "]" ] ;
(* M10: comodín de unidad — Unidad puede ser "*" [ "^" entero>0 ]; NO declarable con unit *)
Matrix<T>   = "Matrix" "<" DimExpr "," DimExpr "," TipoExpr ">" ;
(* TipoExpr es un TIPO COMPLETO: Approx64[s], Decimal<…>[u], alias… *)

SentAssume  = "assume" "(" ExpresionCmp ")" ";" ;

ApproxCall  = "approx" "(" Expresion ")" ;
ExactCall   = "exact_checked" "<" Entero "," Entero ">" "(" Expresion ")" ;
```

### 4.2 Cadena de frontera — M12 (RFC-0002 v0.3.9)

```ebnf
LitCadena  = '"' { carácter-imprimible | escapado } '"' ;
escapado   = '\"' | '\\' | '\n' | '\t' ;
             (* otro escape → E0900; cadena sin cerrar → E0900 *)

TipoFrontera = "CStr" ;
```

Semántica (v0.4.4): el literal SOLO retorna/asigna a `CStr` (E0301 en
otro destino) y ningún valor calculado puede volverse `CStr`; un
parámetro `CStr` se rechaza (E9990) — la cadena de frontera SOLO viaja
del módulo al anfitrión. El C lo recibe como `const char *` y cada
módulo exporta `abada_{modulo}_error_message(int)` con el catálogo de
E-codes (RFC-0002 Apéndice B).


Notas: `assume` es contextual (no keyword reservada); `approx`/`exact_checked`
son builtins del checker, no funciones del usuario; M11 añade los builtins
contextuales `rows(e)`/`cols(e)` (Dim→valor: retornan `Decimal` exacto con
intervalo `[1,hi]` demostrado por la cota de la dimensión); `Matrix` ahora acepta
cualquier `TipoExpr` como elemento (errata M4, §8.4). M14 cierra la deuda de §2:
`dot(a, b)` (Hadamard+sum; unidades multiplican) y `sum_axis(m, eje)` (eje 0 →
fila 1×C, eje 1 → columna R×1, conteo demostrable) EXISTEN; `sqrt/exp/ln/sin/cos`
son nuevos builtins del universo Approx (`sqrt` exige exponentes pares:
[m²]→[m]; las demás exigen argumento dimensionless); M18 COMPLETA la familia:
`tan/asin/acos` (1 argumento) y `atan2/pow/hypot` (2 argumentos) — atan2/pow
dimensionless (el radián es adimensional en SI: ángulos SIN unidad),
hypot con unidades IGUALES que comparte ([m]·hypot(3[m],4[m])=5[m]);
`map` sigue POSTERGADO (exige funciones de primera clase).

---

## 5. Precedencia y Semántica de Operadores

| Nivel | Operadores | Asociatividad | Semántica |
|---|---|---|---|
| 1 (mayor) | llamada `f(x)`, genérica `f<8>(x)`, índice `M[i, j]`, **atributo `x'round(2, m)`** | izquierda | postfix; indexación base 1 column-major verificada contra cotas |
| 2 | `^` (potencia entera) | derecha | `x^2` valores (presupuesto de dígitos) y `s^2` unidades |
| 3 | `-` unario, `not` | prefijo | |
| 4 | `*  /  .*  ./` | izquierda | `*` entre matrices = **matmul verificado**; `.*`/`./` elemento a elemento; entre escalares, aritmética de RFC-0002 §3 |
| 5 | `+  -` | izquierda | exige igualdad de unidades y dimensión |
| 6 | `=  /=  <  <=  >  >=` | no asociativos | sin coerción: tipos idénticos o literal adaptable |
| 7 | `and` | — | booleanos |
| 8 | `or` | — | booleanos |
| 9 (menor) | `?` (propagación) | sufijo | `checked(x)?` — propaga `Err` al retorno |

La distinción `*` (matmul) vs `.*` (Hadamard) es deliberada: el operador que puede cambiar dimensiones es el más visible.

---

## 6. Sentencias de Control y el Rigor Máximo en Práctica

* **`if / elsif / else / end if;`** — condición de tipo `Boolean` puro.
* **`case … is … end case;`** — desempaquetado obligatorio de `Result` cuando no se usa `?`:

```text
case aplicar_iva(sub, tasa) is
    when Ok(total)  => return total;
    when Err(cod)   => return reportar_fallo(cod);
end case;
```

* **`checked(e)` es contextual:** su tipo destino es el declarado en el enlace/retorno; `checked(x)?` es azúcar de `case` para "propagar y seguir".
* **`while … loop … end loop;`** (M15) — iteración honesta: la condición debe ser `Boolean` puro; NO se exige cota demostrable. La cabecera se verifica desde el PEOR CASO (rango declarado de los `var` mutables — sin estrechamiento post-bucle) y la terminación se registra como obligación de prueba (R7); en runtime el presupuesto MAX_ITER = 1 000 000 corta con `E0710` — nada itera para jamás.
* **`ident[expr, expr] := expr;`** (M15) — escritura a elemento de matriz `var` con almacenamiento LOCAL (inicializada con literal de matriz); escribir sobre un alias (parámetro u otra matriz asignada) → E9990: en C comparte memoria. El valor debe ser asignable al ELEMENTO (mismo estrechamiento que cualquier asignación).
* **Checklist del rigor máximo (reglas R1–R10):**

| Regla | Consecuencia |
|---|---|
| R1 | Ningún redondeo por defecto: toda reducción de escala pasa por `x'round(F, modo)` explícito |
| R2 | Ningún estrechamiento de rango implícito: `saturate`/`checked`/`assume` siempre visibles |
| R3 | División siempre `x'div(y, F, modo)` o `checked(x'div(...))` (RFC-0002 §3.5) |
| R4 | Universos nunca se mezclan: `approx(e)` y `exact_checked<P,F>(e)` explícitos (E0701) |
| R5 | Comparaciones sin coerción: tipos idénticos o literal exactamente adaptable |
| R6 | Widening exacto implícito permitido (padding de ceros) y registrado en el manifiesto |
| R7 | Todo `assume` — y la terminación de cada `while` (M15, RFC-0002 §4.3/§4.4) — genera obligación de prueba visible en el manifiesto |
| R8 | Los quick-fixes del compilador **sugieren** código explícito; jamás lo aplican en silencio |
| R9 | Solo `export function` cruza la frontera ABI C; todo lo demás es privado del módulo |
| R10 | Anotaciones: en `let`, aserción verificada contra la inferencia (`E0205`); en `var`, obligatoria — es el presupuesto del acumulador |

---

## 7. Ejemplos Canónicos

Los dos módulos de referencia (`examples/`) son el corpus de aceptación de M0/M1. Ambos están en sintaxis v0.3 (`Decimal`, `var`, atributos, sufijos de unidad, base 1, `export`):

* `examples/dinamica.aba` — física: `calcular_dinamica` (export, matmul N×1·1×3, `(masas * acel)'round(4, half_even)`), `masa_total` (suma con cota demostrada, **sin anotación**), `trabajo_total` (`var acc` + `checked(acc)`), `demo_gravedad` (privada, literales matriciales con sufijo).
* `examples/facturacion.aba` — finanzas: `subtotal_cobrado` (privada, Hadamard + suma acotada), `aplicar_iva` (export, `checked(total_bruto'round(2, half_even))`), `tasa_por_volumen` (privada), `convertir_eur_a_usd` (export, `Fuente<T>`), `cobro_total` (export).

Fragmento ilustrativo (de `examples/dinamica.aba`):

```text
export function trabajo_total<N : Dim in 1..1024>(
    fuerzas    : Matrix<N, 1, Fuerza>,
    distancias : Matrix<N, 1, Distancia>
) -> Result<Trabajo> is
begin
    var acc : Decimal<26, 7>[J] = 0[J];      -- el presupuesto se declara UNA vez
    for i in 1..N loop
        let trabajo_i = fuerzas[i, 1] * distancias[i, 1];   -- exacto: Decimal<20, 7>[J], inferido
        acc := acc + trabajo_i;   -- suma inferida Decimal<27,7> (acarreo); el rango cabe en acc
    end loop;
    return checked(acc);                     -- puede exceder Trabajo -> checked obligatorio
end trabajo_total;
```

Obsérvese lo que la v0.3 eliminó respecto a la v0.2: la anotación de `trabajo_i` (la inferencia ya sabe `Decimal<20,7>[J]`), el padding de ceros (`0[J]`, no `0.0000000[J]`) y el `round` redundante (la escala de `acc` ya es 7; el estrechamiento real lo hace `checked`). El ejemplo es simultáneamente más corto y más preciso.

---

## 8. Erratas de RFC-0002 Detectadas durante el Diseño

1. **Cotas `where` faltantes en §5.2** (detectada en v0.1): **APLICADA en RFC-0002 v0.3.1.** Sin ellas el intervalo del producto de divisas no cabe en el retorno y el compilador exigiría `checked`. La versión canónica añade:
   ```text
   type MontoEUR            = Decimal<12, 2>[EUR]       where 0.00 .. 10000000.00;
   type TipoCambioUSDperEUR = Decimal<12, 6>[USD / EUR] where 0.000001 .. 100.000000;
   ```
   Lección: **las cotas `where` no son decoración — son las demostraciones que el compilador consume.**
2. **Renombrado global `Fixed<D,F>` → `Decimal<D,F>`** (Ronda 3): **APLICADO en RFC-0002 v0.3.1** (§2.3, §3, §5.2, Apéndice A/B; 31→0 ocurrencias operativas). La semántica no cambia: enteros escalados por potencias de 10.

3. **Erratas detectadas por el parser de M1** (implementación de referencia `checker/src/syntax`, 2026-11-27):
   * La EBNF de §4 omitía el **acceso a método** en `postfix`: `.` ident [ `(` args `)` ] — requerido por `Fuente.valor()` (RFC-0002 §5.2) y usado por los ejemplos canónicos desde el inicio.
   * La lista de §2 dice "28 keywords" pero debe decir **29**: `loop` sobrevive como parte fija de `for … loop … end loop` / `while … loop … end loop`, luego debe reservarse.
   * En `import`, la wildcard `.*` convive con el token Hadamard `.*`: se desambigua por contexto de parser (el lexer la une; el parser la acepta como wildcard tras una ruta calificada).
   * La familia **E09xx (error de sintaxis)** se añade al catálogo del Apéndice B de RFC-0002.

4. **Erratas detectadas por M4** (implementación de `checker/src/app/infer.rs`, 2026-11-27):
   * La EBNF de §4 restringía el elemento de `Matrix<R, C, T>` a un alias nominal: M4 exige que sea un **tipo completo** (`Approx64[s]`, `Decimal<…>[u]`) — el checker de unidades por elemento lo requiere.
   * El literal flotante con sufijo (`8.0f64`) es OBLIGATORIO en el universo Approx; la forma C-style sin sufijo se rechaza en el lexer con `E0900` (§2.6 de RFC-0002). La EBNF de §4 se extiende con `FNum := dígitos [ '.' dígitos ] [ exponenete ] ( "f32" | "f64" )`.
   * `assume(cond);` como sentencia es contextual (no keyword reservada): el parser la reconoce por forma `ident (expr) ;` y el checker exige `Boolean` (R7 ampliado a condiciones, no solo rangos).

---

## 9. Puntos Abiertos — Estado tras la Ronda 3

| # | Punto | Estado |
|---|---|---|
| O-1 | Idioma de keywords | **CERRADO**: inglés; diagnósticos en español |
| O-2 | Comentarios de bloque | **CERRADO** para 0.x: solo `--` de línea |
| O-3 | Atributos estilo Ada | **CERRADO (Ronda 3)**: adoptados — `'round`, `'div`, `'abs`, `'transpose` |
| O-4 | `mod` para redondeos por tramos | **CERRADO (M13)**: `x'mod(m)` — módulo Ada exacto, signo del divisor, sin redondeo; RFC-0002 v0.3.10 §3.9 |
| O-5 | Cadenas (`CStr`) para mensajes de frontera | M3 |
| O-6 | Encabezado de módulo con versión | Pendiente del gestor de paquetes |
| O-7 | Cotas inline `Matrix<1..1024, 3, T>` | Postergado post-M1 |

**No quedan preguntas de diseño abiertas para M0/M1.** La sintaxis propia de Ábada está definida y congelada para el prototipo.

---

## 10. Impacto en el Plan de Hitos (RFC-0002 §12)

* **M0** no cambia en alcance: el prototipo del type-checker usa AST manual y debe aceptar los dos ejemplos canónicos v0.3, emitiendo `E0301/E0401/E0403/E0501` ante mutaciones. Diagnóstico nuevo en el catálogo: `E0205 — Aserción de tipo no verificada` (anotación de `let` que difiere de la inferencia).
* **M1** implementa lexer/parser contra la EBNF de §4; el lexer se congela con keywords en inglés y el token `'`.

---

## Historial de Cambios

| Versión | Fecha | Cambio |
|---|---|---|
| 0.1 | 2026-11-27 | Borrador inicial: Ronda 1; léxico, EBNF, precedencia, ejemplos canónicos, errata RFC-0002, O-1..O-7 |
| 0.2 | 2026-11-27 | Ronda 2 — keywords en inglés, base 1 (E0403), sufijo de unidad en literales, `export` (R9) |
| 0.3 | 2026-11-27 | Ronda 3 — `Fixed`→`Decimal`; `var` como única binding mutable (`loop` deja de declarar); atributos Ada `'round/'div/'abs/'transpose` (cierra O-3); `is begin` conservado; anotaciones `let` como aserciones verificadas (R10, E0205); `0[J]` sin padding; ejemplos reescritos sin redundancia |
| 0.3.1 | 2026-11-27 | Erratas del parser M1: postfix con acceso a método `.` ident; keywords 28 → 29 (`loop` reservada); wildcard `import ….*` desambiguada por contexto; familia E09xx añadida al catálogo de RFC-0002 |
| 0.4.4 | 2026-11-27 | M12 — `CStr` y literal de cadena: token `"…"` con escapes `\" \\ \n \t` (desconocido/sin cerrar → E0900), tipo de frontera `CStr` (§4.2: solo retorno, parámetro → E9990), el literal solo retorna/asigna a `CStr` (E0301); sin cambio de keywords (RFC-0002 v0.3.9) |
| 0.4.5 | 2026-11-27 | M13 — atributo `'mod`: `attribute` añade `'mod(m)` — módulo Ada exacto (signo del divisor, sin modo); gotcha §5: el unario va detrás del postfix (`-7'mod(3)` es `-(7'mod(3))`); O-4 CERRADO (RFC-0002 v0.3.10) |
| 0.4.6 | 2026-11-27 | M14 — biblioteca matemática mínima: `dot`/`sum_axis`/`sqrt`/`exp`/`ln`/`sin`/`cos` como builtins contextuales (§2); `map` postergado explícito (HOFs); sin keywords nuevas (RFC-0002 v0.3.11) |
| 0.4.7 | 2026-11-27 | M15 — iteración honesta: EBNF añade `ident[expr, expr] := expr` (escritura a elemento, buffer local); §6 documenta `while` sin cota demostrable (condición Boolean, peor caso en la cabecera, presupuesto MAX_ITER → E0710) y el alias prohibido en escritura; R7 ampliado a la terminación (RFC-0002 v0.3.12) |
| 0.4.8 | 2026-11-27 | M16 — `std.linalg` exacta: sin keywords ni EBNF nueva (`Result<Matrix<…>>` ya es `type_expr` recursivo y `?` ya es sufijo nivel 9); §6 anota el binding del PAYLOAD (`var m = f()?`) y la copia por valor de matrices en `var`/`:=` (la matriz deja de ser una vista); los literales de matriz `[…]` admiten argumento de función (RFC-0002 v0.3.13) |
| 0.4.9 | 2026-11-27 | M17 — atributo `'sqrt`: la EBNF de `attr` añade `"sqrt" "(" entero "," modo ")"` — raíz EXACTA correctamente redondeada (el tercer atributo con modo, junto a `'round`/`'div`); índices generales demostrados en `[expr, expr]` (cualquier expresión Exact con intervalo entero ⊆ [1, dim]); sin keywords nuevas (RFC-0002 v0.3.14) |
| 0.4.10 | 2026-11-27 | M18 — math flotante completa: la familia de builtins Approx crece a `tan/asin/acos/atan2/pow/hypot` (§2); SIN keywords ni atributos nuevos (son llamadas `ident(args)` reconocidas por el checker, como M11/M14); tooling `--emit-json`/`--bench` fuera de la gramática (banderas CLI) (RFC-0002 v0.3.15) |
| 0.4.11 | 2026-11-27 | M19 — atributo `'nroot`: la EBNF de `attr` añade `"nroot" "(" entero "," entero "," modo ")"` — raíz N-ésima EXACTA (cuarto atributo con modo, junto a `'round`/`'div`/`'sqrt`); sin keywords nuevas (RFC-0002 v0.3.16) |
| 0.4.12 | 2026-11-27 | M20 — SIN cambios de gramática: `jacobi` es una función ROM de `std.linalg` (import declarativo); el cliente nota la fricción E0401 de literales con dims genéricas como FALLO de diseño productivo (los retornos matriciales completos documentan mejor que los vectores extraídos) (RFC-0002 v0.3.17) |
| 0.4.13 | 2026-11-27 | M21 — SIN cambios de gramática: `jacobi_eigen` es función ROM de `std.linalg`; la identidad genérica C×C se construye con lenguaje EXISTENTE (copia para heredar tipo + SetIndex) — el truco de inversa se consolida como PATRÓN de inicialización matricial genérica (RFC-0002 v0.3.18) |
| 0.4.14 | 2026-11-27 | M22 — SIN cambios de gramática: `percentil`/`moda` son funciones ROM de `std.stat`; el contrato se escribe con el lenguaje EXISTENTE (`type` + `where` de M4 → E0501 en la llamada) y el nearest-rank con `'div` ceiling cuyo intervalo pasó a MODE-AWARE — la imagen del modo, exacta (RFC-0002 v0.3.19) |
| 0.4.15 | 2026-11-27 | M23 — SIN cambios de gramática: `barrido_gs` es función ROM de `std.linalg`; la demostración se escribe con el lenguaje EXISTENTE (`type` + `where` de M4 sobre la partición D + F → 'div plano; el acceso a elemento conserva la cota) — el contraste E0601/divisor-plano prueba que el TIPO porta la prueba (RFC-0002 v0.3.20) |
| 0.4.16 | 2026-11-27 | M24 — SIN cambios de gramática: `std.random` es un módulo ROM nuevo (fila en el registro include_str!); el RNG se escribe con el lenguaje EXISTENTE (LCG con 'mod y cotas where — el 'mod ganó forma exacta: [0, hi_m − 1]); el where del retorno es el rango PROBADO, no el aspiracional (RFC-0002 v0.3.21) |
| 0.4.17 | 2026-11-27 | M25 — SIN cambios de gramática: la identidad de expresiones es semántica del VERIFICADOR (el mismo identificador en ambos operandos refina el intervalo); el lenguaje no gana sintaxis ni el usuario escribe nada — los workarounds 'abs simplemente se RETIRAN del corpus (RFC-0002 v0.3.22) |
| 0.4.18 | 2026-11-27 | M26 — el formateador CANONIZA la superficie sin cambiar la gramática: `--fmt` emite el lenguaje EXISTENTE con una sola forma (el invariante parse∘fmt∘parse = parse lo demuestra sobre el corpus); documenta la forma canónica de los import wildcard, las unidades y los genéricos `: Dim` (RFC-0002 v0.3.23) |
| 0.4.19 | 2026-11-27 | M27 — SIN cambios de gramática: el LSP expone la forma canónica (M26) y los spans del lexer sobre JSON-RPC 2.0/stdio; el lenguaje no gana sintaxis — el editor ahora LA VE (RFC-0002 v0.3.24) |
| 0.4.20 | 2026-11-28 | M28 — SIN cambios de gramática: el hover expone firmas y tipos resueltos con la EBNF viva (genéricos `: Dim in lo..hi` tal cual); DOCUMENTA la restricción descubierta por el corpus del hover: la anotación de un `const` es un tipo NOMBRADO sin genéricos (`const N : Alias` sí, `const N : Decimal<4, 2>` E0900) — el alias cubre el caso genérico (RFC-0002 v0.3.25) |
| 0.4.21 | 2026-11-29 | M29 — SIN cambios de gramática: definition resuelve con las REGLAS DE ÁMBITO del lenguaje (binding local → fn local → fn de import → decl de módulo) y la regla M6 de nombres (el Location del hermano apunta al archivo cuyo nombre cuadra con el módulo importado); el lenguaje no gana sintaxis (RFC-0002 v0.3.26) |
| 0.4.22 | 2026-11-30 | M30 — PRIMERA PUERTA DE DATOS: el builtin `leer_csv<D, F>("ruta", R, C)` usa la sintaxis EXISTENTE de llamada con genéricos explícitos (`mediana<4>(v)` ya era EBNF); la ruta y las dims son constantes de compilación (literales); el CSV de texto plano entra EXACTO a mantisa/escala — sin exponente, sin flotante (RFC-0002 v0.3.27) |
| 0.4.23 | 2026-11-30 | M31 — SIN cambios de gramática: el GESTOR DE PAQUETES (O-6) fija el FORMATO de abada.pkg (JSON: pkg/version/entry?/deps[name,version,path]), abada.lock (JSON: entries[name,version,hash fnv64:<hex>,source] ordenado por nombre — reproducible byte a byte) y los errores del gestor (PKG-E0100 manifiesto/dep · E0101 nombre≠module · E0102 no parsea · E0103 lock malformado · E0200 vendor manipulado · E0201 lock ausente · E0300 proyecto no verifica); el lenguaje no gana sintaxis (RFC-0002 v0.3.28) |
| 0.4.24 | 2026-11-30 | M32 — SIN cambios de gramática: el corpus Monte Carlo usa la EBNF existente (cadenas desplegadas de estados, if de conteo, 'div exacto, approx → f64); el anfitrión de simulación consume la ROM std.random con semilla fija — la reproducibilidad como política del corpus (RFC-0002 v0.3.29) |
| 0.4.25 | 2026-11-30 | M33 — SIN cambios de gramática: el refactor a workspace de 7 crates no toca la EBNF ni el CLI (binario único abada_checker); la arquitectura queda documentada en docs/ARQUITECTURA.md (RFC-0002 v0.3.30) |
| 0.4.26 | 2026-11-30 | M34 — DOS keywords nuevas: `property N(params) : comparación;` (top_decl) y `ensures N(args);` en el encabezado de function (antes de `is`); el formatter emite `is` en línea propia SOLO cuando hay ensures (la canónica sin contratos no cambia un byte); round-trip parse∘fmt∘parse verificado con contratos |
| 0.4.27 | 2026-11-30 | M35 — SIN cambios de gramática: `abada audit` es herramienta del CLI (--audit) y el lock abada.lock gana el campo "assumes" (marcas de obligaciones por dep, JSON determinista de una línea) — la honestidad en la cadena de suministro |
| 0.4.28 | 2026-11-30 | M36 — SIN cambios de gramática: std.physics es la sexta ROM (include_str! + registro en app::stdlib); literales de escala profunda (e hasta 28 decimales) ya cubiertos por la EBNF de literales; el corpus fisica.aba usa la comparación `=` de igualdad exacta para la verificación cruzada ROM↔local |
| 0.4.29 | 2026-11-30 | M37 — SIN cambios de gramática: std.errprop es la séptima ROM; el workbench densidad.aba compone unidades locales (unit gpcm3 = g / cm3) con sufijos en literales (200.0000[g]'div(50.0000[cm3], …)) — la EBNF existente basta para el laboratorio completo |
| 0.4.30 | 2026-12-01 | M38 — SIN cambios de gramática: std.fit es la octava ROM; el workbench calibracion.aba adosa unidades a la recta ajustada con literales portadores (m * 1.0000[ohmpc] * t + b * 1.0000[omega]) y el checker verifica la composición ([ohmpc]·[celsius] = [omega]); `?` encadena Result del ajuste (patrón de eigen/mecanica) — la EBNF existente basta para el metrologista completo |
| 0.4.31 | 2026-12-01 | M39 — SIN cambios de gramática: std.ode es la novena ROM y TODO su cuerpo usa la EBNF existente: el lazo `for i in 1..C` con genérico acotado (ForBound::Param, patrón de statslib M8), `var`/`:=` (M0-M1), `?` en asignación (nuevo uso del Propagate existente), menos unario y atributos 'div/'round — la dinámica del físico cabe completa en el lenguaje v0.3 |
| 0.4.32 | 2026-12-01 | M40 — SIN cambios de gramática: la frontera exact_checked<P, F>(e) ya estaba en la EBNF desde M14 (llamada con genéricos explícitos) y el corpus puente.aba la ejercita: literales flotantes 0.0f64, atan2/sin/exp/ln/hypot/sqrt del universo Approx, genéricos <12, 11> y <10, 9> en la llamada, `?` en let — el puente completo cabe en la EBNF v0.3 |
| 0.4.33 | 2026-12-01 | M41 — SIN cambios de gramática: el registro de sugerencias vive en el render de diagnósticos (abada-domain) y el corpus negativo ejercita la sintaxis EXISTENTE por el lado del error — el mensaje de Ábada es parte del producto desde RFC-0002 §10 y M41 lo completa: código estable + span + contexto + notas + AYUDA siempre |
| 0.4.34 | 2026-12-01 | M42 — SIN cambios de gramática: el demo maestro compone CUATRO ROM (physics·errprop·fit·ode) en un solo módulo con la EBNF existente — la composición multi-import resuelve contra la ROM embebida, las unidades locales atan la física completa y la regla de la ayuda específica se demostró en vivo |
| 0.4.35 | 2026-12-01 | M43 — CON cambios de gramática: `..` entra en posición de EXPRESIÓN (liga entre comparación y suma: `let r = 1..2;`), `in` se agrega como operador de comparación (membresía `x in r` y contención `r1 in r2`), tres atributos nuevos 'lo/'hi/'width, la forma `r1'div(r2, F)` de 2 argumentos sobre intervalos y el tipo builtin `intervalo` en anotaciones de retorno — el formatter canónico re-emite todo (invariante parse∘fmt∘parse) |
| 0.4.36 | 2026-12-01 | M44 — CON cambios de gramática: `print` entra como sentencia de EFECTO (`print(e1, e2, …);` — palabra clave CONTEXTUAL: identificador en posición de sentencia seguido de `(`, igual que `assume`), con lista de expresiones separadas por comas; NO es expresión (una llamada `print(x)` fuera de sentencia resuelve a función desconocida); el formatter canónico RE-ESCAPA las cadenas (`\"`, `\\`, `\n`, `\t`) manteniendo el invariante parse∘fmt∘parse |
| 0.4.39 | 2026-11-27 | M47 — SIN cambios de gramática: el literal `a..b` y la anotación `intervalo[u]` ya estaban en la EBNF desde M43 (0.4.35) — M47 les da UNIDADES a los extremos (los sufijos de unidad de M22 portan) y CONTRATO a la anotación; la EBNF v0.3 basta para la física de la caída unitada |
| 0.4.40 | 2026-11-27 | M48 — SIN cambios de gramática: `texto(e1, …)` es una llamada builtin reconocida por el checker (patrón de `checked`/`assume`); los comentarios `--` ya eran trivia del lexer — M48 los PRESERVA en el formatter canónico (idempotente byte a byte) y los pinta en el LSP (semanticTokens comment); documentSymbol/semanticTokens/documentHighlight/definition son protocolo LSP, no gramática |
| 0.4.41 | 2026-12-03 | M49 — SIN cambios de gramática: `resultado` es un identificador CONTEXTUAL (como print/assume) — dentro de una cláusula `ensures` liga al valor de retorno y fuera sigue siendo un identificador normal (el usuario puede nombrar una variable resultado sin conflicto: la ligadura es temporal a la descarga); `and`/`or`/`not` ya estaban en la EBNF (parseados desde M0/M1) — M49 los VERIFICA (E0208/E0902); `CStr` ya era un tipo de anotación (M12) — M49 admite el parámetro |
| 0.4.42 | 2026-12-03 | M50 — CAMBIOS de gramática: literal de carácter `#c` (UN byte: un carácter ASCII o un escape `\"` `\\` `\n` `\t`; el NUL y los bytes > 127 son error de sintaxis — el byte es indivisible) y anotación de tipo `Char`; los builtins `largo`/`byte`/`char`/`codigo` son llamadas reconocidas (el patrón de `texto`/`checked`) — sin palabras clave nuevas; la igualdad sigue siendo `=` y la desigualdad `/=` (los bytes se comparan igual que los decimales) |
| 0.4.43 | 2026-11-27 | M51 — SIN cambios de gramática: EL RENOMBRE Ábaco → Ábada (identidad propia — el nombre con menos colisiones en software); la EBNF es byte a byte la misma, los literales `#c` y `Char` de M50 intactos, el id de lenguaje del LSP pasa a `abada` (el VSIX declara el nuevo id; la extensión `.aba` no cambia) |
| 1.0.0-rc.1 | 2026-12-05 | M56 — EL CONGELAMIENTO: la EBNF se marca CONGELADA (sin cambios sintácticos pendientes — las fronteras honestas de M12/M50 permanecen: escapes cerrados `\" \\ \n \t`, `#a` ASCII-only, sin funciones como valores, sin while-nuevo; todo lo que la ROM no puede es E9990 y su estado se consulta en los RFC). Este es el ÚLTIMO número de versión del documento: de aquí en adelante el RFC-0003 es contrato, no borrador |
| 0.4.37 | 2026-12-02 | M45 — CON cambios de gramática: el atributo 'deriv entra en la familia de atributos postfix aplicado al NOMBRE de una función local — el receptor es un identificador y el primer argumento es el nombre del parámetro a derivar, seguido de TODOS los valores de los parámetros en orden; NO es palabra clave nueva: viaja por el mismo mecanismo de atributos 'round/'div/'sqrt y el formatter canónico lo re-emite (invariante parse∘fmt∘parse) |
| 0.4.38 | 2026-12-02 | M46 — SIN cambios de gramática: el REGISTRO REMOTO es tooling del gestor de paquetes (`pkg publish | fetch | list` + familia PKG-E0400…E0404); el índice y el artefacto abapkg-v1 son JSON determinista (la misma disciplina del lock M31) y la dirección del remoto es una RUTA (git-push-a-una-ruta) declarable en el campo "registry" del manifiesto o por CLI (el CLI manda) |
| 0.4.3 | 2026-11-27 | M11 — builtins contextuales `rows(e)`/`cols(e)` (Dim→valor): retornan `Decimal` exacto con intervalo `[1,hi]` demostrado por la cota de la dimensión; la EBNF no cambia (son llamadas `ident(args)` reconocidas por el checker) |
| 0.4.2 | 2026-11-27 | M10 — unidad comodín en tipos flotantes: `Approx64[*]` y `Approx64[*^2]` (solo en el bracket de `Approx`; el pseudo-unit `*` NO es declarable con `unit`); parámetros transparentes a unidades con ligadura por llamada (RFC-0002 v0.3.7) |
| 0.4.1 | 2026-11-27 | M7 — encabezado de módulo punteado: `program = "module" ident { "." ident } ";"` para el namespace de la stdlib embebida (`std.money`, `std.si`); los módulos de usuario siguen siendo un identificador simple |
| 0.4 | 2026-11-27 | M4 — universo Approx: `FNum` con sufijo obligatorio (`f32`/`f64`, C-style rechazado), tipos `Approx64/32[u]`, sentencia `assume(cond);` (contextual), builtins `approx()`/`exact_checked<P,F>()`, `Matrix<R,C,TipoExpr>` con elemento tipo completo (errata §8.4); §8.1/§8.2 marcadas APLICADAS en RFC-0002 v0.3.1; §10 M4 ✅ |

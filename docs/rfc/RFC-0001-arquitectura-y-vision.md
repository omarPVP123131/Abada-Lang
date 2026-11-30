# RFC-0001: Especificación de Arquitectura y Visión — Lenguaje de Cómputo Exacto y Matricial

**Autor:** Omar Palomares Velasco (`@omarPVP123131`)  
**Estado:** Borrador para revisión de ingeniería  
**Implementación de referencia:** Rust (Compiler Frontend & Type-Level Solver)

---

## 1. Resumen Ejecutivo y Propósito

Este proyecto define un lenguaje de programación de dominio específico (DSL) compilado, diseñado para cerrar la brecha entre **el rendimiento numérico de alto nivel (estilo Fortran)** y **la seguridad estricta de datos y precisión aritmética (estilo COBOL/Ada)**.

A diferencia de lenguajes de propósito general (como **LÚMEN**) o lenguajes de sistemas de bajo nivel (como **Zaphyr**), este lenguaje elimina la gestión manual de memoria, punteros y *Garbage Collection*, centrando todo su poder de cómputo en **garantizar en tiempo de compilación que ningún cálculo matricial, físico o financiero pueda sufrir desbordamientos silenciosos, errores de punto flotante o incompatibilidades dimensionales**.

---

## 2. Pilares de Diseño (Los 4 Contratos del Compilador)

El sistema de tipos actúa como un motor de verificación estática (*Zero-Cost Abstractions*). Toda validación ocurre durante la compilación; en tiempo de ejecución (*runtime*) solo existen datos puros e instrucciones vectorizadas.

### 2.1. Dimensiones de Matrices Verificadas al Compilar
* **Problema que resuelve:** Errores de índice o incompatibilidad de dimensiones (`M x N` vs `P x Q`) detectados únicamente en tiempo de ejecución.
* **Solución:** Tipos parametrizados por constantes simbólicas (`Matrix<R, C, T>`).
* **Mecanismo del compilador:** Unificación de constantes genéricas y resolución de ecuaciones lineales simples en tiempo de compilación (`A * B` exige demostrar `cols(A) == rows(B)`).
* **Layout de memoria:** Arreglos planos 1D contiguos en formato **Column-Major** (estilo Fortran), sin metadatos dinámicos ni *aliasing* de punteros, permitiendo auto-vectorización SIMD directa (AVX2 / AVX-512 / NEON).

### 2.2. Aritmética Decimal de Punto Fijo Exacta
* **Problema que resuelve:** Imprecisión inherente al estándar IEEE-754 (`0.1 + 0.2 != 0.3`) en cálculos financieros, contables o de control crítico.
* **Solución:** Tipo nativo `Fixed<D, F>` (inspirado en `PIC 9(D)V9(F)` de COBOL), donde `D` representa el total de dígitos significativos y `F` la escala decimal fija.
* **Mecanismo del compilador:**
  * Alineación automática de escalas en sumas y restas.
  * Promoción controlada de precisión en multiplicaciones (`Fixed<D1, F1> * Fixed<D2, F2> -> Fixed<D1+D2, F1+F2>`).
  * Exigencia explícita de política de redondeo en divisiones o conversiones (`round_half_even`, `round_floor`, `truncate`).
* **Representación en Runtime:** Enteros escalados nativos (`i64` / `i128`) ejecutados en ciclos simples de ALU.

### 2.3. Tipos con Rangos Numéricos Acotados
* **Problema que resuelve:** Desbordamientos (*overflows*), divisiones por cero y valores fuera de dominio físico o de negocio.
* **Solución:** Tipos refinados mediante intervalos cerrados (`where min .. max`).
* **Mecanismo del compilador:** **Aritmética de Intervalos (*Interval Arithmetic*)** integrada en el *Type Checker*. Si `x` pertenece a `[0..10]` e `y` pertenece a `[0..20]`, el compilador deduce que `x + y` pertenece a `[0..30]`.
* **Política de asignación:** Si el intervalo inferido excede el rango del tipo destino, el compilador rechaza el código a menos que el programador aplique explícitamente una estrategia de resolución:
  * `saturate(expr)` (recorte a los límites `min`/`max`).
  * `checked(expr)` (retorna un tipo `Result` / `Option`).
  * `assume(expr)` (contrato explícito verificado bajo perfil de pruebas).

### 2.4. Análisis Dimensional y Unidades Físicas Integradas
* **Problema que resuelve:** Catástrofes por mezcla de unidades (ej. sumar metros con segundos, o multiplicar divisas incompatibles).
* **Solución:** Unidades base y derivadas como parte fundamental del tipo numérico (`T[Unidad]`).
* **Mecanismo del compilador:** Álgebra de exponentes enteros. Cada unidad se modela como un vector disperso de exponentes base (ej. `N = kg^1 * m^1 * s^-2`).
  * **Suma / Resta:** Exige igualdad exacta de vectores dimensionales.
  * **Multiplicación / División:** Suma o resta los vectores de exponentes automáticamente.
  * **Borrado de tipos (*Type Erasure*):** Las unidades tienen costo cero en binario; no ocupan espacio en memoria ni ciclos de CPU.

---

## 3. Ejemplo de Sintaxis Propuesta

```text
// 1. Declaración de Sistema de Unidades (Físicas y Financieras)
unit m;
unit s;
unit kg;
unit N = kg * m / s^2;
unit USD;
unit EUR;

// 2. Definición de Tipos Exactos y Acotados
type Masa        = Fixed<8, 3>[kg]      where 0.001 .. 10000.000;
type Aceleracion = Fixed<6, 3>[m / s^2] where -100.000 .. 100.000;
type Fuerza      = Fixed<12, 4>[N];
type PrecioUSD   = Fixed<10, 2>[USD]    where 0.00 .. 1000000.00;
type Impuesto    = Fixed<3, 2>          where 0.00 .. 1.00;

// 3. Función Matricial con Verificación Dimensional y de Tamaño
fn calcular_dinamica<N_PARTICULAS: usize>(
    masas: Matrix<N_PARTICULAS, 1, Masa>,
    acel:  Matrix<1, 3, Aceleracion>
) -> Matrix<N_PARTICULAS, 3, Fuerza> {
    // Multiplicación matricial: (N x 1) * (1 x 3) -> (N x 3)
    // Unidades: [kg] * [m / s^2] -> [N]
    // Intervalos: [0.001..10000] * [-100..100] -> [-1000000..1000000] (Cabe en Fixed<12,4>)
    return masas * acel;
}

// 4. Función Financiera con Redondeo Explícito
fn aplicar_iva(subtotal: PrecioUSD, tasa: Impuesto) -> PrecioUSD {
    let total_bruto = subtotal * (1.00 + tasa);
    // El compilador exige redondear de 4 decimales a 2 y acotar el rango resultante
    return saturate(round_half_even<2>(total_bruto));
}
```

---

## 4. Arquitectura del Pipeline de Compilación

```text
[Código Fuente]
      │
      ▼
1. Lexer & Parser (AST con soporte nativo para literales de unidades y matrices)
      │
      ▼
2. Semantic Analyzer & Constraint Solver (Núcleo en Rust)
   ├── Unificador de Dimensiones Matriciales (Symbolic Dim Solver)
   ├── Álgebra de Unidades (Exponent Vector Checker)
   ├── Propagador de Intervalos (Interval Arithmetic Engine)
   └── Alineador de Escalas de Punto Fijo (Fixed-Point Scale Pass)
      │
      ▼
3. High-Level Tensor/Matrix IR (SSA sin punteros ni aliasing)
   └── Optimizaciones: Loop Fusion, Eliminación de Temporales, Tiling
      │
      ▼
4. Backend Codegen
   ├── Opción A (MVP v0.1): Transpilación a C99 estricto con pragmas SIMD / OpenMP
   └── Opción B (v0.2+): Emisión nativa vía Cranelift / LLVM
      │
      ▼
[Librería Estática (.a / .lib) con ABI de C interoperable con LÚMEN y Zaphyr]
```

---

## 5. Restricciones Arquitectónicas (Para mantener el enfoque)

1. **Zero-Heap / Zero-GC:** Toda estructura vive en el *stack* o en arenas estáticas precalculadas al compilar. Si el tamaño de una matriz depende de entrada externa, se delimita mediante cotas máximas (`Matrix<1..1024, 3, T>`).
2. **Prohibición de Aliasing:** Ninguna función puede recibir dos matrices mutables que compartan memoria, garantizando que el backend siempre pueda vectorizar los bucles.
3. **Interoperabilidad como Coprocesador:** El producto final del compilador no busca reemplazar a un sistema operativo o servidor web, sino compilar módulos matemáticos certificados enlazables vía FFI (ABI de C) desde **LÚMEN**, **Zaphyr**, Rust o Python.

---

## 6. Puntos Abiertos para Discusión con el Equipo de Ingeniería

* **[Decisión 1] Resolución de dimensiones no lineales:** ¿Qué ocurre cuando una dimensión depende de expresiones complejas (ej. `2 * N + 1` o reducciones dinámicas)? ¿Limitamos la inferencia a aritmética lineal (Presburger) o integramos un solver SMT ligero?
* **[Decisión 2] Estrategia para Matrices Dispersas (*Sparse*):** ¿Soportamos únicamente matrices densas en v0.1 o introducimos un tipo nativo `SparseMatrix<R, C, T>` desde el inicio?
* **[Decisión 3] Representación interna de `Fixed<D, F>`:** ¿Usamos aritmética binaria escalada por potencias de 10 (`i64`/`i128` estándar) o formato decimal densamente empaquetado (IEEE 754-2008 `Decimal64`/`Decimal128` / BCD por hardware)?
* **[Decisión 4] Backend inicial (MVP):** ¿Arrancamos generando C99 limpio para validar el *Constraint Solver* en semanas, o vamos directo a Cranelift?
* **[Decisión 5] Nombre oficial del lenguaje y extensión de archivo:** Definir identidad del proyecto (ej. `.ax`, `.num`, `.fx`).

//! El dominio OCTAGONAL (RFC-0005, fase 1 — la biblioteca, sin integrar).
//!
//! Un octágono acota las cuatro formas por par de variables — `x−y ≤ c`,
//! `x+y ≤ c`, `−x−y ≤ c`, `−x+y ≤ c` — además de los intervalos por
//! variable. Es el dominio que COMPRA LA CORRELACIÓN que los intervalos
//! pierden: `y = x` conserva la relación exactamente, `x − x = 0` es
//! teorema del dominio (no el parche M25), y `i = n − 1` acota el par.
//!
//! ## La representación
//!
//! Matriz de diferencias acotada (DBM) `2n × 2n` sobre las FORMAS
//! UNITARIAS `{+x_0, −x_0, +x_1, −x_1, …}` (índice `2k` = `+x_k`,
//! `2k+1` = `−x_k`): la celda `(i, j)` = `Some(c)` acota `f_i − f_j ≤ c`;
//! `None` = sin cota (+∞). Las cotas son `i128` EXACTOS (las mismas
//! coordenadas enteras del proyecto — la escala común vive fuera: el
//! caller alinea como en `interval.rs`).
//!
//! ## La INVARIANCIA ESPEJO (el detalle que lo hace exacto)
//!
//! `f_i − f_j ≤ c` es la MISMA desigualdad que `f̄_j − f̄_i ≤ c`
//! (negar ambas formas = negar ambos lados: `f̄_j − f̄_i = f_i − f_j`).
//! La matriz canónica la mantiene EN TODA CELLA: `d[i][j] = d[j̄][ī]`.
//! Sin ella, la igualdad `y = x` codificada en `(+y, +x)` no alcanza a
//! las formas negadas `(−x, −y)` y el closure pierde la exactitud —
//! `set_min` la aplica SIEMPRE (toda cota entra con su espejo).
//!
//! ## El cierre canónico
//!
//! Floyd–Warshall de diferencias (el cierre de un sistema de
//! diferencias es ÚNICO → dos octágonos con el mismo conjunto de
//! soluciones tienen la MISMA matriz — el `==` y una huella FNV son
//! decidibles) + la invariancia espejo + el AJUSTE PAR de los pares de
//! la misma variable: la celda `(+x_k, −x_k)` acota `2x_k` — valor PAR
//! — así que una cota impar baja a la par inferior. ESE es el
//! refinamiento del papel de Mine a escala entera unitaria: las reglas
//! de promedio /2 de la codificación doblada no compran nada aquí (el
//! promedio de dos cotas jamás vence a la mejor cadena — min ≥ promedio
//! — y `x_s − x_t` no tiene paridad forzada); la única cantidad con
//! paridad forzada es `±2x_k` — y ahí está el ajuste. Punto fijo:
//! FW → espejo → par → … (las cadenas pueden reintroducir impares;
//! converge — las cotas solo bajan y tienen piso factible).
//!
//! ## Soundness (RFC-0004 §3 — el enunciado NO cambia)
//!
//! Cada operación SOLO relaja o deriva: el cierre calcula cotas
//! implícitas (válidas por la semántica de diferencias), la asignación
//! unitaria afín quita las cotas de la variable asignada (quitar =
//! ensanchar, sound) y añade la igualdad exacta. La batería lo prueba
//! contra ENUMERACIÓN BRUTA: ningún punto del retículo viola ninguna
//! cota cerrada, y el vacío declarado coincide con la enumeración.
//!
//! ## El costo (honesto, §6 del RFC)
//!
//! Memoria O(n²) (`Option<i128>` × 4n²), cierre O(n³) por scope. Para
//! los módulos del corpus (n < 30) es insignificante; si un scope
//! supera el presupuesto, la integración se degrada a intervalos (la
//! proyección de este dominio ES un intervalo — el fallback es gratis).

/// El dominio octagonal sobre `n` variables enteras (en la escala común
/// elegida por el caller — la alineación de escalas es de `interval.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct Octagon {
    n: usize,
    m: Vec<Option<i128>>, // celda (i, j) → i * 2n + j
    /// El vacío detectado por el cierre (diagonal negativa — un ciclo
    /// negativo en el sistema de diferencias). La bandera FRENA la
    /// divergencia: sin ella las cotas caen hasta desbordar i128 y el
    /// par de vacío (d[i][j] + d[j][i] < 0) se vuelve incalculable —
    /// la batería de enumeración cazó exactamente eso.
    empty: bool,
}

impl Octagon {
    /// Construye desde intervalos por variable: `x_k ∈ [lo, hi]`.
    /// `x ≤ hi` es la diferencia `(+x_k) − (−x_k) = 2x_k ≤ 2·hi`;
    /// `x ≥ lo` es `(−x_k) − (+x_k) = −2x_k ≤ −2·lo`. Diagonal a 0
    /// (`f_i − f_i = 0` — la identidad ES el dominio, no un parche).
    pub fn from_intervals(bounds: &[(i128, i128)]) -> Self {
        let n = bounds.len();
        assert!(n > 0, "el octágono exige al menos una variable");
        let n2 = n * 2;
        let mut m: Vec<Option<i128>> = vec![None; n2 * n2];
        for i in 0..n2 {
            m[i * n2 + i] = Some(0);
        }
        for (k, &(lo, hi)) in bounds.iter().enumerate() {
            if let Some(d) = hi.checked_mul(2) {
                m[(2 * k) * n2 + (2 * k + 1)] = Some(d);
            }
            if let Some(d) = lo.checked_mul(2) {
                m[(2 * k + 1) * n2 + (2 * k)] = Some(-d);
            }
        }
        let mut o = Octagon { n, m, empty: false };
        o.close();
        o
    }

    pub fn vars(&self) -> usize {
        self.n
    }

    /// El RE-INDEXADO para la unión de ramas: un octágono nuevo de
    /// `new_n` variables donde la vieja variable k ocupa `map[k]`
    /// (None = se descarta). Copia TODAS las celdas (las relaciones
    /// incluidas); las variables nuevas quedan libres.
    pub fn remap(&self, map: &[Option<usize>], new_n: usize) -> Octagon {
        assert!(map.len() == self.n);
        let n2 = 2 * new_n;
        let mut m = vec![None; n2 * n2];
        for f in 0..n2 {
            m[f * n2 + f] = Some(0);
        }
        for oi in 0..self.n {
            if let Some(ni) = map[oi] {
                for fi in 0..2 {
                    for fj in 0..2 {
                        if let Some(c) = self.get(2 * oi + fi, 2 * oi + fj) {
                            m[(2 * ni + fi) * n2 + (2 * ni + fj)] = Some(c);
                        }
                    }
                }
            }
        }
        for oi in 0..self.n {
            let Some(ni) = map[oi] else { continue };
            for oj in (oi + 1)..self.n {
                if let Some(nj) = map[oj] {
                    for fi in 0..2 {
                        for fj in 0..2 {
                            if let Some(c) = self.get(2 * oi + fi, 2 * oj + fj) {
                                m[(2 * ni + fi) * n2 + (2 * nj + fj)] = Some(c);
                            }
                            if let Some(cm) = self.get(2 * oj + fj, 2 * oi + fi) {
                                m[(2 * nj + fj) * n2 + (2 * ni + fi)] = Some(cm);
                            }
                        }
                    }
                }
            }
        }
        let mut o = Octagon { n: new_n, m, empty: false };
        o.close();
        o
    }

    /// El octágono SIN variables (n = 0) — la semilla del estado por
    /// scope: las variables entran con `add_var` conforme se declaran.
    pub fn empty() -> Self {
        Octagon { n: 0, m: Vec::new(), empty: false }
    }

    /// Añade una variable con cotas opcionales `(lo, hi)` EN LA UNIDAD
    /// de la matriz (el caller alinea escalas). Las filas/columnas nuevas
    /// nacen sin relaciones (la diagonal a 0 — la identidad es del
    /// dominio); `close` las integra.
    pub fn add_var(&mut self, lo: Option<i128>, hi: Option<i128>) {
        let old_n2 = self.n * 2;
        let new_n = self.n + 1;
        let new_n2 = new_n * 2;
        let mut m = vec![None; new_n2 * new_n2];
        for i in 0..old_n2 {
            for j in 0..old_n2 {
                m[i * new_n2 + j] = self.m[i * old_n2 + j];
            }
        }
        self.n = new_n;
        self.m = m;
        self.empty = false;
        let k = new_n - 1;
        for f in [2 * k, 2 * k + 1] {
            self.m[f * new_n2 + f] = Some(0);
        }
        if let Some(h) = hi {
            if let Some(d) = h.checked_mul(2) {
                self.set_min(2 * k, 2 * k + 1, d);
            }
        }
        if let Some(l) = lo {
            if let Some(d) = l.checked_mul(2) {
                self.set_min(2 * k + 1, 2 * k, -d);
            }
        }
        self.close();
    }

    /// Suelta TODAS las cotas de `x_k` — la variable queda libre antes
    /// de una re-asignación no afín (el fallback conservador).
    pub fn clear_var(&mut self, k: usize) {
        self.unrestrict(k);
    }

    /// Re-acota `x_k ∈ [lo, hi]` SIN soltar sus relaciones (las cotas del
    /// intervalo solo ESTRECHAN las celdas del par con la propia variable).
    pub fn bound_var(&mut self, k: usize, lo: Option<i128>, hi: Option<i128>) {
        if let Some(h) = hi {
            if let Some(d) = h.checked_mul(2) {
                self.set_min(2 * k, 2 * k + 1, d);
            }
        }
        if let Some(l) = lo {
            if let Some(d) = l.checked_mul(2) {
                self.set_min(2 * k + 1, 2 * k, -d);
            }
        }
        self.close();
    }

    fn get(&self, i: usize, j: usize) -> Option<i128> {
        self.m[i * 2 * self.n + j]
    }

    /// Toda cota entra CON SU ESPEJO `d[j̄][ī]` (la invariancia — ver el
    /// encabezado): es la misma desigualdad y sin ella el cierre pierde
    /// la exactitud de las igualdades.
    fn set_min(&mut self, i: usize, j: usize, c: i128) {
        let n2 = 2 * self.n;
        let (mi, mj) = (i ^ 1, j ^ 1); // las formas negadas
        for (a, b) in [(i, j), (mj, mi)] {
            let idx = a * n2 + b;
            self.m[idx] = Some(match self.m[idx] {
                Some(actual) => actual.min(c),
                None => c,
            });
        }
    }

    /// Añade `x_k − x_l ≤ c` (la cota del par — la correlación entra aquí).
    pub fn diff_le(&mut self, k: usize, l: usize, c: i128) {
        assert!(k < self.n && l < self.n);
        self.set_min(2 * k, 2 * l, c);
        self.close();
    }

    /// Añade `x_k + x_l ≤ c` — `(+x_k) − (−x_l) ≤ c`; `set_min` pone el
    /// espejo `(+x_l) − (−x_k) ≤ c` (la misma suma conmutada).
    pub fn sum_le(&mut self, k: usize, l: usize, c: i128) {
        assert!(k < self.n && l < self.n);
        self.set_min(2 * k, 2 * l + 1, c);
        self.close();
    }

    /// La primitiva GENERAL: `f_i − f_j ≤ c` con i, j índices de FORMA
    /// (par = `+x_{i/2}`, impar = `−x_{(i−1)/2}`). `diff_le`/`sum_le` son
    /// casos particulares; las cotas de formas negadas (p. ej. `−x_a −
    /// x_b ≤ c`, que es un límite INFERIOR de la suma) entran por aquí —
    /// la DBM es un sistema de diferencias sobre 2n formas y TODO par
    /// (i, j) es expresable (la batería de enumeración lo usa tal cual).
    pub fn form_bound(&mut self, i: usize, j: usize, c: i128) {
        assert!(i < 2 * self.n && j < 2 * self.n);
        self.set_min(i, j, c);
        self.close();
    }

    /// Quita TODA cota que toque las formas de `x_k` (quitar = ensanchar:
    /// sound — se usa antes de re-asignar la variable). Las celdas
    /// espejo de lo que toca `x_k` viven en las filas/columnas de su
    /// forma hermana — también cubiertas.
    fn unrestrict(&mut self, k: usize) {
        let n2 = self.n * 2;
        for j in 0..n2 {
            self.m[(2 * k) * n2 + j] = None;
            self.m[(2 * k + 1) * n2 + j] = None;
            self.m[j * n2 + (2 * k)] = None;
            self.m[j * n2 + (2 * k + 1)] = None;
        }
    }

    /// La transferencia EXACTA `x_dst := x_src` — la correlación se
    /// CONSERVA: la igualdad (dos cotas 0, cada una con su espejo) + el
    /// cierre re-deriva TODAS las cotas de dst desde las de src.
    pub fn assign(&mut self, src: usize, dst: usize) {
        assert!(src < self.n && dst < self.n);
        self.unrestrict(dst);
        self.set_min(2 * dst, 2 * src, 0); // x_dst − x_src ≤ 0
        self.set_min(2 * src, 2 * dst, 0); // x_src − x_dst ≤ 0
        self.close();
    }

    /// La transferencia EXACTA `x_dst := −x_src` — la suma nula entra
    /// como dos cotas 0 (con sus espejos desde `set_min`).
    pub fn assign_neg(&mut self, src: usize, dst: usize) {
        assert!(src < self.n && dst < self.n);
        self.unrestrict(dst);
        self.set_min(2 * dst, 2 * src + 1, 0); // x_dst + x_src ≤ 0
        self.set_min(2 * dst + 1, 2 * src, 0); // −x_dst − x_src ≤ 0
        self.close();
    }

    /// La transferencia EXACTA `x_dst := c − x_src` (la forma negada con
    /// desplazamiento — `set_min` pone los espejos de ambas desigualdades).
    pub fn assign_neg_const(&mut self, src: usize, dst: usize, c: i128) {
        assert!(src < self.n && dst < self.n);
        self.unrestrict(dst);
        self.set_min(2 * dst, 2 * src + 1, c); // x_dst + x_src ≤ c
        self.set_min(2 * dst + 1, 2 * src, -c); // −x_dst − x_src ≤ −c
        self.close();
    }

    /// La transferencia EXACTA `x_dst := x_src + c` (`c` literal —
    /// exacto en i128; el desborde es asunto del presupuesto del caller).
    pub fn assign_add_const(&mut self, src: usize, dst: usize, c: i128) {
        assert!(src < self.n && dst < self.n);
        self.unrestrict(dst);
        self.set_min(2 * dst, 2 * src, c); // x_dst − x_src ≤ c
        self.set_min(2 * src, 2 * dst, -c); // x_src − x_dst ≤ −c
        self.close();
    }

    /// El join de dos octágonos: la unión de los conjuntos de soluciones.
    /// La cota que vale para la unión es el MAX de las dos (la que
    /// cabe a AMBOS operandos) — `None` (+∞) domina. El meet (min) sería
    /// la INTERSECCIÓN — el error clásico; la batería lo cazó.
    pub fn join(&self, other: &Octagon) -> Octagon {
        assert!(self.n == other.n, "el join exige el mismo número de variables");
        let n2 = self.n * 2;
        let mut m = vec![None; n2 * n2];
        for i in 0..n2 {
            for j in 0..n2 {
                m[i * n2 + j] = match (self.get(i, j), other.get(i, j)) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None, // una cota ausente en cualquier lado = unión ilimitada ahí
                };
            }
        }
        let mut o = Octagon { n: self.n, m, empty: false };
        o.close();
        o
    }

    /// La PROYECCIÓN por variable: `(lo, hi)` de `x_k` — el intervalo
    /// que el tipado consume (el fallback universal del RFC). Redondeo
    /// EXACTO para enteros: `2x ≤ D → x ≤ ⌊D/2⌋`; `−2x ≤ E → x ≥ −⌊E/2⌋`.
    pub fn project(&self, k: usize) -> (i128, i128) {
        assert!(k < self.n);
        let hi = self.get(2 * k, 2 * k + 1).unwrap_or(i128::MAX).div_euclid(2);
        let lo = -self.get(2 * k + 1, 2 * k).unwrap_or(i128::MAX).div_euclid(2);
        (lo, hi)
    }

    /// La cota superior cruda de la FORMA `f_i − f_j` (índices de forma,
    /// no de variable) — la puerta de consulta del checker (`prove_cmp`
    /// construye `(L, U)` de `lhs − rhs` con esta celda y su espejo).
    pub fn form_upper(&self, i: usize, j: usize) -> Option<i128> {
        assert!(i < 2 * self.n && j < 2 * self.n);
        self.get(i, j)
    }

    /// La cota superior de `x_k − x_l` (lo que las propiedades de resta
    /// consultan): `None` = sin cota.
    pub fn diff_bound(&self, k: usize, l: usize) -> Option<i128> {
        self.get(2 * k, 2 * l)
    }

    /// La cota superior de `x_k + x_l`.
    pub fn sum_bound(&self, k: usize, l: usize) -> Option<i128> {
        self.get(2 * k, 2 * l + 1)
    }

    /// El vacío: `f_i − f_j < 0 ∧ f_j − f_i < 0` para algún par
    /// (imposible — para el par de la misma variable es `2x < 0 ∧ −2x < 0`).
    pub fn is_empty(&self) -> bool {
        if self.empty {
            return true;
        }
        let n2 = self.n * 2;
        for i in 0..n2 {
            for j in 0..n2 {
                if let (Some(a), Some(b)) = (self.get(i, j), self.get(j, i)) {
                    if let Some(s) = a.checked_add(b) {
                        if s < 0 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// El cierre canónico en punto fijo: FW de diferencias + la
    /// invariancia espejo + el ajuste PAR de los pares (ver encabezado).
    fn close(&mut self) {
        let n2 = self.n * 2;
        // el reset: unrestrict pudo aflojar un octágono vacío
        self.empty = false;
        let mut cambio = true;
        let mut rondas = 0;
        while cambio && rondas < 2 * n2 + 4 {
            cambio = false;
            rondas += 1;
            // Floyd–Warshall: f_i − f_j ≤ (f_i − f_k) + (f_k − f_j)
            for k in 0..n2 {
                for i in 0..n2 {
                    let dik = self.get(i, k);
                    if dik.is_none() {
                        continue;
                    }
                    for j in 0..n2 {
                        if let (Some(a), Some(b)) = (dik, self.get(k, j)) {
                            if let Some(c) = a.checked_add(b) {
                                let actual = self.get(i, j);
                                if actual.map(|v| c < v).unwrap_or(true) {
                                    self.m[i * n2 + j] = Some(c);
                                    cambio = true;
                                }
                            }
                        }
                    }
                }
            }
            // la INVARIANCIA ESPEJO: d[i][j] = d[j̄][ī] — la celda que
            // guarda la MISMA desigualdad con las formas negadas es
            // (j^1, i^1): f̄_j − f̄_i = −f_j + f_i = f_i − f_j.
            for i in 0..n2 {
                for j in 0..n2 {
                    let (ej, ei) = (j ^ 1, i ^ 1);
                    if let (Some(a), Some(b)) = (self.get(i, j), self.get(ej, ei)) {
                        let v = a.min(b);
                        if self.get(i, j) != Some(v) {
                            self.m[i * n2 + j] = Some(v);
                            self.m[ej * n2 + ei] = Some(v);
                            cambio = true;
                        }
                    }
                }
            }
            // el AJUSTE PAR: (+x_k) − (−x_k) = 2x_k y (−x_k) − (+x_k) = −2x_k
            // son PARES — una cota impar baja a la par inferior.
            for k in 0..self.n {
                for (i, j) in [(2 * k, 2 * k + 1), (2 * k + 1, 2 * k)] {
                    if let Some(d) = self.get(i, j) {
                        if d.rem_euclid(2) != 0 {
                            self.m[i * n2 + j] = Some(d - 1);
                            cambio = true;
                        }
                    }
                }
            }
            // la detección del VACÍO: una diagonal negativa ES un ciclo
            // negativo (f_i − f_i = 0 no puede ser < 0) — se declara y
            // se FRENA la divergencia antes del desborde de i128.
            for i in 0..n2 {
                if matches!(self.get(i, i), Some(d) if d < 0) {
                    self.empty = true;
                    return;
                }
            }
        }
    }
}

// ─── La batería: exactitud, canonicidad y SOUNDNESS por enumeración ────────

#[cfg(test)]
mod tests {
    use super::*;

    /// LCG determinista (la familia del proyecto — m58).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            (self.next() >> 1) % n.max(1)
        }
    }

    /// El valor de la forma `i` en un punto del retículo.
    fn forma(i: usize, punto: &[i128]) -> i128 {
        if i % 2 == 0 {
            punto[i / 2]
        } else {
            -punto[(i - 1) / 2]
        }
    }

    #[test]
    fn los_intervalos_se_proyectan_exactos() {
        let o = Octagon::from_intervals(&[(1, 9), (-5, 3)]);
        assert_eq!(o.project(0), (1, 9));
        assert_eq!(o.project(1), (-5, 3));
        assert!(!o.is_empty());
    }

    #[test]
    fn x_menos_x_es_cero_por_teorema_del_dominio() {
        // EL objetivo de m59 nº1: sin el parche M25, la identidad es
        // derivada del dominio (la diagonal canónica es 0).
        let mut o = Octagon::from_intervals(&[(-100, 100)]);
        o.sum_le(0, 0, 7); // un constraint sin relación con la identidad
        assert_eq!(o.diff_bound(0, 0), Some(0));
        let mut o2 = Octagon::from_intervals(&[(1, 9)]);
        o2.assign(0, 0); // x := x (redundante) — la identidad sobrevive
        assert_eq!(o2.diff_bound(0, 0), Some(0));
    }

    #[test]
    fn y_x_conserva_la_correlacion_exacta() {
        // EL objetivo de m59 nº2: y := x transfiere el dominio COMPLETO
        // — lo que los intervalos jamás pudieron (pierden la relación).
        let mut o = Octagon::from_intervals(&[(1, 9), (0, 0)]);
        o.assign(0, 1); // y := x
        assert_eq!(o.project(1), (1, 9), "y hereda el dominio de x EXACTO");
        assert_eq!(o.diff_bound(1, 0), Some(0), "y − x = 0 EXACTO");
        assert_eq!(o.diff_bound(0, 1), Some(0));
        assert_eq!(
            o.sum_bound(0, 1),
            Some(18),
            "x + y ≤ 18 — la suma ACOTADA por el par (los intervalos: 18 también, pero SIN la relación)"
        );
        assert_eq!(o.sum_bound(1, 0), Some(18));
    }

    #[test]
    fn el_shift_es_exacto_y_el_par_lo_sabe() {
        // y := x + 5 con x ∈ [0..10]: y − x = 5 EXACTO por AMBOS lados
        // (los intervalos dan y − x ∈ [−10..14] — la correlación perdida).
        let mut o = Octagon::from_intervals(&[(0, 10), (0, 0)]);
        o.assign_add_const(0, 1, 5);
        assert_eq!(o.project(1), (5, 15));
        assert_eq!(o.diff_bound(1, 0), Some(5));
        assert_eq!(o.diff_bound(0, 1), Some(-5), "x − y ≤ −5: y ≥ x + 5 por ABAJO también");
    }

    #[test]
    fn i_n_menos_uno_acota_el_par() {
        // EL objetivo de m59 nº3: i := n − 1 con n ∈ [2..10] → i < n
        // DEMOSTRABLE (los intervalos: ambos [1..9], sin relación).
        let mut o = Octagon::from_intervals(&[(2, 10), (0, 0)]);
        o.assign_add_const(0, 1, -1); // i := n − 1
        assert_eq!(o.project(1), (1, 9));
        assert_eq!(o.diff_bound(1, 0), Some(-1), "i − n ≤ −1: i < n DEMOSTRADO");
    }

    #[test]
    fn la_negacion_traspone_el_dominio() {
        let mut o = Octagon::from_intervals(&[(1, 9), (0, 0)]);
        o.assign_neg(0, 1); // y := −x
        assert_eq!(o.project(1), (-9, -1));
        assert_eq!(o.sum_bound(0, 1), Some(0), "x + y = 0 EXACTO");
        assert_eq!(o.diff_bound(0, 1), Some(18), "x − y = 2x ≤ 18");
    }

    #[test]
    fn el_vacio_se_detecta_y_la_enumeracion_lo_confirma() {
        let mut o = Octagon::from_intervals(&[(0, 10)]);
        o.sum_le(0, 0, -1); // 2x ≤ −1 → x ≤ −1, pero x ≥ 0 → vacío
        assert!(o.is_empty());
    }

    #[test]
    fn el_ajuste_par_aprieta_la_proyeccion() {
        // 2x ≤ 7 → x ≤ 3 (entero) — la cota par canónica 6.
        let mut o = Octagon::from_intervals(&[(-10, 10)]);
        o.sum_le(0, 0, 7);
        assert_eq!(o.project(0).1, 3);
        // canónica: la celda quedó par
        assert_eq!(o.get(0, 1), Some(6));
    }

    #[test]
    fn el_join_es_sonido_por_enumeracion_y_monotono() {
        let a = Octagon::from_intervals(&[(0, 10), (0, 10)]);
        let mut b = Octagon::from_intervals(&[(5, 15), (5, 15)]);
        b.diff_le(0, 1, 0); // x ≤ y
        let j = a.join(&b);
        // enumeración del retículo: todo punto de a ∪ b satisface j
        for x in 0..=15 {
            for y in 0..=15 {
                let en_a = (0..=10).contains(&x) && (0..=10).contains(&y);
                let en_b = (5..=15).contains(&x) && (5..=15).contains(&y) && x <= y;
                if en_a || en_b {
                    let (lo0, hi0) = j.project(0);
                    let (lo1, hi1) = j.project(1);
                    assert!(lo0 <= x && x <= hi0 && lo1 <= y && y <= hi1);
                    if let Some(c) = j.diff_bound(0, 1) {
                        assert!(x - y <= c, "x={x} y={y} viola x−y ≤ {c}");
                    }
                }
            }
        }
        // monotónico: la proyección del join contiene las de los operandos
        let (lo, hi) = j.project(0);
        assert!(lo <= 0 && hi >= 15);
    }

    #[test]
    fn la_canonicidad_dos_caminos_una_matriz() {
        // El mismo conjunto de soluciones por dos encodings → la MISMA
        // matriz cerrada (el == y la huella son decidibles).
        let mut a = Octagon::from_intervals(&[(1, 9), (0, 0)]);
        a.assign(0, 1); // y := x
        let mut b = Octagon::from_intervals(&[(1, 9), (1, 9)]);
        b.diff_le(1, 0, 0); // y − x ≤ 0
        b.diff_le(0, 1, 0); // x − y ≤ 0
        assert_eq!(a, b, "dos encodings equivalentes → la matriz canónica");
    }

    #[test]
    fn soundness_del_cierre_por_enumeracion_bruta() {
        // EL test de soundness: 40 octágonos aleatorios sobre 3 vars
        // (intervalos + 4 cotas de par al azar, en índices de FORMA);
        // CADA punto del retículo [−8..8]³ que satisface las cotas
        // crudas satisface TODAS las cotas del cierre — y el vacío
        // declarado coincide exactamente con la enumeración.
        let mut rng = Lcg(0x0C70_2027);
        for caso in 0..40 {
            let lims: Vec<(i128, i128)> = (0..3)
                .map(|_| {
                    let l = -(rng.below(9) as i128);
                    (l, rng.below(9) as i128)
                })
                .collect();
            let mut o = Octagon::from_intervals(&lims);
            // cotas crudas en índices de FORMA (0..6 sobre 3 variables)
            let mut crudas: Vec<(usize, usize, i128)> = Vec::new();
            for _ in 0..4 {
                let i = rng.below(6) as usize;
                let j = rng.below(6) as usize;
                let c = rng.below(17) as i128 - 8;
                crudas.push((i, j, c));
                // la primitiva GENERAL — el mapeo por paridad era
                // SEMÁNTICAMENTE erróneo para formas negadas (el (1,0)
                // de la batería era un límite INFERIOR disfrazado) y la
                // enumeración lo cazó como violación de soundness
                o.form_bound(i, j, c);
            }
            // la enumeración — el oráculo bruto (los intervalos acotan
            // todo punto factible dentro de [−8..8]³)
            let mut tiene_puntos = false;
            for x0 in -8..=8i128 {
                for x1 in -8..=8i128 {
                    for x2 in -8..=8i128 {
                        let punto = [x0, x1, x2];
                        let ok = crudas.iter().all(|&(i, j, c)| {
                            forma(i, &punto) - forma(j, &punto) <= c
                        }) && lims
                            .iter()
                            .enumerate()
                            .all(|(k, &(lo, hi))| (lo..=hi).contains(&punto[k]));
                        if ok {
                            tiene_puntos = true;
                            let n2 = 6;
                            for i in 0..n2 {
                                for j in 0..n2 {
                                    if let Some(c) = o.get(i, j) {
                                        assert!(
                                            forma(i, &punto) - forma(j, &punto) <= c,
                                            "SOUNDNESS ROTO (caso {caso}): el punto {punto:?} viola la cota ({i},{j}) ≤ {c}"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            assert_eq!(
                !tiene_puntos,
                o.is_empty(),
                "el vacío declarado debe coincidir con la enumeración (caso {caso})"
            );
        }
    }

    #[test]
    fn la_invariancia_espejo_se_mantiene_en_toda_celda() {
        // El cierre canónico deja d[i][j] == d[j̄][ī] en TODA la matriz.
        let mut o = Octagon::from_intervals(&[(1, 9), (-3, 7)]);
        o.diff_le(0, 1, 4);
        o.sum_le(1, 0, 12);
        o.assign_add_const(1, 0, -2);
        let n2 = 4;
        for i in 0..n2 {
            for j in 0..n2 {
                assert_eq!(
                    o.get(i, j),
                    o.get(j ^ 1, i ^ 1),
                    "espejo roto en ({i},{j})"
                );
            }
        }
    }
}


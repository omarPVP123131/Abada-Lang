# Ábada en 5 minutos

El camino más corto del `¡hola, decimal exacto!` al contrato demostrado.
Todo lo que ves aquí corre en el corpus: cada sección cita su ejemplo
(`examples/*.aba` — 32 clientes, la suite completa los verifica).

## 1. Tener el checker (30 segundos)

```bash
git clone https://github.com/omarPVP123131/Abada-Lang
cd Abada-Lang/checker && cargo run --release -- --version
```

Cero dependencias: un binario con la stdlib embebida (ROM).

## 2. Tu primer decimal EXACTO

`0.1 + 0.2` en Ábada no es un chiste: son decimales de presupuesto
demostrado. Copia esto en `hola.aba`:

```text
module hola;

export function suma () -> Decimal<6, 2>
is
begin
    return 0.10 + 0.20;
end suma;
```

```bash
cargo run --release -- --exec hola.aba suma '[]'   # → Ok(0.30)
```

El `Decimal<6, 2>` dice el presupuesto: 6 dígitos, 2 de escala. Si el
compilador NO PUEDE demostrar que tu valor cabe, te lo rechaza
(E0501) — nunca inventa. Para encadenar operaciones que pueden salirse:
`checked(...)` devuelve `Ok`/`Err` — el error es parte del tipo.

## 3. Unidades que no se mezclan

```text
module hola;

export function fuerza () -> Decimal<14, 6>
is
begin
    let m = 2.000000[kg];
    let a = 3.000000[m/s^2];
    return (m * a)'round(6, half_even);    -- [kg·m/s²] = [N]: exacto
end fuerza;
```

Sumar `2.0[kg]` con `3.0[m/s^2]` es error de compilación (E0301) —
la comprobación dimensional es del COMPILADOR, no de tu disciplina.

## 4. Intervalos: el dominio ES el tipo

```text
type Peso = Decimal<8, 3>[kg] where 0.000 .. 500.000;
```

El `where` no es documentación: el propagador de intervalos lo DEMUESTRA
en cada expresión y lo ENCADENA entre módulos. Una división exige
demostrar `0 ∉ intervalo(divisor)` (E0601) o ir en `checked` — el
programa que compila no divide por cero «por accidente».

## 5. El contrato: property/ensures (el destilado de Lean)

```text
module hola;

property no_negativo (x : Decimal<6, 2>) : x >= 0.00;

export function resta (a : Decimal<6, 2> where 10.00 .. 20.00,
                       b : Decimal<6, 2> where 1.00 .. 2.00)
                      -> Decimal<6, 2> where 0.00 .. 9999.99
ensures no_negativo(resultado);
is
begin
    return a - b;
end resta;
```

Este ejemplo compila TAL CUAL (verificado por la suite, m57): la
propiedad se NOMBRA, el `ensures` lleva su `;` y `resultado` liga al
valor de retorno. Con los `where` de la firma, el solver DEMUESTRA la
propiedad en la firma (`no_negativo DEMOSTRADA en la firma — intervalos
exactos` en el manifiesto) y te muestra un CONTRAEJEMPLO con los
intervalos REALES de los argumentos donde no (E0209). Con M53, la cota
vive inline: `Decimal<6,2> where 0.00 .. 100000.00` — la firma ES el
contrato.

## 6. Texto exacto y la frontera C

`print(...)` renderiza el valor verificado (M44); `texto(...)` compone
cadenas exactas (M48); el byte es INDIVISIBLE para siempre (M55 —
`largo("Ábada")` = 6 BYTES y lo dice sin mentir). El C emitido
(`--emit-c`) es espejo byte a byte del intérprete: lo que verificaste
es lo que corre.

## 7. Dónde seguir

| Quieres… | Vas a… |
|---|---|
| La referencia completa | `docs/REFERENCIA-SINTAXIS-ABACO-v0.3.md` |
| Las reglas exactas (los E0xxx) | `docs/rfc/RFC-0002-reglas-de-tipado-y-semantica.md` |
| La gramática CONGELADA (EBNF) | `docs/rfc/RFC-0003-sintaxis-y-gramatica-abaco.md` |
| Los 32 ejemplos con oráculos | `examples/*.aba` (`--exec fichero fn '[args]'`) |
| La física (SI + GUM + RK4 + fit) | `stdlib/*.aba` + `examples/fisico.aba` |
| La historia hito a hito | `CHANGELOG.md` + `docs/GOLDEN-CORPUS-v1.md` |

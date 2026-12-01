# MANIFIESTO DE RESPALDO — Ábaco

El respaldo del proyecto es **auditable**: cada artefacto tiene ID de Drive
y procedimiento de recuperación probado. Política: cada cierre de hito sube
(a) tarball ⭐ con `.git` incluido y (b) los docs que cambian como archivos
individuales ⭐. La historia completa es **19/19 tarballs** en Drive.

## 1. Tarballs (histórico completo, todos ⭐)

| Tarball | ID de Drive | Hitos que cubre |
|---|---|---|
| abaco-mvp-v0.4.0.tar.gz | `1TFj02KoCeGIaL06ghXdwzSkNMBQ4gaNM` | M0…M19 |
| abaco-v0.4.1-m20.tar.gz | `1FjIvFtjMauo4GJ7jxr9iziBVPyTbUI3B` | M20 (unidades comodín) |
| abaco-v0.4.2-m21.tar.gz | `13Jhbt648tYN11-xDvxQ637RCFe7tIH1M` | M21 (matrices genéricas) |
| abaco-v0.4.3-m22.tar.gz | `1UezzWO5tufNcirAMcZEfr0FD2Ky8aeIl` | M22 ('mod exacto) |
| abaco-v0.4.4-m23.tar.gz | `1ZQ8bFb2bQUZhGv0EneblxHWzY1rzKZCd` | M23 ('nroot) |
| abaco-v0.4.5-m24.tar.gz | `1nwjnblHW-6Q6PkQJq4PjTz5T8-bM9QVm` | M24 (std.random) |
| abaco-v0.4.6-m25.tar.gz | `1Cp1CK_0pNDVFeIMsgg883CZbjQy1DXFR` | M25 (identidad de intervalos) |
| abaco-v0.4.7-m26.tar.gz | `112LU0E-L6dVkoBD6Gc5540yocZvTm95C` | M26 (formatter canónico) |
| abaco-v0.4.8-m27.tar.gz | `1ekuOmqXeioBI5CNvlOtTZv-s4Kl6cYqg` | M27 (LSP I) |
| abaco-v0.4.9-m28.tar.gz | `1aWz0vclOwvhWKLNiBowwjXIBKwdQWsev` | M28 (LSP II) |
| abaco-v0.4.10-m29.tar.gz | `1PF3ejD7SiYgJI3CNS4-RbivqMWUPrw35` | M29 (LSP III) |
| abaco-v0.4.11-m30.tar.gz | `1x9yoj294XIOQrrYW-8hf0cZtKyPQXQQf` | M30 (leer_csv) |
| abaco-v0.4.12-m31.tar.gz | `13YzjrevzB3H9J9T2ZyHdEqS2hpZvSqjJ` | M31 (pkg) |
| abaco-v0.4.13-m32.tar.gz | `1o3X6lydT8g4b0C_6eKrK9l4WFTJIAafg` | M32 (Monte Carlo) |
| abaco-v0.5.0-m33.tar.gz | `1GXpVJRkghXKZkCCKxZ8DCw3lhDr_zNAy` | M33 (workspace 7 crates) |
| abaco-v0.5.1-m34.tar.gz | `1InZJTlJJOwZcsglbeZGXTKybb4zZgV2e` | M34 (property/ensures) |
| abaco-v0.5.2-m35.tar.gz | `1ayMZCatyfBwpsYNVUgsO3CqY0Vp6RV9C` | M35 (audit + watermark) |
| abaco-v0.5.3-m36.tar.gz | `1-1HuuwxsmCvRHVCFPuy4SVbQqBMgnZ2z` | M36 (std.physics + GUM) |
| abaco-v0.5.4-m37.tar.gz | `19R6gA6bTKPgr4Yr3oDaJ5ukKGcqdOfuJ` | M37 (std.errprop + GUM por modelo) |

**Estado actual (M37):** commit `12fba8d`, tag `v0.5.4-m37`, suite 483/483
`--workspace`, 0 warnings, humo 20/20.

## 2. Docs individuales ⭐ (además del tarball)

| Documento | ID de Drive |
|---|---|
| README-v0.5.3-m36.md | `1t6iuJpDSILK7F-dqIkX3DCEKUhFuyl0U` |
| ARQUITECTURA-v0.5.3-m36.md | `1mbaGzO91acQF0NfUaY4yYcfggKSAEzyA` |
| GOLDEN-CORPUS-v1-m36.md | `1djKAeVTYdmZoUW7HF-JXofx2hwxN1LrQ` |
| EVALUACION-MADUREZ-v0.4-m36.md | `138ApkzU96divIg1a9xUfAnMKRUrd5n7W` |
| MANIFIESTO-BACKUP-v0.5.3-m36.md | `1hZCqgUmUMlBDKFStlQAyEwbIJzSf8JPI` |
| README-v0.5.2-m35.md (histórico) | `13McenLErzSSLx3ogRU3febdXfzKqUWO1` |
| ARQUITECTURA-v0.5.2-m35.md (histórico) | `1a5Bg_7DiOhG62hyCcP6N_sGdXuOwBGYb` |
| ABACO-VS-LEAN-v0.5.0-m33.md | `1RGgzh5Vus3MA3ibCO65NMMMiXH5Ir3g3` |
| GOLDEN-CORPUS-v1-m35.md (histórico) | `1Mij-AwF26VZPeDkizrmU2ZkYeBEQH2-_` |
| EVALUACION-MADUREZ-v0.4-m35.md (histórico) | `1lp1B5QPJT3xlccZZXuXQj4xy7JwEdLyM` |

## 3. Google Docs vivos (sync por hito, verificado con find_text)

| Doc | ID | Estado |
|---|---|---|
| RFC-0002 (reglas de tipado) | `1wWsyoblfX2E5YBAuUyqlkGH0JNLRU3WEM1lZvmXvmcg` | v0.3.34 · M37 |
| RFC-0003 (sintaxis y gramática) | `1clE27PpyHW8tQsBQYNdvkFCJ0kVD6O4wVZ33S7jbQ-s` | v0.4.29 · M37 |

## 4. Procedimiento de recuperación (PROBADO en M33, M35, M36 y M37)

El sandbox puede perder `.git`, `~/.cargo` y `target/` — la recuperación es
determinista:

```bash
# 1. toolchain
curl -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable --profile minimal
source ~/.cargo/env

# 2. historial completo desde el ÚLTIMO tarball (incluye .git)
tar xzf abaco-v0.5.4-m37.tar.gz -C /home/user .git
git log --oneline -1   # 12fba8d M37

# 3. rebuild y verificación
cd checker && cargo build --release --workspace
cargo test --release --workspace   # 483/483
```

Probado: el árbol restaurado coincide **byte a byte** con el commit
(`git status --porcelain` = 0). Los tarballs del último hito también
persisten en el workspace local — la historia tiene redundancia doble
(local + Drive) y los docs viven en TRES capas: workspace, tarball y
archivo individual ⭐.

**Actualizado hasta M37 (v0.5.4):** docs individuales m37 en Drive —
README-v0.5.4-m37.md · ARQUITECTURA-v0.5.4-m37.md ·
GOLDEN-CORPUS-v1-m37.md · EVALUACION-MADUREZ-v0.4-m37.md ·
MANIFIESTO-BACKUP-v0.5.4-m37.md (este archivo).

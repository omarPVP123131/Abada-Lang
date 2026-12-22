//! EL BINARIO DEL KERNEL — `abada-kernel <certificado.json> <modulo.ab>`.
//!
//! La herramienta SEPARADA del RFC-0006 §4: lee el certificado del
//! refutador y el módulo, re-enumera el dominio con SU PROPIO evaluador
//! (de Bruijn, cero dependencias de abada-app) y contesta si el
//! certificado y su veredicto coinciden. La demostración = certificado +
//! verificador pequeño auditable a mano.

use std::fs;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("uso: abada-kernel <certificado.json> <modulo.ab>");
        std::process::exit(2);
    }
    let cert_txt = match fs::read_to_string(&args[0]) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: no se puede leer {}: {}", args[0], e);
            std::process::exit(2);
        }
    };
    let modulo = match fs::read_to_string(&args[1]) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: no se puede leer {}: {}", args[1], e);
            std::process::exit(2);
        }
    };
    println!("══ KERNEL DE BRUIJN — verificación independiente ══");
    match abada_kernel::verifica(&cert_txt, &modulo) {
        Ok(v) => {
            println!("veredicto del kernel: {}{}", v.veredicto_kernel, fmt_punto(&v.punto));
            if v.valido {
                println!("CERTIFICADO VÁLIDO — {}", v.razon);
            } else {
                println!("CERTIFICADO INVÁLIDO — {}", v.razon);
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("error: {}", e);
            std::process::exit(2);
        }
    }
}

fn fmt_punto(p: &Option<Vec<(String, i128)>>) -> String {
    match p {
        Some(pts) => {
            let parts: Vec<String> = pts.iter().map(|(n, v)| format!("{} = {}", n, v)).collect();
            format!(" ({})", parts.join(", "))
        }
        None => String::new(),
    }
}

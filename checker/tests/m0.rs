//! Suite de integración M0: el corpus completo debe comportarse exactamente
//! como espera RFC-0003 §7 (aceptar los canónicos, rechazar mutaciones).

use abada_checker::app::check;
use abada_checker::tools::corpus::{self, Expect};

#[test]
fn suite_m0_completa() {
    for case in corpus::suite() {
        let module = (case.build)();
        let out = check::check_module(&module);
        let rendered: Vec<String> = out.diags.iter().map(|d| d.render()).collect();
        match &case.expect {
            Expect::Accept => {
                assert!(out.ok, "debe aceptar {} — diagnósticos:\n{}", case.name, rendered.join("\n"));
            }
            Expect::Reject(code) => {
                assert!(!out.ok, "debe rechazar {} — pero no hubo diagnósticos", case.name);
                assert!(
                    out.diags.iter().any(|d| d.code == *code),
                    "esperaba {} en {} — diagnósticos:\n{}",
                    code.id(),
                    case.name,
                    rendered.join("\n")
                );
            }
        }
    }
}

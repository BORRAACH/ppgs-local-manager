//! A última rede de proteção: um pânico ao desenhar um quadro vira uma mensagem,
//! não o fim do aplicativo (regra herdada do PdfCraft).

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

/// Quadros seguidos que podem falhar antes de desistir: uma janela que falha
/// sempre não pode ser usada nem fechada por dentro.
const LIMITE: u32 = 3;

#[derive(Default)]
pub struct Guarda {
    seguidos: u32,
}

impl Guarda {
    /// Roda o quadro; devolve a mensagem do pânico, se houve um.
    pub fn proteger(&mut self, quadro: impl FnOnce()) -> Option<String> {
        let Err(causa) = catch_unwind(AssertUnwindSafe(quadro)) else {
            self.seguidos = 0;
            return None;
        };
        self.seguidos += 1;
        if self.seguidos >= LIMITE {
            resume_unwind(causa);
        }
        let texto = causa.downcast_ref::<&str>().map(|s| (*s).to_owned());
        Some(texto.or_else(|| causa.downcast_ref::<String>().cloned()).unwrap_or_else(|| "causa desconhecida".into()))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn um_panico_isolado_e_contido_mas_uma_sequencia_encerra() {
        let mut guarda = Guarda::default();
        for _ in 0..5 {
            assert_eq!(guarda.proteger(|| panic!("ops")).as_deref(), Some("ops"));
            assert_eq!(guarda.proteger(|| {}), None);
        }
        let sequencia =
            catch_unwind(AssertUnwindSafe(|| (0..LIMITE).for_each(|_| _ = guarda.proteger(|| panic!("ops")))));
        assert!(sequencia.is_err());
    }
}

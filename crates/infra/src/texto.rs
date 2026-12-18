//! O que os dois tipos de log têm em comum.

/// Tira as sequências de cor do terminal (`ESC [ … m` e parentes) e os outros
/// caracteres de controle.
pub fn sem_cores(texto: &str) -> String {
    let mut limpo = String::with_capacity(texto.len());
    let mut letras = texto.chars().peekable();
    while let Some(letra) = letras.next() {
        if letra == '\u{1b}' {
            if letras.next_if_eq(&'[').is_some() {
                letras.find(|c| ('\u{40}'..='\u{7e}').contains(c));
            }
        } else if letra == '\t' {
            limpo.push_str("    ");
        } else if !letra.is_control() {
            limpo.push(letra);
        }
    }
    limpo
}

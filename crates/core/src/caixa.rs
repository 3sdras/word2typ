//! Texto colado em CAIXA ALTA (comum em capas feitas no Word) volta à grafia
//! normal: nomes com iniciais maiúsculas, títulos com só a primeira letra.
//! Siglas (palavras sem vogal, como "XPTZ", ou entre parênteses, como "(UFE)")
//! são mantidas.

/// Partículas que ficam minúsculas no meio de nomes próprios e instituições.
const PARTICULAS: [&str; 16] = [
    "de", "da", "do", "das", "dos", "e", "em", "na", "no", "nas", "nos", "a", "o", "as", "os", "para",
];

/// Tem letras e nenhuma delas é minúscula?
pub fn toda_maiuscula(s: &str) -> bool {
    let letras: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
    letras.len() >= 2 && letras.iter().all(|c| !c.is_lowercase())
}

/// Siglas dos estados, que aparecem em "CIDADE EXEMPLO – GO".
const UFS: [&str; 27] = [
    "AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA", "PB", "PR", "PE", "PI",
    "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO",
];

fn e_sigla(w: &str) -> bool {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '(' && c != ')');
    if UFS.contains(&w) {
        return true;
    }
    if w.starts_with('(') && w.ends_with(')') {
        return true;
    }
    let letras: String = w.chars().filter(|c| c.is_alphabetic()).collect();
    !letras.is_empty() && !letras.to_lowercase().chars().any(|c| "aeiouáéíóúâêôãõàü".contains(c))
}

fn capitalizar(w: &str) -> String {
    let minusc = w.to_lowercase();
    let mut out = String::with_capacity(minusc.len());
    let mut feito = false;
    for c in minusc.chars() {
        if !feito && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            feito = true;
        } else {
            out.push(c);
        }
    }
    out
}

/// "UNIVERSIDADE FEDERAL DE EXEMPLO (UFE)" → "Universidade Federal de Exemplo (UFE)".
/// Só mexe se o texto estiver todo em maiúsculas.
pub fn nome(s: &str) -> String {
    if !toda_maiuscula(s) {
        return s.to_string();
    }
    s.split(' ')
        .enumerate()
        .map(|(i, w)| {
            if e_sigla(w) {
                w.to_string()
            } else if i > 0 && PARTICULAS.contains(&w.to_lowercase().as_str()) {
                w.to_lowercase()
            } else {
                capitalizar(w)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "TÍTULO FICTÍCIO NA XPTZ" → "Título fictício na XPTZ".
/// Nomes próprios ficam minúsculos: o usuário corrige à mão se precisar.
pub fn frase(s: &str) -> String {
    if !toda_maiuscula(s) {
        return s.to_string();
    }
    let mut primeira = true;
    s.split(' ')
        .map(|w| {
            let r = if e_sigla(w) {
                w.to_string()
            } else if primeira {
                capitalizar(w)
            } else {
                w.to_lowercase()
            };
            if w.chars().any(|c| c.is_alphabetic()) {
                primeira = false;
            }
            r
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomes_e_titulos() {
        assert_eq!(nome("FULANA BELTRANA DOS EXEMPLOS"), "Fulana Beltrana dos Exemplos");
        assert_eq!(nome("UNIVERSIDADE FEDERAL DE EXEMPLO (UFE)"), "Universidade Federal de Exemplo (UFE)");
        assert_eq!(nome("Fulana de Tal"), "Fulana de Tal");
        assert_eq!(nome("CIDADE EXEMPLO – GO"), "Cidade Exemplo – GO");
        assert_eq!(frase("A XPTZ E O TÍTULO FICTÍCIO"), "A XPTZ e o título fictício");
        assert_eq!(frase("uma proposta"), "uma proposta");
    }
}

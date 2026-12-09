//! Regras aplicadas nos dois modos, antes das regras específicas.

use serde_json::{json, Value};

use crate::ast::{self, raw_typst};

/// Marca de fim de figura, para as regras seguintes reconhecerem a figura.
pub const FIM_FIGURA: &str = "] // fim da figura";

fn so_negrito(inl: &[Value]) -> bool {
    !inl.is_empty()
        && inl.iter().any(|x| ast::tag(x) == "Strong")
        && inl.iter().all(|x| matches!(ast::tag(x), "Strong" | "Space" | "SoftBreak"))
}

/// Em documentos sem nenhum estilo de título, parágrafos curtos inteiramente
/// em negrito viram títulos: nível 1 se estiverem em maiúsculas, senão 2.
/// Devolve quantos títulos foram criados.
pub fn inferir_titulos(blocks: &mut [Value]) -> usize {
    if blocks.iter().any(|b| ast::header_level(b).is_some()) {
        return 0;
    }
    let mut n = 0;
    for b in blocks.iter_mut() {
        let Some(inl) = ast::para_inlines(b) else { continue };
        if !so_negrito(inl) {
            continue;
        }
        let texto = ast::block_text(b).trim().to_string();
        let palavras = texto.split_whitespace().count();
        if palavras == 0 || palavras > 12 || texto.ends_with(['.', ',', ';']) {
            continue;
        }
        let letras: Vec<char> = texto.chars().filter(|c| c.is_alphabetic()).collect();
        let maiusculas = !letras.is_empty() && letras.iter().all(|c| c.is_uppercase());
        let nivel = if maiusculas { 1 } else { 2 };
        // Desembrulha o negrito: o tema cuida do peso do título.
        let mut conteudo = Vec::new();
        for x in inl {
            if ast::tag(x) == "Strong" {
                conteudo.extend(ast::content(x).as_array().cloned().unwrap_or_default());
            } else {
                conteudo.push(x.clone());
            }
        }
        *b = json!({"t": "Header", "c": [nivel, ["", [], []], conteudo]});
        n += 1;
    }
    n
}

fn e_legenda(b: &Value) -> Option<String> {
    let estilo = ast::custom_style(b)?.to_lowercase();
    if !(estilo.contains("caption") || estilo.contains("legenda")) {
        return None;
    }
    Some(ast::block_text(b).trim().to_string())
}

/// "Figura 1 – Gráfico" → "Gráfico" (o Typst numera sozinho).
pub fn sem_rotulo(legenda: &str) -> String {
    let ws: Vec<&str> = legenda.split_whitespace().collect();
    let rotulos = ["figura", "tabela", "quadro", "gráfico", "grafico", "ilustração", "imagem", "fig."];
    let numero = ws.get(1).map_or(false, |w| {
        let w = w.trim_end_matches(['.', ':', '-', '–']);
        !w.is_empty() && w.chars().all(|c| c.is_ascii_digit() || c == '.')
    });
    if numero && rotulos.contains(&ws[0].to_lowercase().as_str()) {
        let mut k = 2;
        while k < ws.len() && matches!(ws[k], "-" | "–" | "—" | ":" | ".") {
            k += 1;
        }
        let resto = ws[k.min(ws.len())..].join(" ");
        return resto.trim_start_matches(['-', '–', '—', ':', '.', ' ']).to_string();
    }
    legenda.to_string()
}

fn so_imagem(b: &Value) -> bool {
    ast::para_inlines(b).map_or(false, |inl| {
        inl.iter().any(|i| ast::tag(i) == "Image")
            && inl.iter().all(|i| matches!(ast::tag(i), "Image" | "Space" | "SoftBreak"))
    })
}

/// Liga legendas do Word (estilo "Legenda"/"Caption") à figura ou tabela
/// vizinha: imagens viram `#figure(caption: ...)`, tabelas recebem a legenda.
pub fn legendas(blocks: Vec<Value>) -> Vec<Value> {
    let blocks = ast::agrupar_estilos(blocks);
    let mut out: Vec<Value> = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        let b = &blocks[i];
        if let Some(leg) = e_legenda(b) {
            let texto = sem_rotulo(&leg);
            // Legenda antes (padrão ABNT) ou depois da ilustração.
            let alvo = if blocks.get(i + 1).map_or(false, |x| so_imagem(x) || ast::tag(x) == "Table") {
                Some(i + 1)
            } else if out.last().map_or(false, |x| so_imagem(x) || ast::tag(x) == "Table") {
                Some(usize::MAX)
            } else {
                None
            };
            if let Some(pos) = alvo {
                let ilustracao = if pos == usize::MAX { out.pop().unwrap() } else { blocks[pos].clone() };
                // Envolve nós mesmos em #figure, em vez de usar a legenda de
                // tabela do pandoc, cuja saída muda entre versões.
                let tipo = if ast::tag(&ilustracao) == "Table" { "table" } else { "image" };
                out.push(raw_typst(format!(
                    "#figure(kind: {tipo}, caption: [{}])[",
                    ast::escape_markup(&texto)
                )));
                out.push(ilustracao);
                out.push(raw_typst(FIM_FIGURA));
                i = if pos == usize::MAX { i + 1 } else { pos + 1 };
                continue;
            }
        }
        out.push(b.clone());
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tira_rotulo_da_legenda() {
        assert_eq!(sem_rotulo("Figura 1 – Gráfico de exemplo"), "Gráfico de exemplo");
        assert_eq!(sem_rotulo("Tabela 2: Notas"), "Notas");
        assert_eq!(sem_rotulo("Gráfico de pizza"), "Gráfico de pizza");
    }
}

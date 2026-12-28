//! Relatório mostrado depois da conversão: o que corrigir, o que conferir e o
//! que foi feito. Só regras sobre o texto do Word, sem IA; vale para as duas
//! saídas (PDF e Word), porque trata do trabalho, não do arquivo gerado.

use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::abnt::TipoAbnt;
use crate::referencias;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Nivel {
    /// Falta ou erro que a norma não aceita.
    Corrigir,
    /// Pode estar certo: só o autor sabe.
    Conferir,
    Feito,
}

#[derive(Debug, Clone, Serialize)]
pub struct Achado {
    pub nivel: Nivel,
    pub texto: String,
    /// Trechos a procurar no documento.
    pub itens: Vec<String>,
}

impl Achado {
    pub fn novo(nivel: Nivel, texto: impl Into<String>) -> Self {
        Achado { nivel, texto: texto.into(), itens: Vec::new() }
    }
    pub fn com(nivel: Nivel, texto: impl Into<String>, itens: Vec<String>) -> Self {
        Achado { nivel, texto: texto.into(), itens }
    }
}

/// O que o leitor do .docx junta para a conferência.
#[derive(Default)]
pub struct Texto {
    /// Parágrafos (AST do pandoc) do texto, das notas e das tabelas.
    pub corpo: Vec<Value>,
    /// Parágrafos da seção de referências.
    pub referencias: Vec<Value>,
    pub legendas: Vec<String>,
    /// Texto corrido, sem as legendas, para achar as menções a ilustrações.
    pub corrido: String,
}

static RE_CHAVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"ligada à referência @(\S+)").unwrap());
static RE_ROTULO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(\p{L}+)\s+(\d+(?:\.\d+)*)").unwrap());
static RE_MENCAO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\p{L}+)\s+(?:n[º°.]\s*)?(\d+(?:\.\d+)*(?:\s*(?:,|e|a|ou|-|–)\s*\d+(?:\.\d+)*)*)").unwrap()
});
static RE_NUMEROS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(a|-|–)?\s*(\d+(?:\.\d+)*)").unwrap());

/// "figuras" → "figura"; sem acento, para "gráfico" e "grafico".
fn rotulo(p: &str) -> String {
    referencias::dobrar(p).trim_end_matches('s').to_string()
}

/// "Figura 2 – Mapa..." → "Figura 2"; legenda sem número, o começo dela.
pub(crate) fn curta(legenda: &str) -> String {
    match RE_ROTULO.find(legenda) {
        Some(m) => m.as_str().trim().to_string(),
        None if legenda.chars().count() > 60 => legenda.chars().take(60).collect::<String>() + "…",
        None => legenda.to_string(),
    }
}

/// Número sem zeros à esquerda ("02" → "2").
fn numero(n: &str) -> String {
    n.split('.').map(|p| Some(p.trim_start_matches('0')).filter(|p| !p.is_empty()).unwrap_or("0")).collect::<Vec<_>>().join(".")
}

/// Citações × lista de referências.
fn citacoes(t: &mut Texto, out: &mut Vec<Achado>) {
    let r = referencias::converter(&t.referencias);
    if r.entradas.is_empty() && r.manuais.is_empty() {
        return;
    }
    crate::obs::iniciar();
    let orfas = referencias::ligar_citacoes(&mut t.corpo, &r);
    let notas = crate::obs::tirar();
    let citadas: Vec<&str> = notas.iter().filter_map(|n| RE_CHAVE.captures(n)).map(|c| c.get(1).unwrap().as_str()).collect();
    // Uma vez só ("FULANO (2010)" e "Fulano (2010)") e sem as de segunda mão:
    // na citação com "apud", a lista só precisa da obra consultada.
    let apud: Vec<String> = t.corrido.lines().filter(|l| l.contains("apud")).map(referencias::dobrar).collect();
    let mut vistas = HashSet::new();
    let mut parecidas = HashSet::new();
    let orfas: Vec<String> = orfas
        .into_iter()
        .rev() // minúsculas depois das maiúsculas na ordenação: ficam as primeiras
        .filter(|o| vistas.insert(referencias::dobrar(o)))
        .filter_map(|o| {
            let (nome, ano) = o.rsplit_once(" (").map(|(n, a)| (referencias::dobrar(n), a.trim_end_matches(')').to_string()))?;
            let primeiro = nome.split([';', ',']).next().unwrap_or("").trim().to_string();
            let de_segunda = Regex::new(&format!(r"{}[^()]{{0,40}}{ano}[^()]{{0,25}}\bapud\b", regex::escape(&primeiro))).unwrap();
            if apud.iter().any(|l| de_segunda.is_match(l)) {
                return None;
            }
            // Mesmo sobrenome na lista, com outro ano.
            let outros: Vec<_> = r.entradas.iter().filter(|e| !e.entidade && e.sobrenomes.iter().any(|s| *s == primeiro) && e.ano != ano).collect();
            if outros.is_empty() {
                return Some(o);
            }
            parecidas.extend(outros.iter().map(|e| e.chave.clone()));
            let anos: Vec<&str> = outros.iter().map(|e| e.ano.as_str()).collect::<BTreeSet<_>>().into_iter().collect();
            Some(format!("{o}: na lista, o ano é {}", anos.join(", ")))
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if !orfas.is_empty() {
        out.push(Achado::com(
            Nivel::Corrigir,
            format!("{} citação(ões) sem referência na lista. Inclua a referência ou acerte o autor e o ano.", orfas.len()),
            orfas,
        ));
    }
    let chaves: HashSet<&str> = citadas.iter().copied().collect();
    let sobram: Vec<String> = r.entradas.iter().filter(|e| !chaves.contains(e.chave.as_str()) && !parecidas.contains(&e.chave)).map(|e| e.original.clone()).collect();
    if !sobram.is_empty() {
        out.push(Achado::com(
            Nivel::Conferir,
            format!("{} referência(s) da lista sem citação reconhecida no texto. A lista deve ter só o que foi citado.", sobram.len()),
            sobram,
        ));
    }
    if !r.manuais.is_empty() {
        out.push(Achado::com(
            Nivel::Conferir,
            format!("{} referência(s) fora dos padrões que o programa reconhece. Compare com a NBR 6023.", r.manuais.len()),
            r.manuais.iter().map(|m| format!("{m}…")).collect(),
        ));
    }
    if !citadas.is_empty() {
        out.push(Achado::novo(Nivel::Feito, format!("{} citação(ões) conferem com {} referência(s) da lista.", citadas.len(), chaves.len())));
    }
}

/// Ilustrações e tabelas: número repetido e falta de menção no texto (14724, 5.8).
fn ilustracoes(t: &Texto, out: &mut Vec<Achado>) {
    let mut mencoes: HashSet<(String, String)> = HashSet::new();
    for c in RE_MENCAO.captures_iter(&t.corrido) {
        let nome = rotulo(&c[1]);
        let mut anterior: Option<u32> = None;
        for n in RE_NUMEROS.captures_iter(&c[2]) {
            let atual = n[2].parse::<u32>().ok();
            if let (Some(_), Some(a), Some(b)) = (n.get(1), anterior, atual) {
                mencoes.extend((a..b.min(a + 100)).map(|k| (nome.clone(), k.to_string())));
            }
            mencoes.insert((nome.clone(), numero(&n[2])));
            anterior = atual;
        }
    }
    let (mut vistas, mut repetidas, mut sem_mencao) = (HashSet::new(), BTreeSet::new(), Vec::new());
    for l in &t.legendas {
        let Some(c) = RE_ROTULO.captures(l) else { continue };
        let id = (rotulo(&c[1]), numero(&c[2]));
        if !vistas.insert(id.clone()) {
            repetidas.insert(format!("{} {}", &c[1], &c[2]));
        } else if !mencoes.contains(&id) {
            sem_mencao.push(format!("{} {}", &c[1], &c[2]));
        }
    }
    if !repetidas.is_empty() {
        out.push(Achado::com(Nivel::Corrigir, "Número repetido em mais de uma legenda.", repetidas.into_iter().collect()));
    }
    if !sem_mencao.is_empty() {
        out.push(Achado::com(
            Nivel::Conferir,
            format!("{} ilustração(ões) ou tabela(s) que o texto não menciona pelo número. A NBR 14724 pede a menção.", sem_mencao.len()),
            sem_mencao,
        ));
    }
}

/// Elementos obrigatórios do tipo de trabalho que não aparecem no Word.
/// `linhas`: do documento, em minúsculas e sem numeração no começo.
fn obrigatorios(linhas: &[String], tipo: TipoAbnt, out: &mut Vec<Achado>) {
    use TipoAbnt::*;
    let comeca = |ps: &[&str]| linhas.iter().any(|l| ps.iter().any(|p| l.starts_with(p)));
    let chaves = comeca(&["palavras-chave", "palavras chave", "palavra-chave", "palavra chave", "descritores"]);
    let resumo = chaves || comeca(&["resumo"]);
    let monografia = matches!(tipo, Tcc | Dissertacao | Tese);
    let (mut faltam, norma) = (Vec::new(), if tipo == Artigo { "NBR 6022" } else if tipo == Relatorio { "NBR 10719" } else { "NBR 14724" });
    if (monografia || matches!(tipo, Relatorio | Artigo)) && !resumo {
        faltam.push("Resumo".to_string());
    }
    if monografia && !comeca(&["abstract", "resumen", "résumé", "resumé"]) {
        faltam.push("Resumo em outra língua (abstract)".into());
    }
    if (monografia || tipo == Artigo) && resumo && !chaves {
        faltam.push("Palavras-chave".into());
    }
    if tipo != Relatorio && !comeca(&["referências", "referencias", "bibliografia"]) && !linhas.iter().any(|l| l.ends_with("referências") && l.len() < 40) {
        faltam.push("Referências".into());
    }
    if !faltam.is_empty() {
        out.push(Achado::com(Nivel::Corrigir, format!("Não achei no Word elementos obrigatórios ({norma})."), faltam));
    }
}

pub fn conferir(mut t: Texto, linhas: &[String], tipo: TipoAbnt) -> Vec<Achado> {
    let mut out = Vec::new();
    obrigatorios(linhas, tipo, &mut out);
    citacoes(&mut t, &mut out);
    ilustracoes(&t, &mut out);
    out
}

/// Avisos da conversão para PDF. Os que a conferência já dá com a lista
/// completa (`conferir`) não se repetem.
pub fn dos_avisos(avisos: &[String]) -> Vec<Achado> {
    const JA_DITOS: [&str; 3] = ["Citações sem referência", "não reconhecida(s) ficaram como texto", "O Word não tem resumo"];
    const CORRIGIR: [&str; 6] = ["obrigatória pela", "não informado", "campos de modelo a preencher", "sem título: a NBR", "sem palavras-chave", "quadro de aviso"];
    avisos
        .iter()
        .filter(|a| !JA_DITOS.iter().any(|x| a.contains(x)))
        .map(|a| {
            let nivel = if CORRIGIR.iter().any(|x| a.contains(x)) {
                Nivel::Corrigir
            } else if a.to_lowercase().contains("confira") || a.contains("sem imagem") {
                Nivel::Conferir
            } else {
                Nivel::Feito
            };
            Achado::novo(nivel, a.clone())
        })
        .collect()
}

/// Do mais urgente ao menos, sem mudar a ordem dentro de cada nível.
pub fn ordenar(mut a: Vec<Achado>) -> Vec<Achado> {
    a.sort_by_key(|x| x.nivel as u8);
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(t: &str) -> Value {
        crate::word::paragrafo_ast(&[(false, t.to_string())])
    }

    #[test]
    fn citacoes_e_referencias() {
        let t = Texto {
            corpo: vec![p("Como diz Fulano (2010), isto é um exemplo (BELTRANO, 2015, p. 3).")],
            referencias: vec![p("FULANO, Exemplo. Livro fictício. Cidade Exemplo: Editora Fictícia, 2010."), p("SICRANO, Exemplo. Outro livro fictício. Cidade Exemplo: Editora Fictícia, 2001.")],
            ..Default::default()
        };
        let linhas: Vec<String> = ["resumo", "palavras-chave: a", "abstract", "referências"].map(String::from).into();
        let a = conferir(t, &linhas, TipoAbnt::Tcc);
        assert_eq!(a.len(), 3, "{a:?}");
        let t = Texto {
            corpo: vec![p("Para D’ Exemplo (1989), Sicrano (2003) e SICRANO (2003) erram (INVENTADO, 2003 apud IMAGINADO, 2009).")],
            corrido: "(INVENTADO, 2003 apud IMAGINADO, 2009) Inventado (2003)".into(),
            referencias: vec![p("D'EXEMPLO, Fulana. Livro inventado. Cidade Exemplo: Editora Fictícia, 1989."), p("SICRANO, Exemplo. Outro livro fictício. Cidade Exemplo: Editora Fictícia, 2001.")],
            ..Default::default()
        };
        let b = conferir(t, &linhas, TipoAbnt::Tcc);
        assert_eq!(b[0].itens, ["Sicrano (2003): na lista, o ano é 2001"], "{b:?}");
        assert_eq!(b.len(), 2, "{b:?}");
        assert!(a[0].nivel == Nivel::Corrigir && a[0].itens[0].to_lowercase().contains("beltrano"));
        assert!(a[1].nivel == Nivel::Conferir && a[1].itens[0].starts_with("SICRANO"));
        assert!(a[2].nivel == Nivel::Feito);
    }

    #[test]
    fn mencao_a_ilustracoes() {
        let t = Texto {
            legendas: ["Figura 1 – A", "Figura 2 – B", "Figura 3 – C", "Tabela 1 – D", "Gráfico 4 – E", "Gráfico 4 – F"].map(String::from).into(),
            corrido: "Nas Figuras 1 a 3 e no gráfico 4 vemos".into(),
            ..Default::default()
        };
        let mut a = Vec::new();
        ilustracoes(&t, &mut a);
        assert_eq!(a[0].itens, ["Gráfico 4"]);
        assert_eq!(a[1].itens, ["Tabela 1"]);
    }

    #[test]
    fn exigencias_por_tipo() {
        let faltam = |tipo| {
            let mut a = Vec::new();
            obrigatorios(&["introdução".to_string()], tipo, &mut a);
            a.first().map_or(0, |x| x.itens.len())
        };
        assert_eq!([faltam(TipoAbnt::Tcc), faltam(TipoAbnt::Artigo), faltam(TipoAbnt::Projeto), faltam(TipoAbnt::Relatorio)], [3, 2, 1, 1]);
    }
}

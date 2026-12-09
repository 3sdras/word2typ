//! Modo ABNT: monta o documento com os modelos do abntyp.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ast::{self, raw_typst};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoAbnt {
    Tcc,
    Dissertacao,
    Tese,
    Projeto,
    Relatorio,
    Artigo,
}

impl TipoAbnt {
    pub fn from_str(s: &str) -> Option<Self> {
        Some(match s.to_lowercase().as_str() {
            "tcc" | "monografia" => Self::Tcc,
            "dissertacao" | "dissertação" => Self::Dissertacao,
            "tese" => Self::Tese,
            "projeto" => Self::Projeto,
            "relatorio" | "relatório" => Self::Relatorio,
            "artigo" => Self::Artigo,
            _ => return None,
        })
    }
}

/// Dados de capa e folha de rosto. Campos vazios ficam de fora de `dados()`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Metadados {
    pub titulo: Option<String>,
    pub subtitulo: Option<String>,
    pub autor: Option<String>,
    pub instituicao: Option<String>,
    pub faculdade: Option<String>,
    pub programa: Option<String>,
    pub local: Option<String>,
    pub ano: Option<i32>,
    pub orientador: Option<String>,
    pub coorientador: Option<String>,
    pub natureza: Option<String>,
    pub objetivo: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RelatorioAbnt {
    pub avisos: Vec<String>,
    pub palavras_chave: Vec<String>,
    pub palavras_chave_en: Vec<String>,
}

/// Seções do Word reconhecidas pelo título.
enum Especial {
    Resumo,
    Abstract,
    Descartar,
    Agradecimentos,
    Dedicatoria,
    Referencias,
    Apendice(String, String),
    Anexo(String, String),
    Normal,
}

fn normalizar(s: &str) -> String {
    s.trim().trim_end_matches([':', '.']).to_lowercase()
}

/// Tira numeração manual: "1.2 Método" → "Método"; "CAPÍTULO 3 – X" → "X".
pub fn sem_numeracao(titulo: &str) -> (usize, String) {
    let ws: Vec<&str> = titulo.split_whitespace().collect();
    let mut n = 0;
    if ws.len() > 1 && ws[0].to_lowercase().starts_with("capítulo") {
        n = 2;
        if ws.get(2).map_or(false, |w| matches!(*w, "-" | "–" | "—")) {
            n = 3;
        }
    } else if let Some(w) = ws.first() {
        let core = w.trim_end_matches(['.', ')', '-', '–']);
        if ws.len() > 1 && !core.is_empty() && core.chars().all(|c| c.is_ascii_digit() || c == '.') {
            n = 1;
            if ws.get(1).map_or(false, |w| matches!(*w, "-" | "–" | "—")) {
                n = 2;
            }
        }
    }
    (n, ws[n.min(ws.len())..].join(" "))
}

fn classificar(titulo: &str) -> Especial {
    let t = normalizar(titulo);
    match t.as_str() {
        "resumo" => return Especial::Resumo,
        "abstract" => return Especial::Abstract,
        "sumário" | "sumario" | "índice" | "indice" | "lista de figuras" | "lista de tabelas"
        | "lista de ilustrações" | "lista de quadros" | "lista de abreviaturas e siglas"
        | "lista de siglas" | "lista de símbolos" | "epígrafe" | "folha de aprovação" => {
            return Especial::Descartar
        }
        "agradecimentos" | "agradecimento" => return Especial::Agradecimentos,
        "dedicatória" | "dedicatoria" => return Especial::Dedicatoria,
        "referências" | "referencias" | "referências bibliográficas" | "bibliografia" => {
            return Especial::Referencias
        }
        _ => {}
    }
    // "APÊNDICE A – Questionário" / "ANEXO B - Norma"
    let ws: Vec<&str> = titulo.split_whitespace().collect();
    if ws.len() >= 2 {
        let p = ws[0].to_lowercase();
        let letra = ws[1].trim_end_matches(['.', ':', '-', '–']).to_string();
        if letra.len() == 1 && letra.chars().all(|c| c.is_ascii_alphabetic()) {
            let resto: Vec<&str> = ws[2..]
                .iter()
                .copied()
                .skip_while(|w| matches!(*w, "-" | "–" | "—" | ":"))
                .collect();
            let nome = resto.join(" ");
            if p == "apêndice" || p == "apendice" {
                return Especial::Apendice(letra.to_uppercase(), nome);
            }
            if p == "anexo" {
                return Especial::Anexo(letra.to_uppercase(), nome);
            }
        }
    }
    Especial::Normal
}

/// Separa a linha "Palavras-chave: a; b; c." do resumo.
fn extrair_palavras_chave(blocos: &mut Vec<Value>, prefixos: &[&str]) -> Vec<String> {
    let pos = blocos.iter().position(|b| {
        let t = ast::block_text(b).to_lowercase();
        prefixos.iter().any(|p| t.trim_start().starts_with(p))
    });
    let Some(pos) = pos else { return Vec::new() };
    let texto = ast::block_text(&blocos[pos]);
    blocos.remove(pos);
    let depois = texto.split_once(':').map(|x| x.1).unwrap_or("");
    let sep = if depois.contains(';') { ';' } else if depois.contains(',') { ',' } else { '.' };
    depois
        .split(sep)
        .map(|s| s.trim().trim_end_matches('.').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Troca o texto de um título, mantendo o resto do nó.
fn renomear_titulo(b: &Value, texto: &str) -> Value {
    let mut novo = b.clone();
    let inlines: Vec<Value> = texto
        .split_whitespace()
        .enumerate()
        .flat_map(|(k, w)| {
            let mut v = Vec::new();
            if k > 0 {
                v.push(serde_json::json!({"t": "Space"}));
            }
            v.push(serde_json::json!({"t": "Str", "c": w}));
            v
        })
        .collect();
    novo["c"][2] = Value::Array(inlines);
    novo
}

fn desembrulhar(blocks: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::new();
    for b in blocks {
        if ast::tag(&b) == "Div" && ast::custom_style(&b).is_some() {
            out.extend(desembrulhar(ast::div_blocks(&b)));
        } else {
            out.push(b);
        }
    }
    out
}

fn tem_imagem(b: &Value) -> bool {
    ast::para_inlines(b).map_or(false, |inl| inl.iter().any(|i| ast::tag(i) == "Image"))
}

fn alinhamento(a: &Value) -> &'static str {
    match ast::tag(a) {
        "AlignLeft" => "left",
        "AlignRight" => "right",
        "AlignCenter" => "center",
        _ => "auto",
    }
}

/// Reescreve uma tabela do pandoc com o `tabela()` do abntyp, que desenha os
/// traços do padrão IBGE (sem bordas laterais) e repete o cabeçalho.
/// A primeira linha (o cabeçalho do Word, ou a primeira do corpo) é o cabeçalho.
fn tabela_ibge(t: &Value) -> Vec<Value> {
    let c = ast::content(t);
    // [attr, caption, colspecs, head, bodies, foot]
    let colspecs = c[2].as_array().cloned().unwrap_or_default();
    let ncols = colspecs.len().max(1);
    let aligns: Vec<&str> = colspecs.iter().map(|cs| alinhamento(&cs[0])).collect();

    let mut linhas: Vec<Value> = Vec::new();
    linhas.extend(c[3][1].as_array().cloned().unwrap_or_default());
    for body in c[4].as_array().into_iter().flatten() {
        linhas.extend(body[2].as_array().cloned().unwrap_or_default());
        linhas.extend(body[3].as_array().cloned().unwrap_or_default());
    }
    linhas.extend(c[5][1].as_array().cloned().unwrap_or_default());

    let mut out = Vec::new();
    // O recuo de primeira linha do texto ABNT não vale dentro das células.
    let mut abre = format!("#[\n#set par(first-line-indent: 0pt)\n#tabela(\n  columns: {ncols},");
    if aligns.iter().any(|a| *a != "auto") {
        abre.push_str(&format!("\n  align: ({},),", aligns.join(", ")));
    }
    out.push(raw_typst(abre));
    for linha in &linhas {
        for cell in linha[1].as_array().into_iter().flatten() {
            // Cell: [attr, align, rowspan, colspan, blocks]
            let rs = cell[2].as_u64().unwrap_or(1);
            let cs = cell[3].as_u64().unwrap_or(1);
            let abre_celula = if rs > 1 || cs > 1 {
                format!("  table.cell(rowspan: {rs}, colspan: {cs})[")
            } else {
                "  [".to_string()
            };
            out.push(raw_typst(abre_celula));
            out.extend(cell[4].as_array().cloned().unwrap_or_default());
            out.push(raw_typst("  ],"));
        }
    }
    out.push(raw_typst(FIM_TABELA));
    out
}

const FIM_TABELA: &str = ")\n] // fim da tabela";

/// Regras dentro do texto: títulos sem numeração manual, citações longas e
/// linhas "Fonte:" abaixo de figuras e tabelas.
fn corpo(blocks: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for b in blocks {
        match ast::tag(&b) {
            "Header" => {
                let (n, limpo) = sem_numeracao(&ast::block_text(&b));
                out.push(if n > 0 { renomear_titulo(&b, &limpo) } else { b });
            }
            "Table" => out.extend(tabela_ibge(&b)),
            "BlockQuote" => {
                out.push(raw_typst("#citacao-longa["));
                out.extend(corpo(ast::content(&b).as_array().cloned().unwrap_or_default()));
                out.push(raw_typst("]"));
            }
            "Para" | "Plain" => {
                let texto = ast::block_text(&b);
                let anterior_e_ilustracao = out.last().map_or(false, |p| {
                    matches!(ast::tag(p), "Figure" | "Table")
                        || tem_imagem(p)
                        || (ast::tag(p) == "RawBlock"
                            && matches!(ast::content(p)[1].as_str(), Some(crate::comum::FIM_FIGURA) | Some(FIM_TABELA)))
                });
                if anterior_e_ilustracao && texto.trim_start().to_lowercase().starts_with("fonte:") {
                    let resto = ast::strip_leading_words(ast::para_inlines(&b).unwrap(), 1);
                    out.push(raw_typst("#fonte["));
                    out.push(ast::para(resto));
                    out.push(raw_typst("]"));
                } else {
                    out.push(b);
                }
            }
            _ => out.push(b),
        }
    }
    out
}

fn s(v: &str) -> String {
    format!("\"{}\"", ast::escape_string(v))
}

fn lista(itens: &[String]) -> String {
    if itens.is_empty() {
        return "()".into();
    }
    let mut x = itens.iter().map(|i| s(i)).collect::<Vec<_>>().join(", ");
    x.push(',');
    format!("({x})")
}

fn natureza_padrao(tipo: TipoAbnt, m: &Metadados) -> (Option<String>, Option<String>) {
    // A folha de rosto do abntyp já imprime a instituição logo abaixo.
    let onde = m.programa.as_ref().map(|p| format!(" ao {p}")).unwrap_or_default();
    match tipo {
        TipoAbnt::Tcc => (
            Some(format!("Trabalho de Conclusão de Curso apresentado{onde}")),
            Some("como requisito parcial para obtenção do grau de bacharel.".into()),
        ),
        TipoAbnt::Dissertacao => (
            Some(format!("Dissertação apresentada{onde}")),
            Some("como requisito parcial para obtenção do título de Mestre.".into()),
        ),
        TipoAbnt::Tese => (
            Some(format!("Tese apresentada{onde}")),
            Some("como requisito parcial para obtenção do título de Doutor.".into()),
        ),
        TipoAbnt::Projeto => (
            Some(if onde.is_empty() { "Projeto de pesquisa.".into() } else { format!("Projeto de pesquisa apresentado{onde}.") }),
            None,
        ),
        _ => (None, None),
    }
}

/// Monta todos os blocos do documento ABNT (preâmbulo incluído, como blocos
/// Typst crus, para que o resumo passe pelo conversor do pandoc).
pub fn montar(
    blocks: Vec<Value>,
    tipo: TipoAbnt,
    meta: &Metadados,
    fonte: &str,
    versao_abntyp: &str,
) -> (Vec<Value>, RelatorioAbnt) {
    let mut rel = RelatorioAbnt::default();
    let blocks = desembrulhar(blocks);

    // Divide em seções de nível 1.
    let primeiro_h1 = blocks.iter().position(|b| ast::header_level(b) == Some(1));
    let (antes, resto) = match primeiro_h1 {
        Some(p) => blocks.split_at(p),
        None => (&blocks[..0], &blocks[..]),
    };
    if !antes.is_empty() {
        rel.avisos.push(format!(
            "{} bloco(s) antes do primeiro título foram descartados (capa e folha de rosto feitas no Word).",
            antes.len()
        ));
    }
    let mut secoes: Vec<(Option<Value>, Vec<Value>)> = Vec::new();
    for b in resto {
        if ast::header_level(b) == Some(1) || secoes.is_empty() {
            let cab = (ast::header_level(b) == Some(1)).then(|| b.clone());
            secoes.push((cab, Vec::new()));
            if cab_is_some(&secoes) {
                continue;
            }
        }
        secoes.last_mut().unwrap().1.push(b.clone());
    }

    let mut resumo: Option<Vec<Value>> = None;
    let mut abstract_: Option<Vec<Value>> = None;
    let mut agradecimentos: Option<Vec<Value>> = None;
    let mut dedicatoria: Option<Vec<Value>> = None;
    let mut texto: Vec<Value> = Vec::new();

    for (cab, mut conteudo) in secoes {
        let Some(cab) = cab else {
            texto.extend(corpo(conteudo));
            continue;
        };
        let titulo = ast::block_text(&cab);
        let (_, titulo_limpo) = sem_numeracao(&titulo);
        match classificar(&titulo_limpo) {
            Especial::Resumo => {
                rel.palavras_chave = extrair_palavras_chave(&mut conteudo, &["palavras-chave", "palavras chave"]);
                resumo = Some(conteudo);
            }
            Especial::Abstract => {
                rel.palavras_chave_en =
                    extrair_palavras_chave(&mut conteudo, &["keywords", "key words", "key-words"]);
                abstract_ = Some(conteudo);
            }
            Especial::Descartar => {
                rel.avisos.push(format!("Seção \"{titulo}\" descartada: o abntyp gera a sua própria."));
            }
            Especial::Agradecimentos => agradecimentos = Some(conteudo),
            Especial::Dedicatoria => dedicatoria = Some(conteudo),
            Especial::Referencias => {
                texto.push(raw_typst("#secao(\"REFERÊNCIAS\")"));
                texto.extend(conteudo);
                rel.avisos.push(
                    "Referências copiadas como texto; confira a formatação (NBR 6023).".into(),
                );
            }
            Especial::Apendice(l, nome) => {
                texto.push(raw_typst(format!("#apendice(\"{l}\", {})", s(&nome))));
                texto.extend(corpo(conteudo));
            }
            Especial::Anexo(l, nome) => {
                texto.push(raw_typst(format!("#anexo(\"{l}\", {})", s(&nome))));
                texto.extend(corpo(conteudo));
            }
            Especial::Normal => {
                texto.extend(corpo(vec![cab]));
                texto.extend(corpo(conteudo));
            }
        }
    }

    let mut m = meta.clone();
    if m.natureza.is_none() && m.objetivo.is_none() {
        let (n, o) = natureza_padrao(tipo, &m);
        m.natureza = n;
        m.objetivo = o;
    }
    for (campo, valor) in [
        ("título", &m.titulo),
        ("autor", &m.autor),
        ("instituição", &m.instituicao),
        ("local", &m.local),
    ] {
        if valor.is_none() {
            rel.avisos.push(format!("Campo \"{campo}\" não informado: a capa ficará incompleta."));
        }
    }
    let ano = m.ano.unwrap_or(2026);

    let mut doc: Vec<Value> = Vec::new();
    let import = format!(
        "// Gerado pelo word2typ. Modo: ABNT ({tipo:?}).\n#import \"@preview/abntyp:{versao_abntyp}\": *"
    );
    doc.push(raw_typst(import));

    let opt = |k: &str, v: &Option<String>| v.as_ref().map(|v| format!("  {k}: {},\n", s(v))).unwrap_or_default();

    match tipo {
        TipoAbnt::Tcc | TipoAbnt::Dissertacao | TipoAbnt::Tese => {
            let mut d = String::from("#show: dados.with(\n");
            d += &opt("titulo", &m.titulo);
            d += &opt("subtitulo", &m.subtitulo);
            d += &opt("autor", &m.autor);
            d += &opt("instituicao", &m.instituicao);
            d += &opt("faculdade", &m.faculdade);
            d += &opt("programa", &m.programa);
            d += &opt("local", &m.local);
            d += &format!("  ano: {ano},\n");
            d += &opt("natureza", &m.natureza);
            d += &opt("objetivo", &m.objetivo);
            d += &opt("orientador", &m.orientador);
            d += &opt("coorientador", &m.coorientador);
            if !rel.palavras_chave.is_empty() {
                d += &format!("  palavras-chave: {},\n", lista(&rel.palavras_chave));
            }
            if !rel.palavras_chave_en.is_empty() {
                d += &format!("  palavras-chave-en: {},\n", lista(&rel.palavras_chave_en));
            }
            d += ")";
            doc.push(raw_typst(d));
            let frente_verso = if tipo == TipoAbnt::Tese { ", frente-verso: true" } else { "" };
            doc.push(raw_typst(format!("#show: normas-abnt.with(fonte: {}{frente_verso})", s(fonte))));
            doc.push(raw_typst("#capa()\n#folha-rosto()"));
            if let Some(c) = dedicatoria {
                envolver(&mut doc, "#dedicatoria[", c);
            }
            if let Some(c) = agradecimentos {
                envolver(&mut doc, "#agradecimentos[", c);
            }
            if let Some(c) = resumo {
                envolver(&mut doc, "#resumo[", c);
            }
            if let Some(c) = abstract_ {
                envolver(&mut doc, "#resumo-en[", c);
            }
            doc.push(raw_typst("#sumario()"));
        }
        TipoAbnt::Projeto => {
            let mut d = String::from("#show: projeto-pesquisa.with(\n");
            d += &opt("titulo", &m.titulo);
            d += &opt("subtitulo", &m.subtitulo);
            d += &opt("autor", &m.autor);
            d += &opt("instituicao", &m.instituicao);
            d += &opt("local", &m.local);
            d += &format!("  ano: {ano},\n");
            d += &opt("tipo-projeto", &m.natureza);
            d += &opt("orientador", &m.orientador);
            d += &opt("coorientador", &m.coorientador);
            d += &format!("  fonte: {},\n)", s(fonte));
            doc.push(raw_typst(d));
            doc.push(raw_typst("#project-cover()\n#project-title-page()\n#sumario()"));
            if resumo.is_some() || abstract_.is_some() {
                rel.avisos.push("Projeto de pesquisa não tem resumo na NBR 15287; o resumo do Word foi descartado.".into());
            }
        }
        TipoAbnt::Relatorio => {
            let mut d = String::from("#show: relatorio.with(\n");
            d += &opt("titulo", &m.titulo);
            d += &opt("subtitulo", &m.subtitulo);
            d += &opt("instituicao", &m.instituicao);
            if let Some(a) = &m.autor {
                d += &format!("  autores: ((name: {}),),\n", s(a));
            }
            d += &opt("local", &m.local);
            d += &format!("  ano: {ano},\n");
            d += &format!("  fonte: {},\n)", s(fonte));
            doc.push(raw_typst(d));
            doc.push(raw_typst("#report-cover()\n#report-title-page()"));
            if let Some(c) = agradecimentos {
                envolver(&mut doc, "#agradecimentos-relatorio[", c);
            }
            if let Some(c) = resumo {
                let abre = format!("#resumo-relatorio(palavras-chave: {})[", lista(&rel.palavras_chave));
                envolver(&mut doc, &abre, c);
            }
            doc.push(raw_typst("#sumario()"));
        }
        TipoAbnt::Artigo => {
            let mut d = String::from("#show: artigo.with(\n");
            d += &opt("titulo", &m.titulo);
            d += &opt("subtitulo", &m.subtitulo);
            if let Some(a) = &m.autor {
                let afil = m.instituicao.as_deref().unwrap_or("");
                d += &format!("  autores: ((name: {}, affiliation: {}),),\n", s(a), s(afil));
            }
            if !rel.palavras_chave.is_empty() {
                d += &format!("  palavras-chave: {},\n", lista(&rel.palavras_chave));
            }
            if !rel.palavras_chave_en.is_empty() {
                d += &format!("  palavras-chave-en: {},\n", lista(&rel.palavras_chave_en));
            }
            d += &format!("  fonte: {},\n", s(fonte));
            doc.push(raw_typst(d));
            if let Some(c) = resumo {
                doc.push(raw_typst("  resumo: ["));
                doc.extend(c);
                doc.push(raw_typst("  ],"));
            }
            if let Some(c) = abstract_ {
                doc.push(raw_typst("  resumo-en: ["));
                doc.extend(c);
                doc.push(raw_typst("  ],"));
            }
            doc.push(raw_typst(")"));
        }
    }

    doc.extend(texto);
    (doc, rel)
}

fn cab_is_some(secoes: &[(Option<Value>, Vec<Value>)]) -> bool {
    secoes.last().map_or(false, |s| s.0.is_some())
}

fn envolver(doc: &mut Vec<Value>, abre: &str, conteudo: Vec<Value>) {
    doc.push(raw_typst(abre));
    doc.extend(conteudo);
    doc.push(raw_typst("]"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tira_numeracao() {
        assert_eq!(sem_numeracao("1.2 Método").1, "Método");
        assert_eq!(sem_numeracao("3 - Resultados").1, "Resultados");
        assert_eq!(sem_numeracao("Introdução").1, "Introdução");
        assert_eq!(sem_numeracao("CAPÍTULO 2 – Revisão").1, "Revisão");
    }

    #[test]
    fn reconhece_apendice() {
        match classificar("APÊNDICE A – Questionário aplicado") {
            Especial::Apendice(l, n) => {
                assert_eq!(l, "A");
                assert_eq!(n, "Questionário aplicado");
            }
            _ => panic!("não reconheceu"),
        }
    }
}

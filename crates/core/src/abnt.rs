//! Modo ABNT: monta o documento com os modelos do abntyp.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ast::{self, raw_typst};
use crate::referencias;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoAbnt {
    Tcc,
    Dissertacao,
    Tese,
    Projeto,
    Relatorio,
    Artigo,
    /// Relatório de estágio, trabalho de disciplina: NBR 14724 sem folha de aprovação.
    Academico,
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
            "academico" | "acadêmico" | "estagio" | "estágio" => Self::Academico,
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
    /// Coautores (além de `autor`); cada um vai numa linha da capa.
    #[serde(default)]
    pub autores: Vec<String>,
    pub instituicao: Option<String>,
    pub faculdade: Option<String>,
    pub programa: Option<String>,
    pub local: Option<String>,
    pub ano: Option<i32>,
    pub orientador: Option<String>,
    pub coorientador: Option<String>,
    pub natureza: Option<String>,
    pub objetivo: Option<String>,
    /// "Orientador" ou "Orientadora" (palavra antes do nome na folha de rosto).
    #[serde(default)]
    pub rotulo_orientador: Option<String>,
    #[serde(default)]
    pub rotulo_coorientador: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RelatorioAbnt {
    pub avisos: Vec<String>,
    pub palavras_chave: Vec<String>,
    pub palavras_chave_en: Vec<String>,
    /// Conteúdo de `referencias.bib`, quando as referências do Word foram
    /// reconhecidas.
    #[serde(skip)]
    pub bib: Option<String>,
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
    /// "ANEXOS", "APÊNDICES", "ANEXOS/APÊNDICES": só separa; o abntyp não usa.
    Divisoria,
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
        "referências" | "referencias" | "referências bibliográficas" | "referencias bibliograficas"
        | "bibliografia" => return Especial::Referencias,
        "anexos" | "apêndices" | "apendices" | "anexos/apêndices" | "apêndices/anexos" | "anexos e apêndices"
        | "apêndices e anexos" | "anexos / apêndices" | "apêndices / anexos" => return Especial::Divisoria,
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
                    // Figuras lado a lado: "Fonte: X Fonte: X" vira uma fonte só.
                    let partes: Vec<String> = texto
                        .split("Fonte:")
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect();
                    let resto = if partes.len() > 1 {
                        let mut unicas: Vec<String> = Vec::new();
                        for p in partes {
                            if !unicas.contains(&p) {
                                unicas.push(p);
                            }
                        }
                        vec![serde_json::json!({"t": "Str", "c": unicas.join("; ")})]
                    } else {
                        ast::strip_leading_words(ast::para_inlines(&b).unwrap(), 1)
                    };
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
        TipoAbnt::Academico => (
            Some(format!("Trabalho apresentado{onde}")),
            Some("como requisito parcial para aprovação na disciplina.".into()),
        ),
        TipoAbnt::Projeto => (
            Some(if onde.is_empty() { "Projeto de pesquisa.".into() } else { format!("Projeto de pesquisa apresentado{onde}.") }),
            None,
        ),
        _ => (None, None),
    }
}

/// Texto do parágrafo é só um marco de seção ("RESUMO", "Apêndice A - X")?
/// Esses parágrafos, comuns em Word sem estilos de título, viram títulos.
fn marco(b: &Value) -> Option<Especial> {
    if !matches!(ast::tag(b), "Para" | "Plain") {
        return None;
    }
    let texto = ast::block_text(b);
    let t = texto.trim();
    if t.is_empty() || t.split_whitespace().count() > 14 {
        return None;
    }
    // Linha de sumário feito à mão ("APÊNDICE A – Questionário ..... 22").
    if t.contains("..") || t.contains('…') {
        return None;
    }
    match classificar(t) {
        Especial::Normal => None,
        e => Some(e),
    }
}

fn como_titulo(b: &Value) -> Value {
    let inlines = ast::para_inlines(b).cloned().unwrap_or_default();
    serde_json::json!({"t": "Header", "c": [1, ["", [], []], inlines]})
}

/// Antes do primeiro título, só interessam as seções reconhecidas (resumo,
/// dedicatória...); o resto é capa/folha de rosto/folha de aprovação feitas à
/// mão. Depois, parágrafos "Apêndice A - ..." e "ANEXOS" viram títulos.
fn promover_marcos(blocks: Vec<Value>) -> Vec<Value> {
    let primeiro_h1 = blocks.iter().position(|b| ast::header_level(b) == Some(1)).unwrap_or(blocks.len());
    // "REFERÊNCIAS" solto só vira título se o Word não tiver esse título e
    // antes dos apêndices (planos de aula anexados costumam ter "Referências:").
    let mut referencias_ok = !blocks.iter().any(|b| {
        ast::tag(b) == "Header" && matches!(classificar(&sem_numeracao(&ast::block_text(b)).1), Especial::Referencias)
    });
    let mut out = Vec::with_capacity(blocks.len());
    for (i, b) in blocks.into_iter().enumerate() {
        // Antes do texto, linha terminada em número é sumário feito à mão
        // ("APÊNDICE A – Questionário 22"); depois, é título ("Plano de aula 1").
        let ultima = ast::block_text(&b).split_whitespace().last().map(String::from).unwrap_or_default();
        if i < primeiro_h1 && !ultima.is_empty() && ultima.chars().all(|c| c.is_ascii_digit()) {
            out.push(b);
            continue;
        }
        match marco(&b) {
            Some(Especial::Apendice(..) | Especial::Anexo(..) | Especial::Divisoria) => {
                referencias_ok = false;
                out.push(como_titulo(&b))
            }
            Some(Especial::Referencias) if referencias_ok && i >= primeiro_h1 => {
                referencias_ok = false;
                out.push(como_titulo(&b))
            }
            Some(_) if i < primeiro_h1 => out.push(como_titulo(&b)),
            _ => out.push(b),
        }
    }
    out
}

/// Limpezas do Word: parágrafos vazios, marca-texto e tabelas de uma coluna
/// usadas como moldura (o conteúdo sai da tabela). Títulos em CAIXA ALTA de
/// nível 3 em diante voltam ao normal (o abntyp põe 1 e 2 em maiúsculas).
fn limpar(blocks: Vec<Value>, rel: &mut RelatorioAbnt) -> Vec<Value> {
    let mut marcas = 0;
    let mut out = Vec::with_capacity(blocks.len());
    for b in blocks {
        match ast::tag(&b) {
            "Para" | "Plain" => {
                let inl = ast::para_inlines(&b).cloned().unwrap_or_default();
                let vazio = ast::block_text(&b).trim().is_empty()
                    && !serde_json::to_string(&inl).unwrap_or_default().contains("\"Image\"");
                if vazio {
                    continue;
                }
                let mut nb = b.clone();
                nb["c"] = Value::Array(sem_marca_texto(inl, &mut marcas));
                out.push(nb);
            }
            "Header" => {
                let mut nb = b.clone();
                let inl = ast::content(&b)[2].as_array().cloned().unwrap_or_default();
                nb["c"][2] = Value::Array(sem_marca_texto(inl, &mut marcas));
                let texto = ast::block_text(&nb);
                if ast::header_level(&nb).unwrap_or(1) >= 3 && crate::caixa::toda_maiuscula(&texto) {
                    nb = renomear_titulo(&nb, &crate::caixa::frase(&texto));
                }
                out.push(nb);
            }
            "Table" if ast::content(&b)[2].as_array().map_or(false, |c| c.len() == 1) => {
                out.extend(limpar(conteudo_das_celulas(&b), rel));
            }
            "BlockQuote" => {
                let filhos = limpar(ast::content(&b).as_array().cloned().unwrap_or_default(), rel);
                if !filhos.is_empty() {
                    out.push(serde_json::json!({"t": "BlockQuote", "c": filhos}));
                }
            }
            _ => out.push(b),
        }
    }
    if marcas > 0 {
        rel.avisos.push(format!("{marcas} trecho(s) com marca-texto do Word: a marcação foi retirada."));
    }
    out
}

/// Recuo feito com citação no Word (comum na dedicatória): só o texto.
fn sem_citacao(blocks: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::new();
    for b in blocks {
        if ast::tag(&b) == "BlockQuote" {
            out.extend(sem_citacao(ast::content(&b).as_array().cloned().unwrap_or_default()));
        } else {
            out.push(b);
        }
    }
    out
}

/// Tira Spans de marca-texto (classe "mark"), mantendo o texto.
fn sem_marca_texto(inlines: Vec<Value>, n: &mut usize) -> Vec<Value> {
    let mut out = Vec::with_capacity(inlines.len());
    for i in inlines {
        if ast::tag(&i) == "Span" && i["c"][0][1].as_array().map_or(false, |c| c.iter().any(|x| x == "mark")) {
            *n += 1;
            let dentro = i["c"][1].as_array().cloned().unwrap_or_default();
            out.extend(sem_marca_texto(dentro, n));
            continue;
        }
        let mut i = i;
        // Recursão em negrito, itálico etc. (conteúdo é uma lista de inlines).
        if matches!(ast::tag(&i), "Strong" | "Emph" | "Underline" | "Strikeout" | "SmallCaps" | "Superscript" | "Subscript") {
            let dentro = i["c"].as_array().cloned().unwrap_or_default();
            i["c"] = Value::Array(sem_marca_texto(dentro, n));
        }
        out.push(i);
    }
    out
}

/// Blocos de todas as células de uma tabela, em ordem.
fn conteudo_das_celulas(t: &Value) -> Vec<Value> {
    let c = ast::content(t);
    let mut linhas: Vec<Value> = Vec::new();
    linhas.extend(c[3][1].as_array().cloned().unwrap_or_default());
    for body in c[4].as_array().into_iter().flatten() {
        linhas.extend(body[2].as_array().cloned().unwrap_or_default());
        linhas.extend(body[3].as_array().cloned().unwrap_or_default());
    }
    linhas.extend(c[5][1].as_array().cloned().unwrap_or_default());
    let mut out = Vec::new();
    for linha in &linhas {
        for cell in linha[1].as_array().into_iter().flatten() {
            out.extend(cell[4].as_array().cloned().unwrap_or_default());
        }
    }
    out
}

#[derive(Default)]
struct DadosDaCapa {
    titulo: Option<String>,
    subtitulo: Option<String>,
    local: Option<String>,
    instituicao: Option<String>,
    faculdade: Option<String>,
    programa: Option<String>,
    natureza: Option<String>,
    orientador: Option<String>,
    coorientador: Option<String>,
    rotulo_orientador: Option<String>,
    rotulo_coorientador: Option<String>,
    aprovacao: Option<Aprovacao>,
}

/// Folha de aprovação encontrada no Word.
#[derive(Default, Debug)]
struct Aprovacao {
    data: Option<String>,
    banca: Vec<Membro>,
}

#[derive(Debug)]
struct Membro {
    titulacao: Option<String>,
    nome: String,
    funcao: Option<String>,
}

/// "Prof (a). Dra. Maria Silva" → (Some("Profa. Dra."), "Maria Silva").
fn separar_titulacao(texto: &str) -> (Option<String>, String) {
    let ws: Vec<&str> = texto.split_whitespace().collect();
    let titulo = |w: &str| {
        let w = w.to_lowercase();
        let w = w.trim_end_matches(['.', ',', ':']);
        matches!(
            w,
            "prof" | "profa" | "prof(a)" | "prof.ª" | "profª" | "(a)" | "dr" | "dra" | "dr(a)" | "me" | "ma" | "ms"
                | "msc" | "esp" | "mestre" | "mestra" | "doutor" | "doutora" | "professor" | "professora" | ""
        )
    };
    let n = ws.iter().take_while(|w| titulo(w)).count();
    if n == 0 {
        return (None, texto.trim().to_string());
    }
    // "Prof (a)." → "Prof(a).": junta o "(a)" solto ao anterior.
    let mut tit: Vec<String> = Vec::new();
    for w in &ws[..n] {
        if *w == "." {
            if let Some(ult) = tit.last_mut() {
                ult.push('.');
                continue;
            }
        }
        if w.starts_with("(a)") {
            if let Some(ult) = tit.last_mut() {
                *ult = format!("{}{}", ult.trim_end_matches('.'), w);
                continue;
            }
        }
        tit.push(w.to_string());
    }
    // "Prof(a). Dra." → "Profa. Dra."; "Dra" → "Dra." (abreviaturas com ponto).
    let feminino = tit.iter().any(|w| matches!(w.to_lowercase().trim_end_matches('.'), "dra" | "ma" | "mestra" | "doutora" | "profa" | "professora"));
    for w in tit.iter_mut() {
        let base = w.trim_end_matches('.').to_lowercase();
        if base == "prof(a)" {
            *w = if feminino { "Profa.".into() } else { "Prof.".into() };
        } else if matches!(base.as_str(), "prof" | "profa" | "dr" | "dra" | "me" | "ma" | "ms" | "msc" | "esp") && !w.ends_with('.') {
            w.push('.');
        }
    }
    let nome = ws[n..].join(" ");
    // "Prof. Ms. ………" no Word = espaço para o nome: fica em branco.
    let nome = if nome.chars().all(|c| matches!(c, '.' | '…' | '_' | ' ' | '-')) { String::new() } else { nome };
    (Some(tit.join(" ")), nome)
}

/// "Profa. Dra Maria" → "Profa. Dra. Maria".
fn com_titulacao_arrumada(texto: &str) -> String {
    match separar_titulacao(texto) {
        (Some(t), n) if !n.is_empty() => format!("{t} {n}"),
        _ => texto.trim().to_string(),
    }
}

/// Linha de função na banca: "Orientadora e Presidente da Banca",
/// "Professor Supervisor", "Membro externo"...
fn eh_funcao(texto: &str) -> bool {
    let b = texto.to_lowercase();
    let t = texto.trim();
    !t.is_empty()
        && t.split_whitespace().count() <= 10
        && [
            "orientador", "orientadora", "presidente", "supervisor", "supervisora", "convidado", "convidada",
            "examinador", "examinadora", "avaliador", "avaliadora", "membro", "interno", "interna", "externo",
            "externa", "titular", "suplente",
        ]
        .iter()
        .any(|k| b.split(|c: char| !c.is_alphanumeric()).any(|w| w == *k))
}

/// "... em 10 de dezembro de 2026, ..." ou "Aprovado em: 10/12/2026".
fn achar_data(texto: &str) -> Option<String> {
    let baixo = texto.to_lowercase();
    let meses = [
        "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro",
        "novembro", "dezembro",
    ];
    let ws: Vec<&str> = texto.split_whitespace().collect();
    let wl: Vec<String> = baixo.split_whitespace().map(String::from).collect();
    for i in 0..wl.len().saturating_sub(4) {
        let dia = wl[i].trim_start_matches('(');
        let mes = wl[i + 2].as_str();
        if dia.len() <= 2
            && dia.chars().all(|c| c.is_ascii_digit())
            && wl[i + 1] == "de"
            && meses.contains(&mes)
            && wl[i + 3] == "de"
        {
            let ano = ws[i + 4].trim_end_matches([',', '.', ';', ')']);
            if ano.len() == 4 && ano.chars().all(|c| c.is_ascii_digit()) {
                return Some(format!("{} de {} de {}", dia, ws[i + 2], ano));
            }
        }
    }
    // dd/mm/aaaa
    for w in &ws {
        let w = w.trim_end_matches([',', '.', ';']);
        let p: Vec<&str> = w.split('/').collect();
        if p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit())) && p[2].len() == 4 {
            return Some(w.to_string());
        }
    }
    None
}

/// Procura a folha de aprovação entre os blocos da capa: um trecho que fala em
/// banca/aprovação, seguido de nomes com titulação ("Prof. Dr. ...") e, logo
/// abaixo de cada um, a função ("Orientadora e Presidente da Banca").
fn achar_aprovacao(textos: &[String]) -> Option<Aprovacao> {
    let inicio = textos.iter().position(|t| {
        let b = t.to_lowercase();
        b.contains("banca examinadora") || b.contains("folha de aprovação") || b.contains("aprovad")
    })?;
    let mut ap = Aprovacao::default();
    let mut i = inicio;
    while i < textos.len() {
        let t = textos[i].trim();
        let b = t.to_lowercase();
        if matches!(classificar(t), Especial::Resumo | Especial::Abstract | Especial::Dedicatoria
            | Especial::Agradecimentos | Especial::Descartar) && i > inicio
        {
            break;
        }
        if ap.data.is_none() {
            ap.data = achar_data(t);
        }
        let (tit, nome) = separar_titulacao(t);
        if tit.is_some() && !eh_funcao(t) && t.split_whitespace().count() <= 12 {
            let mut funcao = None;
            if let Some(prox) = textos.get(i + 1) {
                if eh_funcao(prox) && !prox.to_lowercase().contains("banca examinadora") {
                    funcao = Some(prox.trim().to_string());
                    i += 1;
                }
            }
            ap.banca.push(Membro { titulacao: tit, nome, funcao });
        } else if b.starts_with("orientador") && t.contains(':') {
            // linha da folha de rosto, não da banca
        }
        i += 1;
    }
    (!ap.banca.is_empty() || ap.data.is_some()).then_some(ap)
}

/// Aproveita da capa/folha de rosto feitas no Word o que tem rótulo claro:
/// o texto de natureza ("Trabalho de Conclusão de Curso apresentado...") e
/// "Orientador(a): Nome".
fn dados_da_capa(blocos: &[Value]) -> DadosDaCapa {
    let mut d = DadosDaCapa::default();
    let mut textos: Vec<String> = Vec::new();
    for b in blocos {
        match ast::tag(b) {
            "BlockQuote" | "Div" => {
                for f in ast::content(b).as_array().into_iter().flatten().chain(b["c"][1].as_array().into_iter().flatten()) {
                    textos.push(ast::block_text(f));
                }
            }
            _ => textos.push(ast::block_text(b)),
        }
    }
    let inicios = [
        "trabalho de conclusão", "monografia", "dissertação", "tese ", "projeto de pesquisa", "relatório",
    ];
    let todos: Vec<String> = textos.iter().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    for t in textos {
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        let baixo = t.to_lowercase();
        if d.natureza.is_none() && t.split_whitespace().count() >= 8 && inicios.iter().any(|i| baixo.starts_with(i)) {
            d.natureza = Some(t.clone());
            continue;
        }
        // "Orientadora: Nome", "Professor(a) Orientador(a): Nome",
        // "Professor(a) Supervisor(a): Nome" (vai no lugar do coorientador,
        // com o rótulo do Word).
        if let Some((antes, nome)) = t.split_once(':') {
            let rot = antes.trim().to_lowercase();
            let nome = nome.trim();
            let curto = rot.split_whitespace().count() <= 4 && !nome.is_empty() && nome.split_whitespace().count() <= 12;
            if curto {
                let alvo = if rot.contains("coorientador") {
                    Some((&mut d.coorientador, &mut d.rotulo_coorientador, false))
                } else if rot.contains("orientador") {
                    Some((&mut d.orientador, &mut d.rotulo_orientador, false))
                } else if rot.contains("supervisor") && d.coorientador.is_none() {
                    Some((&mut d.coorientador, &mut d.rotulo_coorientador, true))
                } else {
                    None
                };
                if let Some((campo, palavra, supervisor)) = alvo {
                    if campo.is_none() {
                        *campo = Some(com_titulacao_arrumada(nome));
                        let ultima = rot.split_whitespace().last().unwrap_or("");
                        if supervisor {
                            // "Supervisora", "Supervisor(a)", "Supervisor"
                            *palavra = Some(capitalizar_primeira(ultima));
                        } else if ultima.ends_with("ora") {
                            // "Orientadora:" → feminino; "Orientador(a):" fica neutro.
                            *palavra = Some(capitalizar_primeira(ultima));
                        }
                    }
                }
            }
        }
    }
    d.aprovacao = achar_aprovacao(&todos);
    instituicao_e_titulo(&todos, &mut d);
    d
}

fn eh_ano_(l: &str) -> bool {
    l.len() == 4 && l.chars().all(|c| c.is_ascii_digit())
}

const INSTITUICOES: &[&str] = &["universidade", "centro universitário", "faculdade", "instituto federal"];
const UNIDADES: &[&str] = &["instituto", "faculdade", "centro", "escola", "departamento", "unidade", "campus", "câmpus"];
const CURSOS: &[&str] = &["curso", "programa", "licenciatura", "bacharelado", "mestrado", "doutorado"];

/// Da capa feita à mão: instituição, unidade e curso (linhas do topo) e o
/// título, que se repete na capa e na folha de rosto.
fn instituicao_e_titulo(linhas: &[String], d: &mut DadosDaCapa) {
    let comeca = |l: &str, ps: &[&str]| {
        let b = l.to_lowercase();
        ps.iter().any(|p| b.starts_with(p))
    };
    let mut usadas = std::collections::HashSet::new();
    for l in linhas.iter().take(8) {
        let l = l.trim();
        if l.is_empty() || l.split_whitespace().count() > 14 {
            continue;
        }
        if d.instituicao.is_none() && comeca(l, INSTITUICOES) {
            d.instituicao = Some(l.to_string());
        } else if d.instituicao.is_some() && d.faculdade.is_none() && comeca(l, UNIDADES) {
            d.faculdade = Some(l.to_string());
        } else if d.programa.is_none() && comeca(l, CURSOS) {
            d.programa = Some(l.to_string());
        } else {
            continue;
        }
        usadas.insert(l.to_lowercase());
    }
    // Local: linha curta logo antes do ano ("Jataí – GO" / "2026").
    for (i, l) in linhas.iter().enumerate().skip(1) {
        if eh_ano_(l.trim()) || l.trim().eq_ignore_ascii_case("[ano]") {
            let ant = linhas[i - 1].trim();
            let n = ant.split_whitespace().count();
            if (1..=4).contains(&n) && !ant.starts_with('[') && !ant.chars().any(|c| c.is_ascii_digit()) {
                d.local = Some(ant.to_string());
                usadas.insert(ant.to_lowercase());
                break;
            }
        }
    }
    // Título: linha que aparece mais de uma vez (capa e folha de rosto) e não
    // é instituição, local, ano, campo de modelo ou rótulo.
    let eh_ano = |l: &str| l.len() == 4 && l.chars().all(|c| c.is_ascii_digit());
    let mut cont: Vec<(String, usize, usize)> = Vec::new(); // (linha, vezes, posição)
    for (i, l) in linhas.iter().enumerate() {
        let l = l.trim();
        let b = l.to_lowercase();
        let n = l.split_whitespace().count();
        if n < 2
            || n > 25
            || eh_ano(l)
            || l.starts_with('[')
            || l.contains(':') && !l.ends_with(':')
            || usadas.contains(&b)
            || comeca(l, INSTITUICOES)
            || comeca(l, UNIDADES)
            || comeca(l, CURSOS)
            || (n <= 4 && (l.contains(" – ") || l.contains(" - ")))
        {
            continue;
        }
        match cont.iter_mut().find(|c| c.0.to_lowercase() == b) {
            Some(c) => c.1 += 1,
            None => cont.push((l.to_string(), 1, i)),
        }
    }
    // Primeira linha repetida que não parece nome de pessoa; "Título:" junta
    // a linha seguinte como subtítulo.
    let nome_de_pessoa = |l: &str| {
        let ws: Vec<&str> = l.split_whitespace().collect();
        ws.len() <= 6
            && crate::caixa::toda_maiuscula(l)
            && ws.iter().all(|w| w.chars().all(|c| c.is_alphabetic()))
            && !ws.iter().any(|w| w.chars().count() > 3 && ["relatório", "trabalho", "projeto", "proposta", "estudo", "ensino"].contains(&w.to_lowercase().as_str()))
    };
    let repetidas: Vec<&(String, usize, usize)> = cont.iter().filter(|c| c.1 >= 2).collect();
    if let Some(c) = repetidas.iter().find(|c| !nome_de_pessoa(&c.0) || c.0.ends_with(':')) {
        if let Some(tit) = c.0.strip_suffix(':') {
            d.titulo = Some(tit.trim().to_string());
            d.subtitulo = linhas.get(c.2 + 1).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        } else {
            d.titulo = Some(c.0.clone());
        }
    }
}

/// Campos de modelo ainda não preenchidos: "[Nome do/a Estagiário/a]", "[Ano]".
fn campos_de_modelo(blocks: &[Value]) -> Vec<String> {
    let mut achados: Vec<String> = Vec::new();
    let ignorar = ["...", "…", "s. l.", "s. n.", "s. d.", "s.l.", "s.n.", "s.d.", "s. l.: s. n."];
    fn textos(b: &Value, out: &mut Vec<String>) {
        match ast::tag(b) {
            "BlockQuote" => ast::content(b).as_array().into_iter().flatten().for_each(|x| textos(x, out)),
            "Div" => ast::content(b)[1].as_array().into_iter().flatten().for_each(|x| textos(x, out)),
            _ => out.push(ast::block_text(b)),
        }
    }
    let mut todos = Vec::new();
    blocks.iter().for_each(|b| textos(b, &mut todos));
    for t in &todos {
        let mut resto = t.as_str();
        while let Some(i) = resto.find('[') {
            let Some(f) = resto[i..].find(']') else { break };
            let dentro = resto[i + 1..i + f].trim();
            let baixo = dentro.to_lowercase();
            let numero = dentro.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '-' | ' '));
            if dentro.chars().count() >= 2
                && dentro.chars().count() <= 80
                && !numero
                && !ignorar.contains(&baixo.as_str())
                && dentro.chars().any(|c| c.is_alphabetic())
            {
                let x = format!("[{dentro}]");
                if !achados.contains(&x) {
                    achados.push(x);
                }
            }
            resto = &resto[i + f + 1..];
        }
    }
    achados
}

fn capitalizar_primeira(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c.flat_map(|x| x.to_lowercase())).collect(),
        None => String::new(),
    }
}

/// Ano corrente (UTC), sem depender de biblioteca de datas.
fn ano_atual() -> i32 {
    let dias = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    // Algoritmo de dias → data civil (Howard Hinnant).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(mes <= 2)) as i32
}

/// Metadados prontos para o abntyp: autores em lista, CAIXA ALTA desfeita
/// (o abntyp já põe em maiúsculas o que a norma pede) e "Título: subtítulo"
/// separado, porque o abntyp acrescenta os dois-pontos.
fn arrumar_metadados(meta: &Metadados, rel: &mut RelatorioAbnt) -> Metadados {
    let mut m = meta.clone();
    let vazio = |v: &Option<String>| v.as_ref().map_or(true, |x| x.trim().is_empty());
    let mut mudou = false;
    let mut nome = |v: &mut Option<String>| {
        if let Some(x) = v {
            let n = crate::caixa::nome(x.trim());
            mudou |= n != *x;
            *x = n;
        }
    };
    let mut autores: Vec<String> = Vec::new();
    for a in m.autor.iter().chain(m.autores.iter()) {
        autores.extend(a.split(['\n', ';']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()));
    }
    for a in autores.iter_mut() {
        let mut o = Some(a.clone());
        nome(&mut o);
        *a = o.unwrap();
    }
    let mut vistos = Vec::new();
    autores.retain(|a| {
        let k = a.to_lowercase();
        let novo = !vistos.contains(&k);
        vistos.push(k);
        novo
    });
    m.autores = autores;
    m.autor = m.autores.first().cloned();
    for campo in [&mut m.instituicao, &mut m.faculdade, &mut m.programa, &mut m.local, &mut m.orientador, &mut m.coorientador] {
        nome(campo);
    }
    if vazio(&m.subtitulo) {
        m.subtitulo = None;
        if let Some((t, sub)) = m.titulo.clone().as_deref().and_then(|t| t.split_once(':')) {
            if !sub.trim().is_empty() {
                m.titulo = Some(t.trim().to_string());
                m.subtitulo = Some(sub.trim().to_string());
            }
        }
    }
    if let Some(t) = &mut m.titulo {
        *t = t.trim().trim_end_matches(':').trim().to_string();
    }
    for campo in [&mut m.titulo, &mut m.subtitulo, &mut m.natureza, &mut m.objetivo] {
        if let Some(x) = campo {
            let f = crate::caixa::frase(x);
            mudou |= f != *x;
            *x = f;
        }
    }
    // Subtítulo começa com minúscula ("TÍTULO: subtítulo"), salvo sigla.
    if let Some(sub) = &mut m.subtitulo {
        let primeira = sub.split_whitespace().next().unwrap_or("");
        if !crate::caixa::toda_maiuscula(primeira) || primeira.chars().filter(|c| c.is_alphabetic()).count() == 1 {
            let mut c = sub.chars();
            if let Some(f) = c.next() {
                *sub = f.to_lowercase().chain(c).collect();
            }
        }
    }
    if mudou {
        rel.avisos.push(
            "Dados da capa em CAIXA ALTA foram convertidos para a grafia normal (o abntyp põe em maiúsculas o que a norma pede). Confira nomes próprios no título.".into(),
        );
    }
    m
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
    let modelo = campos_de_modelo(&blocks);
    if !modelo.is_empty() {
        rel.avisos.push(format!(
            "O Word ainda tem campos de modelo a preencher, que vão aparecer no PDF: {}.",
            modelo.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    let blocks = limpar(desembrulhar(blocks), &mut rel);
    let blocks = promover_marcos(blocks);

    // Divide em seções de nível 1.
    let primeiro_h1 = blocks.iter().position(|b| ast::header_level(b) == Some(1));
    let (antes, resto) = match primeiro_h1 {
        Some(p) => blocks.split_at(p),
        None => (&blocks[..0], &blocks[..]),
    };
    let da_capa = dados_da_capa(antes);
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
    let mut lista_ref: Option<referencias::Referencias> = None;
    let mut listas: Vec<&str> = Vec::new();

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
            Especial::Divisoria => {}
            Especial::Descartar => {
                let t = normalizar(&titulo_limpo);
                if t.starts_with("lista de figuras") || t.starts_with("lista de ilustra") {
                    listas.push("#lista-ilustracoes(tipo: \"todas\")");
                } else if t.starts_with("lista de tabelas") {
                    listas.push("#lista-tabelas()");
                } else if t.starts_with("lista de quadros") {
                    listas.push("#lista-quadros()");
                }
                rel.avisos.push(format!("Seção \"{titulo}\" descartada: o abntyp gera a sua própria."));
            }
            Especial::Agradecimentos if conteudo.is_empty() => {
                rel.avisos.push("Agradecimentos vazios no Word: a página foi omitida.".into());
            }
            Especial::Dedicatoria if conteudo.is_empty() => {}
            Especial::Agradecimentos => agradecimentos = Some(conteudo),
            Especial::Dedicatoria => dedicatoria = Some(sem_citacao(conteudo)),
            Especial::Referencias => {
                let r = referencias::converter(&conteudo);
                if r.entradas.is_empty() {
                    texto.push(raw_typst("#secao(\"REFERÊNCIAS\")"));
                    // NBR 6023: alinhadas à esquerda, sem recuo, espaço simples e
                    // uma linha em branco entre elas.
                    texto.push(raw_typst(
                        "#[\n#set par(first-line-indent: 0pt, justify: false, leading: 0.65em, spacing: 1.3em)",
                    ));
                    texto.extend(conteudo);
                    texto.push(raw_typst("]"));
                    rel.avisos.push(
                        "Referências copiadas como texto (nenhuma foi reconhecida); confira a formatação (NBR 6023).".into(),
                    );
                } else {
                    emitir_referencias(&mut texto, &r, &mut rel);
                    lista_ref = Some(r);
                }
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

    if let Some(r) = &lista_ref {
        let orfas = referencias::ligar_citacoes(&mut texto, r);
        if !orfas.is_empty() {
            rel.avisos.push(format!(
                "Citações sem referência correspondente na lista: {}. Confira autor e ano.",
                orfas.join("; ")
            ));
        }
    }
    let aprovacao = da_capa.aprovacao;
    let mut meta = meta.clone();
    let mut aproveitados = Vec::new();
    for (campo, valor, nome) in [
        (&mut meta.titulo, da_capa.titulo, "título"),
        (&mut meta.subtitulo, da_capa.subtitulo, "subtítulo"),
        (&mut meta.instituicao, da_capa.instituicao, "instituição"),
        (&mut meta.local, da_capa.local, "local"),
        (&mut meta.faculdade, da_capa.faculdade, "faculdade/instituto"),
        (&mut meta.programa, da_capa.programa, "curso/programa"),
        (&mut meta.natureza, da_capa.natureza, "natureza"),
        (&mut meta.orientador, da_capa.orientador, "orientador"),
        (&mut meta.coorientador, da_capa.coorientador, "coorientador"),
        (&mut meta.rotulo_orientador, da_capa.rotulo_orientador, "palavra Orientador/Orientadora"),
        (&mut meta.rotulo_coorientador, da_capa.rotulo_coorientador, "rótulo do coorientador/supervisor"),
    ] {
        if campo.as_ref().map_or(true, |x| x.trim().is_empty()) && valor.is_some() {
            *campo = valor;
            aproveitados.push(nome);
        }
    }
    if !aproveitados.is_empty() {
        rel.avisos.push(format!(
            "Tirado da folha de rosto do Word: {}. Confira no formulário da capa.",
            aproveitados.join(", ")
        ));
    }
    let mut m = arrumar_metadados(&meta, &mut rel);
    if m.natureza.is_none() && m.objetivo.is_none() {
        let (n, o) = natureza_padrao(tipo, &m);
        m.natureza = n;
        m.objetivo = o;
    }
    if matches!(tipo, TipoAbnt::Tcc | TipoAbnt::Dissertacao | TipoAbnt::Tese | TipoAbnt::Academico) && resumo.is_none() {
        rel.avisos.push(
            "O Word não tem resumo: a NBR 14724 o marca como obrigatório (em relatório de estágio, \"no que couber\").".into(),
        );
    }
    if matches!(tipo, TipoAbnt::Tcc | TipoAbnt::Dissertacao | TipoAbnt::Tese | TipoAbnt::Academico) && m.orientador.is_none() {
        rel.avisos.push("Orientador(a) não informado: a folha de rosto sairá sem ele.".into());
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
    let ano = m.ano.unwrap_or_else(ano_atual);
    let autores = m.autores.clone();
    // Vários autores: um por linha na capa e na folha de rosto.
    m.autor = (!autores.is_empty()).then(|| autores.join("\n"));

    let mut doc: Vec<Value> = Vec::new();
    let import = format!(
        "// Gerado pelo word2typ. Modo: ABNT ({tipo:?}).\n#import \"@preview/abntyp:{versao_abntyp}\": *"
    );
    doc.push(raw_typst(import));

    let opt = |k: &str, v: &Option<String>| v.as_ref().map(|v| format!("  {k}: {},\n", s(v))).unwrap_or_default();

    match tipo {
        TipoAbnt::Tcc | TipoAbnt::Dissertacao | TipoAbnt::Tese | TipoAbnt::Academico => {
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
            d += &opt("rotulo-orientador", &m.rotulo_orientador);
            d += &opt("rotulo-coorientador", &m.rotulo_coorientador);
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
            // NBR 14724 (4.2.1.3): a folha de aprovação é obrigatória em TCC,
            // dissertação e tese. Usa a banca do Word quando houver; senão, gera
            // uma com espaços em branco. Relatório de estágio não tem banca.
            if tipo != TipoAbnt::Academico || aprovacao.is_some() {
                doc.push(raw_typst(folha_aprovacao(aprovacao, m.orientador.as_deref(), m.rotulo_orientador.as_deref(), &mut rel)));
            }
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
            for l in &listas {
                doc.push(raw_typst(*l));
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
            d += &opt("rotulo-orientador", &m.rotulo_orientador);
            d += &opt("rotulo-coorientador", &m.rotulo_coorientador);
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
            if !autores.is_empty() {
                let l: Vec<String> = autores.iter().map(|a| format!("(name: {})", s(a))).collect();
                d += &format!("  autores: ({},),\n", l.join(", "));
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
            if !autores.is_empty() {
                let afil = s(m.instituicao.as_deref().unwrap_or(""));
                let l: Vec<String> = autores.iter().map(|a| format!("(name: {}, affiliation: {afil})", s(a))).collect();
                d += &format!("  autores: ({},),\n", l.join(", "));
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

/// Monta `#folha-aprovacao(...)`. Sem banca no Word, põe o orientador como
/// presidente e duas linhas em branco para os demais membros.
fn folha_aprovacao(ap: Option<Aprovacao>, orientador: Option<&str>, rotulo: Option<&str>, rel: &mut RelatorioAbnt) -> String {
    let ap = ap.unwrap_or_else(|| {
        rel.avisos.push(
            "Não achei a folha de aprovação no Word; gerei uma com a banca em branco (obrigatória pela NBR 14724). Confira.".into(),
        );
        let presidente = format!("{} – Presidente da banca", rotulo.unwrap_or("Orientador"));
        let mut banca = vec![Membro {
            titulacao: None,
            nome: orientador.unwrap_or("").to_string(),
            funcao: Some(presidente),
        }];
        for _ in 0..2 {
            banca.push(Membro { titulacao: None, nome: String::new(), funcao: None });
        }
        Aprovacao { data: None, banca }
    });
    let mut f = String::from("#folha-aprovacao(\n");
    if let Some(d) = &ap.data {
        f += &format!("  data: {},\n", s(d));
    }
    let membros: Vec<String> = ap
        .banca
        .iter()
        .map(|b| {
            let mut m = format!("(nome: {}", s(&b.nome));
            if let Some(t) = &b.titulacao {
                m += &format!(", titulacao: {}", s(t));
            }
            if let Some(fu) = &b.funcao {
                m += &format!(", funcao: {}", s(fu));
            }
            m + ")"
        })
        .collect();
    f += &format!("  banca: ({},),\n)", membros.join(", "));
    f
}

/// Referências reconhecidas → `#abnt-bibliography` com o `.bib` gerado. Se
/// alguma ficou como texto, usa `itens:` para manter a ordem do Word.
fn emitir_referencias(texto: &mut Vec<Value>, r: &referencias::Referencias, rel: &mut RelatorioAbnt) {
    rel.bib = Some(r.bib.clone());
    if r.manuais.is_empty() {
        texto.push(raw_typst("#abnt-bibliography(read(\"referencias.bib\"), completa: true)"));
    } else {
        texto.push(raw_typst("#abnt-bibliography(read(\"referencias.bib\"), completa: true, itens: ("));
        for item in &r.itens {
            match item {
                referencias::Item::Chave(k) => texto.push(raw_typst(format!("<{k}>,"))),
                referencias::Item::Texto(b) => {
                    texto.push(raw_typst("["));
                    texto.push(b.clone());
                    texto.push(raw_typst("],"));
                }
            }
        }
        texto.push(raw_typst("))"));
        rel.avisos.push(format!(
            "{} referência(s) não reconhecida(s) ficaram como texto, sem formatação automática: {}.",
            r.manuais.len(),
            r.manuais.iter().map(|m| format!("\"{m}…\"")).collect::<Vec<_>>().join("; ")
        ));
    }
    rel.avisos.push(format!(
        "{} referência(s) convertidas para referencias.bib e formatadas pelo abntyp (NBR 6023). Confira a lista.",
        r.entradas.len()
    ));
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
    fn capa_de_relatorio_de_estagio() {
        let p = |s: &str| ast::para(s.split(' ').flat_map(|w| [serde_json::json!({"t":"Str","c":w}), serde_json::json!({"t":"Space"})]).collect());
        let blocos: Vec<Value> = [
            "UNIVERSIDADE FEDERAL DE JATAÍ", "INSTITUTO DE CIÊNCIAS EXATAS E TECNOLÓGICAS", "CURSO DE LICENCIATURA EM MATEMÁTICA",
            "Relatório Detalhado de Estágio", "Maria Souza", "Jataí – GO", "2026",
            "Relatório Detalhado de Estágio", "Maria Souza",
            "Professor(a) Orientador(a): Prof. Dr. João Silva", "Professora Supervisora: Ana Lima", "Jataí – GO", "2026",
        ].iter().map(|s| p(s)).collect();
        let d = dados_da_capa(&blocos);
        assert_eq!(d.titulo.as_deref(), Some("Relatório Detalhado de Estágio"));
        assert_eq!(d.programa.as_deref(), Some("CURSO DE LICENCIATURA EM MATEMÁTICA"));
        assert_eq!(d.local.as_deref(), Some("Jataí – GO"));
        assert_eq!(d.orientador.as_deref(), Some("Prof. Dr. João Silva"));
        assert_eq!(d.coorientador.as_deref(), Some("Ana Lima"));
        assert_eq!(d.rotulo_coorientador.as_deref(), Some("Supervisora"));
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

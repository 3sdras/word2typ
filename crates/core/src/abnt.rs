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
pub(crate) enum Especial {
    Resumo,
    Abstract,
    /// Resumo numa terceira língua: título e rótulo das palavras-chave.
    ResumoOutro(&'static str, &'static str),
    Descartar,
    Agradecimentos,
    Dedicatoria,
    Epigrafe,
    Referencias,
    Apendice(String, String),
    Anexo(String, String),
    /// "ANEXOS", "APÊNDICES", "ANEXOS/APÊNDICES": só separa; o abntyp não usa.
    Divisoria,
    Normal,
}

/// "REFERÊNCIAS (em ordem alfabética...)" → "referências": a observação entre
/// parênteses no fim não muda a seção.
fn normalizar(s: &str) -> String {
    let t = s.trim();
    let t = match t.find(" (") {
        Some(i) if t.ends_with(')') && i > 0 => &t[..i],
        _ => t,
    };
    t.trim().trim_end_matches([':', '.']).to_lowercase()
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
        // Romano com pontuação ("V.", "IV -", "II)"); "I" sozinho é palavra.
        let romano = core.len() < w.len() || ws.get(1).is_some_and(|w| matches!(*w, "-" | "–" | "—"));
        let romano = romano && !core.is_empty() && core.len() <= 5 && core.chars().all(|c| matches!(c, 'I' | 'V' | 'X'));
        if ws.len() > 1 && !core.is_empty() && (romano || core.chars().all(|c| c.is_ascii_digit() || c == '.')) {
            n = 1;
            if ws.get(1).map_or(false, |w| matches!(*w, "-" | "–" | "—")) {
                n = 2;
            }
        }
    }
    (n, ws[n.min(ws.len())..].join(" "))
}

/// "Lista de figuras", "lista de siglas", "índice de tablas"...: as listas
/// que o abntyp monta sozinho.
fn lista_gerada(t: &str) -> bool {
    let Some(resto) = ["lista de ", "lista das ", "lista dos ", "índice de ", "indice de "].iter().find_map(|p| t.strip_prefix(p)) else {
        return false;
    };
    const ITENS: [&str; 16] = [
        "ilustra", "figura", "tabela", "tabla", "quadro", "cuadro", "gráfico", "grafico", "abrevia", "sigla", "símbolo", "simbolo",
        "fotografia", "mapa", "equaç", "algoritmo",
    ];
    t.split_whitespace().count() <= 8 && ITENS.iter().any(|i| resto.starts_with(i))
}

pub(crate) fn classificar(titulo: &str) -> Especial {
    let t = normalizar(titulo);
    match t.as_str() {
        "resumo" => return Especial::Resumo,
        "abstract" => return Especial::Abstract,
        "resumen" => return Especial::ResumoOutro("RESUMEN", "Palabras clave"),
        "résumé" | "resume" => return Especial::ResumoOutro("RÉSUMÉ", "Mots-clés"),
        "riassunto" => return Especial::ResumoOutro("RIASSUNTO", "Parole chiave"),
        "sumário" | "sumario" | "índice" | "indice" | "índice general" | "indice general" | "contents" | "table of contents"
        | "folha de aprovação" => return Especial::Descartar,
        "epígrafe" | "epigrafe" => return Especial::Epigrafe,
        // Só as listas que o abntyp gera: "Lista de asistencia de los
        // participantes" é conteúdo.
        _ if lista_gerada(&t) => return Especial::Descartar,
        "agradecimentos" | "agradecimento" | "agradecimientos" | "agradecimiento" | "acknowledgements" | "acknowledgments" => {
            return Especial::Agradecimentos
        }
        "dedicatória" | "dedicatoria" | "dedicatorias" => return Especial::Dedicatoria,
        "referências" | "referencias" | "referência" | "referencia" | "referências bibliográficas" | "referencias bibliograficas" | "referencias bibliográficas"
        | "bibliografia" | "bibliografía" | "bibliografia consultada" | "referências consultadas" | "references" | "bibliography" => {
            return Especial::Referencias
        }
        // Índice remissivo (de autores, de assuntos): a paginação é a do Word,
        // mas o conteúdo fica, sem número, depois das referências.
        _ if (t.starts_with("índice de ") || t.starts_with("indice de ") || t.starts_with("índice onom") || t.starts_with("índice remissivo"))
            && t.split_whitespace().count() <= 4 =>
        {
            return Especial::Divisoria
        }
        "anexos" | "apêndices" | "apendices" | "anexos/apêndices" | "apêndices/anexos" | "anexos e apêndices"
        | "apêndices e anexos" | "anexos / apêndices" | "apêndices / anexos" | "apêndice" | "apendice" | "anexo"
        | "anexo (s)" | "anexo(s)" | "apêndice (s)" | "apêndice(s)"
        // Glossário: título sem indicativo numérico (NBR 14724 5.2.3), depois das referências.
        | "glossário" | "glossario" => return Especial::Divisoria,
        _ => {}
    }
    // "APÊNDICE A – Questionário" / "ANEXO B - Norma" / "APENDICE - A"
    let ws: Vec<&str> = titulo.split_whitespace().enumerate().filter(|(i, w)| *i != 1 || !matches!(*w, "-" | "–" | "—")).map(|x| x.1).collect();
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
    let texto = match pos {
        Some(pos) => {
            let t = ast::block_text(&blocos[pos]);
            blocos.remove(pos);
            t
        }
        None => match palavras_chave_no_paragrafo(blocos, prefixos) {
            Some(t) => t,
            None => return Vec::new(),
        },
    };
    let depois = texto.split_once(':').map(|x| x.1).unwrap_or("");
    let sep = if depois.contains(';') { ';' } else if depois.contains(',') { ',' } else { '.' };
    depois
        .split(sep)
        .map(|s| s.trim().trim_end_matches('.').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// "... texto do resumo. Palavras-chave: a; b." no mesmo parágrafo: corta o
/// parágrafo antes do rótulo (depois de fim de frase ou quebra de linha) e
/// devolve o texto do rótulo em diante.
fn palavras_chave_no_paragrafo(blocos: &mut [Value], prefixos: &[&str]) -> Option<String> {
    let b = blocos.iter_mut().rev().find(|b| matches!(ast::tag(b), "Para" | "Plain"))?;
    let inl = b["c"].as_array()?.clone();
    let k = (1..inl.len()).find(|&k| {
        let resto = ast::inlines_text(&Value::Array(inl[k..].to_vec())).to_lowercase();
        let antes = ast::inlines_text(&Value::Array(inl[..k].to_vec()));
        let fim_de_frase = matches!(ast::tag(&inl[k - 1]), "LineBreak" | "SoftBreak")
            || antes.trim_end().ends_with(['.', '!', '?']);
        fim_de_frase
            && prefixos.iter().any(|p| {
                resto.starts_with(p) && resto[p.len()..].trim_start_matches('s').trim_start().starts_with(':')
            })
    })?;
    let mut fica = inl[..k].to_vec();
    while fica.last().is_some_and(|x| matches!(ast::tag(x), "Space" | "SoftBreak" | "LineBreak")) {
        fica.pop();
    }
    *b = ast::para(fica);
    Some(ast::inlines_text(&Value::Array(inl[k..].to_vec())))
}

/// NBR 6028 (4.1.2): resumo em parágrafo único, sem tópicos. O abntyp
/// interrompe a compilação se não for; aqui os parágrafos e itens de lista do
/// Word são juntados num só, com aviso.
fn paragrafo_unico(blocos: Vec<Value>, nome: &str, rel: &mut RelatorioAbnt) -> Vec<Value> {
    fn juntar(b: &Value, partes: &mut Vec<Vec<Value>>, outros: &mut usize) {
        match ast::tag(b) {
            "Para" | "Plain" => partes.push(ast::para_inlines(b).cloned().unwrap_or_default()),
            "BulletList" => ast::content(b).as_array().into_iter().flatten().flat_map(|i| i.as_array().into_iter().flatten()).for_each(|x| juntar(x, partes, outros)),
            "OrderedList" => ast::content(b)[1].as_array().into_iter().flatten().flat_map(|i| i.as_array().into_iter().flatten()).for_each(|x| juntar(x, partes, outros)),
            "BlockQuote" => ast::content(b).as_array().into_iter().flatten().for_each(|x| juntar(x, partes, outros)),
            "Div" => ast::div_blocks(b).iter().for_each(|x| juntar(x, partes, outros)),
            _ => *outros += 1,
        }
    }
    let mut partes = Vec::new();
    let mut outros = 0;
    blocos.iter().for_each(|b| juntar(b, &mut partes, &mut outros));
    if partes.len() <= 1 && outros == 0 && blocos.iter().all(|b| matches!(ast::tag(b), "Para" | "Plain")) {
        // Quebras de linha manuais no meio do resumo também saem.
        return blocos
            .into_iter()
            .map(|mut b| {
                if let Some(a) = b["c"].as_array_mut() {
                    for i in a.iter_mut() {
                        if ast::tag(i) == "LineBreak" {
                            *i = serde_json::json!({"t": "Space"});
                        }
                    }
                }
                b
            })
            .collect();
    }
    let mut inlines = Vec::new();
    for p in partes.into_iter().filter(|p| !p.is_empty()) {
        if !inlines.is_empty() {
            inlines.push(serde_json::json!({"t": "Space"}));
        }
        inlines.extend(
            p.into_iter()
                .filter(|i| ast::tag(i) != "Image")
                .map(|i| if ast::tag(&i) == "LineBreak" { serde_json::json!({"t": "Space"}) } else { i }),
        );
    }
    let mut aviso = format!("O {nome} do Word tinha mais de um parágrafo ou tópicos; a NBR 6028 pede parágrafo único, então o texto foi juntado num só. Confira.");
    if outros > 0 {
        aviso.push_str(&format!(" {outros} elemento(s) que não são texto (tabela, figura) saíram do {nome}."));
    }
    rel.avisos.push(aviso);
    vec![ast::para(inlines)]
}

/// Referência do próprio trabalho no alto do resumo ("SOBRENOME, Nome.
/// Título. 2021. 147 f. Dissertação (Mestrado em ...) – ..."): sai do texto e
/// vai para o parâmetro `referencia` do abntyp.
fn tirar_referencia(blocos: &mut Vec<Value>) -> Option<Value> {
    let pos = blocos.iter().take(3).position(|b| {
        let t = ast::block_text(b);
        let t = t.trim();
        let primeira = t.split([',', ' ']).next().unwrap_or("");
        let tipo = ["dissertação", "tese", "trabalho de conclusão", "trabalho final", "trabalho de final", "monografia", "relatório", "projeto de", "thesis", "dissertation"]
            .iter()
            .any(|k| t.to_lowercase().contains(k));
        primeira.chars().filter(|c| c.is_alphabetic()).count() >= 2
            && crate::caixa::toda_maiuscula(primeira)
            && t[primeira.len()..].starts_with(',')
            // Folhas ("80 f.") ou, sem elas, o ano no fim ("Cidade Exemplo, 2010.").
            && (t.contains(" f. ") || t.contains(" p. ") || t.contains(" f.,") || t.trim_end_matches('.').rsplit([' ', ',']).next().is_some_and(|w| w.len() == 4 && w.chars().all(|c| c.is_ascii_digit())))
            && tipo
            && t.split_whitespace().count() <= 80
    })?;
    Some(blocos.remove(pos))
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

fn tem_imagem_dentro(v: &Value) -> bool {
    match v {
        Value::Object(o) => o.get("t").and_then(Value::as_str) == Some("Image") || o.values().any(tem_imagem_dentro),
        Value::Array(a) => a.iter().any(tem_imagem_dentro),
        _ => false,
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
    // Tabela de muitas colunas estreitas com uma larga de texto (cronograma):
    // em `auto`, a coluna de texto fica espremida. Ela recebe a largura do
    // Word; as estreitas ficam em `auto`, do tamanho do conteúdo.
    let larguras: Vec<f64> = colspecs.iter().filter_map(|cs| (ast::tag(&cs[1]) == "ColWidth").then(|| cs[1]["c"].as_f64()).flatten()).collect();
    let mut ordenadas = larguras.clone();
    ordenadas.sort_by(|a, b| a.total_cmp(b));
    let mediana = ordenadas.get(ordenadas.len() / 2).copied().unwrap_or(0.0);
    let colunas = if larguras.len() == ncols && ncols >= 6 && larguras.iter().any(|w| *w >= 3.0 * mediana) {
        let cols: Vec<String> = larguras.iter().map(|w| if *w >= 3.0 * mediana { format!("{:.1}%", 100.0 * w) } else { "auto".into() }).collect();
        format!("({})", cols.join(", "))
    } else if linhas.iter().any(tem_imagem_dentro) {
        // Imagem com largura em % numa coluna `auto` fica do tamanho da
        // tabela toda, e a legenda pode ficar sozinha no pé da página:
        // colunas iguais, imagem do tamanho da célula.
        format!("({})", vec!["1fr"; ncols].join(", "))
    } else {
        ncols.to_string()
    };
    let mut abre = format!("#[\n#set par(first-line-indent: 0pt)\n#tabela(\n  columns: {colunas},");
    // Muitas colunas (cronograma de 24 meses): em 12 pt "Jan Fev Mar..." não
    // cabem na largura do texto e se sobrepõem; letra de 10 pt e margem
    // interna menor nas células.
    if ncols >= 13 {
        abre = abre.replacen("#tabela(", "#set text(size: 10pt)\n#tabela(\n  inset: (x: 2pt, y: 5pt),", 1);
    }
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
            "Table" => {
                // Quadro (NBR 14724 5.8 / IBGE): fechado, com traços laterais.
                let quadro = out.last().map_or(false, |p| {
                    ast::tag(p) == "RawBlock" && ast::content(p)[1].as_str().map_or(false, |c| c.starts_with("#figure(kind: \"quadro\""))
                });
                let mut t = tabela_ibge(&b);
                if quadro {
                    if let Some(abre) = t.first_mut() {
                        let c = ast::content(abre)[1].as_str().unwrap_or("").replace("#tabela(", "#quadro(");
                        *abre = raw_typst(c);
                    }
                }
                out.extend(t);
            }
            "BlockQuote" => {
                out.push(raw_typst("#citacao-longa["));
                out.extend(corpo(ast::content(&b).as_array().cloned().unwrap_or_default()));
                out.push(raw_typst("]"));
            }
            "Para" | "Plain" if equacao_numerada(&b).is_some() => {
                // Equação com o número digitado ao lado ("x = ... (1)"): vira
                // equação destacada, numerada pelo Typst à direita (NBR 14724 5.6).
                let m = equacao_numerada(&b).unwrap();
                out.push(raw_typst("#[\n#set math.equation(numbering: \"(1)\")"));
                out.push(ast::para(vec![serde_json::json!({"t": "Math", "c": [{"t": "DisplayMath"}, m]})]));
                out.push(raw_typst("]"));
            }
            "Para" | "Plain" if equacao_em_texto(&b).is_some() => {
                // Mesma coisa com a equação digitada como texto comum: o texto
                // fica como está, mas destacado e numerado pelo Typst.
                out.push(raw_typst("#math.equation(block: true, numbering: \"(1)\", ["));
                out.push(serde_json::json!({"t": "Plain", "c": equacao_em_texto(&b).unwrap()}));
                out.push(raw_typst("])"));
            }
            "Para" | "Plain" => {
                let texto = ast::block_text(&b);
                let anterior_e_ilustracao = out.last().map_or(false, |p| {
                    matches!(ast::tag(p), "Figure" | "Table")
                        || tem_imagem(p)
                        || (ast::tag(p) == "RawBlock"
                            && matches!(ast::content(p)[1].as_str(), Some(crate::comum::FIM_FIGURA) | Some(FIM_TABELA)))
                }) || (out.len() >= 3
                    && ast::content(&out[out.len() - 1])[1].as_str() == Some("]")
                    && ast::content(&out[out.len() - 3])[1].as_str() == Some("#fonte["));
                let nota = texto.trim_start().to_lowercase();
                if anterior_e_ilustracao && (nota.starts_with("nota:") || nota.starts_with("notas:")) {
                    out.push(raw_typst("#nota-figura["));
                    out.push(ast::para(ast::strip_leading_words(ast::para_inlines(&b).unwrap(), 1)));
                    out.push(raw_typst("]"));
                    continue;
                }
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

fn equacao_numerada(b: &Value) -> Option<String> {
    let inl: Vec<&Value> = ast::para_inlines(b)?.iter().filter(|i| !matches!(ast::tag(i), "Space" | "SoftBreak")).collect();
    if inl.len() != 2 || ast::tag(inl[0]) != "Math" {
        return None;
    }
    let n = ast::inlines_text(&Value::Array(vec![inl[1].clone()]));
    let n = n.trim();
    let ok = n.starts_with('(') && n.ends_with(')') && n[1..n.len() - 1].chars().all(|c| c.is_ascii_digit() || c == '.') && n.len() > 2;
    ok.then(|| ast::content(inl[0])[1].as_str().unwrap_or("").to_string())
}

/// "x2 + y2 = z2 (1)" em texto comum: curto, com sinal de relação e quase
/// sem palavras. Devolve os inlines sem o número.
fn equacao_em_texto(b: &Value) -> Option<Vec<Value>> {
    let mut inl = ast::para_inlines(b)?.clone();
    while inl.last().is_some_and(|x| matches!(ast::tag(x), "Space" | "SoftBreak")) {
        inl.pop();
    }
    let n = ast::inlines_text(&Value::Array(vec![inl.last()?.clone()]));
    let num = n.len() > 2 && n.starts_with('(') && n.ends_with(')') && n[1..n.len() - 1].chars().all(|c| c.is_ascii_digit() || c == '.');
    if !num || inl.iter().any(|x| matches!(ast::tag(x), "Math" | "Image" | "Link" | "Note")) {
        return None;
    }
    inl.pop();
    while inl.last().is_some_and(|x| matches!(ast::tag(x), "Space" | "SoftBreak")) {
        inl.pop();
    }
    let t = ast::inlines_text(&Value::Array(inl.clone()));
    let ws: Vec<&str> = t.split_whitespace().collect();
    let palavras = ws.iter().filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 4).count();
    let ok = !ws.is_empty() && ws.len() <= 20 && palavras <= 2 && palavras * 3 <= ws.len() && t.contains(['=', '≤', '≥', '≠', '≈', '<', '>']) && !t.trim_end().ends_with('.');
    ok.then_some(inl)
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

/// Classe do título criado de "Resumo: texto..." na mesma linha.
const NA_LINHA: &str = "w2t-na-linha";

fn resumo_na_linha(b: &Value) -> Option<(Value, Value)> {
    let p = match ast::tag(b) {
        "BlockQuote" => ast::content(b).as_array().filter(|a| a.len() == 1)?.first()?.clone(),
        "Para" | "Plain" => b.clone(),
        _ => return None,
    };
    let inl = ast::para_inlines(&p)?;
    let t = ast::block_text(&p);
    let primeira = t.split_whitespace().next()?;
    let nome = primeira.trim_end_matches(['.', ':', '-', '–']);
    if primeira == nome || t.split_whitespace().count() < 8 {
        return None;
    }
    let rotulo = match nome.to_lowercase().as_str() {
        "resumo" => "RESUMO",
        "abstract" => "ABSTRACT",
        "resumen" => "RESUMEN",
        _ => return None,
    };
    let cab = serde_json::json!({"t": "Header", "c": [1, ["", [NA_LINHA], []], [{"t": "Str", "c": rotulo}]]});
    Some((cab, ast::para(ast::strip_leading_words(inl, 1))))
}

fn como_titulo(b: &Value) -> Value {
    let inlines = ast::para_inlines(b).cloned().unwrap_or_default();
    serde_json::json!({"t": "Header", "c": [1, ["", [], []], inlines]})
}

/// Antes do primeiro título, só interessam as seções reconhecidas (resumo,
/// dedicatória...); o resto é capa/folha de rosto/folha de aprovação feitas à
/// mão. Depois, parágrafos "Apêndice A - ..." e "ANEXOS" viram títulos.
fn promover_marcos(mut blocks: Vec<Value>) -> Vec<Value> {
    // Título de nível 1 comum antes do resumo (título do artigo ou da capa
    // que virou título por estar em negrito) é capa, não seção do texto: volta
    // a ser parágrafo. Só 1 ou 2, para não mexer em documento com "Resumo" no fim.
    let e_texto = |b: &Value| {
        ast::header_level(b) == Some(1) && matches!(classificar(&sem_numeracao(&ast::block_text(b)).1), Especial::Normal)
    };
    let e_resumo = |b: &Value| {
        resumo_na_linha(b).is_some()
            || (ast::header_level(b) == Some(1)
                && matches!(classificar(&sem_numeracao(&ast::block_text(b)).1), Especial::Resumo | Especial::Abstract))
    };
    if let Some(r) = blocks.iter().position(e_resumo) {
        let antes: Vec<usize> = (0..r).filter(|&i| e_texto(&blocks[i])).collect();
        if antes.len() <= 2 {
            for i in antes {
                let inl = blocks[i]["c"][2].clone();
                blocks[i] = ast::para(vec![serde_json::json!({"t": "Strong", "c": inl})]);
            }
        }
    }
    let primeiro_h1 = blocks.iter().position(|b| ast::header_level(b) == Some(1)).unwrap_or(blocks.len());
    let n_blocos = blocks.len();
    let primeiro_titulo = blocks.iter().position(|b| ast::header_level(b).is_some()).unwrap_or(n_blocos);
    // Primeiro título do texto (não de resumo, abstract...).
    let primeiro_texto = blocks
        .iter()
        .position(|b| ast::header_level(b) == Some(1) && matches!(classificar(&sem_numeracao(&ast::block_text(b)).1), Especial::Normal))
        .unwrap_or(blocks.len());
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
        // "Resumo. Neste trabalho..." (título na mesma linha do texto), comum
        // em modelos de artigo: vira o título e o parágrafo.
        if i < primeiro_texto {
            if let Some((cab, resto)) = resumo_na_linha(&b) {
                out.push(cab);
                out.push(resto);
                continue;
            }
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
            // Referências antes de qualquer título é lista de elementos do
            // modelo, não a seção.
            Some(Especial::Referencias) if i < primeiro_titulo && primeiro_titulo < n_blocos => out.push(b),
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
                nb["c"][2] = Value::Array(sem_quebras(sem_marca_texto(inl, &mut marcas)));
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

/// Quebras de linha dentro de um título ("2⏎REFERENCIAL TEÓRICO") viram
/// espaço; espaços nas pontas saem.
fn sem_quebras(inl: Vec<Value>) -> Vec<Value> {
    let mut v: Vec<Value> = inl
        .into_iter()
        .map(|i| if matches!(ast::tag(&i), "LineBreak" | "SoftBreak") { serde_json::json!({"t": "Space"}) } else { i })
        .collect();
    while v.first().map_or(false, |i| ast::tag(i) == "Space") {
        v.remove(0);
    }
    while v.last().map_or(false, |i| ast::tag(i) == "Space") {
        v.pop();
    }
    v
}

/// Níveis de título: Referências, Apêndice, Resumo... são sempre nível 1
/// (há modelos que usam "Título 6" para eles); a NBR 6024 vai até a seção
/// quinária; e um nível não pode pular outro (1 → 3 viraria "1.0.1").
fn ajustar_niveis(blocks: Vec<Value>) -> Vec<Value> {
    let mut anterior = 0u64;
    blocks
        .into_iter()
        .map(|mut b| {
            if let Some(n) = ast::header_level(&b) {
                let especial = !matches!(classificar(&sem_numeracao(&ast::block_text(&b)).1), Especial::Normal);
                let mut novo = if especial { 1 } else { n.min(5) };
                novo = novo.min(anterior + 1).max(1);
                anterior = novo;
                b["c"][0] = Value::from(novo);
            }
            b
        })
        .collect()
}

/// Word que não usa estilo de título no texto: parágrafo curto que começa
/// com numeração de seção ("1 INTRODUÇÃO", "2.1 SEÇÃO SECUNDÁRIA",
/// "3. CONSIDERAÇÕES FINAIS") e está em maiúsculas ou em negrito vira título
/// do nível da numeração. Sumário do Word (estilos "toc") fica de fora.
fn inferir_titulos_numerados(blocks: Vec<Value>, n: &mut usize) -> Vec<Value> {
    blocks
        .into_iter()
        .map(|b| match ast::tag(&b) {
            "Div" => {
                let estilo = ast::custom_style(&b).unwrap_or_default().to_lowercase();
                if estilo.starts_with("toc") || estilo.contains("sumário") || estilo.contains("sumario") {
                    return b;
                }
                // Estilo de título próprio do modelo ("Vértices Seção Primária",
                // "Título 2 UFX"): os parágrafos viram títulos desse nível.
                if let Some(nivel) = nivel_do_estilo(&estilo) {
                    let filhos = ast::div_blocks(&b);
                    if !filhos.is_empty() && filhos.iter().all(|f| matches!(ast::tag(f), "Para" | "Plain")) {
                        *n += filhos.len();
                        return serde_json::json!({"t": "Div", "c": [b["c"][0].clone(), filhos.iter().map(|f| {
                            serde_json::json!({"t": "Header", "c": [nivel, ["", [], []], sem_quebras(ast::para_inlines(f).cloned().unwrap_or_default())]})
                        }).collect::<Vec<_>>()]});
                    }
                }
                let mut d = b.clone();
                d["c"][1] = Value::Array(inferir_titulos_numerados(ast::div_blocks(&b), n));
                d
            }
            // Título 1 numerado pela lista do Word: lista de um item só, curto,
            // marcado para o sumário (âncora "_Toc"), em maiúsculas ou negrito.
            "OrderedList" if titulo_em_lista(&b).is_some() => {
                *n += 1;
                let inl = titulo_em_lista(&b).unwrap();
                serde_json::json!({"t": "Header", "c": [1, ["", [], []], sem_quebras(inl)]})
            }
            "Para" | "Plain" => match nivel_numerado(&b) {
                Some(nivel) => {
                    *n += 1;
                    let mut inl = Vec::new();
                    for x in ast::para_inlines(&b).cloned().unwrap_or_default() {
                        if ast::tag(&x) == "Strong" {
                            inl.extend(ast::content(&x).as_array().cloned().unwrap_or_default());
                        } else {
                            inl.push(x);
                        }
                    }
                    serde_json::json!({"t": "Header", "c": [nivel, ["", [], []], sem_quebras(inl)]})
                }
                None => b,
            },
            _ => b,
        })
        .collect()
}

/// Nível de título pelo nome de um estilo do Word feito pelo modelo:
/// "Seção Primária" → 1 ... "Seção Quinária" → 5; "Título 2", "Heading 3" → 2, 3.
pub(crate) fn nivel_do_estilo(estilo: &str) -> Option<usize> {
    let e = estilo.to_lowercase();
    let e = e.trim_end_matches(" char").trim();
    for (k, n) in [("primária", 1), ("primaria", 1), ("secundária", 2), ("secundaria", 2), ("terciária", 3), ("terciaria", 3), ("quaternária", 4), ("quaternaria", 4), ("quinária", 5), ("quinaria", 5)] {
        if e.contains(k) && (e.contains("seção") || e.contains("secao") || e.contains("título") || e.contains("titulo")) {
            return Some(n);
        }
    }
    let ws: Vec<&str> = e.split_whitespace().collect();
    for (i, w) in ws.iter().enumerate() {
        if matches!(*w, "título" | "titulo" | "heading") {
            if let Some(d) = ws.get(i + 1).and_then(|x| x.parse::<usize>().ok()).filter(|d| (1..=9).contains(d)) {
                return Some(d);
            }
        }
    }
    None
}

fn titulo_em_lista(b: &Value) -> Option<Vec<Value>> {
    let itens = ast::content(b)[1].as_array()?;
    if itens.len() != 1 {
        return None;
    }
    let blocos = itens[0].as_array()?;
    if blocos.len() != 1 {
        return None;
    }
    let inl = ast::para_inlines(&blocos[0])?;
    let t = ast::block_text(&blocos[0]);
    let t = t.trim();
    let n = t.split_whitespace().count();
    if n == 0 || n > 12 || t.ends_with(['.', ',', ';', ':']) {
        return None;
    }
    let toc = serde_json::to_string(inl).unwrap_or_default().contains("\"_Toc");
    let letras: Vec<char> = t.chars().filter(|c| c.is_alphabetic()).collect();
    let maiusculas = letras.len() >= 3 && letras.iter().all(|c| c.is_uppercase());
    let negrito = inl.iter().any(|x| ast::tag(x) == "Strong")
        && inl.iter().all(|x| matches!(ast::tag(x), "Strong" | "Space" | "SoftBreak" | "LineBreak" | "Span"));
    (toc || maiusculas || negrito).then(|| inl.clone())
}

fn nivel_numerado(b: &Value) -> Option<usize> {
    let inl = ast::para_inlines(b)?;
    let t = ast::block_text(b);
    let t = t.trim();
    let ws: Vec<&str> = t.split_whitespace().collect();
    if ws.len() < 2 || ws.len() > 15 || t.ends_with(['.', ',', ';', ':']) || t.contains("..") || t.contains('…') {
        return None;
    }
    if ws.last().map_or(false, |w| w.chars().all(|c| c.is_ascii_digit())) {
        return None; // linha de sumário feito à mão
    }
    let core = ws[0].trim_end_matches(['.', ')', '-', '–']);
    if core.is_empty() || !core.chars().all(|c| c.is_ascii_digit() || c == '.') || core.starts_with('.') {
        return None;
    }
    let partes: Vec<&str> = core.split('.').collect();
    if partes.iter().any(|p| p.is_empty() || p.len() > 2) || partes.len() > 5 || partes[0].parse::<u32>().ok()? == 0 {
        return None;
    }
    let resto = ws[1..].join(" ");
    let letras: Vec<char> = resto.chars().filter(|c| c.is_alphabetic()).collect();
    if letras.len() < 3 {
        return None;
    }
    let maiusculas = letras.iter().all(|c| c.is_uppercase());
    let negrito = inl.iter().any(|x| ast::tag(x) == "Strong")
        && inl.iter().all(|x| matches!(ast::tag(x), "Strong" | "Space" | "SoftBreak" | "LineBreak" | "Span"));
    let estilo = inl.iter().any(|x| {
        ast::tag(x) == "Span"
            && x["c"][0][2].as_array().into_iter().flatten().any(|kv| kv[0] == "custom-style" && kv[1].as_str().map_or(false, |e| nivel_do_estilo(e).is_some()))
    });
    (maiusculas || negrito || estilo).then_some(partes.len())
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
    titulo_artigo: Option<String>,
    titulo_en: Option<String>,
    doi: Option<String>,
    /// Artigo: autores escritos abaixo do título, com a filiação da nota.
    autores_artigo: Vec<(String, Option<String>)>,
    submissao: Option<String>,
    aceite: Option<String>,
    /// Ano da capa ("2018", "Nov. 2010").
    ano: Option<i32>,
    /// Nomes que se repetem na capa e na folha de rosto.
    autores: Vec<String>,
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
    instituicao: Option<String>,
}

/// "Prof (a). Dra. Fulana de Tal" → (Some("Profa. Dra."), "Fulana de Tal").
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

/// "Profa. Dra Fulana" → "Profa. Dra. Fulana".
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
            // "Prof. Dr. ______ Instituição: ______": instituição à parte;
            // traços de preencher ficam em branco.
            let (nome, inst) = match nome.split_once("Instituição:").or_else(|| nome.split_once("Instituicao:")) {
                Some((n, i)) => (n.trim().to_string(), Some(i.trim().to_string())),
                None => (nome, None),
            };
            let em_branco = |x: &str| x.chars().all(|c| matches!(c, '.' | '…' | '_' | ' ' | '-'));
            let nome = if em_branco(&nome) { String::new() } else { nome };
            let instituicao = inst.filter(|i| !em_branco(i));
            ap.banca.push(Membro { titulacao: tit, nome, funcao, instituicao });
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
/// Onde começa texto corrido nos blocos antes do primeiro título: a partir
/// do primeiro parágrafo longo ou lista, se dali em diante houver
/// texto de verdade (300 palavras ou mais), voltando sobre até dois
/// parágrafos curtos logo antes (um título sem estilo). Capa e folha de
/// rosto não chegam a isso.
fn inicio_do_texto(antes: &[Value]) -> Option<usize> {
    let palavras = |b: &Value| ast::block_text(b).split_whitespace().count();
    let k = antes.iter().position(|b| match ast::tag(b) {
        "BulletList" | "OrderedList" => true,
        // Tabela não: na capa do Word costuma vir a dos autores.
        "Para" | "Plain" | "Div" => palavras(b) >= 50,
        _ => false,
    })?;
    if antes[k..].iter().map(palavras).sum::<usize>() < 300 {
        return None;
    }
    let mut ini = k;
    while ini > 0 && k - ini < 2 && matches!(ast::tag(&antes[ini - 1]), "Para" | "Plain" | "Div") && (1..15).contains(&palavras(&antes[ini - 1])) {
        ini -= 1;
    }
    Some(ini)
}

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
        "trabalho de conclusão", "trabalho de final de curso", "trabalho final de curso", "monografia", "dissertação", "tese ",
        "projeto de pesquisa", "projeto de prestação", "projeto de estágio", "relatório",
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
    if d.titulo.is_none() {
        // Artigo: o título é o primeiro parágrafo curto todo em negrito; sem
        // negrito, o primeiro parágrafo curto que não é rótulo.
        let curto = |b: &Value, negrito: bool| {
            let inl = ast::para_inlines(b)?;
            let t = ast::block_text(b).trim().to_string();
            let n = t.split_whitespace().count();
            let todo_negrito = inl.iter().any(|x| ast::tag(x) == "Strong")
                && inl.iter().all(|x| matches!(ast::tag(x), "Strong" | "Space" | "SoftBreak" | "LineBreak" | "Span"));
            let b = t.to_lowercase();
            let instituicao = INSTITUICOES.iter().chain(UNIDADES).chain(CURSOS).any(|i| b.starts_with(i));
            let ok = (2..=30).contains(&n) && !t.ends_with('.') && !rotulo_antes_de_dois_pontos(&t) && !instituicao && (!negrito || todo_negrito);
            ok.then_some(t)
        };
        d.titulo_artigo = blocos.iter().find_map(|b| curto(b, true)).or_else(|| blocos.iter().find_map(|b| curto(b, false)));
    }
    d.titulo_en = titulo_em_ingles(blocos, d.titulo.as_deref().or(d.titulo_artigo.as_deref()));
    d.autores_artigo =
        autores_do_artigo(blocos, &[d.titulo.as_deref(), d.titulo_artigo.as_deref(), d.titulo_en.as_deref(), d.local.as_deref()]);
    // NBR 6022: DOI do artigo.
    d.doi = todos.iter().find_map(|t| {
        let (rot, resto) = t.split_once(':')?;
        let r = resto.trim();
        (rot.trim().eq_ignore_ascii_case("doi") && r.contains("10.") && !r.contains(' ')).then(|| r.to_string())
    });
    // Artigo (NBR 6022): datas de submissão e de aprovação.
    for t in &todos {
        let baixo = t.to_lowercase();
        for (chaves, campo) in [
            (&["submetido em", "recebido em", "data de submissão"][..], &mut d.submissao),
            (&["aceito em", "aprovado em", "data de aprovação", "data de aceite"][..], &mut d.aceite),
        ] {
            if campo.is_some() {
                continue;
            }
            if let Some(i) = chaves.iter().filter_map(|c| baixo.find(c).map(|i| i + c.len())).min() {
                let resto = t[i..].trim_start_matches([':', ' ']);
                let fim = ["aceito", "aprovado", "submetido", "recebido", "publicado"]
                    .iter()
                    .filter_map(|k| resto.to_lowercase().find(k))
                    .min()
                    .unwrap_or(resto.len());
                let data = resto[..fim].trim().trim_end_matches(['.', ';', ',']).trim();
                if data.chars().any(|c| c.is_ascii_digit()) && data.split_whitespace().count() <= 6 {
                    *campo = Some(data.to_string());
                }
            }
        }
    }
    d
}

/// "Orientador: Fulano", "Título: ..." (rótulo) — não "Revistas científicas:
/// a busca pela qualidade" (título com subtítulo).
/// Artigo (NBR 6022): título em outra língua logo abaixo do título, em
/// inglês ou todo em itálico.
fn titulo_em_ingles(blocos: &[Value], titulo: Option<&str>) -> Option<String> {
    let norm = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let titulo = norm(titulo?);
    let i = blocos.iter().position(|b| !titulo.is_empty() && norm(&ast::block_text(b)).starts_with(&titulo))?;
    parece_titulo_en(blocos[i + 1..].iter().find(|b| !ast::block_text(b).trim().is_empty())?)
}

/// Artigo: parágrafos com nome de pessoa ("Fulana de Tal¹", "Beltrana de Tal,
/// Sicrano de Tal") abaixo do título. A filiação vem da nota de rodapé do nome ou
/// do parágrafo seguinte, se ele citar a instituição.
fn autores_do_artigo(blocos: &[Value], titulos: &[Option<&str>]) -> Vec<(String, Option<String>)> {
    let norm = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let titulos: Vec<String> = titulos.iter().flatten().map(|t| norm(t)).collect();
    let e_titulo = |t: &str| titulos.iter().any(|x| !x.is_empty() && norm(t).starts_with(x.as_str()));
    let inicio = blocos.iter().position(|b| e_titulo(&ast::block_text(b))).map_or(0, |i| i + 1);
    let instituicao = |t: &str| {
        let b = t.to_lowercase();
        ["universidade", "instituto", "faculdade", "departamento", "programa", "centro", "escola", "university", "college"]
            .iter()
            .any(|k| b.contains(k))
    };
    let e_nome = |t: &str| {
        let t = t.trim().trim_end_matches(|c: char| c.is_ascii_digit() || "*¹²³⁴⁵⁶⁷⁸⁹⁰†‡ ".contains(c));
        let ws: Vec<&str> = t.split_whitespace().collect();
        (2..=7).contains(&ws.len())
            && !instituicao(t)
            && !t.contains([':', '@', '/', '(', '['])
            && ws.iter().all(|w| {
                matches!(*w, "da" | "de" | "do" | "das" | "dos" | "e" | "di" | "van" | "von" | "del")
                    || w.chars().next().is_some_and(|c| c.is_uppercase())
            })
            && ws.iter().all(|w| !w.contains('.') || w.chars().count() <= 3)
            && ws.iter().any(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 3)
            && t.chars().any(|c| c.is_lowercase())
            && !t.chars().any(|c| c.is_ascii_digit())
    };
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    let mut i = inicio;
    while i < blocos.len() && i < inicio + 12 {
        let b = &blocos[i];
        i += 1;
        let Some(inl) = ast::para_inlines(b) else { continue };
        let t = ast::block_text(b).split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() || e_titulo(&t) {
            continue;
        }
        let pedacos: Vec<&str> = t.split([';', ',']).map(str::trim).filter(|x| !x.is_empty()).collect();
        // "Belo Horizonte" seguido de "2026" é o local da capa.
        let antes_do_ano = blocos.get(i).is_some_and(|p| eh_ano_(ast::block_text(p).trim()));
        if pedacos.is_empty() || antes_do_ano || !pedacos.iter().all(|x| e_nome(x)) {
            continue;
        }
        // Uma nota por nome, na ordem; com um nome só, a primeira nota.
        let notas: Vec<String> = inl
            .iter()
            .filter(|x| ast::tag(x) == "Note")
            .map(|x| ast::content(x).as_array().into_iter().flatten().map(ast::block_text).collect::<Vec<_>>().join(" "))
            .map(|x| x.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();
        let mut afil: Option<String> = None;
        if notas.len() == pedacos.len() || (pedacos.len() == 1 && !notas.is_empty()) {
            for (p, n) in pedacos.iter().zip(&notas) {
                let nome = p.trim_end_matches(|c: char| c.is_ascii_digit() || "*¹²³⁴⁵⁶⁷⁸⁹⁰†‡ ".contains(c)).to_string();
                out.push((nome, (!n.is_empty()).then(|| n.clone())));
            }
            continue;
        }
        if notas.is_empty() {
            if let Some(prox) = blocos.get(i) {
                let pt = ast::block_text(prox).split_whitespace().collect::<Vec<_>>().join(" ");
                if instituicao(&pt) && pt.split_whitespace().count() <= 30 {
                    afil = Some(pt);
                    i += 1;
                }
            }
        }
        for p in pedacos {
            let nome = p.trim_end_matches(|c: char| c.is_ascii_digit() || "*¹²³⁴⁵⁶⁷⁸⁹⁰†‡ ".contains(c)).to_string();
            out.push((nome, afil.clone()));
        }
    }
    out
}

fn parece_titulo_en(b: &Value) -> Option<String> {
    let inl = ast::para_inlines(b)?;
    let t = ast::block_text(b).split_whitespace().collect::<Vec<_>>().join(" ");
    let palavras: Vec<String> = t.to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(String::from).collect();
    let tem = |l: &[&str]| palavras.iter().any(|w| l.contains(&w.as_str()));
    let ingles = tem(&["the", "of", "and", "for", "in", "on", "with", "to", "from", "an", "its", "by"])
        && !tem(&["de", "do", "da", "dos", "das", "em", "para", "com", "um", "uma", "e", "no", "na", "ao", "el", "los", "las", "del", "y"]);
    let italico = inl.iter().any(|x| ast::tag(x) == "Emph")
        && inl.iter().all(|x| matches!(ast::tag(x), "Emph" | "Space" | "SoftBreak" | "LineBreak" | "Span"));
    let n = palavras.len();
    ((2..=30).contains(&n) && !t.ends_with('.') && !rotulo_antes_de_dois_pontos(&t) && (ingles || italico)).then_some(t)
}

fn rotulo_antes_de_dois_pontos(l: &str) -> bool {
    let antes = l.split(':').next().unwrap_or("").to_lowercase();
    antes.split_whitespace().count() <= 1
        || [
            "orientador", "coorientador", "supervisor", "título", "titulo", "autor", "aluno", "discente", "curso",
            "área", "area", "data", "aprovad", "banca", "local", "ano", "instituição", "linha", "professor", "prof",
        ]
        .iter()
        .any(|k| antes.contains(k))
}

/// Linha do ano da capa: "2018", "Nov. 2010", "Dezembro de 2014".
fn eh_ano_(l: &str) -> bool {
    ano_da_linha(l).is_some()
}

pub(crate) fn ano_da_linha(l: &str) -> Option<i32> {
    let ws: Vec<&str> = l.split(|c: char| c.is_whitespace() || c == '/').filter(|w| !w.is_empty()).collect();
    let ult = *ws.last()?;
    let ano = (ult.len() == 4 && ult.chars().all(|c| c.is_ascii_digit())).then(|| ult.parse::<i32>().ok()).flatten()?;
    let meses = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
    let antes_ok = match ws.len() {
        1 => true,
        2 | 3 => {
            let m = ws[0].to_lowercase();
            meses.iter().any(|x| m.starts_with(x)) && ws[1..ws.len() - 1].iter().all(|w| *w == "de")
        }
        _ => false,
    };
    (antes_ok && (1900..2100).contains(&ano)).then_some(ano)
}

const INSTITUICOES: &[&str] = &["universidade", "centro universitário", "faculdade", "instituto federal"];
const UNIDADES: &[&str] = &["instituto", "faculdade", "centro", "escola", "departamento", "unidade", "campus", "câmpus", "regional", "coordenação"];
const CURSOS: &[&str] = &["curso", "programa", "licenciatura", "bacharelado", "mestrado", "doutorado", "estágio"];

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
    // Local: linha curta logo antes do ano ("Cidade Exemplo – GO" / "2026").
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
    let eh_ano = eh_ano_;
    d.ano = linhas.iter().find_map(|l| ano_da_linha(l.trim()));
    let mut cont: Vec<(String, usize, usize)> = Vec::new(); // (linha, vezes, posição)
    for (i, l) in linhas.iter().enumerate() {
        let l = l.trim();
        let b = l.to_lowercase();
        let n = l.split_whitespace().count();
        if n < 2
            || n > 25
            || eh_ano(l)
            || l.starts_with('[')
            || l.starts_with('(')
            || ["orientador", "coorientador", "prof", "supervisor", "nome "].iter().any(|p| b.starts_with(p))
            || (l.contains(':') && !l.ends_with(':') && rotulo_antes_de_dois_pontos(l))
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
    // Nome de pessoa: em CAIXA ALTA, ou com cada palavra em maiúscula
    // ("Fulano Beltrano de Exemplo").
    let nome_de_pessoa = |l: &str| {
        let ws: Vec<&str> = l.split_whitespace().collect();
        let conectivo = |w: &str| ["da", "de", "do", "das", "dos", "e"].contains(&w);
        (2..=7).contains(&ws.len())
            && (crate::caixa::toda_maiuscula(l)
                || ws.iter().all(|w| conectivo(w) || w.chars().next().is_some_and(|c| c.is_uppercase())))
            && ws.iter().all(|w| w.chars().all(|c| c.is_alphabetic()))
            && !ws.iter().any(|w| {
                [
                    "relatório", "trabalho", "projeto", "proposta", "estudo", "ensino", "matemática", "educação", "escola", "nome", "autor",
                    "autora", "aluno", "aluna", "ano", "entrega", "defesa", "banca", "examinadora", "produto", "técnico", "engenharia",
                    "resultados", "esperados", "título", "subtítulo", "data", "local", "cidade", "mês", "sobrenome", "orientador",
                ]
                .contains(&w.to_lowercase().as_str())
            })
    };
    // Linha repetida seguida do ano é o local da capa ("SÃO PAULO" / "2024").
    let antes_do_ano = |pos: usize| linhas.get(pos + 1).map_or(false, |l| eh_ano_(l.trim()) || l.trim().eq_ignore_ascii_case("[ano]"));
    if d.local.is_none() {
        if let Some(c) = cont.iter().find(|c| c.1 >= 2 && c.0.split_whitespace().count() <= 4 && antes_do_ano(c.2)) {
            d.local = Some(c.0.clone());
        }
    }
    let local = d.local.clone().unwrap_or_default().to_lowercase();
    let repetidas: Vec<&(String, usize, usize)> =
        cont.iter().filter(|c| c.1 >= 2 && c.0.to_lowercase() != local && !antes_do_ano(c.2)).collect();
    // Título quebrado em duas linhas, as duas repetidas na folha de rosto
    // ("TÍTULO FICTÍCIO QUEBRADO EM" / "DUAS LINHAS").
    let igual = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    let continuacao = |c: &(String, usize, usize)| -> Option<String> {
        let prox = linhas.get(c.2 + 1)?;
        let outra = (c.2 + 1..linhas.len()).find(|&j| igual(&linhas[j], &c.0))?;
        let maiusc = crate::caixa::toda_maiuscula;
        (maiusc(&c.0) && maiusc(prox) && !igual(prox, &c.0) && repetidas.iter().any(|r| igual(&r.0, prox)) && linhas.get(outra + 1).is_some_and(|l| igual(l, prox)))
            .then(|| prox.trim().to_string())
    };
    let escolhido = repetidas.iter().find(|c| !nome_de_pessoa(&c.0) || c.0.ends_with(':')).copied();
    let segunda = escolhido.and_then(|c| continuacao(c));
    // Autores: nomes que se repetem na capa e na folha de rosto.
    // Só numa capa de verdade (com ano e instituição ou local); a linha
    // seguida do ano em algum lugar é o local ("São Paulo" / "2021").
    let seguida_do_ano = |l: &str| linhas.windows(2).any(|w| igual(&w[0], l) && eh_ano_(w[1].trim()));
    let capa = d.ano.is_some() && (d.instituicao.is_some() || d.local.is_some());
    d.autores = repetidas
        .iter()
        .filter(|c| capa && nome_de_pessoa(&c.0) && !seguida_do_ano(&c.0) && segunda.as_deref().map_or(true, |s| !igual(s, &c.0)))
        .map(|c| c.0.clone())
        .collect();
    if let Some(c) = escolhido {
        if let Some(tit) = c.0.strip_suffix(':') {
            d.titulo = Some(tit.trim().to_string());
            d.subtitulo = linhas.get(c.2 + 1).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        } else if let Some(s) = segunda {
            d.titulo = Some(format!("{} {}", c.0, s));
        } else {
            d.titulo = Some(c.0.clone());
        }
    }
    // Capa feita à mão com o título escrito diferente na folha de rosto
    // ("EXEMPLO" / "EXEMPLOS"): a primeira linha do topo que não é
    // instituição, curso, nome, local, ano ou rótulo.
    if d.titulo.is_none() && !d.autores.is_empty() {
        d.titulo = linhas.iter().take(12).map(|l| l.trim()).find(|l| {
            let n = l.split_whitespace().count();
            (3..=25).contains(&n)
                && !usadas.contains(&l.to_lowercase())
                && !comeca(l, INSTITUICOES)
                && !comeca(l, UNIDADES)
                && !comeca(l, CURSOS)
                && !nome_de_pessoa(l)
                && !eh_ano(l)
                && !l.starts_with('[')
        }).map(String::from);
    }
}

/// Cabeçalho de formulário com estilo de título no Word ("SERVIÇO PÚBLICO
/// FEDERAL", "UNIVERSIDADE FEDERAL DE EXEMPLO" no topo de cada ficha) não é
/// capítulo: vira parágrafo.
/// "CAPÍTULO 2" sozinho, com o nome do capítulo no bloco seguinte: o rótulo
/// sai (o abntyp numera) e o nome vira o título. Antes virava um capítulo
/// vazio.
fn rotulo_de_capitulo(blocks: Vec<Value>) -> Vec<Value> {
    let rotulo = |b: &Value| {
        let t = ast::block_text(b).to_lowercase();
        let ws: Vec<&str> = t.split_whitespace().collect();
        ws.len() == 2
            && matches!(ws[0], "capítulo" | "capitulo")
            && (ws[1].chars().all(|c| c.is_ascii_digit()) || ws[1].chars().all(|c| matches!(c, 'i' | 'v' | 'x' | 'l')))
    };
    let mut out: Vec<Value> = Vec::with_capacity(blocks.len());
    let mut it = blocks.into_iter().peekable();
    while let Some(b) = it.next() {
        if matches!(ast::tag(&b), "Header" | "Para" | "Plain") && rotulo(&b) {
            match it.peek() {
                Some(p) if ast::header_level(p).is_some() => continue,
                Some(p) if matches!(ast::tag(p), "Para" | "Plain") && (1..=15).contains(&ast::block_text(p).split_whitespace().count()) => {
                    let p = it.next().unwrap();
                    let mut c = Vec::new();
                    for x in ast::para_inlines(&p).cloned().unwrap_or_default() {
                        if ast::tag(&x) == "Strong" { c.extend(ast::content(&x).as_array().cloned().unwrap_or_default()) } else { c.push(x) }
                    }
                    out.push(serde_json::json!({"t": "Header", "c": [ast::header_level(&b).unwrap_or(1), ["", [], []], c]}));
                    continue;
                }
                _ => {}
            }
        }
        out.push(b);
    }
    out
}

/// Referência do próprio trabalho ("FULANA, Exemplo; BELTRANO, Exemplo. Título. 2010.
/// 80 f. Trabalho de Conclusão de Curso..."), que o Word põe junto da ficha
/// ou da ficha de identificação do estágio, fora do resumo.
fn referencia_do_trabalho(b: &Value, exige_ano: bool) -> bool {
    let t = ast::block_text(b);
    let t = t.trim();
    let baixo = t.to_lowercase();
    let sobrenome = t.split(',').next().unwrap_or("");
    sobrenome.chars().count() >= 3
        && sobrenome.chars().all(|c| c.is_uppercase() || c == ' ' || c == '-')
        && sobrenome.split_whitespace().count() <= 3
        && (!exige_ano || t.split(|c: char| !c.is_ascii_digit()).any(|d| d.len() == 4))
        && ["trabalho de", "trabalho final", "relatório", "monografia", "dissertação", "tese (", "projeto de", "estágio"].iter().any(|k| baixo.contains(k))
}

fn cabecalho_de_formulario(blocks: Vec<Value>) -> Vec<Value> {
    // "REFERÊNCIAS" num parágrafo sem estilo de título (o resto do Word tem
    // títulos): vira título, para a lista ser reconhecida.
    let tem_refs = blocks.iter().any(|b| ast::header_level(b).is_some() && matches!(classificar(&sem_numeracao(&ast::block_text(b)).1), Especial::Referencias));
    let tem_titulos = blocks.iter().any(|b| ast::header_level(b).is_some());
    // Só se até o próximo título vierem só parágrafos (a lista); figura ou
    // tabela no meio é sinal de que apêndices sem título vêm junto.
    let so_texto_ate_titulo = |i: usize| {
        blocks[i + 1..].iter().take_while(|b| ast::header_level(b).is_none()).all(|b| matches!(ast::tag(b), "Para" | "Plain" | "Div"))
    };
    let alvo: Vec<bool> = (0..blocks.len())
        .map(|i| {
            let b = &blocks[i];
            tem_titulos
                && !tem_refs
                && matches!(ast::tag(b), "Para" | "Plain")
                && ast::block_text(b).split_whitespace().count() <= 4
                && matches!(classificar(&sem_numeracao(&ast::block_text(b)).1), Especial::Referencias)
                && so_texto_ate_titulo(i)
        })
        .collect();
    let blocks: Vec<Value> = blocks
        .into_iter()
        .zip(alvo)
        .map(|(b, refs)| {
            if refs {
                let inl: Vec<Value> = ast::para_inlines(&b).cloned().unwrap_or_default();
                let mut c = Vec::new();
                for x in inl {
                    if ast::tag(&x) == "Strong" { c.extend(ast::content(&x).as_array().cloned().unwrap_or_default()) } else { c.push(x) }
                }
                serde_json::json!({"t": "Header", "c": [1, ["", [], []], c]})
            } else {
                b
            }
        })
        .collect();
    blocks
        .into_iter()
        .map(|b| {
            let t = ast::block_text(&b).trim().to_lowercase();
            if ast::header_level(&b).is_some() && (t.starts_with("serviço público federal") || INSTITUICOES.iter().any(|i| t.starts_with(i))) {
                ast::para(ast::content(&b)[2].as_array().cloned().unwrap_or_default())
            } else {
                b
            }
        })
        .collect()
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
                // Colchetes que são do texto, não do modelo: interpolação em
                // citação, tradutor, tipo do documento na referência (APA).
                // Chamada entre colchetes ("[FULANO, 2000]") e palavra
                // acrescentada a uma citação ("[porém]", "[deve ser]").
                && !dentro.split(|c: char| !c.is_ascii_digit()).any(|d| d.len() == 4)
                && !(dentro.chars().next().is_some_and(|c| c.is_lowercase()) && dentro.split_whitespace().count() <= 2)
                && !["sic", "recurso eletrônico", "online", "on-line", "s.f", "n.d", "trad", "grifo", "tradução nossa", "tesis", "tese ", "dissertação", "vídeo", "video", "archivo", "mensagem"]
                    .iter()
                    .any(|p| baixo.starts_with(p))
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
/// Linhas de comentário que separam, no .typ gerado, os capítulos (seções
/// primárias do texto) do que fica no arquivo principal.
pub const MARCA_CAPITULO: &str = "// word2typ:capitulo ";
pub const MARCA_PRINCIPAL: &str = "// word2typ:principal";

pub fn montar(
    blocks: Vec<Value>,
    tipo: TipoAbnt,
    meta: &Metadados,
    fonte: &str,
    versao_abntyp: &str,
    autor_arquivo: Option<String>,
    titulo_arquivo: Option<String>,
) -> (Vec<Value>, RelatorioAbnt) {
    let mut rel = RelatorioAbnt::default();
    let modelo = campos_de_modelo(&blocks);
    if !modelo.is_empty() {
        rel.avisos.push(format!(
            "O Word ainda tem campos de modelo a preencher, que vão aparecer no PDF: {}.",
            modelo.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    let mut inferidos = 0;
    let blocks = inferir_titulos_numerados(blocks, &mut inferidos);
    if inferidos > 0 {
        rel.avisos.push(format!(
            "{inferidos} parágrafo(s) numerados como seção (\"2.1 SEÇÃO SECUNDÁRIA\") sem estilo de título no Word viraram títulos. Confira."
        ));
    }
    let blocks = limpar(desembrulhar(blocks), &mut rel);
    let blocks = ajustar_niveis(promover_marcos(cabecalho_de_formulario(rotulo_de_capitulo(blocks))));

    // Divide em seções de nível 1.
    let primeiro_h1 = blocks.iter().position(|b| ast::header_level(b) == Some(1));
    let (antes, resto) = match primeiro_h1 {
        Some(p) => blocks.split_at(p),
        None => (&blocks[..0], &blocks[..]),
    };
    let da_capa = dados_da_capa(antes);
    let titulo_repetido = da_capa.titulo.is_some();
    let sobrenomes: Vec<String> = da_capa.autores.iter().filter_map(|a| a.split_whitespace().last().map(|s| s.to_uppercase())).collect();
    let texto_da_capa: String = antes.iter().map(|b| ast::block_text(b).split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase() + "\n").collect();
    // Título das propriedades do Word: vale se também está escrito na capa
    // ou se a capa não tem título repetido; senão (trabalho antigo
    // reaproveitado, nome da universidade), fica o da capa.
    let titulo_arquivo = titulo_arquivo.filter(|t| {
        let b = t.to_lowercase();
        !INSTITUICOES.iter().any(|i| b.starts_with(i))
    });
    let na_capa = titulo_arquivo.as_ref().is_some_and(|t| {
        let inicio = t.split(|c: char| c.is_whitespace() || c == ':').filter(|w| !w.is_empty()).take(4).collect::<Vec<_>>().join(" ").to_lowercase();
        texto_da_capa.contains(&inicio)
    });
    let mut meta = meta.clone();
    if (na_capa || !titulo_repetido) && meta.titulo.as_ref().map_or(true, |x| x.trim().is_empty()) && titulo_arquivo.is_some() {
        if !na_capa {
            rel.avisos.push(format!(
                "Título não encontrado na capa do Word; usei o das propriedades do arquivo (\"{}\"), que pode ser de outro trabalho. Confira.",
                titulo_arquivo.as_deref().unwrap_or("")
            ));
        }
        meta.titulo = titulo_arquivo;
    }
    let meta = &meta;
    // Capa e folha de rosto feitas no Word saem; mas texto corrido antes do
    // primeiro título (Word sem títulos no começo) é conteúdo e fica.
    let (antes, texto_sem_titulo) = match inicio_do_texto(antes) {
        Some(k) => (&antes[..k], &antes[k..]),
        None => (antes, &antes[..0]),
    };
    if !antes.is_empty() {
        rel.avisos.push(format!(
            "{} bloco(s) antes do primeiro título foram descartados (capa e folha de rosto feitas no Word).",
            antes.len()
        ));
    }
    let mut secoes: Vec<(Option<Value>, Vec<Value>)> = Vec::new();
    if !texto_sem_titulo.is_empty() {
        rel.avisos.push(format!(
            "{} bloco(s) de texto antes do primeiro título reconhecido foram mantidos no começo do texto, sem título. Confira os títulos no Word.",
            texto_sem_titulo.len()
        ));
        secoes.push((None, texto_sem_titulo.to_vec()));
    }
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
    let mut listas: Vec<String> = Vec::new();
    let mut epigrafe: Option<(Vec<Value>, String)> = None;
    let mut adiados: Vec<Value> = Vec::new();
    let mut titulo_en: Option<String> = None;
    let mut refs_pendentes: Vec<Value> = Vec::new();
    let mut refs_conteudo: Vec<Value> = Vec::new();
    let mut secoes_refs = 0;
    // Onde a lista entra: antes do primeiro apêndice ou anexo.
    let mut pos_refs: Option<usize> = None;
    let mut texto_depois_das_refs = false;
    let mut ref_resumo: Option<Value> = None;
    let mut outros_resumos: Vec<(&str, &str, Vec<String>, Vec<Value>)> = Vec::new();
    let mut ref_abstract: Option<Value> = None;

    for (cab, mut conteudo) in secoes {
        let Some(cab) = cab else {
            texto.extend(corpo(conteudo));
            continue;
        };
        let titulo = ast::block_text(&cab);
        let (_, titulo_limpo) = sem_numeracao(&titulo);
        let classe = classificar(&titulo_limpo);
        // Seção pré-textual não engole o texto: o que vem depois de um título
        // de qualquer nível (Word com o sumário seguido de "Título 2" sem
        // nenhum "Título 1", por exemplo) volta para o texto.
        if matches!(classe, Especial::Resumo | Especial::Abstract | Especial::ResumoOutro(..) | Especial::Agradecimentos | Especial::Dedicatoria | Especial::Epigrafe | Especial::Descartar) {
            if let Some(p) = conteudo.iter().position(|b| ast::header_level(b).is_some()) {
                let resto = conteudo.split_off(p);
                rel.avisos.push(format!(
                    "Depois de \"{}\" vinha texto com títulos ({}...); ele foi mantido no corpo do trabalho. Confira os níveis de título no Word.",
                    titulo.trim(),
                    ast::block_text(&resto[0]).trim()
                ));
                adiados.extend(resto);
            }
        }
        // "Resumo: texto..." na mesma linha é um parágrafo, mais a linha de
        // palavras-chave; o que vier depois, sem título no Word, é o texto.
        let na_linha = cab["c"][1][1].as_array().is_some_and(|c| c.iter().any(|x| x == NA_LINHA));
        if na_linha && conteudo.len() > 1 {
            let kw = ["palavras-chave", "palavras chave", "keywords", "key words", "key-words", "palabras clave", "palabras-clave", "mots-clés", "mots clés", "parole chiave"];
            let e_kw = |b: &Value| {
                let t = ast::block_text(b).trim_start().to_lowercase();
                kw.iter().any(|k| t.starts_with(k))
            };
            let fim = conteudo.iter().take(4).position(e_kw).map_or(1, |p| p + 1);
            let resto = conteudo.split_off(fim.min(conteudo.len()));
            // Modelo de artigo com o título em inglês logo antes do "Abstract:".
            match (&classe, resto.as_slice()) {
                (Especial::Resumo, [b]) if parece_titulo_en(b).is_some() => titulo_en = parece_titulo_en(b),
                _ => {
                    adiados.splice(0..0, resto);
                }
            }
        }
        if matches!(classe, Especial::Agradecimentos | Especial::Dedicatoria) && epigrafe.is_none() {
            // Só se sobrar texto: uma seção que é só uma citação é o próprio texto dela.
            let mut c = conteudo.clone();
            if let Some(e) = separar_epigrafe(&mut c) {
                if !c.is_empty() {
                    epigrafe = Some(e);
                    conteudo = c;
                }
            }
        }
        if secoes_refs > 0 && pos_refs.is_none() {
            match classe {
                Especial::Apendice(..) | Especial::Anexo(..) | Especial::Divisoria => pos_refs = Some(texto.len()),
                Especial::Normal => texto_depois_das_refs = true,
                _ => {}
            }
        }
        // No resumo ela fica: a NBR 6028 permite a referência antes do texto.
        let pre_textual = matches!(classe, Especial::Agradecimentos | Especial::Dedicatoria | Especial::Epigrafe);
        // No texto (ficha de identificação do estágio), só se começar pelo
        // sobrenome de um dos autores da capa.
        let do_autor = |b: &Value| {
            let t = ast::block_text(b).trim().to_uppercase();
            sobrenomes.iter().any(|s| t.starts_with(&format!("{s},")))
        };
        if pre_textual || matches!(classe, Especial::Normal) {
            let antes = conteudo.len();
            conteudo.retain(|b| !((pre_textual && referencia_do_trabalho(b, true)) || (do_autor(b) && referencia_do_trabalho(b, false))));
            if conteudo.len() < antes {
                rel.avisos.push(
                    "A referência do próprio trabalho (\"SOBRENOME, Nome. Título. Ano. Trabalho de...\") estava junto dos elementos pré-textuais e foi retirada: o abntyp monta capa e folha de rosto com esses dados. Se for a ficha catalográfica, ela vem da biblioteca.".into(),
                );
            }
        }
        match classe {
            Especial::Resumo => {
                rel.palavras_chave = extrair_palavras_chave(&mut conteudo, &["palavras-chave", "palavras chave"]);
                if rel.palavras_chave.is_empty() {
                    rel.avisos.push("Resumo sem palavras-chave: a NBR 6028 (4.4) pede as palavras-chave logo abaixo do resumo.".into());
                }
                ref_resumo = tirar_referencia(&mut conteudo);
                resumo = Some(paragrafo_unico(conteudo, "resumo", &mut rel));
            }
            Especial::Abstract => {
                rel.palavras_chave_en =
                    extrair_palavras_chave(&mut conteudo, &["keywords", "key words", "key-words"]);
                ref_abstract = tirar_referencia(&mut conteudo);
                abstract_ = Some(paragrafo_unico(conteudo, "abstract", &mut rel));
            }
            Especial::ResumoOutro(tit, rotulo) => {
                let kw = extrair_palavras_chave(&mut conteudo, &["palabras clave", "palabras-clave", "mots-clés", "mots clés", "parole chiave"]);
                let c = paragrafo_unico(conteudo, "resumo em outra língua", &mut rel);
                outros_resumos.push((tit, rotulo, kw, c));
            }
            // "APÊNDICES" só separa; com texto logo abaixo (sem "APÊNDICE A -
            // ..."), o texto fica, sob um título sem número.
            Especial::Divisoria if conteudo.is_empty() => {}
            Especial::Divisoria => {
                texto.push(raw_typst(format!("#titulo-sem-num({})", s(&titulo_limpo.trim().to_uppercase()))));
                texto.extend(corpo(sem_numero(conteudo)));
            }
            Especial::Epigrafe => {
                let mut c = conteudo;
                match separar_epigrafe(&mut c) {
                    Some(e) => epigrafe = Some(e),
                    None if !c.is_empty() => {
                        rel.avisos.push("Epígrafe sem autoria entre parênteses no fim: foi omitida; confira.".into())
                    }
                    None => {}
                }
            }
            Especial::Descartar => {
                let t = normalizar(&titulo_limpo);
                let tit = titulo_limpo.trim().to_uppercase();
                if t.starts_with("lista de figuras") || t.starts_with("lista de ilustra") {
                    listas.push("#lista-ilustracoes(tipo: \"todas\")".into());
                } else if t.starts_with("lista de gráficos") || t.starts_with("lista de graficos") {
                    listas.push(format!("#lista-ilustracoes(tipo: \"grafico\", titulo: {})", s(&tit)));
                } else if t.starts_with("lista de tabelas") {
                    listas.push("#lista-tabelas()".into());
                } else if t.starts_with("lista de quadros") {
                    listas.push("#lista-quadros()".into());
                } else if t.starts_with("lista de símbolos") || t.starts_with("lista de simbolos") || t.starts_with("lista de abrevia") || t.starts_with("lista de siglas") {
                    let simbolos = t.starts_with("lista de símbolos") || t.starts_with("lista de simbolos");
                    let pares = pares_da_lista(&conteudo, simbolos);
                    if pares.is_empty() {
                        rel.avisos.push(format!("Seção \"{}\" sem itens reconhecíveis (sigla e significado): foi omitida.", titulo.trim()));
                    } else {
                        let itens = pares.iter().map(|(a, b)| format!("({}, {})", s(a), s(b))).collect::<Vec<_>>().join(", ");
                        if t.starts_with("lista de símbolos") || t.starts_with("lista de simbolos") {
                            // Ordem de apresentação no texto (NBR 14724 4.2.1.12).
                            listas.push(format!("#lista-simbolos(({itens},))"));
                        } else {
                            // Ordem alfabética: o abntyp ordena (4.2.1.11).
                            let titulo_lista = if tit.contains('/') || tit.contains("ACR") { "LISTA DE ABREVIATURAS E SIGLAS".to_string() } else { tit.clone() };
                            listas.push(format!("#lista-siglas(titulo: {}, ({itens},).to-dict())", s(&titulo_lista)));
                        }
                        rel.avisos.push(format!("{}: {} item(ns) passaram para a lista do abntyp. Confira.", titulo.trim(), pares.len()));
                    }
                } else {
                    rel.avisos.push(format!("Seção \"{}\" do Word trocada pela que o abntyp gera.", titulo.trim()));
                }
            }
            Especial::Agradecimentos if conteudo.is_empty() => {
                rel.avisos.push("Agradecimentos vazios no Word: a página foi omitida.".into());
            }
            Especial::Dedicatoria if conteudo.is_empty() => {}
            Especial::Agradecimentos => agradecimentos = Some(conteudo),
            Especial::Dedicatoria => dedicatoria = Some(sem_citacao(conteudo)),
            Especial::Referencias => {
                // Guardadas até o fim do texto: no Word, "REFERÊNCIAS" às vezes
                // vem no meio, com seções do texto depois (NBR 14724 4.2.3).
                // Mais de uma seção de referências vira uma lista só.
                secoes_refs += 1;
                refs_conteudo.extend(conteudo);
            }
            Especial::Apendice(l, nome) => {
                if nome.trim().is_empty() {
                    rel.avisos.push(format!("Apêndice {l} sem título: a NBR 14724 pede a letra, travessão e o título."));
                }
                texto.push(raw_typst(MARCA_PRINCIPAL));
                texto.push(raw_typst(format!("#apendice(\"{l}\", {})", s(&nome))));
                texto.extend(corpo(sem_numero(conteudo)));
            }
            Especial::Anexo(l, nome) => {
                if nome.trim().is_empty() {
                    rel.avisos.push(format!("Anexo {l} sem título: a NBR 14724 pede a letra, travessão e o título."));
                }
                texto.push(raw_typst(MARCA_PRINCIPAL));
                texto.push(raw_typst(format!("#anexo(\"{l}\", {})", s(&nome))));
                texto.extend(corpo(sem_numero(conteudo)));
            }
            Especial::Normal => {
                // Marca para `lib::separar_capitulos`.
                texto.push(raw_typst(format!("{MARCA_CAPITULO}{}", titulo_limpo.split_whitespace().collect::<Vec<_>>().join(" "))));
                texto.extend(corpo(vec![cab]));
                texto.extend(corpo(conteudo));
            }
        }
        if !adiados.is_empty() {
            texto.extend(corpo(std::mem::take(&mut adiados)));
        }
    }
    if secoes_refs > 0 {
        if secoes_refs > 1 {
            rel.avisos.push(format!("O Word tinha {secoes_refs} seções de referências; viraram uma lista só (NBR 14724 4.2.3). Confira."));
        }
        let mut texto = Vec::new();
                let r = referencias::converter(&refs_conteudo);
                if r.entradas.is_empty() {
                    texto.push(raw_typst("#secao(\"REFERÊNCIAS\")"));
                    // NBR 6023: alinhadas à esquerda, sem recuo, espaço simples e
                    // uma linha em branco entre elas.
                    texto.push(raw_typst(
                        "#[\n#set par(first-line-indent: 0pt, justify: false, leading: 0.65em, spacing: 1.3em)",
                    ));
                    for b in std::mem::take(&mut refs_conteudo) {
                        let t = ast::block_text(&b);
                        if !t.trim().is_empty() {
                            texto.push(crate::obs::bloco("referência", &nao_reconhecida(&t)));
                        }
                        texto.push(b);
                    }
                    texto.push(raw_typst("]"));
                    rel.avisos.push(
                        "Referências copiadas como texto (nenhuma foi reconhecida); confira a formatação (NBR 6023).".into(),
                    );
                } else {
                    emitir_referencias(&mut texto, &r, &mut rel);
                    lista_ref = Some(r);
                }
                refs_pendentes.push(raw_typst(MARCA_PRINCIPAL));
                refs_pendentes.extend(texto);
    }
    match pos_refs {
        Some(p) => {
            texto.splice(p..p, refs_pendentes);
        }
        None => texto.append(&mut refs_pendentes),
    }
    if texto_depois_das_refs {
        rel.avisos.push(
            "No Word, \"REFERÊNCIAS\" vinha antes de seções do texto; a lista foi para depois da última seção do texto (NBR 14724 4.2.3). Confira.".into(),
        );
    }
    // Word com "Lista de figuras" e "Lista de ilustrações": uma lista só.
    let mut vistas = Vec::new();
    listas.retain(|l| {
        let novo = !vistas.contains(l);
        vistas.push(l.clone());
        novo
    });
    // Lista de ilustrações junto com lista de quadros: os quadros saem só na sua.
    if listas.iter().any(|l| l.starts_with("#lista-quadros")) {
        for l in listas.iter_mut() {
            if l.as_str() == "#lista-ilustracoes(tipo: \"todas\")" {
                *l = "#lista-ilustracoes(tipo: (image, \"grafico\", \"fotografia\", \"mapa\", \"desenho\", \"esquema\", \"fluxograma\", \"organograma\", \"planta\", \"retrato\", \"imagem\"))".into();
            }
        }
    }

    // Sem lista reconhecida, só acerta a grafia das chamadas (NBR 10520:2023).
    let sem_lista = referencias::Referencias::default();
    let orfas = referencias::ligar_citacoes(&mut texto, lista_ref.as_ref().unwrap_or(&sem_lista));
    if lista_ref.is_some() {
        if !orfas.is_empty() {
            rel.avisos.push(format!(
                "Citações sem referência correspondente na lista: {}. Confira autor e ano.",
                orfas.join("; ")
            ));
        }
    }
    let mut da_capa = da_capa;
    da_capa.titulo_en = da_capa.titulo_en.or(titulo_en);
    let aprovacao = da_capa.aprovacao.take();
    if tipo == TipoAbnt::Artigo && da_capa.titulo.is_none() {
        da_capa.titulo = da_capa.titulo_artigo.take();
    }
    // Trabalho no formato de artigo (TCC-artigo): sem capa no Word, título no
    // primeiro parágrafo e nomes com nota de rodapé ("Graduando...",
    // "Professor..., orientador do trabalho").
    let mut autor_da_capa: Option<String> = None;
    if tipo != TipoAbnt::Artigo && da_capa.titulo.is_none() && da_capa.autores.is_empty() && !da_capa.autores_artigo.is_empty() {
        let primeiro = antes.iter().map(|b| ast::block_text(b).split_whitespace().collect::<Vec<_>>().join(" ")).find(|t| !t.is_empty());
        if primeiro.is_some() && primeiro == da_capa.titulo_artigo {
            da_capa.titulo = da_capa.titulo_artigo.take();
        }
        let orienta = |n: &Option<String>| n.as_deref().is_some_and(|n| n.to_lowercase().contains("orientador"));
        if da_capa.orientador.is_none() {
            da_capa.orientador = da_capa.autores_artigo.iter().find(|a| orienta(&a.1)).map(|a| a.0.clone());
        }
        autor_da_capa = da_capa.autores_artigo.iter().find(|a| !orienta(&a.1)).map(|a| a.0.clone());
    }
    let mut meta = meta.clone();
    let mut aproveitados = Vec::new();
    // Autor: o informado; no artigo, os nomes abaixo do título; senão, o das
    // propriedades do arquivo Word (muitas vezes, quem fez o modelo).
    if meta.autor.is_none() && meta.autores.is_empty() {
        if tipo == TipoAbnt::Artigo && !da_capa.autores_artigo.is_empty() {
            meta.autores = da_capa.autores_artigo.iter().map(|a| a.0.clone()).collect();
            aproveitados.push("autores");
        } else if let Some(a) = autor_da_capa {
            meta.autor = Some(a);
            aproveitados.push("autor");
        } else if !da_capa.autores.is_empty() {
            meta.autor = Some(da_capa.autores.join("\n"));
            aproveitados.push("autor");
        } else if let Some(a) = autor_arquivo.filter(|a| !a.chars().any(|c| c == '@' || c.is_ascii_digit())) {
            rel.avisos.push(format!(
                "Autor não encontrado na capa do Word; usei o das propriedades do arquivo (\"{a}\"), que costuma ser quem salvou o arquivo. Confira."
            ));
            meta.autor = Some(a);
        }
    }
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
    if meta.ano.is_none() && da_capa.ano.is_some() {
        meta.ano = da_capa.ano;
        aproveitados.push("ano");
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
    if m.ano.is_none() {
        rel.avisos.push(format!("Ano não encontrado na capa do Word: a capa sai com o ano atual ({}). Confira.", ano_atual()));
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
            if let Some((c, autor)) = epigrafe.take() {
                doc.push(raw_typst("#epigrafe(["));
                doc.extend(c);
                doc.push(raw_typst(format!("], {})", s(&autor))));
            }
            for (abre, c, r) in [("#resumo", resumo, ref_resumo), ("#resumo-en", abstract_, ref_abstract)] {
                let Some(c) = c else { continue };
                match r {
                    // NBR 6028 4.1.5: a referência do trabalho antes do texto do resumo.
                    Some(r) => {
                        doc.push(raw_typst(format!("{abre}(referencia: [")));
                        doc.push(r);
                        envolver(&mut doc, "])[", c);
                    }
                    None => envolver(&mut doc, &format!("{abre}["), c),
                }
            }
            for (tit, rotulo, kw, c) in outros_resumos.drain(..) {
                doc.push(raw_typst(format!(
                    "#foreign-abstract(titulo: {}, rotulo-palavras-chave: {}, palavras-chave: {}, conteudo: [",
                    s(tit),
                    s(rotulo),
                    lista(&kw)
                )));
                doc.extend(c);
                doc.push(raw_typst("])"));
            }
            for l in &listas {
                doc.push(raw_typst(l.clone()));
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
            d += &opt("titulo-en", &da_capa.titulo_en);
            d += &opt("doi", &da_capa.doi);
            if !autores.is_empty() {
                let geral = m.instituicao.clone().unwrap_or_default();
                let afil = |a: &str| {
                    da_capa.autores_artigo.iter().find(|x| x.0.to_lowercase() == a.to_lowercase()).and_then(|x| x.1.clone()).unwrap_or_else(|| geral.clone())
                };
                let l: Vec<String> = autores.iter().map(|a| format!("(name: {}, affiliation: {})", s(a), s(&afil(a)))).collect();
                d += &format!("  autores: ({},),\n", l.join(", "));
            }
            if !rel.palavras_chave.is_empty() {
                d += &format!("  palavras-chave: {},\n", lista(&rel.palavras_chave));
            }
            if !rel.palavras_chave_en.is_empty() {
                d += &format!("  palavras-chave-en: {},\n", lista(&rel.palavras_chave_en));
            }
            d += &format!("  fonte: {},\n", s(fonte));
            if let Some(x) = &da_capa.submissao {
                d += &format!("  submissao: {},\n", s(x));
            }
            if let Some(x) = &da_capa.aceite {
                d += &format!("  aprovacao: {},\n", s(x));
            }
            doc.push(raw_typst(d));
            if let Some(c) = agradecimentos {
                doc.push(raw_typst("  agradecimentos: ["));
                doc.extend(c);
                doc.push(raw_typst("  ],"));
            }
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

    if !outros_resumos.is_empty() {
        rel.avisos.push(format!(
            "Este modelo do abntyp só tem resumo e abstract; o resumo em outra língua ({}) ficou de fora.",
            outros_resumos.iter().map(|o| o.0).collect::<Vec<_>>().join(", ")
        ));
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
            instituicao: None,
        }];
        for _ in 0..2 {
            banca.push(Membro { titulacao: None, nome: String::new(), funcao: None, instituicao: None });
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
            if let Some(i) = &b.instituicao {
                m += &format!(", instituicao: {}", s(i));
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

fn literal_obs(k: &str, b: &Value) -> String {
    format!(
        "\"{}\": autoria e ano reconhecidos (@{k}), mas fica como escrita no Word, sem formatação automática, porque foge dos padrões que o word2typ formata; as citações a ela ganham link. Confira a grafia (NBR 6023)",
        referencias::resumo_ref(&ast::block_text(b))
    )
}

/// Observação de um parágrafo da seção de referências que ficou como texto.
fn nao_reconhecida(t: &str) -> String {
    if referencias::parece_referencia(t) {
        format!("\"{}\": NÃO reconhecida, fica como texto, sem formatação automática; confira (NBR 6023)", referencias::resumo_ref(t))
    } else {
        format!("\"{}\": não parece referência (instrução ou exemplo do modelo?); fica como texto", referencias::resumo_ref(t))
    }
}

/// Referências reconhecidas → `#abnt-bibliography` com o `.bib` gerado. Se
/// alguma ficou como texto, usa `itens:` para manter a ordem do Word.
fn emitir_referencias(texto: &mut Vec<Value>, r: &referencias::Referencias, rel: &mut RelatorioAbnt) {
    rel.bib = Some(r.bib.clone());
    let ok = |k: &str| {
        let e = r.entradas.iter().find(|e| e.chave == k);
        let o = e.map_or("", |e| e.original.as_str());
        crate::obs::linha("referência", &format!("\"{o}\": reconhecida, vai para referencias.bib como @{k}; confira os campos lá e como saiu no PDF"))
    };
    let tem_texto = r.itens.iter().any(|i| !matches!(i, referencias::Item::Chave(_)));
    if r.bib.trim().is_empty() {
        // Todas mantidas como escritas: sem .bib, a lista sai como texto.
        texto.push(raw_typst("#secao(\"REFERÊNCIAS\")"));
        texto.push(raw_typst("#[\n#set par(first-line-indent: 0pt, justify: false, leading: 0.65em, spacing: 1.3em)"));
        for item in &r.itens {
            match item {
                referencias::Item::Literal(k, b) => {
                    texto.push(crate::obs::bloco("referência", &literal_obs(k, b)));
                    texto.push(b.clone());
                }
                referencias::Item::Texto(b) => {
                    texto.push(crate::obs::bloco("referência", &nao_reconhecida(&ast::block_text(b))));
                    texto.push(b.clone());
                }
                referencias::Item::Chave(_) => {}
            }
        }
        texto.push(raw_typst("]"));
        rel.bib = None;
    } else if !tem_texto {
        for item in &r.itens {
            if let referencias::Item::Chave(k) = item {
                texto.push(raw_typst(ok(k)));
            }
        }
        texto.push(raw_typst("#abnt-bibliography(read(\"referencias.bib\"), completa: true)"));
    } else {
        texto.push(raw_typst("#abnt-bibliography(read(\"referencias.bib\"), completa: true, itens: ("));
        for item in &r.itens {
            match item {
                referencias::Item::Chave(k) => texto.push(raw_typst(format!("{}\n<{k}>,", ok(k)))),
                referencias::Item::Literal(k, b) => {
                    texto.push(crate::obs::bloco("referência", &literal_obs(k, b)));
                    texto.push(raw_typst("["));
                    texto.push(b.clone());
                    texto.push(raw_typst("],"));
                }
                referencias::Item::Texto(b) => {
                    texto.push(crate::obs::bloco("referência", &nao_reconhecida(&ast::block_text(b))));
                    texto.push(raw_typst("["));
                    texto.push(b.clone());
                    texto.push(raw_typst("],"));
                }
            }
        }
        texto.push(raw_typst("))"));
        if !r.manuais.is_empty() {
            rel.avisos.push(format!(
                "{} referência(s) não reconhecida(s) ficaram como texto, sem formatação automática: {}.",
                r.manuais.len(),
                r.manuais.iter().map(|m| format!("\"{m}…\"")).collect::<Vec<_>>().join("; ")
            ));
        }
        if r.nao_referencias > 0 {
            rel.avisos.push(format!(
                "{} parágrafo(s) da seção de referências não parecem referência (instruções ou exemplos do modelo?) e ficaram como texto. Confira se devem sair.",
                r.nao_referencias
            ));
        }
    }
    let literais = r.literais.len();
    rel.avisos.push(format!(
        "{} referência(s) convertidas para referencias.bib e formatadas pelo abntyp (NBR 6023){}. Confira a lista.",
        r.entradas.len() - literais,
        if literais > 0 { format!("; {literais} mantida(s) como escritas no Word, com link nas citações") } else { String::new() }
    ));
}

/// Subdivisões de apêndice e anexo não continuam a numeração do texto (o
/// abntyp numeraria "6.1" depois do capítulo 6) nem entram no sumário.
fn sem_numero(blocks: Vec<Value>) -> Vec<Value> {
    blocks
        .into_iter()
        .map(|mut b| {
            if ast::tag(&b) == "Header" {
                b["c"][1][1] = serde_json::json!(["unnumbered", "unlisted"]);
            }
            b
        })
        .collect()
}

/// Epígrafe no fim dos agradecimentos ou da dedicatória (o Word não lhe dá
/// título): citação seguida da autoria entre parênteses, "(Fulano, 2015, p. 10)".
/// Devolve o texto (sem aspas) e a autoria, e tira esses blocos do conteúdo.
fn separar_epigrafe(conteudo: &mut Vec<Value>) -> Option<(Vec<Value>, String)> {
    fn autoria(t: &str) -> Option<(String, String)> {
        let t = t.trim().trim_end_matches('.').trim();
        if !t.ends_with(')') {
            return None;
        }
        let i = t.rfind('(')?;
        let dentro = &t[i + 1..t.len() - 1];
        let ok = (dentro.contains(',') || dentro.contains(';'))
            && dentro.chars().count() <= 80
            && dentro.chars().next().map_or(false, |c| c.is_uppercase());
        ok.then(|| (t[..i].trim().to_string(), referencias::grafia_da_chamada(dentro.trim())))
    }
    // Citação recuada com o autor sozinho na última linha ("Fulano de Tal").
    if let Some(q) = conteudo.last().filter(|b| ast::tag(b) == "BlockQuote") {
        let filhos = ast::content(q).as_array().cloned().unwrap_or_default();
        if filhos.len() >= 2 {
            let autor = ast::block_text(filhos.last().unwrap()).trim().trim_start_matches(['—', '–', '-']).trim().to_string();
            let ws: Vec<&str> = autor.split_whitespace().collect();
            let nome = (1..=6).contains(&ws.len())
                && !autor.ends_with('.')
                && !autor.chars().any(|c| c.is_ascii_digit())
                && ws.iter().all(|w| w.chars().next().map_or(false, |c| c.is_uppercase() || !c.is_alphabetic()) || w.len() <= 3);
            if nome {
                let texto: Vec<String> = filhos[..filhos.len() - 1].iter().map(ast::block_text).collect();
                let citacao = texto.join(" ");
                conteudo.pop();
                let inl: Vec<Value> = citacao
                    .trim()
                    .trim_matches(['"', '“', '”', '\'', ' '])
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
                return Some((vec![serde_json::json!({"t": "Plain", "c": inl})], autor));
            }
        }
    }
    let ultimo = conteudo.last()?;
    let ultimo = if ast::tag(ultimo) == "BlockQuote" {
        ast::content(ultimo).as_array().and_then(|a| a.last()).cloned()?
    } else {
        ultimo.clone()
    };
    let (antes, autor) = autoria(&ast::block_text(&ultimo))?;
    let tirar_aspas = |t: &str| t.trim().trim_matches(['"', '“', '”', '\'', ' ']).to_string();
    let citacao = if antes.is_empty() {
        // "(AUTOR, ano)." numa linha só: a citação é o bloco anterior.
        if conteudo.len() < 2 {
            return None;
        }
        let ant = conteudo[conteudo.len() - 2].clone();
        let t = ast::block_text(&ant);
        if t.trim().is_empty() || t.split_whitespace().count() > 120 {
            return None;
        }
        conteudo.truncate(conteudo.len() - 2);
        tirar_aspas(&t)
    } else {
        conteudo.pop();
        tirar_aspas(&antes)
    };
    let inl: Vec<Value> = citacao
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
    // Plain: sem parágrafo, as aspas do abntyp ficam coladas ao texto.
    Some((vec![serde_json::json!({"t": "Plain", "c": inl})], autor))
}

/// Itens de uma lista de siglas ou de símbolos feita no Word: tabela de duas
/// colunas, ou linhas "ABNT – Associação ..." / "ABNT<tab>Associação ...".
/// Linhas de instrução do modelo ("(elemento opcional...)", "Exemplos:") saem.
fn pares_da_lista(blocos: &[Value], simbolos: bool) -> Vec<(String, String)> {
    let mut pares = Vec::new();
    for b in blocos {
        match ast::tag(b) {
            "Table" => {
                let c = ast::content(b);
                let mut linhas: Vec<Value> = Vec::new();
                linhas.extend(c[3][1].as_array().cloned().unwrap_or_default());
                for body in c[4].as_array().into_iter().flatten() {
                    linhas.extend(body[3].as_array().cloned().unwrap_or_default());
                }
                for l in &linhas {
                    let cels: Vec<String> = l[1]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|cell| {
                            cell[4].as_array().into_iter().flatten().map(ast::block_text).collect::<Vec<_>>().join(" ").trim().to_string()
                        })
                        .collect();
                    if cels.len() >= 2 && !cels[0].is_empty() && !cels[1].is_empty() {
                        pares.push((cels[0].clone(), cels[1..].join(" ")));
                    }
                }
            }
            "Para" | "Plain" => {
                let t = ast::block_text(b);
                let t = t.trim();
                let baixo = t.to_lowercase();
                if t.is_empty() || t.starts_with(['(', '[']) || baixo.starts_with("exemplo") || baixo.starts_with("elemento") {
                    continue;
                }
                let sep = [" – ", " - ", " — ", " = ", ": "].iter().filter_map(|x| t.find(x).map(|i| (i, x.len()))).min();
                let (a, d) = match sep {
                    Some((i, n)) if i > 0 && t[..i].split_whitespace().count() <= 3 => (t[..i].trim(), t[i + n..].trim()),
                    _ => match t.split_once(char::is_whitespace) {
                        Some((a, d)) if a.chars().count() <= 12 && a.chars().any(|c| !c.is_lowercase()) => (a, d.trim()),
                        _ => continue,
                    },
                };
                // Linha de sumário ("1.1 FORMATAÇÃO 20") ou texto corrido não é item.
                let numero = a.chars().all(|c| c.is_ascii_digit() || c == '.');
                let pagina = d.split_whitespace().last().map_or(false, |w| w.chars().all(|c| c.is_ascii_digit()));
                let maiusculas = a.chars().filter(|c| c.is_uppercase()).count();
                let sigla = simbolos || maiusculas >= 2 || a.chars().all(|c| !c.is_lowercase());
                if !a.is_empty() && !d.is_empty() && !numero && !pagina && sigla && d.split_whitespace().count() <= 15 {
                    pares.push((a.to_string(), d.to_string()));
                }
            }
            _ => {}
        }
    }
    pares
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

    fn p(t: &str) -> Value {
        let mut v = Vec::new();
        for (i, w) in t.split(' ').enumerate() {
            if i > 0 {
                v.push(serde_json::json!({"t": "Space"}));
            }
            v.push(serde_json::json!({"t": "Str", "c": w}));
        }
        ast::para(v)
    }

    #[test]
    fn equacao_digitada() {
        assert!(equacao_em_texto(&p("x2 + y2 = z2 (1)")).is_some());
        assert!(equacao_em_texto(&p("O resultado aparece na tabela = ver (1)")).is_none());
        assert!(equacao_em_texto(&p("Veja o item (2)")).is_none());
    }

    #[test]
    fn palavras_chave_no_fim_do_resumo() {
        let mut b = vec![p("Texto do resumo. Palavras-chave: a; b; c.")];
        assert_eq!(extrair_palavras_chave(&mut b, &["palavras-chave"]), vec!["a", "b", "c"]);
        assert_eq!(ast::block_text(&b[0]), "Texto do resumo.");
    }

    #[test]
    fn titulo_em_outra_lingua() {
        assert!(parece_titulo_en(&p("Teaching algebra with Typst")).is_some());
        assert!(parece_titulo_en(&p("Ensino de álgebra com Typst")).is_none());
        assert!(parece_titulo_en(&p("Fulana de Tal")).is_none());
    }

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
            "UNIVERSIDADE FEDERAL DE EXEMPLO", "INSTITUTO DE CIÊNCIAS EXATAS E TECNOLÓGICAS", "CURSO DE LICENCIATURA EM MATEMÁTICA",
            "Relatório Detalhado de Estágio", "Fulana de Tal", "Cidade Exemplo – GO", "2026",
            "Relatório Detalhado de Estágio", "Fulana de Tal",
            "Professor(a) Orientador(a): Prof. Dr. Beltrano de Tal", "Professora Supervisora: Sicrana de Tal", "Cidade Exemplo – GO", "2026",
        ].iter().map(|s| p(s)).collect();
        let d = dados_da_capa(&blocos);
        assert_eq!(d.titulo.as_deref(), Some("Relatório Detalhado de Estágio"));
        assert_eq!(d.programa.as_deref(), Some("CURSO DE LICENCIATURA EM MATEMÁTICA"));
        assert_eq!(d.local.as_deref(), Some("Cidade Exemplo – GO"));
        assert_eq!(d.orientador.as_deref(), Some("Prof. Dr. Beltrano de Tal"));
        assert_eq!(d.coorientador.as_deref(), Some("Sicrana de Tal"));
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

//! Modo ferrmat: tema-periodico-ardosia + caixas sugeridas por heurística.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::ast::{self, raw_typst};

/// Quanto o app deve sugerir caixas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NivelCaixas {
    /// Só sinais fortes (estilos do Word, caixas de texto, "Teorema 1.").
    Conservador,
    /// Sinais fortes + médios, com espaçamento mínimo entre caixas.
    Equilibrado,
    /// Tudo o que a heurística encontrar.
    Generoso,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Confianca {
    Media,
    Alta,
}

/// Uma caixa ou ambiente inserido no documento (mostrado na revisão).
#[derive(Debug, Clone, Serialize)]
pub struct Sugestao {
    /// Posição da candidata no documento (estável entre conversões).
    pub id: usize,
    /// Se a caixa entrou no documento.
    pub aceita: bool,
    /// Função Typst usada: `nota`, `dica`, `atencao`, `destaque`, `teorema`...
    pub funcao: String,
    pub titulo: Option<String>,
    pub trecho: String,
    pub confianca: Confianca,
    pub motivo: String,
}

/// Ambientes matemáticos do ferrmat, pela palavra que os anuncia no texto.
const AMBIENTES: &[(&str, &str)] = &[
    ("teorema", "teorema"),
    ("lema", "lema"),
    ("corolário", "corolario"),
    ("corolario", "corolario"),
    ("proposição", "proposicao"),
    ("proposicao", "proposicao"),
    ("axioma", "axioma"),
    ("conjectura", "conjectura"),
    ("afirmação", "afirmacao"),
    ("definição", "definicao"),
    ("definicao", "definicao"),
    ("notação", "notacao"),
    ("propriedade", "propriedade"),
    ("exemplo", "exemplo"),
    ("problema", "problema"),
    ("observação", "observacao"),
    ("observacao", "observacao"),
];

/// Caixas anunciadas por uma palavra seguida de dois-pontos.
const PREFIXOS_CAIXA: &[(&str, &str, &str)] = &[
    ("nota", "nota", "Nota"),
    ("obs", "nota", "Observação"),
    ("obs.", "nota", "Observação"),
    ("lembre-se", "nota", "Lembre-se"),
    ("dica", "dica", "Dica"),
    ("atenção", "atencao", "Atenção"),
    ("atencao", "atencao", "Atenção"),
    ("importante", "atencao", "Importante"),
    ("cuidado", "atencao", "Cuidado"),
    ("aviso", "atencao", "Aviso"),
];

const TITULOS_RESUMO: &[&str] = &[
    "resumo",
    "síntese",
    "sintese",
    "em resumo",
    "pontos-chave",
    "pontos chave",
    "para lembrar",
    "resumo do capítulo",
];

const MARCAS_FIM_PROVA: &[&str] = &["∎", "□", "■", "c.q.d.", "q.e.d.", "cqd"];

/// Caixa sugerida pelo nome de um estilo do Word.
fn caixa_por_estilo(estilo: &str) -> Option<&'static str> {
    use crate::docx::{ESTILO_BORDA, ESTILO_CAIXA_TEXTO, ESTILO_SOMBREADO};
    if estilo == ESTILO_SOMBREADO || estilo == ESTILO_BORDA {
        return Some("destaque");
    }
    if estilo == ESTILO_CAIXA_TEXTO {
        return Some("nota");
    }
    let e = estilo.to_lowercase();
    if e.contains("intense quote") || e.contains("citação intensa") || e.contains("destaque") {
        Some("destaque")
    } else if e.contains("dica") || e.contains("tip") {
        Some("dica")
    } else if e.contains("atenção") || e.contains("aviso") || e.contains("warning") || e.contains("importante") {
        Some("atencao")
    } else if e.contains("nota") || e.contains("note") {
        Some("nota")
    } else {
        None
    }
}

fn palavras(b: &Value) -> Vec<String> {
    ast::block_text(b).split_whitespace().map(String::from).collect()
}

/// Reconhece "Teorema 2.1 (Nome)." e devolve (palavras consumidas, título).
fn cabecalho_ambiente(ws: &[String]) -> Option<(usize, Option<String>, bool)> {
    let mut n = 1;
    let primeira = ws.first()?;
    let pontuada = primeira.ends_with(['.', ':']);
    let mut tem_numero = false;
    if !pontuada {
        if let Some(w) = ws.get(1) {
            let core = w.trim_end_matches(['.', ':']);
            if !core.is_empty() && core.chars().all(|c| c.is_ascii_digit() || c == '.') {
                tem_numero = true;
                n = 2;
            }
        }
    }
    let mut titulo = None;
    if let Some(w) = ws.get(n) {
        if w.starts_with('(') {
            let mut partes = Vec::new();
            for (k, w) in ws[n..].iter().enumerate().take(12) {
                partes.push(w.as_str());
                if w.trim_end_matches(['.', ':']).ends_with(')') {
                    let t = partes.join(" ");
                    let t = t.trim_start_matches('(').trim_end_matches(['.', ':']).trim_end_matches(')');
                    titulo = Some(t.to_string());
                    n += k + 1;
                    break;
                }
            }
        }
    }
    let anunciado = pontuada || tem_numero || titulo.is_some();
    Some((n, titulo, anunciado))
}

fn chave(w: &str) -> String {
    w.trim_end_matches(['.', ':']).to_lowercase()
}

fn abre(funcao: &str, titulo: Option<&str>) -> Value {
    match titulo {
        Some(t) => raw_typst(format!("#{funcao}(titulo: [{}])[", ast::escape_markup(t))),
        None => raw_typst(format!("#{funcao}[")),
    }
}

fn fecha() -> Value {
    raw_typst("]")
}

fn trecho(blocos: &[Value]) -> String {
    let t: String = blocos.iter().map(ast::block_text).collect::<Vec<_>>().join(" ");
    let mut s: String = t.chars().take(90).collect();
    if t.chars().count() > 90 {
        s.push('…');
    }
    s
}

/// Se o primeiro parágrafo de uma caixa parece um título (curto, sem ponto
/// final, seguido de mais conteúdo), tira-o do corpo e o devolve.
fn titulo_curto(inner: &mut Vec<Value>) -> Option<String> {
    if inner.len() < 2 {
        return None;
    }
    let primeiro = inner.first()?;
    ast::para_inlines(primeiro)?;
    let t = ast::block_text(primeiro).trim().to_string();
    let palavras = t.split_whitespace().count();
    if palavras == 0 || palavras > 8 || t.ends_with(['.', ';', ',']) {
        return None;
    }
    inner.remove(0);
    Some(t.trim_end_matches(':').to_string())
}

/// Desembrulha os `Div` de estilo que não viraram caixa, para o escritor
/// Typst do pandoc não gerar blocos extras.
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

/// Registro das caixas candidatas e das escolhas do usuário.
struct Contexto<'a> {
    escolhas: &'a HashMap<usize, bool>,
    prox: usize,
    sugestoes: Vec<Sugestao>,
}

impl Contexto<'_> {
    /// Registra a candidata e diz se ela entra. A escolha do usuário (feita na
    /// tela de revisão) vale mais que o padrão da heurística. Os ids seguem a
    /// ordem do documento, então são estáveis entre conversões do mesmo arquivo.
    fn decidir(&mut self, mut s: Sugestao, padrao: bool) -> bool {
        s.id = self.prox;
        self.prox += 1;
        s.aceita = *self.escolhas.get(&s.id).unwrap_or(&padrao);
        let aceita = s.aceita;
        self.sugestoes.push(s);
        aceita
    }
}

fn sugestao(funcao: &str, titulo: Option<String>, trecho: String, confianca: Confianca, motivo: String) -> Sugestao {
    Sugestao { id: 0, aceita: true, funcao: funcao.into(), titulo, trecho, confianca, motivo }
}

/// Aplica as regras de caixas aos blocos do documento.
///
/// `escolhas` mapeia o id de uma sugestão para aceitar (`true`) ou recusar
/// (`false`); ids ausentes seguem a heurística.
pub fn transformar(
    blocks: Vec<Value>,
    nivel: NivelCaixas,
    escolhas: &HashMap<usize, bool>,
) -> (Vec<Value>, Vec<Sugestao>) {
    let mut ctx = Contexto { escolhas, prox: 0, sugestoes: Vec::new() };
    let out = aplicar(blocks, nivel, &mut ctx);
    (out, ctx.sugestoes)
}

fn aplicar(blocks: Vec<Value>, nivel: NivelCaixas, ctx: &mut Contexto) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    // Fim (em `out`) da última caixa de confiança média: só elas são espaçadas,
    // para não encher o texto de caixas fracas seguidas.
    let mut ultima_caixa: Option<usize> = None;
    let espaco_minimo = 2;

    let aceita = |conf: Confianca, ultima: Option<usize>, pos: usize| match nivel {
        NivelCaixas::Conservador => conf == Confianca::Alta,
        NivelCaixas::Generoso => true,
        NivelCaixas::Equilibrado => {
            conf == Confianca::Alta || ultima.map_or(true, |u| pos.saturating_sub(u) >= espaco_minimo)
        }
    };

    let blocks = ast::agrupar_estilos(blocks);
    let mut i = 0;
    while i < blocks.len() {
        let b = &blocks[i];

        // 1. Estilo nomeado do Word (inclui sombreamento, borda e caixa de texto).
        if let Some(estilo) = ast::custom_style(b) {
            if let Some(funcao) = caixa_por_estilo(&estilo) {
                let original = desembrulhar(ast::div_blocks(b));
                let mut inner = original.clone();
                let titulo = titulo_curto(&mut inner);
                let s = sugestao(funcao, titulo.clone(), trecho(&inner), Confianca::Alta, format!("estilo do Word \"{estilo}\""));
                if ctx.decidir(s, true) {
                    out.push(abre(funcao, titulo.as_deref()));
                    out.extend(inner);
                    out.push(fecha());
                } else {
                    out.extend(original);
                }
                i += 1;
                continue;
            }
            // Estilo sem caixa: processa o conteúdo como blocos normais.
            out.extend(aplicar(ast::div_blocks(b), nivel, ctx));
            i += 1;
            continue;
        }

        // 2. Tabela de uma célula = caixa desenhada no Word.
        if let Some(mut inner) = ast::single_cell_table(b) {
            let mut titulo = None;
            if let Some(primeiro) = inner.first() {
                if let Some(inl) = ast::para_inlines(primeiro) {
                    let so_negrito = inl.iter().all(|x| matches!(ast::tag(x), "Strong" | "Space"));
                    let texto = ast::block_text(primeiro);
                    if so_negrito && !texto.is_empty() && texto.split_whitespace().count() <= 8 && inner.len() > 1 {
                        titulo = Some(texto.trim_end_matches(':').to_string());
                        inner.remove(0);
                    }
                }
            }
            let inner = desembrulhar(inner);
            let s = sugestao("nota", titulo.clone(), trecho(&inner), Confianca::Alta, "tabela de uma única célula".into());
            if ctx.decidir(s, true) {
                out.push(abre("nota", titulo.as_deref()));
                out.extend(inner);
                out.push(fecha());
            } else {
                out.push(b.clone());
            }
            i += 1;
            continue;
        }

        // 3. Seção "Resumo", "Síntese"... no fim de um capítulo.
        if let Some(nivel_titulo) = ast::header_level(b) {
            let texto = ast::block_text(b);
            if nivel_titulo >= 2 && TITULOS_RESUMO.contains(&texto.trim().to_lowercase().trim_end_matches(':')) {
                let mut j = i + 1;
                while j < blocks.len() && ast::header_level(&blocks[j]).map_or(true, |l| l > nivel_titulo) {
                    j += 1;
                }
                if j > i + 1 {
                    let inner = desembrulhar(blocks[i + 1..j].to_vec());
                    let padrao = aceita(Confianca::Media, ultima_caixa, out.len());
                    let s = sugestao("destaque", Some(texto.clone()), trecho(&inner), Confianca::Media, "seção de resumo".into());
                    if ctx.decidir(s, padrao) {
                        out.push(abre("destaque", Some(texto.trim())));
                        out.extend(inner);
                        out.push(fecha());
                        ultima_caixa = Some(out.len());
                        i = j;
                        continue;
                    }
                }
            }
        }

        // 4. Parágrafo anunciado por palavra-chave.
        if ast::para_inlines(b).is_some() {
            let ws = palavras(b);
            if let Some(primeira) = ws.first() {
                let k = chave(primeira);

                // 4a. Demonstração até a marca de fim.
                if (k == "demonstração" || k == "demonstracao" || k == "prova") && primeira.ends_with(['.', ':']) {
                    let mut j = i;
                    let mut achou_fim = false;
                    while j < blocks.len() && j < i + 8 {
                        if j > i && ast::header_level(&blocks[j]).is_some() {
                            break;
                        }
                        let t = ast::block_text(&blocks[j]).trim().to_lowercase();
                        j += 1;
                        if MARCAS_FIM_PROVA.iter().any(|m| t.ends_with(m)) {
                            achou_fim = true;
                            break;
                        }
                    }
                    if !achou_fim {
                        j = i + 1;
                    }
                    let mut inner: Vec<Value> = blocks[i..j].to_vec();
                    let resto = ast::strip_leading_words(ast::para_inlines(&inner[0]).unwrap(), 1);
                    inner[0] = ast::para(resto);
                    // Tira a marca de fim (o ferrmat desenha o seu próprio ∎).
                    if achou_fim {
                        if let Some(Value::Array(inl)) = inner.last_mut().and_then(|p| p.get_mut("c")) {
                            if let Some(Value::Object(o)) = inl.last_mut() {
                                if let Some(Value::String(s)) = o.get_mut("c") {
                                    for m in MARCAS_FIM_PROVA {
                                        if s.to_lowercase().ends_with(m) {
                                            let corte = s.len() - m.len();
                                            s.truncate(corte);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    let s = sugestao("demonstracao", None, trecho(&inner), Confianca::Alta, format!("parágrafo começa com \"{primeira}\""));
                    if ctx.decidir(s, true) {
                        out.push(raw_typst("#demonstracao["));
                        out.extend(inner);
                        out.push(fecha());
                        i = j;
                        continue;
                    }
                }

                // 4b. Teorema, Definição, Exemplo...
                if let Some((_, funcao)) = AMBIENTES.iter().find(|(p, _)| *p == k) {
                    if let Some((n, titulo, anunciado)) = cabecalho_ambiente(&ws) {
                        if anunciado {
                            let resto = ast::strip_leading_words(ast::para_inlines(b).unwrap(), n);
                            let motivo = format!("parágrafo começa com \"{}\"", ws[..n].join(" "));
                            let s = sugestao(funcao, titulo.clone(), trecho(std::slice::from_ref(b)), Confianca::Alta, motivo);
                            if ctx.decidir(s, true) {
                                out.push(abre(funcao, titulo.as_deref()));
                                out.push(ast::para(resto));
                                out.push(fecha());
                                i += 1;
                                continue;
                            }
                        }
                    }
                }

                // 4c. "Nota:", "Atenção:", "Dica:"...
                let tem_dois_pontos = primeira.ends_with(':') || k == "lembre-se";
                if tem_dois_pontos {
                    if let Some((_, funcao, titulo)) = PREFIXOS_CAIXA.iter().find(|(p, _, _)| *p == k) {
                        let padrao = aceita(Confianca::Media, ultima_caixa, out.len());
                        let n = if k == "lembre-se" { 0 } else { 1 };
                        let resto = ast::strip_leading_words(ast::para_inlines(b).unwrap(), n);
                        let s = sugestao(funcao, Some((*titulo).into()), trecho(std::slice::from_ref(b)), Confianca::Media, format!("parágrafo começa com \"{primeira}\""));
                        if ctx.decidir(s, padrao) {
                            out.push(abre(funcao, Some(titulo)));
                            out.push(ast::para(resto));
                            out.push(fecha());
                            ultima_caixa = Some(out.len());
                            i += 1;
                            continue;
                        }
                    }
                }
            }
        }

        out.push(b.clone());
        i += 1;
    }
    out
}

/// Preâmbulo do documento no modo ferrmat.
pub fn preambulo(versao_ferrmat: &str, titulo: Option<&str>, autor: Option<&str>) -> String {
    let mut s = format!(
        r#"// Gerado pelo word2typ. Modo: ferrmat (tema-periodico-ardosia).
#import "@preview/ferrmat:{versao_ferrmat}": *
#set text(lang: "pt", region: "br")
#show: tema-periodico-ardosia.with(fonte: "Linux Biolinum O")

// Caixas nas cores da paleta ardósia, para combinar com o tema.
#let destaque = caixa.with(cor: paleta-ardosia.secundaria)
#let nota = caixa.with(cor: paleta-ardosia.primaria)
#let dica = caixa.with(cor: green.darken(20%))
#let atencao = caixa.with(cor: red.darken(10%), borda: "completa", raio: 4pt)

"#
    );
    if let Some(t) = titulo {
        s.push_str(&format!(
            "#align(center)[#text(size: 22pt, weight: \"bold\")[{}]]\n",
            ast::escape_markup(t)
        ));
        if let Some(a) = autor {
            s.push_str(&format!("#align(center)[{}]\n", ast::escape_markup(a)));
        }
        s.push_str("#v(1.5em)\n\n");
    }
    s
}

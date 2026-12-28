//! Saída para Word: uma cópia do .docx com a formatação das normas da ABNT.
//!
//! Não passa pelo pandoc nem pelo Typst: altera o XML da cópia, e o que não é
//! reconhecido (equações, desenhos, comentários) fica como estava. As regras
//! vêm das normas: NBR 14724:2024 (seção 5), NBR 6024:2012 (4.1), NBR 6023
//! (6.3), NBR 10520:2023 (7.1.1), NBR 6027 e apresentação tabular do IBGE (4.3).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context, Result};
use regex::Regex;
use serde_json::{json, Value};

use crate::abnt::{ano_da_linha, classificar, nivel_do_estilo, Especial, TipoAbnt};
use crate::comum::{e_fonte_ou_nota, partes_de_legenda};
use crate::relatorio::{self, Achado, Nivel, Texto};
use crate::xml::{self, El, No};

pub struct ResultadoWord {
    pub docx: PathBuf,
    pub relatorio: Vec<Achado>,
}

// Estilos próprios (id e nome no Word).
const TEXTO: &str = "ABNTTexto";
const CITACAO: &str = "ABNTCitacaoLonga";
const FONTE: &str = "ABNTFonte";
const REFERENCIA: &str = "ABNTReferencia";
const TABELA: &str = "ABNTTabela";
const FIGURA: &str = "ABNTFigura";
const PRE: &str = "ABNTTituloPreTextual";
const SEM_NUM: &str = "ABNTTituloSemNumero";

/// Largura da mancha: 21 cm - 3 cm - 2 cm, em twips.
const MANCHA: i64 = 9071;

/// Ordem dos filhos de `w:pPr` exigida pelo esquema.
const ORDEM_PPR: [&str; 24] = [
    "w:pStyle", "w:keepNext", "w:keepLines", "w:pageBreakBefore", "w:framePr", "w:widowControl", "w:numPr", "w:pBdr", "w:shd",
    "w:tabs", "w:bidi", "w:spacing", "w:ind", "w:contextualSpacing", "w:mirrorIndents", "w:jc", "w:textDirection", "w:textAlignment",
    "w:outlineLvl", "w:divId", "w:cnfStyle", "w:rPr", "w:sectPr", "w:pPrChange",
];

static RE_NUMERO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:(?i:cap[ií]tulo)\s+(?:\d{1,2}|[IVX]{1,5})\b\s*[-–—:.]?\s*|(\d{1,2}(?:\s?\.\s?\d{1,2})*)([\s.)\-‑−–—:\u{AD}]*)|[IVX]{1,5}(?:\.\d{1,2}|\s*[.)\-–—])+\s*|[-–—]\s*)").unwrap()
});
static RE_CAPITULO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?i)cap[ií]tulo\s+(\d{1,2}|[ivx]{1,5})\s*[-–—:.]?$").unwrap());
static RE_ANEXO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?i:anexo|ap[eê]ndice)\s+(?:[A-Z]|[IVX]{1,5}|\d{1,2})\s*(?:[-–—:.]|$)").unwrap());
/// "D’ Ambrósio" → "D'Ambrósio".
static RE_APOSTROFO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([DdLlOo])['’]\s+").unwrap());
static RE_LISTA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?i)listas? de (ilustra|figura|tabela|quadro|gr[aá]fico|sigla|abrevia|s[ií]mbolo)\S*(\s\S+){0,3}$").unwrap());
static RE_LEGENDA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\S+\s+[\d.]*\d(\s*[-–—:.]\s*)\S").unwrap());

fn el(nome: &str, attrs: &[(&str, &str)]) -> El {
    El::novo(nome, attrs)
}

fn v(nome: &str, valor: &str) -> El {
    El::novo(nome, &[("w:val", valor)])
}

// ---------------------------------------------------------------------------
// Texto dos parágrafos
// ---------------------------------------------------------------------------

/// Elementos cujo texto não é do parágrafo (caixa de texto, cópia, excluído).
fn alheio(nome: &str) -> bool {
    matches!(nome, "w:pPr" | "w:rPr" | "w:drawing" | "w:pict" | "w:object" | "mc:AlternateContent" | "w:del" | "w:instrText" | "w:moveFrom")
}

fn desescapar(t: &str) -> String {
    quick_xml::escape::unescape(t).map(|c| c.into_owned()).unwrap_or_else(|_| t.into())
}

fn juntar_texto(e: &El, s: &mut String) {
    for f in e.els() {
        match f.nome.as_str() {
            "w:t" => f.filhos.iter().for_each(|n| {
                if let No::Cru(t) = n {
                    s.push_str(&desescapar(t))
                }
            }),
            "w:tab" => s.push('\t'),
            "w:br" | "w:cr" => s.push('\n'),
            "w:noBreakHyphen" => s.push('-'),
            n if alheio(n) => {}
            _ => juntar_texto(f, s),
        }
    }
}

fn texto(e: &El) -> String {
    let mut s = String::new();
    juntar_texto(e, &mut s);
    s
}

/// Parágrafo na AST do pandoc, para os reconhecedores de citações e
/// referências. Trechos: (negrito, texto).
pub(crate) fn paragrafo_ast(trechos: &[(bool, String)]) -> Value {
    let mut inl = Vec::new();
    for (negrito, t) in trechos {
        let t = RE_APOSTROFO.replace_all(t, "$1'");
        let mut partes = Vec::new();
        for (i, palavra) in t.split(char::is_whitespace).enumerate() {
            if i > 0 {
                partes.push(json!({"t": "Space"}));
            }
            if !palavra.is_empty() {
                partes.push(json!({"t": "Str", "c": palavra}));
            }
        }
        if *negrito {
            inl.push(json!({"t": "Strong", "c": partes}));
        } else {
            inl.extend(partes);
        }
    }
    json!({"t": "Para", "c": inl})
}

fn trechos(e: &El, out: &mut Vec<(bool, String)>) {
    for f in e.els().filter(|f| !alheio(&f.nome)) {
        if f.nome == "w:r" {
            let b = f.filho("w:rPr").and_then(|r| r.filho("w:b")).is_some_and(|b| !matches!(b.attr("w:val"), Some("0" | "false")));
            match out.last_mut() {
                Some(u) if u.0 == b => u.1.push_str(&texto(f)),
                _ => out.push((b, texto(f))),
            }
        } else {
            trechos(f, out);
        }
    }
}

/// Guarda os parágrafos de `e` (ele mesmo ou os de dentro) para a conferência.
fn guardar(e: &El, referencias: bool, t: &mut Texto) {
    if matches!(e.nome.as_str(), "mc:Fallback" | "w:del") {
        return;
    }
    if e.nome == "w:p" {
        let mut tr = Vec::new();
        trechos(e, &mut tr);
        if tr.iter().any(|x| !x.1.trim().is_empty()) {
            let p = paragrafo_ast(&tr);
            if referencias {
                t.referencias.push(p);
            } else {
                t.corpo.push(p);
                t.corrido.push_str(&texto(e));
                t.corrido.push('\n');
            }
        }
    }
    e.els().for_each(|f| guardar(f, referencias, t));
}

/// Troca os caracteres [ini, fim) do texto do parágrafo por `novo`, mexendo só
/// nos trechos atingidos (a formatação dos outros fica).
fn trocar_texto(e: &mut El, ini: usize, fim: usize, novo: &str) {
    fn ir(e: &mut El, pos: &mut usize, ini: usize, fim: usize, novo: &mut Option<String>) {
        let mut fora = Vec::new();
        for (i, n) in e.filhos.iter_mut().enumerate() {
            let Some(f) = n.el_mut() else { continue };
            match f.nome.as_str() {
                "w:t" => {
                    let atual: Vec<char> = f.filhos.iter().map(|n| if let No::Cru(t) = n { desescapar(t) } else { String::new() }).collect::<String>().chars().collect();
                    let (a, b) = (*pos, *pos + atual.len());
                    *pos = b;
                    if b <= ini || a >= fim {
                        continue;
                    }
                    let mut t: String = atual[..ini.saturating_sub(a)].iter().collect();
                    t.push_str(&novo.take().unwrap_or_default());
                    t.extend(&atual[(fim - a).min(atual.len())..]);
                    f.filhos = vec![No::Cru(quick_xml::escape::escape(&t).into_owned())];
                    f.por_attr("xml:space", "preserve");
                }
                "w:tab" | "w:br" | "w:cr" | "w:noBreakHyphen" => {
                    if (ini..fim).contains(pos) {
                        fora.push(i);
                    }
                    *pos += 1;
                }
                n if alheio(n) => {}
                _ => ir(f, pos, ini, fim, novo),
            }
        }
        for i in fora.into_iter().rev() {
            e.filhos.remove(i);
        }
    }
    ir(e, &mut 0, ini, fim, &mut Some(novo.to_string()));
}

fn tem_objeto(p: &El) -> bool {
    p.algum(&|e| matches!(e.nome.as_str(), "w:drawing" | "w:pict" | "w:object"))
}

/// Desenho flutuante: o autor costuma abrir espaço para ele com linhas vazias.
fn flutuante(p: &El) -> bool {
    p.algum(&|e| e.nome == "wp:anchor" || (e.nome.starts_with("v:") && e.attr("style").is_some_and(|s| s.replace(' ', "").contains("position:absolute"))))
}

/// Tira os espaços e tabulações que faziam as vezes de recuo.
fn sem_recuo_digitado(p: &mut El) {
    let n = texto(p).chars().take_while(|c| matches!(c, ' ' | '\t' | '\u{a0}')).count();
    if n > 0 {
        trocar_texto(p, 0, n, "");
    }
}

/// Parágrafo que só serve de espaço (nada além de texto em branco e quebras).
fn vazio(p: &El) -> bool {
    let conteudo = |e: &El| {
        matches!(
            e.nome.as_str(),
            "w:drawing" | "w:pict" | "w:object" | "m:oMath" | "m:oMathPara" | "w:footnoteReference" | "w:endnoteReference" | "w:sectPr" | "w:fldChar" | "w:fldSimple"
                | "w:sym" | "w:commentReference" | "w:commentRangeStart" | "w:commentRangeEnd" | "w:sdt" | "w:ins" | "w:del"
        )
    };
    let marcas = |n: &str| p.els().filter(|e| e.nome == n).count();
    texto(p).trim().is_empty() && !p.algum(&conteudo) && marcas("w:bookmarkStart") == marcas("w:bookmarkEnd")
}

fn quebra_de_pagina(p: &El) -> bool {
    p.algum(&|e| e.nome == "w:br" && e.attr("w:type") == Some("page"))
}

fn tirar_quebras_de_pagina(p: &mut El) {
    p.cada(&mut |e| e.filhos.retain(|n| !n.el().is_some_and(|b| b.nome == "w:br" && b.attr("w:type") == Some("page"))));
}

/// Tira a quebra de página que encerra o parágrafo.
fn tirar_quebra_final(p: &mut El) {
    for r in p.filhos.iter_mut().rev().filter_map(No::el_mut) {
        if r.nome != "w:r" {
            if alheio(&r.nome) || !texto(r).is_empty() {
                return;
            }
            continue;
        }
        while let Some(u) = r.filhos.iter().rposition(|n| n.el().is_some_and(|e| e.nome != "w:rPr" && e.nome != "w:lastRenderedPageBreak")) {
            if !r.filhos[u].el().is_some_and(|b| b.nome == "w:br" && b.attr("w:type") == Some("page")) {
                return;
            }
            r.filhos.remove(u);
        }
    }
}

// ---------------------------------------------------------------------------
// Estilos do documento original (para reconhecer recuo, negrito e nível)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Estilos {
    por_id: HashMap<String, El>,
    padrao: Option<String>,
    /// Títulos listados no sumário do autor (ver `chave`).
    sumario: std::collections::HashSet<String>,
}

impl Estilos {
    fn ler(raiz: &El) -> Self {
        let mut s = Self::default();
        for e in raiz.els().filter(|e| e.nome == "w:style") {
            let Some(id) = e.attr("w:styleId") else { continue };
            if e.attr("w:type") == Some("paragraph") && matches!(e.attr("w:default"), Some("1" | "true")) {
                s.padrao = Some(id.into());
            }
            s.por_id.insert(id.into(), e.clone());
        }
        s
    }
    fn id<'a>(&'a self, p: &'a El) -> Option<&'a str> {
        p.filho("w:pPr").and_then(|x| x.val("w:pStyle")).or(self.padrao.as_deref())
    }
    fn nome(&self, p: &El) -> String {
        self.id(p).and_then(|i| self.por_id.get(i)).and_then(|e| e.val("w:name")).unwrap_or("").to_lowercase()
    }
    /// Primeiro valor dado por `f` no parágrafo ou na cadeia de estilos dele.
    fn achar<T>(&self, p: &El, f: impl Fn(&El) -> Option<T>) -> Option<T> {
        if let Some(x) = f(p) {
            return Some(x);
        }
        let mut id = self.id(p).map(String::from);
        for _ in 0..12 {
            let e = self.por_id.get(&id?)?;
            if let Some(x) = f(e) {
                return Some(x);
            }
            id = e.val("w:basedOn").map(String::from);
        }
        None
    }
    fn recuo(&self, p: &El) -> i64 {
        self.achar(p, |e| {
            let i = e.filho("w:pPr")?.filho("w:ind")?;
            i.attr("w:left").or(i.attr("w:start"))?.parse().ok()
        })
        .unwrap_or(0)
    }
    fn alinhamento(&self, p: &El) -> String {
        self.achar(p, |e| e.filho("w:pPr")?.val("w:jc").map(String::from)).unwrap_or_default()
    }
    fn em_lista(&self, p: &El) -> bool {
        self.achar(p, |e| Some(e.filho("w:pPr")?.filho("w:numPr")?.val("w:numId").unwrap_or("1") != "0")).unwrap_or(false)
    }
    fn todo_negrito(&self, p: &El) -> bool {
        let ligado = |r: &El| r.filho("w:rPr").and_then(|x| x.filho("w:b")).map(|b| !matches!(b.attr("w:val"), Some("0" | "false")));
        let do_estilo = self.achar(p, |e| if e.nome == "w:p" { None } else { ligado(e) }).unwrap_or(false);
        let mut runs = Vec::new();
        fn colher<'a>(e: &'a El, out: &mut Vec<&'a El>) {
            for f in e.els() {
                if f.nome == "w:r" {
                    out.push(f)
                } else if !alheio(&f.nome) {
                    colher(f, out)
                }
            }
        }
        colher(p, &mut runs);
        let mut com_texto = runs.iter().filter(|r| !texto(r).trim().is_empty()).peekable();
        com_texto.peek().is_some() && com_texto.all(|r| ligado(r).unwrap_or(do_estilo))
    }
}

// ---------------------------------------------------------------------------
// Reconhecimento
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tipo {
    Titulo(usize),
    /// Título centralizado, sem número; `true` se é pré-textual.
    SemNumero(bool),
    Vazio,
    Legenda,
    Fonte,
    Figura,
    Citacao,
    Lista,
    Equacao,
    /// Linha curta centralizada ou à direita: mantém o alinhamento.
    Alinhado,
    Corpo,
    /// Linha de sumário ou de lista de ilustrações.
    Sumario,
    Tabela,
    /// Desenho flutuante e o espaço aberto para ele.
    Intocado,
    Outro,
}

fn maiusculas(t: &str) -> bool {
    let mut l = t.chars().filter(|c| c.is_alphabetic()).peekable();
    l.peek().is_some() && l.all(|c| !c.is_lowercase())
}

/// Fim da numeração digitada (em caracteres) e quantos níveis ela tem.
fn numeracao(t: &str) -> Option<(usize, Option<String>)> {
    let m = RE_NUMERO.captures(t)?;
    let fim = m.get(0)?.end();
    let seguinte = t[fim..].chars().next()?;
    let separado = m.get(2).is_some_and(|x| !x.as_str().trim().is_empty());
    if seguinte.is_ascii_digit() && !separado || matches!(seguinte, 'ª' | 'º' | '°' | '%' | '/' | ',') {
        return None;
    }
    let n = m.get(1).map(|x| x.as_str().replace(' ', ""));
    Some((t[..fim].chars().count(), n))
}

fn linha_de_sumario(t: &str) -> bool {
    let t = t.trim();
    t.contains("....") || t.contains('…') || (t.chars().last().is_some_and(|c| c.is_ascii_digit()) && t.chars().any(char::is_alphabetic))
}

/// Só letras e algarismos, sem a numeração, para comparar com o sumário.
fn chave(t: &str) -> String {
    let t: String = numeracao(t).map_or(t.to_string(), |(n, _)| t.chars().skip(n).collect());
    t.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect()
}

fn nivel_do_titulo(p: &El, est: &Estilos, sem_estilos: bool) -> Option<usize> {
    let t = texto(p);
    let t = t.trim();
    let palavras = t.split_whitespace().count();
    if palavras == 0 {
        return None;
    }
    let digitado = numeracao(t).and_then(|(_, n)| n).map(|n| n.split('.').count());
    let nome = est.nome(p);
    if let Some(n) = nivel_do_estilo(&nome) {
        // Texto corrido com estilo de título é engano comum.
        let frase = t.ends_with([':', ';']) && palavras > 3 && !maiusculas(t) || t.ends_with('.') && palavras > 12;
        return (palavras <= 35 && n <= 5 && !frase).then(|| digitado.unwrap_or(n).min(5));
    }
    if nome == "title" || nome == "subtitle" || palavras > 15 || t.ends_with(['.', ',', ';', ':']) || linha_de_sumario(t) || est.em_lista(p) && digitado.is_none() && !sem_estilos {
        return None;
    }
    if RE_LEGENDA.is_match(t) && partes_de_legenda(t).is_some() {
        return None;
    }
    if est.sumario.contains(&chave(t)) {
        // "I.2 Objetivos": o romano também indica o nível.
        let romano = t.split_whitespace().next().filter(|w| w.starts_with(['I', 'V', 'X'])).map_or(1, |w| 1 + w.trim_end_matches('.').matches('.').count());
        return Some(digitado.unwrap_or(romano).min(5));
    }
    let negrito = est.todo_negrito(p);
    if let Some(d) = digitado.filter(|_| negrito || maiusculas(t)) {
        return Some(d.min(5));
    }
    (sem_estilos && negrito && palavras <= 12 && !t.to_lowercase().starts_with("prof")).then(|| if maiusculas(t) { 1 } else { 2 })
}

fn sem_numero(t: &str) -> Option<bool> {
    let t = t.trim();
    if t.split_whitespace().count() > 25 || t.contains("....") || t.contains('…') || t.eq_ignore_ascii_case("referência:") {
        return None;
    }
    if RE_LISTA.is_match(t) {
        return Some(true);
    }
    if RE_ANEXO.is_match(t) && !t.ends_with('.') && !(t.contains('\t') && linha_de_sumario(t)) {
        return Some(false);
    }
    let t = numeracao(t).map_or(t.to_string(), |(n, _)| t.chars().skip(n).collect());
    match classificar(&t) {
        Especial::Resumo | Especial::Abstract | Especial::ResumoOutro(..) | Especial::Agradecimentos => Some(true),
        Especial::Descartar if !t.to_lowercase().contains("folha") => Some(true),
        Especial::Referencias | Especial::Apendice(..) | Especial::Anexo(..) | Especial::Divisoria => Some(false),
        _ => None,
    }
}

fn tipo_do_bloco(b: &El, est: &Estilos, sem_estilos: bool) -> Tipo {
    if b.nome == "w:tbl" {
        return Tipo::Tabela;
    }
    if b.nome != "w:p" {
        return Tipo::Outro;
    }
    if vazio(b) {
        return Tipo::Vazio;
    }
    let nome = est.nome(b);
    let t = texto(b);
    let t = t.trim();
    // Também as listas feitas à mão, com tabulação ou pontinhos até a página.
    let a_mao = (t.contains('\t') || t.contains("....") || t.contains('…')) && t.chars().last().is_some_and(|c| c.is_ascii_digit()) && t.split_whitespace().count() <= 40;
    if nome.starts_with("toc ") || nome == "table of figures" || (a_mao && !b.tem("m:oMath")) {
        return Tipo::Sumario;
    }
    let palavras = t.split_whitespace().count();
    if tem_objeto(b) && palavras <= 2 {
        return Tipo::Figura;
    }
    if b.tem("m:oMathPara") || (b.tem("m:oMath") && palavras <= 2) {
        return Tipo::Equacao;
    }
    if t.is_empty() {
        return Tipo::Outro;
    }
    if let Some(pre) = sem_numero(t) {
        return Tipo::SemNumero(pre);
    }
    if nome == "caption" || (palavras <= 45 && RE_LEGENDA.is_match(t) && partes_de_legenda(t).is_some()) {
        return if e_fonte_ou_nota(t) { Tipo::Fonte } else { Tipo::Legenda };
    }
    if e_fonte_ou_nota(t) && palavras <= 60 {
        return Tipo::Fonte;
    }
    if let Some(n) = nivel_do_titulo(b, est, sem_estilos) {
        return Tipo::Titulo(n);
    }
    if est.em_lista(b) {
        return Tipo::Lista;
    }
    let recuo = est.recuo(b);
    if palavras >= 15 && (recuo >= 1700 || (recuo >= 900 && (nome.contains("cita") || nome.contains("quote")))) {
        return Tipo::Citacao;
    }
    if palavras <= 15 && matches!(est.alinhamento(b).as_str(), "center" | "right" | "end") {
        return Tipo::Alinhado;
    }
    Tipo::Corpo
}

// ---------------------------------------------------------------------------
// Formatação
// ---------------------------------------------------------------------------

/// Tira a formatação direta que o estilo passa a dar; negrito, itálico,
/// sublinhado e sobrescrito do autor ficam (menos nos títulos).
fn limpar_trechos(p: &mut El, titulo: bool) {
    let mut notas = Vec::new();
    p.cada(&mut |e| {
        if e.nome == "w:r" && (e.tem("w:footnoteReference") || e.tem("w:endnoteReference")) {
            notas.extend(e.filho("w:rPr").and_then(|r| r.val("w:rStyle")).map(String::from));
        }
    });
    p.cada(&mut |e| {
        if e.nome != "w:rPr" {
            return;
        }
        // O número da nota de rodapé continua sobrescrito.
        let titulo = titulo && e.val("w:vertAlign").is_none() && !e.val("w:rStyle").is_some_and(|s| notas.contains(&s.to_string()));
        let simbolo = e.filho("w:rFonts").and_then(|f| f.attr("w:ascii")).is_some_and(fonte_de_simbolos);
        if !simbolo {
            e.tirar(&["w:rFonts"]);
        }
        e.tirar(&["w:sz", "w:szCs", "w:color", "w:shd", "w:spacing", "w:w", "w:kern"]);
        if titulo {
            e.tirar(&["w:rStyle", "w:b", "w:bCs", "w:i", "w:iCs", "w:u", "w:caps", "w:smallCaps", "w:highlight"]);
        }
    });
}

fn fonte_de_simbolos(f: &str) -> bool {
    let f = f.to_lowercase();
    ["symbol", "wingdings", "webdings", "math", "mt extra"].iter().any(|s| f.contains(s))
}

/// Dá o estilo ao parágrafo e refaz o `w:pPr`, mantendo só `manter`.
fn dar_estilo(p: &mut El, estilo: &str, manter: &[&str], extras: Vec<El>) {
    let antigo = p.filho("w:pPr").cloned().unwrap_or_default();
    p.tirar(&["w:pPr"]);
    let mut novos = vec![v("w:pStyle", estilo)];
    for f in antigo.els() {
        if (f.nome == "w:sectPr" || manter.contains(&f.nome.as_str())) && !extras.iter().any(|x| x.nome == f.nome) {
            novos.push(f.clone());
        }
    }
    novos.extend(extras);
    novos.sort_by_key(|e| ORDEM_PPR.iter().position(|o| *o == e.nome).unwrap_or(ORDEM_PPR.len()));
    p.filhos.insert(0, No::El(el("w:pPr", &[]).com(novos)));
}

fn borda(nome: &str, tipo: &str) -> El {
    el(nome, &[("w:val", tipo), ("w:sz", "8"), ("w:space", "0"), ("w:color", "auto")])
}

/// Fonte menor e espaço simples nas células; com legenda "Tabela", só os
/// traços horizontais do IBGE (4.3.1 e 4.3.3).
fn formatar_tabela(t: &mut El, ibge: bool) {
    t.cada(&mut |e| {
        if e.nome == "w:p" {
            limpar_trechos(e, false);
            dar_estilo(e, TABELA, &["w:numPr", "w:jc", "w:tabs"], vec![]);
        }
    });
    let grade: i64 = t.filho("w:tblGrid").map_or(0, |g| g.els().filter_map(|c| c.attr("w:w")?.parse::<i64>().ok()).sum());
    if t.filho("w:tblPr").is_none() {
        t.filhos.insert(0, No::El(el("w:tblPr", &[])));
    }
    let pr = t.filho_mut("w:tblPr").unwrap();
    let mut novos = Vec::new();
    if grade > MANCHA {
        pr.tirar(&["w:tblW", "w:tblInd", "w:tblLayout"]);
        novos.push(el("w:tblW", &[("w:w", "5000"), ("w:type", "pct")]));
        novos.push(el("w:tblLayout", &[("w:type", "autofit")]));
    }
    if ibge {
        pr.tirar(&["w:tblBorders"]);
        novos.push(el("w:tblBorders", &[]).com(vec![
            borda("w:top", "single"),
            borda("w:left", "nil"),
            borda("w:bottom", "single"),
            borda("w:right", "nil"),
            borda("w:insideH", "nil"),
            borda("w:insideV", "nil"),
        ]));
    }
    pr.filhos.extend(novos.into_iter().map(No::El));
    const ORDEM: [&str; 15] = [
        "w:tblStyle", "w:tblpPr", "w:tblOverlap", "w:bidiVisual", "w:tblStyleRowBandSize", "w:tblStyleColBandSize", "w:tblW", "w:jc",
        "w:tblCellSpacing", "w:tblInd", "w:tblBorders", "w:shd", "w:tblLayout", "w:tblCellMar", "w:tblLook",
    ];
    pr.filhos.sort_by_key(|n| n.el().and_then(|e| ORDEM.iter().position(|o| *o == e.nome)).unwrap_or(ORDEM.len()));
    if !ibge {
        return;
    }
    let linhas = t.els().filter(|e| e.nome == "w:tr").count();
    for (i, tr) in t.els_mut().filter(|e| e.nome == "w:tr").enumerate() {
        if i == 0 && linhas > 1 {
            // Cabeçalho repetido quando a tabela passa de página.
            if tr.filho("w:trPr").is_none() {
                let k = tr.filhos.iter().position(|n| !n.e("w:tblPrEx")).unwrap_or(0);
                tr.filhos.insert(k, No::El(el("w:trPr", &[])));
            }
            let pr = tr.filho_mut("w:trPr").unwrap();
            pr.tirar(&["w:tblHeader"]);
            pr.filhos.push(No::El(el("w:tblHeader", &[])));
        }
        tr.tirar(&["w:tblPrEx"]);
        for tc in tr.els_mut().filter(|e| e.nome == "w:tc") {
            if tc.filho("w:tcPr").is_none() {
                tc.filhos.insert(0, No::El(el("w:tcPr", &[])));
            }
            let pr = tc.filho_mut("w:tcPr").unwrap();
            pr.tirar(&["w:tcBorders", "w:shd"]);
            if i == 0 && linhas > 1 {
                // tcBorders vem logo depois de tcW, gridSpan e vMerge.
                let k = pr.filhos.iter().rposition(|n| ["w:cnfStyle", "w:tcW", "w:gridSpan", "w:hMerge", "w:vMerge"].iter().any(|x| n.e(x))).map_or(0, |k| k + 1);
                pr.filhos.insert(k, No::El(el("w:tcBorders", &[]).com(vec![borda("w:bottom", "single")])));
            }
        }
    }
}

#[derive(Default)]
struct Estado {
    contador: [usize; 5],
    referencias: bool,
    achou_referencias: bool,
    resumo: bool,
    titulo_antes: bool,
    achou_texto: bool,
    trocados: Vec<String>,
    titulos: usize,
    citacoes: usize,
    legendas: usize,
    ibge: usize,
    flutuantes: usize,
    listas_a_mao: usize,
    sem_fonte: Vec<String>,
    lido: Texto,
}

/// Uma linha de legenda por ilustração: "Figura 1 - X" → "Figura 1 – X" (14724, 5.8).
fn travessao(p: &mut El) {
    let t = texto(p);
    let Some(m) = RE_LEGENDA.captures(&t).and_then(|c| c.get(1)) else { return };
    let (a, b) = (t[..m.start()].chars().count(), t[..m.end()].chars().count());
    trocar_texto(p, a, b, " – ");
}

/// Corrige os títulos pelo contexto: o que está entre os pré-textuais ou
/// depois do primeiro apêndice não é seção do texto.
fn ajustar_titulos(itens: &mut Vec<(Tipo, No)>, sem_estilos: bool, s: &Estado) {
    let txt = |x: &(Tipo, No)| x.1.el().map(texto).unwrap_or_default().trim().to_string();
    if !s.achou_texto {
        let total: usize = itens.iter().map(|x| txt(x).len()).sum();
        let mut soma = 0;
        let mut pre = None;
        let mut depois = 0;
        let mut texto_em = None;
        for (i, x) in itens.iter().enumerate() {
            soma += txt(x).len();
            if x.0 == Tipo::SemNumero(true) && soma * 5 < total * 2 {
                pre = Some(i);
                depois = soma;
            }
        }
        if let Some(p) = pre {
            soma = depois;
            for (i, x) in itens.iter().enumerate().skip(p + 1) {
                soma += txt(x).len();
                if (soma - depois) * 10 > total {
                    break;
                }
                if matches!(x.0, Tipo::Titulo(_)) && ["introducao", "introdução", "apresentação", "apresentacao"].contains(&chave(&txt(x)).as_str()) {
                    texto_em = Some(i);
                    break;
                }
            }
            for x in itens[..texto_em.unwrap_or(p)].iter_mut() {
                match x.0 {
                    Tipo::Titulo(1) => x.0 = Tipo::SemNumero(true),
                    Tipo::Titulo(_) => x.0 = Tipo::Alinhado,
                    Tipo::SemNumero(false) => x.0 = Tipo::Sumario,
                    _ => {}
                }
            }
        }
    }
    let mut i = 0;
    let mut anexos = false;
    while i < itens.len() {
        let t = txt(&itens[i]);
        if let Tipo::SemNumero(false) = itens[i].0 {
            anexos |= !matches!(classificar(&chave(&t)), Especial::Referencias) && !chave(&t).starts_with("gloss");
        }
        if let Tipo::Titulo(n) = itens[i].0 {
            let sem_secao = !itens[i].1.el().is_some_and(|e| e.tem("w:sectPr"));
            let seguinte = matches!(itens.get(i + 1), Some(x) if matches!(x.0, Tipo::Titulo(_)) );
            if anexos || (sem_estilos && numeracao(&t).is_none() && i > 0 && itens[i - 1].0 == Tipo::Figura) {
                itens[i].0 = Tipo::Alinhado;
            } else if RE_CAPITULO.is_match(&t) && seguinte && sem_secao {
                // "CAPÍTULO 2" numa linha e o nome na outra: o número é automático.
                itens.remove(i);
                itens[i].0 = Tipo::Titulo(1);
                continue;
            } else if itens[i + 1..].iter().find(|x| !txt(x).is_empty()).is_some_and(|x| x.0 == Tipo::Titulo(n) && chave(&txt(x)) == chave(&t)) {
                // Página só com o nome do capítulo, repetido na seguinte.
                itens[i].0 = Tipo::Alinhado;
            } else if t.ends_with(':') && sem_secao && itens.get(i + 1).is_some_and(|x| x.0 == Tipo::Titulo(n) && numeracao(&txt(x)).is_none()) {
                // Título partido em dois parágrafos.
                let (_, resto) = itens.remove(i + 1);
                if let (Some(a), No::El(b)) = (itens[i].1.el_mut(), resto) {
                    a.filhos.push(No::El(el("w:r", &[]).com(vec![el("w:t", &[("xml:space", "preserve")])])));
                    a.els_mut().last().unwrap().els_mut().last().unwrap().filhos.push(No::Cru(" ".into()));
                    a.filhos.extend(b.filhos.into_iter().filter(|f| !f.e("w:pPr")));
                }
            }
        }
        i += 1;
    }
}

fn formatar_lista(blocos: Vec<No>, est: &Estilos, sem_estilos: bool, s: &mut Estado) -> Vec<No> {
    // Espaços em branco feitos com Enter saem: o espaçamento vem dos estilos.
    let mut itens: Vec<(Tipo, No)> = Vec::new();
    let mut quebra = false;
    let tipos: Vec<Tipo> = blocos.iter().map(|n| n.el().map_or(Tipo::Outro, |e| tipo_do_bloco(e, est, sem_estilos))).collect();
    // Menos os que vêm junto de um desenho flutuante.
    let solto: Vec<bool> = blocos.iter().map(|n| n.el().is_some_and(|e| e.nome == "w:p" && flutuante(e))).collect();
    let mut manter = solto.clone();
    for i in 1..blocos.len() {
        manter[i] |= manter[i - 1] && tipos[i] == Tipo::Vazio;
    }
    for i in (1..blocos.len()).rev() {
        manter[i - 1] |= manter[i] && tipos[i - 1] == Tipo::Vazio;
    }
    s.flutuantes += solto.iter().filter(|x| **x).count();
    for ((n, tipo), manter) in blocos.into_iter().zip(tipos).zip(manter) {
        if manter && matches!(tipo, Tipo::Vazio | Tipo::Figura) {
            itens.push((Tipo::Intocado, n));
            continue;
        }
        if tipo == Tipo::Vazio {
            quebra |= n.el().is_some_and(quebra_de_pagina);
            continue;
        }
        let mut n = n;
        if quebra && !matches!(tipo, Tipo::Titulo(1) | Tipo::SemNumero(_)) {
            if let Some(p) = n.el_mut().filter(|e| e.nome == "w:p") {
                // A quebra de página do autor fica no parágrafo seguinte.
                let k = p.filhos.iter().position(|f| !f.e("w:pPr")).unwrap_or(p.filhos.len());
                p.filhos.insert(k, No::El(el("w:r", &[]).com(vec![el("w:br", &[("w:type", "page")])])));
            }
        }
        quebra = false;
        itens.push((tipo, n));
    }
    // Legenda só vale junto de ilustração ou tabela; e vai acima dela.
    let ilustra = |t: Option<&(Tipo, No)>| t.is_some_and(|x| matches!(x.0, Tipo::Figura | Tipo::Tabela | Tipo::Intocado));
    for i in 0..itens.len() {
        if itens[i].0 != Tipo::Legenda {
            continue;
        }
        let antes = i > 0 && ilustra(itens.get(i - 1));
        // "Tabela 1 – X" / "Fonte: Y" / tabela.
        let depois = ilustra(itens.get(i + 1)) || (itens.get(i + 1).is_some_and(|x| x.0 == Tipo::Fonte) && ilustra(itens.get(i + 2)));
        let com_estilo = itens[i].1.el().is_some_and(|e| est.nome(e) == "caption" && partes_de_legenda(&texto(e)).is_some());
        // Figura / Fonte / Legenda.
        let antes_da_fonte = i > 1 && itens[i - 1].0 == Tipo::Fonte && ilustra(itens.get(i - 2));
        if !antes && !depois && !antes_da_fonte && !com_estilo {
            itens[i].0 = Tipo::Corpo;
        } else if !depois {
            let alvo = if antes { i - 1 } else if antes_da_fonte { i - 2 } else { continue };
            let ja_tem = alvo > 0 && itens[alvo - 1].0 == Tipo::Legenda;
            let secao = itens[alvo..=i].iter().any(|x| x.1.el().is_some_and(|e| e.nome == "w:p" && e.tem("w:sectPr")));
            if !ja_tem && !secao && itens[alvo].0 != Tipo::Intocado {
                let x = itens.remove(i);
                itens.insert(alvo, x);
            }
        }
    }

    ajustar_titulos(&mut itens, sem_estilos, s);
    // Título que abre página: a quebra manual antes dele daria folha em branco,
    // e o desenho que o autor pôs no alto da página vai para depois dele.
    let mut i = 0;
    while i < itens.len() {
        if matches!(itens[i].0, Tipo::Titulo(1) | Tipo::SemNumero(_)) {
            let ini = itens[..i].iter().rposition(|x| x.0 != Tipo::Intocado).map_or(0, |k| k + 1);
            if let Some(k) = (ini..i).rev().find(|&k| itens[k].1.el().is_some_and(quebra_de_pagina)) {
                if !itens[k..i].iter().any(|x| x.1.el().is_some_and(|e| e.tem("w:sectPr"))) {
                    let titulo = itens.remove(i);
                    itens.insert(k, titulo);
                    for x in &mut itens[k + 1..=i] {
                        x.1.el_mut().into_iter().for_each(tirar_quebras_de_pagina);
                    }
                }
            } else if let Some(e) = i.checked_sub(1).and_then(|k| itens[k].1.el_mut()).filter(|e| e.nome == "w:p") {
                tirar_quebra_final(e);
            }
        }
        i += 1;
    }

    let mut out: Vec<No> = Vec::new();
    let tipos: Vec<Tipo> = itens.iter().map(|x| x.0).collect();
    let mut tabela_ibge = false;
    for (i, (tipo, mut n)) in itens.into_iter().enumerate() {
        let Some(e) = n.el_mut() else {
            out.push(n);
            continue;
        };
        let titulo_antes = std::mem::take(&mut s.titulo_antes);
        match tipo {
            Tipo::Legenda => s.lido.legendas.push(texto(e).trim().to_string()),
            Tipo::Outro | Tipo::Sumario | Tipo::Titulo(_) | Tipo::SemNumero(_) => {}
            _ => guardar(e, s.referencias, &mut s.lido),
        }
        match tipo {
            Tipo::Outro => {
                if e.nome == "w:sdt" && !e.algum(&|x| x.nome == "w:instrText" && x.filhos.iter().any(|c| matches!(c, No::Cru(t) if t.contains("TOC ")))) {
                    if let Some(c) = e.filho_mut("w:sdtContent") {
                        c.filhos = formatar_lista(std::mem::take(&mut c.filhos), est, sem_estilos, s);
                    }
                } else if e.nome == "w:sdt" {
                    e.cada(&mut |p| {
                        if p.nome == "w:p" {
                            limpar_trechos(p, false);
                            if sem_numero(&texto(p)) == Some(true) {
                                limpar_trechos(p, true);
                                dar_estilo(p, PRE, &[], vec![]);
                            }
                        }
                    });
                } else if e.nome == "w:p" {
                    limpar_trechos(e, false);
                    dar_estilo(e, TEXTO, &["w:jc"], vec![el("w:ind", &[("w:firstLine", "0")])]);
                }
            }
            Tipo::Vazio => {}
            Tipo::Intocado => {
                // O desenho, os rótulos sobre ele e o espaço ficam na mesma página.
                if matches!(tipos.get(i + 1), Some(Tipo::Intocado | Tipo::Fonte)) {
                    if e.filho("w:pPr").is_none() {
                        e.filhos.insert(0, No::El(el("w:pPr", &[])));
                    }
                    let ppr = e.filho_mut("w:pPr").unwrap();
                    ppr.tirar(&["w:keepNext"]);
                    let k = ppr.filhos.iter().position(|n| n.e("w:pStyle")).map_or(0, |k| k + 1);
                    ppr.filhos.insert(k, No::El(el("w:keepNext", &[])));
                }
            }
            Tipo::Sumario => {
                limpar_trechos(e, false);
                let nome = est.nome(e);
                if !nome.starts_with("toc ") && nome != "table of figures" {
                    s.listas_a_mao += 1;
                }
            }
            Tipo::Titulo(nivel) => {
                tirar_quebras_de_pagina(e);
                limpar_trechos(e, true);
                sem_recuo_digitado(e);
                let t = texto(e);
                let digitado = numeracao(&t);
                s.contador[nivel - 1] += 1;
                s.contador[nivel..].fill(0);
                let numero = s.contador[..nivel].iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".");
                if let Some((fim, d)) = digitado {
                    if let Some(d) = d.filter(|d| *d != numero) {
                        s.trocados.push(format!("\"{}\" ({d} → {numero})", t.chars().skip(fim).take(50).collect::<String>().trim()));
                    }
                    trocar_texto(e, 0, fim, "");
                }
                let mut extras = Vec::new();
                if titulo_antes && nivel > 1 {
                    extras.push(el("w:spacing", &[("w:before", "0")]));
                }
                dar_estilo(e, &format!("#titulo{nivel}"), &[], extras);
                s.titulos += 1;
                s.titulo_antes = true;
                s.achou_texto = true;
                s.referencias = false;
                s.resumo = false;
            }
            Tipo::SemNumero(pre) => {
                tirar_quebras_de_pagina(e);
                limpar_trechos(e, true);
                let t = texto(e);
                if let Some((fim, _)) = numeracao(&t) {
                    trocar_texto(e, 0, fim, "");
                }
                let limpo: String = numeracao(&t).map_or(t.clone(), |(n, _)| t.chars().skip(n).collect());
                let c = classificar(&limpo);
                s.referencias = matches!(c, Especial::Referencias);
                s.achou_referencias |= s.referencias;
                s.resumo = matches!(c, Especial::Resumo | Especial::Abstract | Especial::ResumoOutro(..));
                dar_estilo(e, if pre { PRE } else { SEM_NUM }, &[], vec![]);
            }
            Tipo::Legenda => {
                let t = texto(e).trim().to_string();
                tabela_ibge = t.to_lowercase().starts_with("tabela") && matches!(tipos.get(i + 1), Some(Tipo::Tabela));
                limpar_trechos(e, false);
                travessao(e);
                dar_estilo(e, "#legenda", &[], vec![]);
                s.legendas += 1;
                let fonte = tipos[i + 1..].iter().take(4).take_while(|x| !matches!(x, Tipo::Legenda | Tipo::Titulo(_))).any(|x| *x == Tipo::Fonte);
                if !fonte {
                    s.sem_fonte.push(relatorio::curta(&t));
                }
            }
            Tipo::Fonte => {
                limpar_trechos(e, false);
                dar_estilo(e, FONTE, &[], vec![]);
            }
            Tipo::Figura => dar_estilo(e, FIGURA, &["w:keepNext"], vec![]),
            Tipo::Citacao => {
                limpar_trechos(e, false);
                sem_recuo_digitado(e);
                dar_estilo(e, CITACAO, &[], vec![]);
                s.citacoes += 1;
            }
            Tipo::Tabela => {
                let ibge = std::mem::take(&mut tabela_ibge);
                s.ibge += ibge as usize;
                formatar_tabela(e, ibge);
            }
            Tipo::Lista => {
                limpar_trechos(e, false);
                let mut extras = Vec::new();
                if e.filho("w:pPr").and_then(|p| p.filho("w:numPr")).is_none() {
                    // A numeração vinha do estilo antigo: passa para o parágrafo.
                    if let Some(n) = est.achar(e, |x| x.filho("w:pPr")?.filho("w:numPr").cloned()) {
                        extras.push(n);
                    }
                }
                // O recuo da lista vence o de primeira linha do estilo do texto.
                if e.filho("w:pPr").and_then(|p| p.filho("w:ind")).is_none() {
                    extras.push(el("w:ind", &[("w:left", "1069"), ("w:hanging", "360")]));
                }
                dar_estilo(e, TEXTO, &["w:numPr", "w:ind", "w:tabs"], extras);
            }
            Tipo::Equacao => dar_estilo(e, TEXTO, &["w:tabs", "w:jc"], vec![el("w:ind", &[("w:firstLine", "0")])]),
            Tipo::Alinhado => {
                limpar_trechos(e, false);
                // Um falso título pode não ter alinhamento; `w:val=""` impede o Word de abrir o arquivo.
                let jc = Some(est.alinhamento(e)).filter(|a| !a.is_empty()).unwrap_or("left".into());
                dar_estilo(e, TEXTO, &["w:jc"], vec![el("w:ind", &[("w:firstLine", "0")]), v("w:jc", &jc)]);
            }
            Tipo::Corpo => {
                limpar_trechos(e, false);
                sem_recuo_digitado(e);
                if s.referencias {
                    dar_estilo(e, REFERENCIA, &[], vec![]);
                } else if s.resumo {
                    dar_estilo(e, TEXTO, &[], vec![el("w:ind", &[("w:firstLine", "0")])]);
                } else {
                    // Linha quebrada à mão ficaria esticada pelo justificado.
                    let quebrada = texto(e).trim().contains(['\n', '\t']) || texto(e).contains("____");
                    dar_estilo(e, TEXTO, if quebrada { &["w:tabs"] } else { &[] }, if quebrada { vec![v("w:jc", "left")] } else { vec![] });
                }
            }
        }
        out.push(n);
    }
    out
}

// ---------------------------------------------------------------------------
// styles.xml, numbering.xml, settings.xml
// ---------------------------------------------------------------------------

struct Formato {
    antes: u32,
    depois: u32,
    linha: u32,
    esquerda: u32,
    primeira: i32,
    alinhar: &'static str,
    corpo: u32,
    negrito: bool,
    italico: bool,
    caixa_alta: bool,
}

const BASE: Formato = Formato { antes: 0, depois: 0, linha: 360, esquerda: 0, primeira: 0, alinhar: "both", corpo: 24, negrito: false, italico: false, caixa_alta: false };

fn estilo(id: &str, nome: &str, f: Formato, extras: Vec<El>) -> El {
    let liga = |b: bool| if b { "1" } else { "0" };
    let mut ind = el("w:ind", &[("w:left", &f.esquerda.to_string()), ("w:right", "0")]);
    ind.por_attr(if f.primeira < 0 { "w:hanging" } else { "w:firstLine" }, &f.primeira.abs().to_string());
    let mut ppr = vec![
        el("w:spacing", &[("w:before", &f.antes.to_string()), ("w:after", &f.depois.to_string()), ("w:line", &f.linha.to_string()), ("w:lineRule", "auto")]),
        ind,
        v("w:jc", f.alinhar),
    ];
    ppr.extend(extras);
    ppr.sort_by_key(|e| ORDEM_PPR.iter().position(|o| *o == e.nome).unwrap_or(ORDEM_PPR.len()));
    let corpo = f.corpo.to_string();
    let mut e = el("w:style", &[("w:type", "paragraph"), ("w:styleId", id)]);
    if id.starts_with("ABNT") {
        e.por_attr("w:customStyle", "1");
    }
    e.com(vec![
        v("w:name", nome),
        el("w:qFormat", &[]),
        el("w:pPr", &[]).com(ppr),
        el("w:rPr", &[]).com(vec![v("w:b", liga(f.negrito)), v("w:i", liga(f.italico)), v("w:caps", liga(f.caixa_alta)), v("w:color", "auto"), v("w:sz", &corpo), v("w:szCs", &corpo)]),
    ])
}

/// Destaque de cada nível de título, igual no texto e no sumário (14724, 5.4).
fn destaque(nivel: usize) -> (bool, bool, bool) {
    [(true, false, true), (false, false, true), (true, false, false), (false, false, false), (false, true, false)][nivel - 1]
}

/// Largura do indicativo ("1.1 ") em 12 pt: a 2ª linha do título alinha com a 1ª letra (14724, 5.2.2).
fn largura_do_indicativo(nivel: usize) -> u32 {
    180 * nivel as u32
}

/// Troca as definições dos estilos; devolve o id de cada `#marca` usada no texto.
fn refazer_estilos(raiz: &mut El, fonte: &str, num_id: &str, tipo: TipoAbnt) -> HashMap<String, String> {
    // Artigo (NBR 6022, 6.1) e relatório técnico (NBR 10719, 5.1): espaço simples.
    let simples = matches!(tipo, TipoAbnt::Artigo | TipoAbnt::Relatorio);
    let base = if simples { Formato { linha: 240, ..BASE } } else { BASE };
    // Uma linha em branco entre o título e o texto.
    let branco = if simples { 280 } else { 420 };
    // Artigo é corrido: os títulos não abrem página.
    let abre_pagina = || (tipo != TipoAbnt::Artigo).then(|| el("w:pageBreakBefore", &[]));
    let f = quick_xml::escape::escape(fonte).into_owned();
    let fontes = || el("w:rFonts", &[("w:ascii", &f), ("w:hAnsi", &f), ("w:eastAsia", &f), ("w:cs", &f)]);
    for e in raiz.els_mut().filter(|e| e.nome == "w:style") {
        let link = e.val("w:name").is_some_and(|n| n.eq_ignore_ascii_case("hyperlink"));
        // Só os títulos reconhecidos entram no sumário.
        if let Some(p) = e.filho_mut("w:pPr") {
            p.tirar(&["w:outlineLvl"]);
        }
        if let Some(r) = e.filho_mut("w:rPr") {
            if !r.filho("w:rFonts").and_then(|x| x.attr("w:ascii")).is_some_and(fonte_de_simbolos) {
                r.tirar(&["w:rFonts"]);
            }
            r.tirar(&["w:sz", "w:szCs"]);
            if link {
                r.tirar(&["w:color", "w:u"]);
            }
        }
    }
    if raiz.filho("w:docDefaults").is_none() {
        raiz.filhos.insert(0, No::El(el("w:docDefaults", &[])));
    }
    let dd = raiz.filho_mut("w:docDefaults").unwrap();
    let lang = dd.filho("w:rPrDefault").and_then(|x| x.filho("w:rPr")).and_then(|x| x.filho("w:lang")).cloned();
    dd.tirar(&["w:rPrDefault"]);
    let mut r = vec![fontes(), v("w:sz", "24"), v("w:szCs", "24")];
    r.extend(lang);
    dd.filhos.insert(0, No::El(el("w:rPrDefault", &[]).com(vec![el("w:rPr", &[]).com(r)])));

    // Capa e outros trechos não alterados que usavam "Título 1", "Legenda"...
    // passam para uma cópia do estilo original, sem numeração.
    let mut ids = HashMap::new();
    let mut copias = Vec::new();
    for e in raiz.els().filter(|e| e.nome == "w:style" && e.attr("w:type") == Some("paragraph")) {
        let nome = e.val("w:name").unwrap_or_default().to_lowercase();
        if nome != "caption" && !(1..=5).any(|n| nome == format!("heading {n}")) {
            continue;
        }
        let id = e.attr("w:styleId").unwrap_or_default().to_string();
        let mut c = e.clone();
        c.por_attr("w:styleId", &format!("{id}Original"));
        c.por_attr("w:customStyle", "1");
        c.tirar(&["w:link", "w:aliases", "w:next"]);
        c.filho_mut("w:name").unwrap().por_attr("w:val", &format!("{nome} (original)"));
        if let Some(p) = c.filho_mut("w:pPr") {
            p.tirar(&["w:numPr", "w:outlineLvl", "w:pageBreakBefore"]);
        }
        ids.insert(id.clone(), format!("{id}Original"));
        copias.push(c);
    }
    raiz.filhos.extend(copias.into_iter().map(No::El));
    raiz.cada(&mut |e| {
        if e.nome == "w:basedOn" {
            if let Some(n) = e.attr("w:val").and_then(|x| ids.get(x)).cloned() {
                e.por_attr("w:val", &n);
            }
        }
    });

    let mut novos: Vec<(String, El)> = Vec::new();
    for n in 1..=5 {
        let (negrito, italico, caixa_alta) = destaque(n);
        let l = largura_do_indicativo(n);
        let mut extras = vec![
            el("w:keepNext", &[]),
            el("w:keepLines", &[]),
            el("w:numPr", &[]).com(vec![v("w:ilvl", &(n - 1).to_string()), v("w:numId", num_id)]),
            v("w:outlineLvl", &(n - 1).to_string()),
        ];
        if n == 1 {
            extras.extend(abre_pagina());
        }
        let antes = if n == 1 && tipo != TipoAbnt::Artigo { 0 } else { branco };
        let fmt = Formato { antes, depois: branco, esquerda: l, primeira: -(l as i32), alinhar: "left", negrito, italico, caixa_alta, ..base };
        novos.push((format!("#titulo{n}"), estilo(&format!("Heading{n}"), &format!("heading {n}"), fmt, extras)));
        let fmt = Formato { alinhar: "left", negrito, italico, caixa_alta, ..base };
        let tab = el("w:tabs", &[]).com(vec![el("w:tab", &[("w:val", "right"), ("w:leader", "dot"), ("w:pos", &MANCHA.to_string())])]);
        novos.push((format!("#sumario{n}"), estilo(&format!("TOC{n}"), &format!("toc {n}"), fmt, vec![tab])));
    }
    let nova = || std::iter::once(el("w:keepNext", &[])).chain(abre_pagina()).collect::<Vec<_>>();
    let sem = || Formato { antes: if tipo == TipoAbnt::Artigo { branco } else { 0 }, depois: branco, alinhar: "center", negrito: true, caixa_alta: true, ..base };
    let mut com_nivel = nova();
    com_nivel.push(v("w:outlineLvl", "0"));
    let menor = || Formato { linha: 240, corpo: 20, alinhar: "center", ..BASE };
    novos.extend([
        ("#legenda".into(), estilo("Caption", "caption", Formato { antes: 240, depois: 60, ..menor() }, vec![el("w:keepNext", &[])])),
        ("#nota".into(), estilo("FootnoteText", "footnote text", Formato { esquerda: 142, primeira: -142, alinhar: "both", ..menor() }, vec![])),
        (TEXTO.into(), estilo(TEXTO, "ABNT Texto", Formato { primeira: 709, ..base }, vec![])),
        (CITACAO.into(), estilo(CITACAO, "ABNT Citação longa", Formato { esquerda: 2268, antes: 240, depois: 240, alinhar: "both", ..menor() }, vec![])),
        (FONTE.into(), estilo(FONTE, "ABNT Fonte", Formato { antes: 60, depois: 240, ..menor() }, vec![])),
        (REFERENCIA.into(), estilo(REFERENCIA, "ABNT Referência", Formato { linha: 240, depois: 240, alinhar: "left", ..BASE }, vec![])),
        (TABELA.into(), estilo(TABELA, "ABNT Tabela", Formato { alinhar: "left", ..menor() }, vec![])),
        (FIGURA.into(), estilo(FIGURA, "ABNT Figura", Formato { linha: 240, alinhar: "center", ..BASE }, vec![el("w:keepNext", &[])])),
        (PRE.into(), estilo(PRE, "ABNT Título pré-textual", sem(), nova())),
        (SEM_NUM.into(), estilo(SEM_NUM, "ABNT Título sem número", sem(), com_nivel)),
    ]);
    for (marca, mut novo) in novos {
        let nome = novo.val("w:name").unwrap_or_default().to_lowercase();
        let velho = raiz.els_mut().find(|e| e.nome == "w:style" && e.attr("w:type") == Some("paragraph") && e.val("w:name").is_some_and(|n| n.to_lowercase() == nome));
        let id = match velho {
            Some(e) => {
                let id = e.attr("w:styleId").unwrap_or_default().to_string();
                novo.por_attr("w:styleId", &id);
                *e = novo;
                id
            }
            None => {
                let id = novo.attr("w:styleId").unwrap_or_default().to_string();
                raiz.filhos.push(No::El(novo));
                id
            }
        };
        ids.insert(marca, id);
    }
    ids
}

/// Numeração progressiva ligada aos títulos: "1.1 " seguido de um espaço,
/// sem ponto nem hífen (NBR 6024, 4.1). Devolve o numId.
fn numerar_titulos(raiz: &mut El, ids: &dyn Fn(usize) -> String) -> String {
    let maior = |r: &El, nome: &str, a: &str| r.els().filter(|e| e.nome == nome).filter_map(|e| e.attr(a)?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
    let abs = maior(raiz, "w:abstractNum", "w:abstractNumId").to_string();
    let num = maior(raiz, "w:num", "w:numId").to_string();
    let titulos: Vec<String> = (1..=5).map(ids).collect();
    // Listas antigas ligadas aos títulos perdem a ligação.
    raiz.cada(&mut |e| {
        if e.nome == "w:lvl" && e.val("w:pStyle").is_some_and(|s| titulos.iter().any(|t| t == s)) {
            e.tirar(&["w:pStyle"]);
        }
    });
    let mut a = el("w:abstractNum", &[("w:abstractNumId", &abs)]).com(vec![v("w:multiLevelType", "multilevel")]);
    for n in 1..=5 {
        let l = largura_do_indicativo(n).to_string();
        let marca = (1..=n).map(|k| format!("%{k}")).collect::<Vec<_>>().join(".");
        a.filhos.push(No::El(el("w:lvl", &[("w:ilvl", &(n - 1).to_string())]).com(vec![
            v("w:start", "1"),
            v("w:numFmt", "decimal"),
            v("w:pStyle", &titulos[n - 1]),
            v("w:suff", "space"),
            v("w:lvlText", &marca),
            v("w:lvlJc", "left"),
            el("w:pPr", &[]).com(vec![el("w:ind", &[("w:left", &l), ("w:hanging", &l)])]),
        ])));
    }
    // Todos os abstractNum vêm antes do primeiro num.
    let k = raiz.filhos.iter().position(|n| n.e("w:num") || n.e("w:numIdMacAtCleanup")).unwrap_or(raiz.filhos.len());
    raiz.filhos.insert(k, No::El(a));
    let k = raiz.filhos.iter().position(|n| n.e("w:numIdMacAtCleanup")).unwrap_or(raiz.filhos.len());
    raiz.filhos.insert(k, No::El(el("w:num", &[("w:numId", &num)]).com(vec![v("w:abstractNumId", &abs)])));
    num
}

// ---------------------------------------------------------------------------
// Seções (página, margens e paginação)
// ---------------------------------------------------------------------------

/// A4, margens 3/2 cm e número a 2 cm da borda superior (14724, 5.1 e 5.3).
fn pagina(s: &mut El) {
    let deitada = s.filho("w:pgSz").and_then(|p| p.attr("w:orient")) == Some("landscape");
    s.tirar(&["w:headerReference", "w:footerReference", "w:pgSz", "w:pgMar", "w:pgNumType", "w:titlePg", "w:pgBorders"]);
    let (l, a) = if deitada { ("16838", "11906") } else { ("11906", "16838") };
    let mut sz = el("w:pgSz", &[("w:w", l), ("w:h", a)]);
    if deitada {
        sz.por_attr("w:orient", "landscape");
    }
    let mar = el(
        "w:pgMar",
        &[("w:top", "1701"), ("w:right", "1134"), ("w:bottom", "1134"), ("w:left", "1701"), ("w:header", "1134"), ("w:footer", "709"), ("w:gutter", "0")],
    );
    let k = s.filhos.iter().rposition(|n| ["w:footnotePr", "w:endnotePr", "w:type"].iter().any(|x| n.e(x))).map_or(0, |k| k + 1);
    s.filhos.insert(k, No::El(mar));
    s.filhos.insert(k, No::El(sz));
}

fn secoes(e: &mut El, f: &mut dyn FnMut(&mut El)) {
    for x in e.els_mut() {
        if x.nome == "w:sectPr" {
            f(x)
        } else if matches!(x.nome.as_str(), "w:p" | "w:pPr" | "w:sdt" | "w:sdtContent") {
            secoes(x, f)
        }
    }
}

fn por_cabecalho(s: &mut El, rid: &str) {
    s.filhos.insert(0, No::El(el("w:headerReference", &[("w:type", "default"), ("r:id", rid)])));
}

/// Termina a seção pré-textual (sem número) antes do bloco `k`, o primeiro
/// título do texto.
fn separar_secao(corpo: &mut El, k: usize) {
    if k == 0 {
        return;
    }
    let ja = corpo.filhos[k - 1].el().is_some_and(|e| e.nome == "w:p" && e.filho("w:pPr").is_some_and(|p| p.filho("w:sectPr").is_some()));
    if ja {
        return;
    }
    let nova = El::novo("w:sectPr", &[]).com(vec![v("w:type", "nextPage")]);
    match corpo.filhos[k - 1].el_mut().filter(|e| e.nome == "w:p") {
        Some(p) => {
            if p.filho("w:pPr").is_none() {
                p.filhos.insert(0, No::El(el("w:pPr", &[])));
            }
            let ppr = p.filho_mut("w:pPr").unwrap();
            let fim = ppr.filhos.iter().position(|n| n.e("w:pPrChange")).unwrap_or(ppr.filhos.len());
            ppr.filhos.insert(fim, No::El(nova));
        }
        None => corpo.filhos.insert(k, No::El(el("w:p", &[]).com(vec![el("w:pPr", &[]).com(vec![nova])]))),
    }
}

// ---------------------------------------------------------------------------
// Conversão
// ---------------------------------------------------------------------------

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const RID_VAZIO: &str = "rIdW2Tvazio";
const RID_NUMERO: &str = "rIdW2Tnumero";

/// Caminho livre para a saída: nunca grava por cima do original nem de uma
/// saída anterior, que a pessoa pode ter editado.
fn destino(entrada: &Path, pasta: Option<&Path>) -> PathBuf {
    let nome = entrada.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let pasta = pasta.map(Path::to_path_buf).unwrap_or_else(|| entrada.parent().unwrap_or(Path::new("")).to_path_buf());
    (1..)
        .map(|k| pasta.join(if k == 1 { format!("{nome}-abnt.docx") } else { format!("{nome}-abnt-{k}.docx") }))
        .find(|p| !p.exists())
        .unwrap()
}

/// Gera um .docx novo, com a formatação da ABNT; o original não é alterado.
/// A cópia formatada, ainda não gravada.
struct Formatado {
    original: zip::ZipArchive<std::fs::File>,
    partes: HashMap<&'static str, String>,
    /// Sobre o trabalho (vale também para o PDF).
    trabalho: Vec<Achado>,
    /// Sobre este arquivo.
    arquivo: Vec<Achado>,
}

/// Confere o texto do Word, sem gravar nada.
pub fn conferir(entrada: &Path, tipo: TipoAbnt) -> Result<Vec<Achado>> {
    Ok(formatar(entrada, "Times New Roman", tipo)?.trabalho)
}

fn formatar(entrada: &Path, fonte: &str, tipo: TipoAbnt) -> Result<Formatado> {
    let arquivo = std::fs::File::open(entrada).with_context(|| format!("arquivo não encontrado: {}", entrada.display()))?;
    let mut z = zip::ZipArchive::new(arquivo).context("o arquivo não é um .docx válido")?;
    let mut ler = |nome: &str| -> Result<Option<String>> {
        let Ok(mut f) = z.by_name(nome) else { return Ok(None) };
        let mut s = String::new();
        f.read_to_string(&mut s)?;
        Ok(Some(s))
    };
    let mut partes: HashMap<&'static str, String> = HashMap::new();
    let mut trabalho = Vec::new();

    let mut doc = xml::ler(&ler("word/document.xml")?.context("o arquivo não é um .docx válido")?)?;
    let mut estilos_xml = xml::ler(&ler("word/styles.xml")?.unwrap_or_else(|| format!("{DECL}<w:styles {NS}></w:styles>")))?;
    let mut est = estilos_xml.filho("w:styles").map(Estilos::ler).unwrap_or_default();

    let numbering = ler("word/numbering.xml")?;
    let sem_numbering = numbering.is_none();
    let mut numeracao_xml = xml::ler(&numbering.unwrap_or_else(|| format!("{DECL}<w:numbering {NS}></w:numbering>")))?;
    let id_titulo = |n: usize| {
        let nome = format!("heading {n}");
        est.por_id
            .iter()
            .find(|(_, e)| e.attr("w:type") == Some("paragraph") && e.val("w:name").is_some_and(|x| x.to_lowercase() == nome))
            .map_or(format!("Heading{n}"), |(id, _)| id.clone())
    };
    let num_id = numerar_titulos(numeracao_xml.filho_mut("w:numbering").context("numbering.xml malformado")?, &id_titulo);
    let ids = refazer_estilos(estilos_xml.filho_mut("w:styles").context("styles.xml malformado")?, fonte, &num_id, tipo);

    let corpo = doc.filho_mut("w:document").and_then(|d| d.filho_mut("w:body")).context("document.xml sem corpo")?;
    if corpo.tem("w:ins") || corpo.tem("w:del") {
        trabalho.push(Achado::novo(Nivel::Corrigir, "Há alterações controladas pendentes no Word; aceite ou rejeite antes da entrega."));
    }

    // Capa e folha de rosto feitas à mão: até a última linha de ano do topo.
    let blocos = std::mem::take(&mut corpo.filhos);
    let textos: Vec<String> = blocos.iter().map(|n| n.el().filter(|e| e.nome == "w:p").map(texto).unwrap_or_default().trim().to_string()).collect();
    let especial = textos.iter().position(|t| sem_numero(t).is_some()).unwrap_or(textos.len());
    let linhas: Vec<String> = textos
        .iter()
        .flat_map(|t| t.lines())
        .map(|l| l.trim_start_matches(|c: char| !c.is_alphabetic()).trim_end().to_lowercase())
        .filter(|l| !l.is_empty())
        .collect();
    let topo = &textos[..especial.min(90)];
    let instituicao = topo.iter().position(|t| ["universidade", "faculdade", "centro universitário", "instituto federal"].iter().any(|i| t.to_lowercase().starts_with(i)));
    let anos: Vec<usize> = (0..topo.len()).filter(|&i| instituicao.is_some_and(|k| k < i) && ano_da_linha(&topo[i]).is_some()).collect();
    let fim_capa = anos.last().map_or(0, |i| i + 1);
    let mut no_sumario = false;
    est.sumario = blocos
        .iter()
        .zip(&textos)
        .filter(|(n, t)| {
            // As listas de figuras e tabelas têm a mesma cara, mas não são títulos.
            match chave(t).as_str() {
                "sumário" | "sumario" | "índice" | "indice" => no_sumario = true,
                _ if RE_LISTA.is_match(t) => no_sumario = false,
                _ => {}
            }
            no_sumario || n.el().is_some_and(|e| est.nome(e).starts_with("toc "))
        })
        .filter(|(n, t)| linha_de_sumario(t) && t.split_whitespace().count() <= 25 && n.el().is_some_and(|e| est.nome(e).starts_with("toc ") || t.contains("...") || t.contains('…') || texto(e).contains('\t')))
        .map(|(_, t)| chave(t))
        .filter(|c| c.len() >= 5)
        .collect();
    let total: usize = textos.iter().map(String::len).sum();
    let mut soma = 0;
    let pre = textos.iter().position(|t| {
        soma += t.len();
        soma * 5 < total * 2 && sem_numero(t) == Some(true)
    });
    let titulo_normal = |n: &No, sem_estilos: bool| n.el().is_some_and(|e| e.nome == "w:p" && matches!(tipo_do_bloco(e, &est, sem_estilos), Tipo::Titulo(_)));
    let sem_estilos = !blocos[fim_capa..].iter().any(|n| n.el().is_some_and(|e| e.nome == "w:p" && nivel_do_estilo(&est.nome(e)).is_some() && !texto(e).trim().is_empty() && sem_numero(&texto(e)).is_none()));
    let toc = |n: &No| n.el().is_some_and(|e| e.nome == "w:sdt" && e.algum(&|x| x.nome == "w:instrText"));
    let inicio = (fim_capa..blocos.len())
        .find(|&i| toc(&blocos[i]) || pre.is_none() && titulo_normal(&blocos[i], sem_estilos) || pre == Some(i))
        .unwrap_or(fim_capa);

    let mut frente = blocos;
    let mut resto = frente.split_off(inicio);
    // Na frente, só a fonte: a disposição da página é a do autor.
    for e in frente.iter_mut().filter_map(No::el_mut) {
        limpar_trechos(e, false);
    }
    let final_ = resto.iter().rposition(|n| n.e("w:sectPr")).map(|k| resto.remove(k));
    let mut s = Estado::default();
    let resto = formatar_lista(resto, &est, sem_estilos, &mut s);
    corpo.filhos = frente;
    corpo.filhos.extend(resto);
    corpo.filhos.push(final_.unwrap_or_else(|| No::El(el("w:sectPr", &[]))));

    // Primeira página do texto: a numeração aparece a partir dela.
    let marca1 = "#titulo";
    let primeiro = corpo.filhos.iter().position(|n| n.el().and_then(|e| e.filho("w:pPr")).and_then(|p| p.val("w:pStyle")).is_some_and(|x| x.starts_with(marca1)));
    if let Some(k) = primeiro.filter(|_| tipo != TipoAbnt::Artigo) {
        separar_secao(corpo, k);
    }
    secoes(corpo, &mut pagina);
    let mut quantas_antes = 0;
    let primeiro = corpo.filhos.iter().position(|n| n.el().and_then(|e| e.filho("w:pPr")).and_then(|p| p.val("w:pStyle")).is_some_and(|x| x.starts_with(marca1)));
    if let Some(k) = primeiro.filter(|_| tipo != TipoAbnt::Artigo) {
        let mut antes = El { filhos: corpo.filhos[..k].to_vec(), ..Default::default() };
        secoes(&mut antes, &mut |_| quantas_antes += 1);
    }
    // A capa não é contada (14724, 5.3): com capa e folha de rosto, ela é a página 0.
    let capa = anos.len() >= 2;
    let mut k = 0;
    secoes(corpo, &mut |sec| {
        if k == 0 && quantas_antes > 0 {
            por_cabecalho(sec, RID_VAZIO);
            if capa {
                let p = sec.filhos.iter().position(|n| n.e("w:pgMar")).map_or(sec.filhos.len(), |p| p + 1);
                sec.filhos.insert(p, No::El(el("w:pgNumType", &[("w:start", "0")])));
            }
        }
        if k == quantas_antes {
            por_cabecalho(sec, RID_NUMERO);
            if k > 0 {
                sec.tirar(&["w:type"]); // padrão: próxima página
            }
        }
        k += 1;
    });
    // Marcas → ids dos estilos deste documento.
    corpo.cada(&mut |e| {
        if e.nome == "w:pPr" {
            e.tirar(&["w:outlineLvl"]);
        }
        if e.nome == "w:pStyle" {
            if let Some(id) = e.attr("w:val").and_then(|x| ids.get(x)).cloned() {
                e.por_attr("w:val", &id);
            }
        }
    });
    partes.insert("word/document.xml", doc.texto_xml());
    partes.insert("word/styles.xml", estilos_xml.texto_xml());
    partes.insert("word/numbering.xml", numeracao_xml.texto_xml());

    for nome in ["word/footnotes.xml", "word/endnotes.xml"] {
        let Some(t) = ler(nome)? else { continue };
        let mut notas = xml::ler(&t)?;
        notas.cada(&mut |n| {
            if matches!(n.nome.as_str(), "w:footnote" | "w:endnote") && n.attr("w:type").is_none() {
                guardar(n, false, &mut s.lido);
                for p in n.els_mut().filter(|e| e.nome == "w:p") {
                    limpar_trechos(p, false);
                    dar_estilo(p, &ids["#nota"], &["w:numPr"], vec![]);
                }
            }
        });
        partes.insert(nome, notas.texto_xml());
    }

    if let Some(t) = ler("word/settings.xml")? {
        let mut c = xml::ler(&t)?;
        if let Some(r) = c.filho_mut("w:settings") {
            // O Word refaz sumário e listas ao abrir; frente e verso exigiria margens espelhadas.
            r.tirar(&["w:updateFields", "w:evenAndOddHeaders", "w:mirrorMargins"]);
            const DEPOIS: [&str; 8] = ["w:hdrShapeDefaults", "w:footnotePr", "w:endnotePr", "w:compat", "w:docVars", "w:rsids", "m:mathPr", "w:themeFontLang"];
            let k = r.filhos.iter().position(|n| DEPOIS.iter().any(|d| n.e(d))).unwrap_or(r.filhos.len());
            r.filhos.insert(k, No::El(v("w:updateFields", "true")));
        }
        partes.insert("word/settings.xml", c.texto_xml());
    }

    // "Marcado como final" no original: a cópia é para continuar editando.
    if let Some(t) = ler("docProps/custom.xml")?.filter(|t| t.contains("_MarkAsFinal")) {
        let re = Regex::new(r#"(?s)<property [^>]*name="_MarkAsFinal".*?</property>"#).unwrap();
        partes.insert("docProps/custom.xml", re.replace(&t, "").into_owned());
    }

    let cab = |miolo: &str| format!("{DECL}<w:hdr {NS}><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/><w:ind w:firstLine=\"0\"/><w:jc w:val=\"right\"/></w:pPr>{miolo}</w:p></w:hdr>");
    let r10 = |x: &str| format!("<w:r><w:rPr><w:sz w:val=\"20\"/></w:rPr>{x}</w:r>");
    partes.insert("word/headerW2T0.xml", cab(""));
    partes.insert(
        "word/headerW2T1.xml",
        cab(&[r10("<w:fldChar w:fldCharType=\"begin\"/>"), r10("<w:instrText xml:space=\"preserve\"> PAGE </w:instrText>"), r10("<w:fldChar w:fldCharType=\"separate\"/>"), r10("<w:t>1</w:t>"), r10("<w:fldChar w:fldCharType=\"end\"/>")].concat()),
    );
    let tipo_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mime = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let mut rels = format!("<Relationship Id=\"{RID_VAZIO}\" Type=\"{tipo_rel}/header\" Target=\"headerW2T0.xml\"/><Relationship Id=\"{RID_NUMERO}\" Type=\"{tipo_rel}/header\" Target=\"headerW2T1.xml\"/>");
    let mut tipos: String = (0..2).map(|i| format!("<Override PartName=\"/word/headerW2T{i}.xml\" ContentType=\"{mime}.header+xml\"/>")).collect();
    if sem_numbering {
        rels.push_str(&format!("<Relationship Id=\"rIdW2Tnumeracao\" Type=\"{tipo_rel}/numbering\" Target=\"numbering.xml\"/>"));
        tipos.push_str(&format!("<Override PartName=\"/word/numbering.xml\" ContentType=\"{mime}.numbering+xml\"/>"));
    }
    let r = ler("word/_rels/document.xml.rels")?.context(".docx sem relações")?;
    partes.insert("word/_rels/document.xml.rels", r.replace("</Relationships>", &format!("{rels}</Relationships>")));
    let c = ler("[Content_Types].xml")?.context(".docx sem tipos de conteúdo")?;
    partes.insert("[Content_Types].xml", c.replace("</Types>", &format!("{tipos}</Types>")));

    trabalho.extend(relatorio::conferir(std::mem::take(&mut s.lido), &linhas, tipo));
    if !s.sem_fonte.is_empty() {
        trabalho.push(Achado::com(Nivel::Corrigir, format!("{} ilustração(ões) ou tabela(s) sem \"Fonte:\" abaixo (NBR 14724, 5.8 e 5.9). Se for de autoria própria, escreva isso na fonte.", s.sem_fonte.len()), std::mem::take(&mut s.sem_fonte)));
    }
    use Nivel::*;
    let mut arquivo = vec![Achado::novo(Conferir, "Ao abrir, o Word pergunta se deve atualizar o sumário e as listas: responda Sim e, se ele der a escolha, marque \"Atualizar a tabela inteira\" (só os números de página não basta).")];
    if !s.achou_texto {
        arquivo.push(Achado::novo(Corrigir, "Nenhum título de seção foi reconhecido: a numeração de seções e de páginas não pôde ser feita. Use os estilos \"Título 1\", \"Título 2\"... no Word e converta de novo."));
    } else if sem_estilos {
        arquivo.push(Achado::novo(Conferir, "O Word não usa estilos de título; linhas curtas em negrito ou numeradas viraram títulos."));
    }
    if !s.trocados.is_empty() {
        arquivo.push(Achado::com(Conferir, format!("{} título(s) mudaram de número. Acerte as menções a seções no texto.", s.trocados.len()), std::mem::take(&mut s.trocados)));
    }
    if s.listas_a_mao > 0 {
        arquivo.push(Achado::novo(Conferir, format!("{} linha(s) de sumário ou de listas foram digitadas à mão: os números de página não se atualizam sozinhos. Troque pelo sumário automático do Word.", s.listas_a_mao)));
    }
    if s.flutuantes > 0 {
        arquivo.push(Achado::novo(Conferir, format!("{} parágrafo(s) têm desenho ou caixa de texto flutuante, que pode ter saído do lugar com as novas margens.", s.flutuantes)));
    }
    if inicio > 0 {
        arquivo.push(Achado::novo(Conferir, "Capa, folha de rosto e o que vem antes do primeiro título só tiveram a fonte e as margens ajustadas; veja a disposição."));
    }
    arquivo.push(Achado::novo(Conferir, "As referências ficaram com o texto original: só o espaçamento e o alinhamento seguem a NBR 6023."));
    arquivo.push(Achado::novo(Feito, format!("Formatados: {} título(s), {} citação(ões) longa(s), {} legenda(s), {} tabela(s) no padrão do IBGE.", s.titulos, s.citacoes, s.legendas, s.ibge)));
    Ok(Formatado { original: z, partes, trabalho, arquivo })
}

pub fn converter_word(entrada: &Path, pasta: Option<&Path>, fonte: &str, tipo: TipoAbnt) -> Result<ResultadoWord> {
    let Formatado { original: mut z, mut partes, mut trabalho, arquivo } = formatar(entrada, fonte, tipo)?;
    let docx = destino(entrada, pasta);
    if let Some(p) = docx.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(p)?;
    }
    let mut saida = zip::ZipWriter::new(std::fs::File::create_new(&docx)?);
    let opcoes = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..z.len() {
        let f = z.by_index_raw(i)?;
        match partes.remove(f.name()) {
            Some(t) => {
                let nome = f.name().to_string();
                saida.start_file(nome, opcoes)?;
                saida.write_all(t.as_bytes())?;
            }
            None => saida.raw_copy_file(f)?,
        }
    }
    for (nome, t) in partes {
        saida.start_file(nome, opcoes)?;
        saida.write_all(t.as_bytes())?;
    }
    saida.finish()?;

    trabalho.extend(arquivo);
    Ok(ResultadoWord { docx, relatorio: relatorio::ordenar(trabalho) })
}

//! Referências do Word → arquivo `.bib` formatado pelo abntyp (NBR 6023).
//!
//! No Word as referências são texto digitado à mão. Aqui cada parágrafo é
//! analisado pelos sinais que a própria NBR 6023 impõe:
//!
//! - autoria no começo: `SOBRENOME, Prenome; SOBRENOME, Prenome.` ou uma
//!   entidade em maiúsculas (`BRASIL.`);
//! - o trecho em **negrito** é o título (livro, tese, site) ou, quando há
//!   texto entre a autoria e o negrito, o periódico (artigo);
//! - o resto tem forma conhecida: `Local: Editora, ano`, `v. 1, n. 2, p. 3-4`,
//!   `Trabalho de Conclusão de Curso (...) – Instituição, Local, ano`,
//!   `Disponível em: ... Acesso em: ...`.
//!
//! Só vira entrada `.bib` o que for reconhecido com segurança; o resto continua
//! como texto, na mesma posição da lista, e o usuário recebe um aviso.
//!
//! Também liga as citações do texto às entradas: `(Santos, 2024, p. 11)` vira
//! `#cite(<santos2024>, supplement: [p. 11])` e `Rocha (2009, p. 205)` vira
//! `#pag(<rocha2009>, "205")`, quando autoria e ano batem com uma única entrada.

use crate::ast;
use crate::caixa;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Marcas privadas que delimitam o negrito dentro do texto da referência.
const NI: char = '\u{E000}';
const NF: char = '\u{E001}';

/// Um item da lista de referências, na ordem do Word.
pub enum Item {
    /// Entrada do `.bib` (chave).
    Chave(String),
    /// Referência não reconhecida: o parágrafo original.
    Texto(Value),
}

/// Dados de uma entrada usados para ligar as citações do texto.
#[derive(Debug, Clone)]
pub struct Entrada {
    pub chave: String,
    /// Sobrenomes normalizados (minúsculas, sem acento), na ordem.
    pub sobrenomes: Vec<String>,
    pub et_al: bool,
    pub ano: String,
    /// Começo do texto do Word (para as observações).
    pub original: String,
}

#[derive(Default)]
pub struct Referencias {
    pub bib: String,
    pub itens: Vec<Item>,
    pub entradas: Vec<Entrada>,
    /// Início das referências que ficaram como texto (para o aviso).
    pub manuais: Vec<String>,
    /// Texto normalizado das referências manuais (para conferir citações).
    pub textos_manuais: Vec<String>,
}

/// Analisa os blocos da seção de referências.
pub fn converter(blocos: &[Value]) -> Referencias {
    let mut r = Referencias { bib: String::new(), itens: Vec::new(), entradas: Vec::new(), manuais: Vec::new(), textos_manuais: Vec::new() };
    let mut usadas: HashMap<String, usize> = HashMap::new();
    for (bloco, bruta) in juntar(blocos) {
        let analisada = bruta.as_ref().and_then(analisar);
        match analisada {
            Some(mut e) => {
                let base = format!("{}{}", chave_de(e.sobrenomes.first().map(String::as_str).unwrap_or("ref")), chave_de(&e.ano));
                let n = usadas.entry(base.clone()).or_insert(0);
                *n += 1;
                let chave = if *n == 1 { base } else { format!("{base}-{}", n) };
                r.bib += &e.bib(&chave);
                r.itens.push(Item::Chave(chave.clone()));
                let original = resumo_ref(&ast::block_text(&bloco));
                r.entradas.push(Entrada { chave, sobrenomes: e.sobrenomes.clone(), et_al: e.et_al, ano: std::mem::take(&mut e.ano), original });
            }
            None => {
                let t = ast::block_text(&bloco);
                if t.trim().is_empty() {
                    continue;
                }
                r.textos_manuais.push(dobrar(&t));
                r.manuais.push(t.chars().take(60).collect::<String>().trim().to_string());
                r.itens.push(Item::Texto(dois_pontos(bloco)));
            }
        }
    }
    r
}

/// Até 90 caracteres da referência, para as observações.
pub fn resumo_ref(t: &str) -> String {
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 90 {
        t.chars().take(90).collect::<String>() + "…"
    } else {
        t
    }
}

/// Referência que fica como texto: "Acesso em 16 jul." e "Disponível em
/// http" ganham os dois-pontos da NBR 6023 (7.5.1 e 7.5.2).
fn dois_pontos(mut bloco: Value) -> Value {
    if let Some(Value::Array(inl)) = bloco.get_mut("c") {
        for k in 2..inl.len() {
            let anterior = ast::content(&inl[k - 2]).as_str().unwrap_or("").to_string();
            let seguinte = inl.get(k + 2).map(|x| ast::inlines_text(&Value::Array(vec![x.clone()]))).unwrap_or_default();
            let antes_ok = matches!(anterior.as_str(), "Acesso" | "acesso" | "Disponível" | "disponível");
            let depois_ok = seguinte.starts_with(|c: char| c.is_ascii_digit()) || seguinte.starts_with("http") || ast::tag(inl.get(k + 2).unwrap_or(&Value::Null)) == "Link";
            if antes_ok && depois_ok && ast::tag(&inl[k]) == "Str" && ast::content(&inl[k]).as_str() == Some("em") {
                inl[k] = json!({"t": "Str", "c": "em:"});
            }
        }
    }
    bloco
}

// ---------------------------------------------------------------------------
// Texto bruto: parágrafo → texto com marcas de negrito e URL dos links
// ---------------------------------------------------------------------------

struct Bruta {
    texto: String,
    links: Vec<String>,
    /// Tipo de inline usado como destaque do título ("Strong" ou "Emph").
    destaque: &'static str,
}

/// Junta "Disponível em:" com o parágrafo seguinte quando o Word quebrou a
/// linha antes do link, e transforma cada parágrafo em texto bruto.
fn juntar(blocos: &[Value]) -> Vec<(Value, Option<Bruta>)> {
    let mut out: Vec<(Value, Option<Bruta>)> = Vec::new();
    for b in blocos {
        let Some(inl) = ast::para_inlines(b) else {
            out.push((b.clone(), None));
            continue;
        };
        if let Some((ultimo, Some(br))) = out.last_mut() {
            let fim = br.texto.trim_end().to_lowercase();
            if fim.ends_with("disponível em:") || fim.ends_with("disponivel em:") {
                let mut juntos = ast::para_inlines(ultimo).cloned().unwrap_or_default();
                juntos.push(json!({"t": "Space"}));
                juntos.extend(inl.iter().cloned());
                *ultimo = ast::para(juntos);
                let novo = bruta(ast::para_inlines(ultimo).unwrap());
                *br = novo;
                continue;
            }
        }
        out.push((b.clone(), Some(bruta(inl))));
    }
    out
}

fn bruta(inlines: &[Value]) -> Bruta {
    // Sem negrito, o destaque do título pode estar em itálico.
    let tem_negrito = serde_json::to_string(inlines).is_ok_and(|s| s.contains("\"t\":\"Strong\""));
    let mut b = Bruta { texto: String::new(), links: Vec::new(), destaque: if tem_negrito { "Strong" } else { "Emph" } };
    for i in inlines {
        percorrer(i, &mut b, false);
    }
    b
}

fn percorrer(i: &Value, b: &mut Bruta, em_negrito: bool) {
    let filhos = |v: &Value| -> Vec<Value> { v.as_array().cloned().unwrap_or_default() };
    match ast::tag(i) {
        "Str" => b.texto.push_str(ast::content(i).as_str().unwrap_or("")),
        "Space" | "SoftBreak" | "LineBreak" => b.texto.push(' '),
        x if x == b.destaque => {
            if !em_negrito {
                b.texto.push(NI);
            }
            for x in filhos(ast::content(i)) {
                percorrer(&x, b, true);
            }
            if !em_negrito {
                b.texto.push(NF);
            }
        }
        "Strong" | "Emph" | "Underline" | "Strikeout" | "SmallCaps" | "Superscript" | "Subscript" => {
            for x in filhos(ast::content(i)) {
                percorrer(&x, b, em_negrito);
            }
        }
        "Span" => {
            for x in filhos(&ast::content(i)[1]) {
                percorrer(&x, b, em_negrito);
            }
        }
        "Link" => {
            if let Some(u) = ast::content(i)[2][0].as_str() {
                b.links.push(u.to_string());
            }
            for x in filhos(&ast::content(i)[1]) {
                percorrer(&x, b, em_negrito);
            }
        }
        "Quoted" => {
            b.texto.push('"');
            for x in filhos(&ast::content(i)[1]) {
                percorrer(&x, b, em_negrito);
            }
            b.texto.push('"');
        }
        "Code" | "Math" => b.texto.push_str(ast::content(i)[1].as_str().unwrap_or("")),
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Análise
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Analisada {
    tipo: &'static str,
    campos: Vec<(&'static str, String)>,
    autores_bib: String,
    sobrenomes: Vec<String>,
    et_al: bool,
    ano: String,
}

impl Analisada {
    fn bib(&self, chave: &str) -> String {
        let mut s = format!("@{}{{{chave},\n", self.tipo);
        if !self.autores_bib.is_empty() {
            s += &format!("  author = {{{}}},\n", self.autores_bib);
        }
        for (k, v) in &self.campos {
            s += &format!("  {k} = {{{}}},\n", valor_bib(v));
        }
        s + "}\n\n"
    }
    fn campo(&mut self, k: &'static str, v: impl Into<String>) {
        let v = v.into();
        let v = v.trim().trim_end_matches([',', ';']).trim();
        if !v.is_empty() {
            self.campos.push((k, v.to_string()));
        }
    }
}

fn valor_bib(v: &str) -> String {
    v.replace(['{', '}'], "")
}

macro_rules! re {
    ($nome:ident, $p:expr) => {
        static $nome: LazyLock<Regex> = LazyLock::new(|| Regex::new($p).unwrap());
    };
}

re!(RE_ESPACOS, r"\s+");
re!(RE_E_AUTOR, r"\s+[eE]\s+(\p{Lu}{2,}[\p{Lu}\- ]*,)");
re!(RE_E_AUTOR_INICIO, r"^[eE]\s+\p{Lu}{2,}[\p{Lu}\- ]*,");
re!(RE_ANTES_PONT, r" ([,.;:])");
re!(RE_DISPONIVEL, r"(?i)\s*dispon[ií]vel\s+em\s*:?\s*(\S*)");
re!(RE_ACESSO, r"(?i)\s*acesso\s+em\s*:?\s*(\d{1,2})º?\s*(?:de\s+)?([a-zç]{3,9})\.?\s*(?:de\s+)?(\d{4})\.?");
re!(RE_DOI, r"(?i)\s*doi\s*:\s*(?:https?://(?:dx\.)?doi\.org/)?(10\.\S+?)\.?(?:\s|$)");
re!(RE_URL, r"https?://\S+");
re!(RE_ANO, r"\b(1[5-9]\d\d|20\d\d)\b");
re!(RE_LIVRO, r"^(?:(\d+(?:st|nd|rd|th)?)\s*(?:ª|º|a)?\s*\.?\s*ed\.\s*)?(?:\[?([^:\[\]]+?)\]?\s*:\s*([^,]+?)\s*,\s*)?(?:\[?c?\]?)?(\d{4})\.?(?:\s*(\d+)\s*p\.)?\s*$");
re!(RE_TESE, r"(?i)(trabalho de conclus[ãa]o de curso|disserta[çc][ãa]o|tese|monografia)");
re!(RE_PAGINAS_F, r"(?i)\b(\d+)\s*f\b\.?");
re!(RE_DATA, r"(?i)^(?:(\d{1,2})\s+(?:de\s+)?)?(?:([a-zç]{3,9})\.?(?:\s*/\s*([a-zç]{3,9})\.?)?\s+(?:de\s+)?)?(\d{4})$");
re!(RE_VOL, r"(?i)^v\.\s*(\S+)$");
re!(RE_NUM, r"(?i)^n\.\s*(\S+)$");
re!(RE_PAG, r"(?i)^p\.\s*(\S+)$");
re!(RE_VNP, r",\s*[vnp]\.\s*\S");
re!(RE_SEM_LOCAL, r"(?i)^\[?s\.\s*l\.\]?$");
re!(RE_EVENTO, r"^(.+?),\s*(\d+)\.?,\s*(\d{4}),\s*([^.]+?)\.\s*\u{E000}\s*(Anais|Proceedings|Resumos|Atas)\s*\u{E001}\s*(?:\[\s*\.\s*\.\s*\.\s*\])?\.?\s*(?:([^:]+?)\s*:\s*([^,]+?)\s*,\s*)?(\d{4})\.?(?:\s*p\.\s*(\S+?)\.?)?$");
re!(RE_CAPITULO, r"^(.+?)\s*\((?:org|orgs|ed|eds|coord|coords)\.?\)\.?\s*\u{E000}(.+?)\u{E001}\s*\.?\s*([^:]+?)\s*:\s*([^,]+?)\s*,\s*(\d{4})\.?(?:\s*p\.\s*(\S+?)\.?)?$");

/// Normaliza espaços e pontuação e põe a pontuação final do negrito do lado
/// de fora ("**Título.**" → "**Título**.").
fn limpar(t: &str) -> String {
    let mut t = RE_ESPACOS.replace_all(t.trim(), " ").into_owned();
    t = t.replace(&format!("{NI} "), &format!(" {NI}")).replace(&format!(" {NF}"), &format!("{NF} "));
    for p in ['.', ',', ':', ';'] {
        t = t.replace(&format!("{p}{NF}"), &format!("{NF}{p}"));
    }
    // marcas vazias ou só com pontuação ("Acesso em**:**")
    let vazio = Regex::new(&format!("{NI}([^{NF}A-Za-zÀ-ÿ0-9]*){NF}")).unwrap();
    t = vazio.replace_all(&t, "$1").into_owned();
    t = RE_ESPACOS.replace_all(&t, " ").into_owned();
    RE_ANTES_PONT.replace_all(&t, "$1").trim().to_string()
}

fn sem_marcas(t: &str) -> String {
    t.replace([NI, NF], "")
}

fn mes_numero(m: &str) -> Option<u32> {
    let m = m.to_lowercase();
    let p: String = m.chars().take(3).collect();
    let meses = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
    meses.iter().position(|x| *x == p).map(|i| i as u32 + 1)
}

/// Minúsculas sem acento, para comparar nomes.
pub fn dobrar(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

fn chave_de(s: &str) -> String {
    dobrar(s).chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

enum Autor {
    Pessoa { sobrenome: String, prenomes: String },
    Entidade(String),
}

const PARTICULAS: &[&str] = &["da", "de", "do", "das", "dos", "e", "d'", "del", "della", "di", "van", "von", "la", "le"];

/// Tenta ler uma lista de autores ("SILVA, João; SOUZA, M. A. et al").
fn ler_autores(t: &str) -> Option<(Vec<Autor>, bool)> {
    let mut t = t.trim().trim_end_matches('.').trim().to_string();
    let mut et_al = false;
    for sufixo in [" et al", " et. al", " et al.", " et. al."] {
        if t.to_lowercase().ends_with(sufixo) {
            t.truncate(t.len() - sufixo.len());
            et_al = true;
            break;
        }
    }
    if t.is_empty() || t.contains(NI) || t.contains(NF) {
        return None;
    }
    // "ARAÚJO, M. S. T. e ABIB, M. L.": autores se separam por ";" (NBR 6023 8.1.1.1).
    let t = RE_E_AUTOR.replace_all(&t, "; $1").into_owned();
    let segs: Vec<&str> = t.split(';').map(str::trim).collect();
    let mut autores = Vec::new();
    for seg in &segs {
        if let Some((sob, pre)) = seg.split_once(',') {
            let sob = sob.trim();
            let pre = pre.trim().trim_end_matches('.');
            let letras: String = sob.chars().filter(|c| c.is_alphabetic()).collect();
            if letras.chars().count() < 2 || !caixa::toda_maiuscula(sob) {
                return None;
            }
            let palavras: Vec<&str> = pre.split_whitespace().collect();
            if palavras.is_empty() || palavras.len() > 8 {
                return None;
            }
            let ok = palavras.iter().all(|w| {
                let primeira = w.chars().next().unwrap();
                PARTICULAS.contains(&w.to_lowercase().as_str()) || primeira.is_uppercase()
            });
            if !ok {
                return None;
            }
            autores.push(Autor::Pessoa { sobrenome: sob.to_string(), prenomes: iniciais(pre) });
        } else {
            // Entidade: só uma, toda em maiúsculas ("BRASIL", "UNESCO").
            if segs.len() != 1 || !caixa::toda_maiuscula(seg) || seg.chars().filter(|c| c.is_alphabetic()).count() < 2 {
                return None;
            }
            autores.push(Autor::Entidade(seg.to_string()));
        }
    }
    Some((autores, et_al))
}

/// Prenomes abreviados como na NBR 6023 (8.1.1): cada inicial com ponto e
/// separada por espaço ("S.M" → "S. M.", "T" → "T."). Sem o ponto o CSL
/// escreve "T. ;".
fn iniciais(pre: &str) -> String {
    pre.split_whitespace()
        .map(|w| {
            let partes: Vec<&str> = w.split('.').filter(|p| !p.is_empty()).collect();
            let todas_iniciais = !partes.is_empty() && partes.iter().all(|p| p.chars().count() == 1 && p.chars().all(char::is_uppercase));
            if todas_iniciais {
                partes.iter().map(|p| format!("{p}.")).collect::<Vec<_>>().join(" ")
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

const SUBORDINADOS: &[&str] = &[
    "ministério", "secretaria", "conselho", "departamento", "instituto", "coordenação", "fundação", "diretoria",
    "superintendência", "câmara", "senado", "presidência", "assembleia", "tribunal", "agência", "comissão",
    "prefeitura", "governo", "procuradoria", "universidade", "faculdade", "escola",
];

/// "BRASIL, Ministério da Educação, Secretaria X. **Título**": os níveis da
/// hierarquia se separam por ponto (NBR 6023 8.1.2).
fn hierarquia_com_pontos(t: &str) -> String {
    let Some(v) = t.find(", ") else { return t.to_string() };
    let entidade = &t[..v];
    let resto = &t[v + 2..];
    let r = resto.to_lowercase();
    if !caixa::toda_maiuscula(entidade) || entidade.contains('.') || !SUBORDINADOS.iter().any(|s| r.starts_with(s)) {
        return t.to_string();
    }
    // Até o fim da hierarquia: o primeiro ". " ou o título em negrito.
    let fim = [resto.find(". "), resto.find(NI)].into_iter().flatten().min().unwrap_or(resto.len());
    format!("{entidade}. {}{}", resto[..fim].replace(", ", ". "), &resto[fim..])
}

/// Separa a autoria do resto. Devolve (autores, et al., resto).
fn separar_autoria(t: &str) -> Option<(Vec<Autor>, bool, String)> {
    // 1. A autoria vai até o negrito ("ONUCHIC, L. De La R. **Título**").
    if let Some(b) = t.find(NI) {
        let antes = t[..b].trim_end();
        if antes.ends_with('.') {
            if let Some((a, e)) = ler_autores(antes) {
                return Some((a, e, t[b..].to_string()));
            }
        }
    }
    // 2. Primeiro ". " cujo prefixo é uma lista de autores válida e cujo
    //    seguimento não é uma inicial ("A. V.").
    let inicial = Regex::new(r"^\p{Lu}\.").unwrap();
    for (p, _) in t.match_indices(". ") {
        let resto = &t[p + 2..];
        // ... nem um segundo autor ligado por "e" ("T. e ABIB, M.").
        if inicial.is_match(resto) || RE_E_AUTOR_INICIO.is_match(resto) {
            continue;
        }
        if let Some((a, e)) = ler_autores(&t[..p]) {
            return Some((a, e, resto.to_string()));
        }
    }
    None
}

fn analisar(b: &Bruta) -> Option<Analisada> {
    let mut t = limpar(&b.texto);
    let mut a = Analisada::default();

    // --- partes finais: Disponível em, Acesso em, DOI ---
    let mut url = b.links.iter().find(|u| u.starts_with("http") && !u.contains("doi.org/")).cloned();
    if let Some(c) = RE_DOI.captures(&t) {
        a.campo("doi", c[1].trim_end_matches(['.', ',']).to_string());
        t = RE_DOI.replace(&t, " ").into_owned();
    }
    if let Some(c) = RE_ACESSO.captures(&t) {
        if let Some(m) = mes_numero(&c[2]) {
            a.campo("urldate", format!("{}-{:02}-{:02}", &c[3], m, c[1].parse::<u32>().ok()?));
        }
        t = RE_ACESSO.replace(&t, " ").into_owned();
    }
    if let Some(c) = RE_DISPONIVEL.captures(&t) {
        if url.is_none() && c[1].starts_with("http") {
            url = Some(c[1].trim_end_matches(['.', ',']).to_string());
        }
        // o link pode ter virado texto com espaços; tira tudo até o fim
        let ini = c.get(0).unwrap().start();
        t.truncate(ini);
    }
    if let Some(m) = RE_URL.find(&t) {
        if url.is_none() {
            url = Some(m.as_str().trim_end_matches(['.', ',']).to_string());
        }
        t = format!("{}{}", &t[..m.start()], &t[m.end()..]);
    }
    let t = limpar(&t);
    let t = t.trim_end_matches(['.', ',', ' ']).to_string() + ".";
    let t = hierarquia_com_pontos(&t);

    // --- autoria ---
    let (autores, et_al, mut resto) = separar_autoria(&t)?;
    let mut nomes = Vec::new();
    for au in &autores {
        match au {
            Autor::Pessoa { sobrenome, prenomes } => {
                let sob = caixa::nome(sobrenome);
                a.sobrenomes.push(dobrar(&sob));
                // "DE OLIVEIRA, Fábio": o CSL tomaria "De" por partícula e o
                // poria no fim ("OLIVEIRA, Fábio De"); as chaves mantêm o
                // sobrenome como o autor escreveu.
                let primeira = sob.split_whitespace().next().unwrap_or("").to_lowercase();
                if sob.contains(' ') && PARTICULAS.contains(&primeira.as_str()) {
                    nomes.push(format!("{{{sob}}}, {prenomes}"));
                } else {
                    nomes.push(format!("{sob}, {prenomes}"));
                }
            }
            Autor::Entidade(e) => {
                // "BRASIL. Ministério da Educação. **Título**": a hierarquia
                // vai em `organization` (CSL authority), que o abntyp escreve
                // depois do autor sem pôr em maiúsculas (NBR 6023 8.1.2).
                let r = resto.to_lowercase();
                if SUBORDINADOS.iter().any(|s| r.starts_with(s) || r.starts_with(&format!("{NI}{s}"))) {
                    let b = resto.find(NI).filter(|&b| b > 0)?;
                    let hierarquia = resto[..b].trim().trim_end_matches('.').trim().to_string();
                    if hierarquia.is_empty() || hierarquia.contains(NF) {
                        return None;
                    }
                    a.campo("organization", hierarquia);
                    resto = resto[b..].to_string();
                }
                let nome = caixa::nome(e);
                a.sobrenomes.push(dobrar(&nome));
                nomes.push(format!("{{{nome}}}"));
            }
        }
    }
    // "et al." vai como "and others": o abntyp escreve "et al." (NBR 6023 8.1.1.2).
    a.et_al = et_al;
    if et_al {
        nomes.push("others".into());
    }
    a.autores_bib = nomes.join(" and ");

    // --- título e resto ---
    let resto = resto.trim().to_string();
    let ok = if resto.starts_with(NI) {
        com_titulo_em_negrito(&mut a, &resto, url.is_some())
    } else if let Some(b) = resto.find(NI) {
        if let Some(p) = resto[..b].find("In:") {
            em_obra_maior(&mut a, resto[..p].trim(), &resto[p..])
        } else {
            artigo(&mut a, resto[..b].trim(), &resto[b..])
        }
    } else {
        sem_destaque(&mut a, &resto, url.is_some())
    };
    if !ok || a.ano.is_empty() {
        return None;
    }
    if let Some(u) = url {
        a.campo("url", u);
    }
    Some(a)
}

/// Referência sem negrito nem itálico: procura o ponto que separa o título do
/// resto testando cada ". " e reaproveita as análises com destaque.
fn sem_destaque(a: &mut Analisada, resto: &str, tem_url: bool) -> bool {
    for (p, _) in resto.match_indices(". ") {
        let titulo = &resto[..p];
        let cauda = &resto[p + 2..];
        // livro ou trabalho acadêmico: "Título. 2. ed. Local: Editora, ano."
        let livro = RE_LIVRO.captures(cauda).is_some_and(|c| c.get(3).is_some());
        let tese = RE_TESE.is_match(cauda) && cauda.starts_with(|c: char| c.is_ascii_digit());
        if livro || tese {
            let mut b = Analisada::default();
            if com_titulo_em_negrito(&mut b, &format!("{NI}{titulo}{NF}. {cauda}"), tem_url) {
                a.tipo = b.tipo;
                a.ano = b.ano;
                a.campos.extend(b.campos);
                return true;
            }
        }
        // artigo: "Título. Periódico, Local, v. 1, n. 2, p. 3-4, ano."
        if let Some((periodico, depois)) = cauda.split_once(',') {
            let tem_vnp = RE_VNP.is_match(depois);
            if tem_vnp && !periodico.contains(". ") {
                let mut b = Analisada::default();
                if artigo(&mut b, titulo, &format!("{NI}{periodico}{NF},{depois}")) {
                    a.tipo = b.tipo;
                    a.ano = b.ano;
                    a.campos.extend(b.campos);
                    return true;
                }
            }
        }
    }
    false
}

/// "**Título**: subtítulo. Local: Editora, ano." (livro, tese, site)
fn com_titulo_em_negrito(a: &mut Analisada, resto: &str, tem_url: bool) -> bool {
    let Some(f) = resto.find(NF) else { return false };
    let mut titulo = resto[NI.len_utf8()..f].trim().to_string();
    let mut depois = resto[f + NF.len_utf8()..].trim_start().to_string();
    if let Some(sub) = depois.strip_prefix(':') {
        // subtítulo até o próximo ". "
        let sub = sub.trim_start();
        let (s, r) = match sub.find(". ") {
            Some(p) => (&sub[..p], &sub[p + 2..]),
            None => (sub.trim_end_matches('.'), ""),
        };
        titulo = format!("{titulo}: {}", s.trim());
        depois = r.to_string();
    } else {
        depois = depois.trim_start_matches(['.', ',']).trim().to_string();
    }
    if depois.contains(NI) || depois.contains("In:") {
        return false;
    }
    let titulo = sem_marcas(&titulo).trim_end_matches('.').to_string();
    a.campo("title", titulo);

    if RE_TESE.is_match(&depois) {
        return tese(a, &depois);
    }
    if let Some(c) = RE_LIVRO.captures(&depois) {
        if c.get(3).is_none() && !tem_url {
            return false;
        }
        a.tipo = if c.get(3).is_some() { "book" } else { "online" };
        if let Some(e) = c.get(1) {
            // "4th": não numérico, o CSL escreve "4th ed." (NBR 6023 8.6:
            // a edição na língua do documento); "2ª" vira "2. ed.".
            a.campo("edition", e.as_str());
        }
        if let Some(l) = c.get(2) {
            if !RE_SEM_LOCAL.is_match(l.as_str()) {
                a.campo("address", l.as_str());
            }
        }
        if let Some(p) = c.get(3) {
            if !p.as_str().to_lowercase().starts_with("s. n") {
                a.campo("publisher", p.as_str());
            }
        }
        a.ano = c[4].to_string();
        a.campo("year", c[4].to_string());
        if let Some(p) = c.get(5) {
            a.campo("pagetotal", p.as_str());
        }
        return true;
    }
    // Página da internet: só título, talvez um ano.
    if tem_url && depois.split_whitespace().count() <= 3 {
        a.tipo = "online";
        if let Some(c) = RE_ANO.captures(&depois) {
            a.ano = c[1].to_string();
            a.campo("year", c[1].to_string());
        } else {
            a.ano = "s.d.".into();
        }
        return true;
    }
    false
}

/// "2021. 35 f. Trabalho de Conclusão de Curso (Graduação em X) – Instituição, Local, 2021."
fn tese(a: &mut Analisada, t: &str) -> bool {
    let Some(m) = RE_TESE.find(t) else { return false };
    let antes = &t[..m.start()];
    let Some(fecha) = t[m.start()..].find(')') else { return false };
    let tipo = t[m.start()..m.start() + fecha + 1].trim();
    let depois = t[m.start() + fecha + 1..].trim().trim_start_matches(['-', '–', '—']).trim().trim_end_matches('.');
    let partes: Vec<&str> = depois.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
    let Some(ano) = partes.last().filter(|x| x.len() == 4 && x.chars().all(|c| c.is_ascii_digit())) else { return false };
    if partes.len() < 2 {
        return false;
    }
    a.tipo = if tipo.to_lowercase().starts_with("tese") { "phdthesis" } else { "thesis" };
    a.campo("type", tipo);
    a.campo("publisher", partes[0]);
    if partes.len() > 2 {
        a.campo("address", partes[1..partes.len() - 1].join(", "));
    }
    if let Some(c) = RE_PAGINAS_F.captures(antes) {
        a.campo("pagetotal", c[1].to_string());
    }
    a.ano = ano.to_string();
    a.campo("year", ano.to_string());
    true
}

/// "Título do artigo. **Periódico**, Local, v. 1, n. 2, p. 3-4, mês ano."
fn artigo(a: &mut Analisada, titulo: &str, resto: &str) -> bool {
    let Some(f) = resto.find(NF) else { return false };
    let periodico = resto[NI.len_utf8()..f].trim().trim_end_matches(['.', ',']);
    let depois = resto[f + NF.len_utf8()..].trim();
    if depois.contains(NI) || !depois.starts_with(',') {
        return false;
    }
    let titulo = titulo.trim().trim_end_matches('.');
    if titulo.is_empty() {
        return false;
    }
    a.tipo = "article";
    a.campo("title", titulo);
    a.campo("journal", periodico);
    let partes: Vec<&str> = depois.trim_start_matches(',').trim_end_matches('.').split(',').map(str::trim).collect();
    let Some((data, meio)) = partes.split_last() else { return false };
    for p in meio {
        if let Some(c) = RE_VOL.captures(p) {
            a.campo("volume", c[1].to_string());
        } else if let Some(c) = RE_NUM.captures(p) {
            a.campo("number", c[1].to_string());
        } else if let Some(c) = RE_PAG.captures(p) {
            a.campo("pages", c[1].replace(['-', '–'], "--"));
        } else if RE_SEM_LOCAL.is_match(p) || p.is_empty() {
        } else if a.campos.iter().all(|(k, _)| *k != "address") && !p.chars().any(|c| c.is_ascii_digit()) {
            a.campo("address", *p);
        } else {
            return false;
        }
    }
    let Some(c) = RE_DATA.captures(data.trim()) else { return false };
    let ano = c[4].to_string();
    match (c.get(1), c.get(2), c.get(3)) {
        (Some(d), Some(m), None) => {
            let Some(m) = mes_numero(m.as_str()) else { return false };
            a.campo("date", format!("{ano}-{m:02}-{:02}", d.as_str().parse::<u32>().unwrap_or(1)));
        }
        // Intervalo de meses ("jan./jun."): o hayagriva guarda uma data só;
        // o mês final vai no `note`, que o abntyp junta à data (NBR 6023 8.11.3).
        (None, Some(m1), Some(m2)) => {
            let (Some(m1), Some(n2)) = (mes_numero(m1.as_str()), mes_numero(m2.as_str())) else { return false };
            const ABREV: [&str; 12] = ["jan.", "fev.", "mar.", "abr.", "maio", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];
            a.campo("date", format!("{ano}-{m1:02}"));
            a.campo("note", format!("mês final: {}", ABREV[n2 as usize - 1]));
        }
        (None, Some(m), None) => {
            let Some(m) = mes_numero(m.as_str()) else { return false };
            a.campo("month", m.to_string());
            a.campo("year", ano.clone());
        }
        _ => a.campo("year", ano.clone()),
    }
    a.ano = ano;
    true
}

/// "Título. In: EVENTO, 12., 2016, Local. **Anais** [...]. Local: Editora, 2016. p. 1-10."
/// ou "Título. In: SOBRENOME, N. (org.). **Livro**. Local: Editora, ano. p. 1-10."
fn em_obra_maior(a: &mut Analisada, titulo: &str, resto: &str) -> bool {
    let titulo = titulo.trim().trim_end_matches('.');
    let depois = resto.trim().trim_start_matches("In:").trim();
    if titulo.is_empty() {
        return false;
    }
    if let Some(c) = RE_EVENTO.captures(depois) {
        a.tipo = "inproceedings";
        a.campo("title", titulo);
        a.campo("booktitle", c[5].to_string());
        a.campo("eventtitle", format!("{}, {}.", caixa::nome(&c[1]), &c[2]));
        a.campo("eventdate", c[3].to_string());
        a.campo("venue", c[4].to_string());
        if let Some(l) = c.get(6) {
            a.campo("address", l.as_str());
        }
        if let Some(p) = c.get(7) {
            a.campo("publisher", p.as_str());
        }
        a.ano = c[8].to_string();
        a.campo("year", c[8].to_string());
        if let Some(p) = c.get(9) {
            a.campo("pages", p.as_str().replace(['-', '–'], "--"));
        }
        return true;
    }
    if let Some(c) = RE_CAPITULO.captures(depois) {
        let Some((eds, _)) = ler_autores(&c[1]) else { return false };
        let editores: Vec<String> = eds
            .iter()
            .map(|e| match e {
                Autor::Pessoa { sobrenome, prenomes } => format!("{}, {prenomes}", caixa::nome(sobrenome)),
                Autor::Entidade(n) => format!("{{{}}}", caixa::nome(n)),
            })
            .collect();
        a.tipo = "inbook";
        a.campo("title", titulo);
        a.campo("editor", editores.join(" and "));
        a.campo("booktitle", c[2].trim().trim_end_matches('.').to_string());
        a.campo("address", c[3].to_string());
        a.campo("publisher", c[4].to_string());
        a.ano = c[5].to_string();
        a.campo("year", c[5].to_string());
        if let Some(p) = c.get(6) {
            a.campo("pages", p.as_str().replace(['-', '–'], "--"));
        }
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Citações no texto
// ---------------------------------------------------------------------------

re!(RE_CIT_PAR, r"\(\s*([\p{L}'\- ;.&]+?),?\s+(\d{4}[a-z]?)(?:,\s*p\.\s*(\d+(?:\s*[-–]\s*\d+)?))?\s*\)");
re!(RE_CIT_NARR, r"\b(\p{Lu}[\p{L}'\-]+)(\s+et\s+al\.)?\s+\((\d{4}[a-z]?)(?:,\s*p\.\s*(\d+(?:\s*[-–]\s*\d+)?))?\s*\)");

re!(RE_PAGINA, r"\bp\.(\d)");
re!(RE_CIT_APUD, r"\(([^()]*\bapud\b[^()]*)\)");

/// NBR 10520:2023 (6.1.1): autor na chamada em maiúsculas e minúsculas
/// ("FREIRE" → "Freire", "ASSOCIAÇÃO BRASILEIRA DE ..." → "Associação
/// Brasileira de ..."). Palavra de até 4 letras fica em maiúsculas (sigla:
/// "IBGE", "ABNT"), a não ser que seja sobrenome na lista ("GIL, Antonio").
fn autoria_abnt(autoria: &str, r: &Referencias) -> String {
    let sobrenome = |w: &str| {
        let d = dobrar(w);
        r.entradas.iter().any(|e| e.sobrenomes.iter().any(|s| *s == d)) || r.textos_manuais.iter().any(|t| t.starts_with(&format!("{d}, ")))
    };
    let mut out = String::new();
    let mut anterior_letra = false;
    let mut palavra = String::new();
    let fechar = |palavra: &mut String, out: &mut String, inicio_de_nome: bool| {
        let letras: Vec<char> = palavra.chars().filter(|c| c.is_alphabetic()).collect();
        let caixa_alta = letras.len() >= 2 && letras.iter().all(|c| c.is_uppercase());
        let baixo = palavra.to_lowercase();
        if !caixa_alta || (letras.len() <= 4 && !PARTICULAS.contains(&baixo.as_str()) && !sobrenome(palavra)) {
            out.push_str(palavra);
        } else if !inicio_de_nome && PARTICULAS.contains(&baixo.as_str()) {
            out.push_str(&baixo);
        } else {
            let mut maiuscula = true;
            for ch in baixo.chars() {
                if maiuscula && ch.is_alphabetic() {
                    out.extend(ch.to_uppercase());
                    maiuscula = false;
                } else {
                    out.push(ch);
                }
                if ch == '-' || ch == '\'' {
                    maiuscula = true;
                }
            }
        }
        palavra.clear();
    };
    let mut inicio_de_nome = true;
    for ch in autoria.chars() {
        if ch.is_alphabetic() || ch == '-' || ch == '\'' {
            palavra.push(ch);
            anterior_letra = true;
        } else {
            if anterior_letra {
                fechar(&mut palavra, &mut out, inicio_de_nome);
                inicio_de_nome = false;
            }
            anterior_letra = false;
            if ch == ';' {
                inicio_de_nome = true;
            }
            out.push(ch);
        }
    }
    if anterior_letra {
        fechar(&mut palavra, &mut out, inicio_de_nome);
    }
    out
}

/// Autoria de uma chamada fora do texto corrido (fonte da epígrafe):
/// "DAVENPORT; PRUSAK, 2012" → "Davenport; Prusak, 2012".
pub fn grafia_da_chamada(t: &str) -> String {
    RE_PAGINA.replace_all(&autoria_abnt(t, &Referencias::default()), "p. $1").into_owned()
}

/// Chamada que fica como texto, na grafia da NBR 10520:2023: autor em
/// maiúsculas e minúsculas e "p. 32" com espaço.
fn grafia_abnt(original: &str, autoria: &str, r: &Referencias, trocas: &mut Vec<(usize, usize, String)>, inicio: usize) {
    // Autores separados por ";", não por "&" (NBR 10520:2023 6.1.3).
    let novo = RE_PAGINA.replace_all(&original.replacen(autoria, &autoria_abnt(autoria, r).replace(" & ", "; "), 1), "p. $1").into_owned();
    if novo != original {
        trocas.push((inicio, inicio + original.len(), ast::escape_markup(&novo).replace("et al\\.", "et al.")));
    }
}

/// Liga as citações dos parágrafos às entradas. Devolve as citações que não
/// têm referência na lista (nem como entrada, nem como texto manual). Cada
/// citação reconhecida ganha uma observação (`obs`) acima do parágrafo.
pub fn ligar_citacoes(blocos: &mut Vec<Value>, r: &Referencias) -> Vec<String> {
    let mut orfas = Vec::new();
    ligar_lista(blocos, r, &mut orfas, true);
    orfas.sort();
    orfas.dedup();
    orfas
}

/// `linha`: comentário de linha acima do parágrafo; senão (lista, nota de
/// rodapé), comentário `/* */` no começo dele.
fn ligar_lista(bs: &mut Vec<Value>, r: &Referencias, orfas: &mut Vec<String>, linha: bool) {
    let mut i = 0;
    while i < bs.len() {
        let mut notas = Vec::new();
        ligar_bloco(&mut bs[i], r, orfas, &mut notas);
        if linha {
            for (k, n) in notas.iter().enumerate() {
                bs.insert(i + k, crate::obs::bloco("citação", n));
            }
            i += notas.len();
        } else if let Some(Value::Array(inl)) = bs[i].get_mut("c") {
            for n in notas.iter().rev() {
                inl.insert(0, crate::obs::em_linha("citação", n));
            }
        }
        i += 1;
    }
}

fn ligar_bloco(b: &mut Value, r: &Referencias, orfas: &mut Vec<String>, notas: &mut Vec<String>) {
    match ast::tag(b) {
        "Para" | "Plain" => {
            if let Some(Value::Array(inl)) = b.get_mut("c") {
                let novo = ligar_inlines(std::mem::take(inl), r, orfas, notas);
                *inl = novo;
            }
        }
        "Div" => {
            if let Some(Value::Array(bs)) = b.get_mut("c").and_then(|c| c.get_mut(1)) {
                ligar_lista(bs, r, orfas, true);
            }
        }
        "BlockQuote" => {
            if let Some(Value::Array(bs)) = b.get_mut("c") {
                ligar_lista(bs, r, orfas, true);
            }
        }
        "BulletList" => {
            if let Some(Value::Array(itens)) = b.get_mut("c") {
                for it in itens.iter_mut().filter_map(Value::as_array_mut) {
                    ligar_lista(it, r, orfas, false);
                }
            }
        }
        "OrderedList" => {
            if let Some(Value::Array(itens)) = b.get_mut("c").and_then(|c| c.get_mut(1)) {
                for it in itens.iter_mut().filter_map(Value::as_array_mut) {
                    ligar_lista(it, r, orfas, false);
                }
            }
        }
        _ => {}
    }
}

/// "et al." ou "apud" em itálico (Emph) no meio de uma chamada.
fn e_et_al(i: &Value) -> bool {
    ast::tag(i) == "Emph" && matches!(ast::inlines_text(ast::content(i)).trim().trim_end_matches('.'), "et al" | "apud")
}

fn texto_simples(i: &Value) -> Option<String> {
    match ast::tag(i) {
        "Str" => ast::content(i).as_str().map(String::from),
        "Space" | "SoftBreak" => Some(" ".into()),
        _ => None,
    }
}

fn ligar_inlines(inl: Vec<Value>, r: &Referencias, orfas: &mut Vec<String>, notas: &mut Vec<String>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < inl.len() {
        if texto_simples(&inl[i]).is_none() && !e_et_al(&inl[i]) {
            let mut x = inl[i].clone();
            if ast::tag(&x) == "Note" {
                if let Some(Value::Array(bs)) = x.get_mut("c") {
                    ligar_lista(bs, r, orfas, false);
                }
            }
            out.push(x);
            i += 1;
            continue;
        }
        let mut j = i;
        let mut texto = String::new();
        while j < inl.len() {
            match texto_simples(&inl[j]) {
                Some(t) => texto.push_str(&t),
                None if e_et_al(&inl[j]) => texto.push_str(&ast::inlines_text(ast::content(&inl[j]))),
                None => break,
            }
            j += 1;
        }
        match substituir(&texto, r, orfas, notas) {
            Some(mut pedacos) => {
                // Mantém o itálico que "et al." e "apud" tinham no Word.
                let italicos: Vec<String> = inl[i..j].iter().filter(|x| e_et_al(x)).map(|x| ast::inlines_text(ast::content(x)).trim().trim_end_matches('.').to_string()).collect();
                for p in pedacos.iter_mut().filter(|p| ast::tag(p) == "RawInline") {
                    if let Some(c) = p["c"][1].as_str().filter(|c| !c.starts_with("#cite") && !c.starts_with("#pag")) {
                        let mut c = c.to_string();
                        if italicos.iter().any(|w| w == "et al") {
                            c = c.replace("et al.", "#emph[et al.]");
                        }
                        if italicos.iter().any(|w| w == "apud") {
                            c = c.replace(" apud ", " #emph[apud] ");
                        }
                        p["c"][1] = Value::String(c);
                    }
                }
                out.extend(pedacos)
            }
            None => out.extend(inl[i..j].iter().cloned()),
        }
        i = j;
    }
    out
}

fn achar(r: &Referencias, nomes: &[String], et_al: bool, ano: &str) -> Option<String> {
    let candidatas: Vec<&Entrada> = r
        .entradas
        .iter()
        .filter(|e| e.ano == ano)
        .filter(|e| {
            if et_al {
                nomes.len() == 1 && e.sobrenomes.first() == nomes.first() && (e.et_al || e.sobrenomes.len() >= 4)
            } else {
                !e.et_al && e.sobrenomes == nomes
            }
        })
        .collect();
    (candidatas.len() == 1).then(|| candidatas[0].chave.clone())
}

fn na_lista_manual(r: &Referencias, nome: &str, ano: &str) -> bool {
    r.textos_manuais.iter().any(|t| t.contains(nome) && t.contains(ano))
        || r.entradas.iter().any(|e| e.sobrenomes.iter().any(|s| s == nome) && e.ano == ano)
}

fn pagina(p: Option<regex::Match>) -> Option<String> {
    p.map(|p| p.as_str().replace(' ', "").replace(['-', '–'], "-"))
}

/// Troca as citações de um trecho de texto simples. `None` se nada mudou.
fn substituir(texto: &str, r: &Referencias, orfas: &mut Vec<String>, notas: &mut Vec<String>) -> Option<Vec<Value>> {
    let sem_ref = if r.entradas.is_empty() && r.textos_manuais.is_empty() {
        "citação reconhecida; não há lista de referências reconhecida para ligá-la"
    } else {
        "citação SEM referência correspondente na lista; confira autor e ano"
    };
    let so_texto = |t: &str, motivo: &str, notas: &mut Vec<String>| {
        notas.push(format!("\"{t}\": citação reconhecida, mas fica como texto, sem link ({motivo}); grafia ajustada à NBR 10520"))
    };
    // (início, fim, código Typst)
    let mut trocas: Vec<(usize, usize, String)> = Vec::new();
    for c in RE_CIT_PAR.captures_iter(texto) {
        let autoria = c[1].trim();
        let baixo = autoria.to_lowercase();
        if baixo.contains("apud") || baixo.split_whitespace().count() > 12 {
            let todo = c.get(0).unwrap();
            so_texto(todo.as_str(), "citação com apud ou autoria longa", notas);
            grafia_abnt(todo.as_str(), &c[1], r, &mut trocas, todo.start());
            continue;
        }
        let (autoria, et_al) = match baixo.find(" et al") {
            Some(p) => (&autoria[..p], true),
            None => (autoria, false),
        };
        let nomes: Vec<String> = autoria.split(';').map(|n| dobrar(n.trim())).filter(|n| !n.is_empty()).collect();
        if nomes.is_empty() || nomes.iter().any(|n| n.split_whitespace().count() > 4) {
            let todo = c.get(0).unwrap();
            so_texto(todo.as_str(), "citação com apud ou autoria longa", notas);
            grafia_abnt(todo.as_str(), &c[1], r, &mut trocas, todo.start());
            continue;
        }
        let ano = &c[2];
        let todo = c.get(0).unwrap();
        match achar(r, &nomes, et_al, ano) {
            Some(k) => {
                let codigo = match pagina(c.get(3)) {
                    Some(p) => format!("#cite(<{k}>, supplement: [p. {p}])"),
                    None => format!("#cite(<{k}>)"),
                };
                notas.push(format!("\"{}\": citação ligada à referência @{k}", todo.as_str()));
                trocas.push((todo.start(), todo.end(), codigo));
            }
            None => {
                if !na_lista_manual(r, &nomes[0], ano) {
                    orfas.push(format!("{} ({ano})", autoria.trim()));
                    notas.push(format!("\"{}\": {}", todo.as_str(), sem_ref));
                } else {
                    so_texto(todo.as_str(), "a referência dela ficou como texto, não reconhecida", notas);
                }
                // Fica como texto, mas na grafia da NBR 10520:2023 (6.1.1).
                grafia_abnt(todo.as_str(), &c[1], r, &mut trocas, todo.start());
            }
        }
    }
    // "(Gough, 1972 apud NARDI, 1993)": o ano no meio impede RE_CIT_PAR.
    for c in RE_CIT_APUD.captures_iter(texto) {
        let todo = c.get(0).unwrap();
        if !trocas.iter().any(|(a, b, _)| todo.start() < *b && *a < todo.end()) {
            so_texto(todo.as_str(), "citação com apud", notas);
            grafia_abnt(todo.as_str(), &c[1], r, &mut trocas, todo.start());
        }
    }
    for c in RE_CIT_NARR.captures_iter(texto) {
        let todo = c.get(0).unwrap();
        if trocas.iter().any(|(a, b, _)| todo.start() < *b && *a < todo.end()) {
            continue;
        }
        let nome = dobrar(&c[1]);
        let et_al = c.get(2).is_some();
        let ano = &c[3];
        match achar(r, std::slice::from_ref(&nome), et_al, ano) {
            Some(k) => {
                let codigo = match pagina(c.get(4)) {
                    Some(p) => format!("#pag(<{k}>, \"{p}\")"),
                    None => format!("#pag(<{k}>)"),
                };
                notas.push(format!("\"{}\": citação ligada à referência @{k}", todo.as_str()));
                trocas.push((todo.start(), todo.end(), codigo));
            }
            None => {
                // Só avisa se parece mesmo nome próprio de autor.
                if !na_lista_manual(r, &nome, ano) && c[1].chars().nth(1).is_some_and(|x| x.is_lowercase()) {
                    orfas.push(format!("{} ({ano})", &c[1]));
                    notas.push(format!("\"{}\": {}", todo.as_str(), sem_ref));
                } else if na_lista_manual(r, &nome, ano) {
                    so_texto(todo.as_str(), "a referência dela ficou como texto, não reconhecida", notas);
                }
                grafia_abnt(todo.as_str(), &c[1], r, &mut trocas, todo.start());
            }
        }
    }
    if trocas.is_empty() {
        return None;
    }
    trocas.sort_by_key(|t| t.0);
    let mut out = Vec::new();
    let mut pos = 0;
    for (a, b, codigo) in trocas {
        texto_para_inlines(&texto[pos..a], &mut out);
        out.push(json!({"t": "RawInline", "c": ["typst", codigo]}));
        pos = b;
    }
    texto_para_inlines(&texto[pos..], &mut out);
    Some(out)
}

fn texto_para_inlines(t: &str, out: &mut Vec<Value>) {
    let mut palavra = String::new();
    for ch in t.chars() {
        if ch == ' ' {
            if !palavra.is_empty() {
                out.push(json!({"t": "Str", "c": std::mem::take(&mut palavra)}));
            }
            out.push(json!({"t": "Space"}));
        } else {
            palavra.push(ch);
        }
    }
    if !palavra.is_empty() {
        out.push(json!({"t": "Str", "c": palavra}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn br(t: &str) -> Bruta {
        Bruta { texto: t.replace("**[", &NI.to_string()).replace("]**", &NF.to_string()), links: vec![], destaque: "Strong" }
    }

    #[test]
    fn chamada_em_maiusculas_e_minusculas() {
        let r = Referencias::default();
        assert_eq!(autoria_abnt("FREIRE", &r), "Freire");
        assert_eq!(autoria_abnt("MARCONI; LAKATOS", &r), "Marconi; Lakatos");
        assert_eq!(autoria_abnt("SOUZA et al.", &r), "Souza et al.");
        assert_eq!(autoria_abnt("ASSOCIAÇÃO BRASILEIRA DE NORMAS TÉCNICAS", &r), "Associação Brasileira de Normas Técnicas");
        assert_eq!(autoria_abnt("IBGE", &r), "IBGE");
        assert_eq!(autoria_abnt("VON KROGH; LEONARD-BARTON", &r), "Von Krogh; Leonard-Barton");
        assert_eq!(grafia_da_chamada("DAVENPORT; PRUSAK, 2012, p.3"), "Davenport; Prusak, 2012, p. 3");
    }

    #[test]
    fn iniciais_com_ponto() {
        assert_eq!(iniciais("S.M"), "S. M.");
        assert_eq!(iniciais("T"), "T.");
        assert_eq!(iniciais("João M."), "João M.");
        assert_eq!(iniciais("L. P. de"), "L. P. de");
    }

    #[test]
    fn segundo_autor_com_e() {
        let (a, _) = ler_autores("ARAÚJO, M. S. T. e ABIB, M. L. V. S.").unwrap();
        assert_eq!(a.len(), 2);
    }

    #[test]
    fn livro() {
        let a = analisar(&br("SILVA, João da; SOUZA, M. A. **[Matemática recreativa]**: jogos e desafios. 2. ed. São Paulo: Ática, 2020.")).unwrap();
        assert_eq!(a.tipo, "book");
        assert_eq!(a.sobrenomes, vec!["silva", "souza"]);
        assert!(a.campos.contains(&("title", "Matemática recreativa: jogos e desafios".into())));
        assert!(a.campos.contains(&("edition", "2".into())));
        assert!(a.campos.contains(&("publisher", "Ática".into())));
    }

    #[test]
    fn artigo_com_doi() {
        let a = analisar(&br("MAGINA, Sandra Maria Pinto; SANTOS, Aparecido dos. O raciocínio de estudantes. **[Ciência & Educação]**, Bauru, v. 20, n. 2, p. 517-533, 2014. DOI: 10.1590/1516-73132014000200016. Disponível em: https://x.org/a. Acesso em: 8 maio 2026.")).unwrap();
        assert_eq!(a.tipo, "article");
        assert!(a.campos.contains(&("pages", "517--533".into())));
        assert!(a.campos.contains(&("urldate", "2026-05-08".into())));
        assert!(a.campos.contains(&("doi", "10.1590/1516-73132014000200016".into())));
    }

    #[test]
    fn tcc() {
        let a = analisar(&br("ARAÚJO, Fernanda Gabriella Medeiros de. **[Contribuições da Matemática Recreativa]**. 2021. 35f. Trabalho de Conclusão de Curso (Graduação em Licenciatura em Matemática) - Universidade Federal do Rio Grande do Norte, Caicó, 2021.")).unwrap();
        assert_eq!(a.tipo, "thesis");
        assert!(a.campos.contains(&("address", "Caicó".into())));
        assert!(a.campos.contains(&("pagetotal", "35".into())));
    }

    #[test]
    fn hierarquia_vai_em_organization() {
        let a = analisar(&br("BRASIL. Ministério da Educação. **[Base Nacional Comum Curricular]**. Brasília: MEC, 2018.")).unwrap();
        assert!(a.campos.contains(&("organization", "Ministério da Educação".into())));
        assert!(a.campos.contains(&("title", "Base Nacional Comum Curricular".into())));
        let b = analisar(&br("BRASIL, Ministério da Educação, Secretaria de Educação Básica. **[PCN]**. Brasília: MEC, 1999.")).unwrap();
        assert!(b.campos.contains(&("organization", "Ministério da Educação. Secretaria de Educação Básica".into())));
    }

    #[test]
    fn et_al_e_intervalo_de_meses() {
        let a = analisar(&br("SILVA, J. et al. **[Livro]**. Rio de Janeiro: X, 2001.")).unwrap();
        assert!(a.autores_bib.ends_with(" and others"));
        let b = analisar(&br("SOUZA, A. O raciocínio de estudantes. **[Revista]**, São Paulo, v. 2, n. 1, p. 1-9, jan./abr. 2014.")).unwrap();
        assert!(b.campos.contains(&("date", "2014-01".into())));
        assert!(b.campos.contains(&("note", "mês final: abr.".into())));
    }

    #[test]
    fn sem_negrito() {
        let a = analisar(&br("AUTOR, A. Título do livro sobre álgebra linear. 2. ed. São Paulo: Editora Exemplo, 2020.")).unwrap();
        assert_eq!(a.tipo, "book");
        assert!(a.campos.contains(&("title", "Título do livro sobre álgebra linear".into())));
        let b = analisar(&br("SOBRENOME, N. Ensino de matemática com tecnologia. Revista Exemplo, Belo Horizonte, v. 10, n. 2, p. 33-48, 2019.")).unwrap();
        assert_eq!(b.tipo, "article");
        assert!(b.campos.contains(&("journal", "Revista Exemplo".into())));
    }

    #[test]
    fn evento() {
        let a = analisar(&br("SILVA, Ana Paula. PIBID e a formação. In: ENCONTRO NACIONAL DE EDUCAÇÃO MATEMÁTICA, 12., 2016, São Paulo. **[Anais]** [...]. São Paulo: SBEM, 2016. p. 1-10.")).unwrap();
        assert_eq!(a.tipo, "inproceedings");
        assert!(a.campos.contains(&("eventtitle", "Encontro Nacional de Educação Matemática, 12.".into())), "{:?}", a.campos);
    }
}

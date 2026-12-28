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
//! Também liga as citações do texto às entradas: `(Fulano, 2024, p. 11)` vira
//! `#cite(<fulano2024>, supplement: [p. 11])` e `Beltrano (2009, p. 205)` vira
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
    /// Referência com autoria e ano reconhecidos, mas mantida como escrita
    /// no Word (o parágrafo já com o rótulo da chave, para as citações).
    Literal(String, Value),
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
    /// Autoria de entidade ou entrada pelo título (não é sobrenome).
    pub entidade: bool,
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
    /// Parágrafos da seção que não parecem referência (instruções e exemplos
    /// do modelo).
    pub nao_referencias: usize,
    /// Chaves das referências mantidas como escritas (citação vira link).
    pub literais: std::collections::HashSet<String>,
}

/// Analisa os blocos da seção de referências.
pub fn converter(blocos: &[Value]) -> Referencias {
    let mut r = Referencias::default();
    let mut usadas: HashMap<String, usize> = HashMap::new();
    let mut autoria_anterior: Option<String> = None;
    for (bloco, mut bruta) in juntar(blocos) {
        // "______. **Título**": mesmo autor da referência anterior (NBR 6023 8.2.2... 9.1).
        let traco = bruta.as_ref().is_some_and(|b| RE_TRACO_AUTOR.is_match(&b.texto));
        if let (Some(b), Some(au)) = (bruta.as_mut(), &autoria_anterior) {
            if let Some(m) = RE_TRACO_AUTOR.find(&b.texto) {
                b.texto = format!("{au}{}", &b.texto[m.end()..]);
            }
        }
        let mut analisada = bruta.as_ref().and_then(analisar);
        // Com o traço, fica como escrita (o traço é do autor); a chave vem
        // do autor anterior.
        if let (true, Some(e)) = (traco, analisada.as_mut()) {
            e.literal = true;
        }
        autoria_anterior = analisada.as_ref().map(|e| e.autoria.clone()).filter(|a| !a.is_empty());
        match analisada {
            Some(mut e) => {
                let base = format!("{}{}", chave_de(e.sobrenomes.first().map(String::as_str).unwrap_or("ref")), chave_de(&e.ano));
                let n = usadas.entry(base.clone()).or_insert(0);
                *n += 1;
                let chave = if *n == 1 { base } else { format!("{base}-{}", n) };
                if e.literal {
                    let mut b = dois_pontos(bloco.clone());
                    if let Some(Value::Array(inl)) = b.get_mut("c") {
                        inl.insert(0, json!({"t": "RawInline", "c": ["typst", format!("#std.metadata(none)<{chave}>")]}));
                    }
                    r.literais.insert(chave.clone());
                    r.itens.push(Item::Literal(chave.clone(), b));
                } else {
                    r.bib += &e.bib(&chave);
                    r.itens.push(Item::Chave(chave.clone()));
                }
                let original = resumo_ref(&ast::block_text(&bloco));
                r.entradas.push(Entrada { chave, sobrenomes: e.sobrenomes.clone(), et_al: e.et_al, ano: std::mem::take(&mut e.ano), original, entidade: e.entidade });
            }
            None => {
                let t = ast::block_text(&bloco);
                if t.trim().is_empty() {
                    continue;
                }
                r.textos_manuais.push(dobrar(&t));
                if parece_referencia(&t) {
                    r.manuais.push(t.chars().take(60).collect::<String>().trim().to_string());
                } else {
                    r.nao_referencias += 1;
                }
                r.itens.push(Item::Texto(dois_pontos(bloco)));
            }
        }
    }
    r
}

/// Parágrafo que pode ser uma referência: tem ano (ou "s.d."), não é título
/// de seção ("5.1.1.2 – Livro", "Exemplo:"), nem código BibTeX, nem
/// instrução longa sem ponto de autoria.
pub fn parece_referencia(t: &str) -> bool {
    let t = t.trim();
    let tem_ano = RE_ANO.is_match(t) || t.to_lowercase().contains("s.d.") || t.to_lowercase().contains("s. d.");
    let codigo = t.starts_with('@') || t.starts_with('}') || t.contains("={") || t.contains("= {") || t.starts_with('%');
    let titulo_de_secao = RE_SECAO_NUM.is_match(t) || t.ends_with(':');
    tem_ano && !codigo && !titulo_de_secao && t.chars().count() >= 20 && t.contains(". ")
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

#[derive(Debug, Default, Clone)]
struct Analisada {
    /// Autoria como escrita no Word ("FULANO, J."), para o "______." seguinte.
    autoria: String,
    /// Fica como escrita no Word (só autoria e ano reconhecidos).
    literal: bool,
    entidade: bool,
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
            // url e doi são literais no BibLaTeX: "\%" ficaria no endereço.
            let v = if matches!(*k, "url" | "doi") { v.replace(['{', '}'], "") } else { valor_bib(v) };
            s += &format!("  {k} = {{{v}}},\n");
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
    // "$" abriria modo matemático e "%" um comentário.
    v.replace(['{', '}'], "").replace('$', "\\$").replace('%', "\\%")
}

macro_rules! re {
    ($nome:ident, $p:expr) => {
        static $nome: LazyLock<Regex> = LazyLock::new(|| Regex::new($p).unwrap());
    };
}

re!(RE_ESPACOS, r"\s+");
re!(RE_QUALIFICADOR, r"\s*\([^()]*\)\s*$");
re!(RE_TRACO_AUTOR, r"^\s*_{3,}\s*\.?");
re!(RE_SECAO_NUM, r"^\d+(?:\.\d+)+\.?\s");
re!(RE_NUMERACAO, r"^\s*\[\d+\]\s*");
re!(RE_ANO_G, r"(?:^|[\s\[,(c\-–])\[?c?(1[5-9]\d\d|20\d\d)([a-z])?\??\]?(?:[.,;:)\s]|$)");
re!(RE_SD, r"(?i)\[?s\.\s?d\.\]?");
re!(RE_AUTORES_VIRG, r"(\p{Lu}[\p{L}'’\-]+(?:\s\p{Lu}[\p{L}'’\-]+)*),\s*((?:\p{Lu}\.\s?-?\s?)+(?:\s?(?:de|da|do|dos|das)\b\.?)?)(?:,\s*|\s+e\s+|\s*&\s*|$)");
re!(RE_ENTRADA_TITULO, r"^(?:(?:A|O|AS|OS|UM|UMA|THE|AN?)\s+)?\p{Lu}{2,}[\p{Lu}'\-]*\s+[\p{Ll}\d]");
// Só "e" minúsculo: "FULANO E BELTRANO, M." é um sobrenome.
re!(RE_E_AUTOR, r"\s+e\s+(\p{Lu}{2,}[\p{Lu}\- ]*,)");
re!(RE_E_AUTOR_INICIO, r"^e\s+\p{Lu}{2,}[\p{Lu}\- ]*,");
re!(RE_RESPONSAVEL, r"(?i)\s*\((?:org|orgs|coord|coords|ed|eds|organizador|organizadores|organizadora|organizadoras|editor|editores)\.?\)\s*\.?$");
re!(RE_EVENTO_ENTRADA, r"^\p{Lu}[\p{Lu}\s\-–]+,\s*\d+\.");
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
            '’' => '\'',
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

/// Primeira palavra (sem acento) de entidade escrita fora das maiúsculas.
const ENTIDADES: &[&str] = &[
    "associacao", "instituto", "universidade", "ministerio", "secretaria", "fundacao", "conselho", "organizacao",
    "sociedade", "agencia", "empresa", "comissao", "departamento", "centro", "escola", "faculdade", "anonimo",
    "banco", "camara", "senado", "tribunal", "prefeitura", "governo", "federacao", "confederacao", "sindicato",
];
const JURISDICOES: &[&str] = &["brasil", "anonimo"];

const PARTICULAS: &[&str] = &["da", "de", "do", "das", "dos", "e", "d'", "del", "della", "di", "van", "von", "la", "le"];

/// Tenta ler uma lista de autores ("FULANO, Exemplo; BELTRANO, M. A. et al").
fn ler_autores(t: &str) -> Option<(Vec<Autor>, bool)> {
    // "(org.)" é tratado em `analisar`.
    let t = RE_RESPONSAVEL.replace(t.trim(), "");
    let mut t = t.trim().trim_end_matches('.').trim().to_string();
    let mut et_al = false;
    for sufixo in [" et al", " et. al", " et al.", " et. al."] {
        if t.to_lowercase().ends_with(sufixo) {
            t.truncate(t.len() - sufixo.len());
            et_al = true;
            break;
        }
    }
    // "FULANO, J.; et al." e "...; BELTRANO, M." (lista cortada).
    let t = t.trim_end_matches([';', ',', ' ']).replace("; ...;", ";").replace("; …;", ";").to_string();
    if t.is_empty() || t.contains(NI) || t.contains(NF) {
        return None;
    }
    // "FULANO, M. S. T. e BELTRANO, M. L.": autores se separam por ";" (NBR 6023 8.1.1.1).
    let mut t = RE_E_AUTOR.replace_all(&t, "; $1").into_owned();
    // Fora da norma: "Robredo, J., Fernandes, M., Castro, F. de".
    if !t.contains(';') && t.matches(',').count() >= 2 {
        let mut fim = 0;
        let mut pares = Vec::new();
        let t_ponto = format!("{t}.");
        for c in RE_AUTORES_VIRG.captures_iter(&t_ponto) {
            let m = c.get(0).unwrap();
            if m.start() != fim {
                break;
            }
            fim = m.end();
            pares.push(format!("{}, {}", c[1].trim(), c[2].trim()));
        }
        if fim == t_ponto.len() && pares.len() >= 2 {
            t = pares.join("; ");
        }
    }
    let segs: Vec<&str> = t.split(';').map(str::trim).collect();
    let mut autores = Vec::new();
    for seg in &segs {
        if let Some((sob, pre)) = seg.split_once(',') {
            let sob = sob.trim();
            let pre = pre.trim().trim_end_matches('.');
            let letras: String = sob.chars().filter(|c| c.is_alphabetic()).collect();
            let palavras: Vec<&str> = pre.split_whitespace().collect();
            // Fora da norma, sobrenome só com a inicial maiúscula ("Fulano,
            // K."): aceito se os prenomes são só iniciais.
            let so_iniciais = !palavras.is_empty()
                && palavras.iter().all(|w| {
                    let w = w.trim_end_matches('.');
                    PARTICULAS.contains(&w.to_lowercase().as_str()) || w.split(['.', '-']).filter(|x| !x.is_empty()).all(|x| x.chars().count() == 1 && x.chars().all(char::is_uppercase))
                });
            let capitalizado = sob.split_whitespace().all(|w| w.chars().next().is_some_and(char::is_uppercase) || PARTICULAS.contains(&w.to_lowercase().as_str()));
            if letras.chars().count() < 2 || !(caixa::toda_maiuscula(sob) || (capitalizado && so_iniciais)) {
                return None;
            }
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
            // Entidade: só uma, toda em maiúsculas ("BRASIL", "UNESCO"), talvez
            // com o país ou a sigla entre parênteses ("INSTITUTO X (Brasil)").
            let nucleo = RE_QUALIFICADOR.replace(seg, "");
            // Fora da norma, em maiúsculas e minúsculas: "Brasil",
            // "Associação Brasileira de ...", "Universidade X"; e "Anônimo".
            let primeira = dobrar(nucleo.split_whitespace().next().unwrap_or(""));
            let capitalizada = nucleo.split_whitespace().all(|w| w.chars().next().is_some_and(char::is_uppercase) || PARTICULAS.contains(&w.to_lowercase().as_str()));
            let entidade_minuscula = capitalizada && (ENTIDADES.contains(&primeira.as_str()) || (nucleo.split_whitespace().count() == 1 && JURISDICOES.contains(&primeira.as_str())));
            if segs.len() != 1 || !(caixa::toda_maiuscula(&nucleo) || entidade_minuscula) || nucleo.chars().filter(|c| c.is_alphabetic()).count() < 2 {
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

/// "FICTOLÂNDIA, Ministério dos Exemplos, Secretaria X. **Título**": os níveis da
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
    // 1. A autoria vai até o negrito ("FULANO, L. De La R. **Título**").
    if let Some(b) = t.find(NI) {
        let antes = t[..b].trim_end();
        if antes.ends_with(['.', ';']) {
            if let Some((a, e)) = ler_autores(antes.trim_end_matches(';')) {
                return Some((a, e, t[b..].to_string()));
            }
        }
    }
    // 2. Primeiro ". " cujo prefixo é uma lista de autores válida e cujo
    //    seguimento não é uma inicial ("A. V.").
    let inicial = Regex::new(r"^\p{Lu}\.").unwrap();
    for (p, _) in t.match_indices(". ") {
        let resto = &t[p + 2..];
        // ... nem um segundo autor ligado por "e" ("T. e BELTRANO, M.").
        if inicial.is_match(resto) || RE_E_AUTOR_INICIO.is_match(resto) {
            continue;
        }
        if let Some((a, e)) = ler_autores(&t[..p]) {
            return Some((a, e, resto.to_string()));
        }
    }
    // 3. Sem autor: entrada pelo título, com a primeira palavra em
    //    maiúsculas ("DICIONÁRIO de ...", "PERSONAL trainer."), título em
    //    destaque logo no início, ou evento ("CONGRESSO X, 8., 2009, ...").
    if RE_ENTRADA_TITULO.is_match(&sem_marcas(t)) || t.starts_with(NI) || RE_EVENTO_ENTRADA.is_match(t) {
        return Some((Vec::new(), false, t.to_string()));
    }
    None
}

re!(RE_AUTOR_DATA, r"^([^()]{2,250}?)\.?\s*\((\d{4}[a-z]?|[sS]\.\s?[fdFD]\.|n\.\s?d\.)(?:,[^)]{0,30})?\)[.,:]?\s+(\S.{9,})$");
re!(RE_SOBRENOME_APA, r"(?:^|,|&|\by\b|\be\b|\band\b)\s*([\p{Lu}][\p{L}'’\-]+(?:[ \-](?:[dD][aeiou]s?|del|van|von|[\p{Lu}][\p{L}'’\-]+))*)(?:\s\p{Lu}\.)?,\s*\p{Lu}(?:\.|$)");

/// Referência no estilo autor-data (APA, comum em artigos e em trabalhos em
/// espanhol): "Fulano, C. M., Beltrano, D. J. & Sicrano, P. (1999). Título...".
/// Fica como escrita no Word; autoria e ano servem para ligar as citações.
fn autor_data(t: &str) -> Option<Analisada> {
    let c = RE_AUTOR_DATA.captures(t)?;
    let autoria = sem_marcas(&c[1]).trim().to_string();
    if autoria.contains(NI) || autoria.split_whitespace().count() > 40 {
        return None;
    }
    let mut a = Analisada { autoria: autoria.clone(), literal: true, ..Default::default() };
    a.ano = c[2].to_string();
    if a.ano.to_lowercase().starts_with('s') || a.ano.starts_with('n') {
        a.ano = "s.d.".into();
    }
    for m in RE_SOBRENOME_APA.captures_iter(&autoria) {
        a.sobrenomes.push(dobrar(m[1].trim()));
    }
    if a.sobrenomes.is_empty() && autoria.trim_end_matches('.').contains(". ") {
        // "BRASIL. Constituição (1988)." é NBR 6023, não autor-data.
        return None;
    }
    if a.sobrenomes.is_empty() {
        // Entidade: "Empresa Ficticia, SL." / "Ministerio de Ejemplos."
        a.entidade = true;
        let nome = autoria.trim_end_matches(['.', ',']).split(", ").next().unwrap_or("").trim().to_string();
        a.sobrenomes.push(dobrar(&nome));
    }
    Some(a)
}

fn analisar(b: &Bruta) -> Option<Analisada> {
    let mut t = limpar(&RE_NUMERACAO.replace(&b.texto, ""));
    // "**ABNT** **NBR 6023**" é um destaque só; "**In**:" não é destaque.
    t = t.replace(&format!("{NF} {NI}"), " ").replace(&format!("{NF}{NI}"), "");
    t = t.replace(&format!("{NI}In{NF}:"), "In:").replace(&format!("{NI}In:{NF}"), "In:");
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
    // Citação de exemplo entre aspas, não referência.
    if t.starts_with(['“', '"', '‘']) || sem_marcas(&t).starts_with(['“', '"', '‘']) {
        return None;
    }
    if let Some(apa) = autor_data(&t) {
        return Some(apa);
    }
    let (autores, et_al, mut resto) = separar_autoria(&t)?;
    a.autoria = t[..t.len() - resto.len()].trim().to_string();
    a.entidade = !matches!(autores.first(), Some(Autor::Pessoa { .. }));
    if autores.is_empty() {
        // Entrada pelo título: a chamada usa a primeira palavra (NBR 10520 6.1.4).
        let primeira = sem_marcas(&resto).split_whitespace().find(|w| w.chars().count() > 2 || caixa::toda_maiuscula(w)).unwrap_or("").to_string();
        a.sobrenomes.push(dobrar(primeira.trim_matches(|c: char| !c.is_alphanumeric())));
    }
    let mut nomes = Vec::new();
    for au in &autores {
        match au {
            Autor::Pessoa { sobrenome, prenomes } => {
                let sob = caixa::nome(sobrenome);
                a.sobrenomes.push(dobrar(&sob));
                // "DE FULANO, Exemplo": o CSL tomaria "De" por partícula e o
                // poria no fim ("FULANO, Exemplo De"); as chaves mantêm o
                // sobrenome como o autor escreveu.
                let primeira = sob.split_whitespace().next().unwrap_or("").to_lowercase();
                if sob.contains(' ') && PARTICULAS.contains(&primeira.as_str()) {
                    nomes.push(format!("{{{sob}}}, {prenomes}"));
                } else {
                    nomes.push(format!("{sob}, {prenomes}"));
                }
            }
            Autor::Entidade(e) => {
                let e = &RE_QUALIFICADOR.replace(e, "").to_string();
                // "FICTOLÂNDIA. Ministério dos Exemplos. **Título**": a hierarquia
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
    // "FULANO, J. (org.)": responsável pela obra, não autor.
    if RE_RESPONSAVEL.is_match(&a.autoria) && !a.autores_bib.is_empty() {
        let eds = std::mem::take(&mut a.autores_bib);
        a.campo("editor", eds);
    }

    // --- título e resto ---
    let resto = resto.trim().to_string();
    let base = a.clone();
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
        // Fora dos padrões acima: leitura tolerante.
        a = base;
        if !literal(&mut a, &resto, url.is_some()) {
            return None;
        }
    }
    if let Some(u) = url {
        a.campo("url", u);
    }
    Some(a)
}

/// Abreviaturas que terminam em ponto sem terminar a frase.
const ABREVIATURAS: &[&str] = &[
    "n", "no", "nº", "v", "p", "f", "ed", "eds", "org", "orgs", "coord", "il", "col", "s", "l", "al", "et", "cap",
    "art", "inc", "dr", "dra", "jr", "sr", "sra", "ltda", "av", "prof", "vol", "nr", "fl", "fls", "trad", "rev",
    "atual", "ampl", "reimpr", "dep", "min", "seç", "pt", "jan", "fev", "mar", "abr", "jun", "jul", "ago", "set",
    "out", "nov", "dez", "séc", "op", "cit", "ibid", "id", "aum", "e-book", "cd", "dvd",
];

/// Fim da primeira frase: ". " que não vem depois de abreviatura ou inicial
/// e é seguido de maiúscula, dígito, colchete ou destaque. Devolve o índice
/// do ponto.
fn fim_de_frase(t: &str) -> Option<usize> {
    for (p, _) in t.match_indices(". ") {
        let antes = t[..p].rsplit([' ', '(', '[']).next().unwrap_or("");
        let palavra = antes.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if ABREVIATURAS.contains(&palavra.as_str()) || (palavra.chars().count() == 1 && antes.chars().all(|c| c.is_uppercase() || c == '.')) {
            continue;
        }
        let depois = t[p + 2..].chars().next().unwrap_or(' ');
        if depois.is_uppercase() || depois.is_ascii_digit() || depois == '[' || depois == NI || depois == '"' {
            return Some(p);
        }
    }
    None
}

/// Divide "título. resto" (com o título talvez em destaque e com subtítulo).
fn titulo_e_resto(r: &str) -> Option<(String, String)> {
    let r = r.trim();
    if let Some(sem_ni) = r.strip_prefix(NI) {
        let f = sem_ni.find(NF)?;
        let mut titulo = sem_ni[..f].trim().to_string();
        let mut depois = sem_ni[f + NF.len_utf8()..].trim_start().to_string();
        if let Some(sub) = depois.strip_prefix(':') {
            let sub = sub.trim_start();
            let p = fim_de_frase(sub).unwrap_or(sub.len());
            titulo = format!("{titulo}: {}", sub[..p].trim().trim_end_matches('.'));
            depois = sub[p..].to_string();
        }
        return Some((titulo, depois.trim_start_matches(['.', ',', ' ']).to_string()));
    }
    let p = fim_de_frase(r).or_else(|| r.find(NI)).unwrap_or(r.len());
    Some((r[..p].trim().to_string(), r[p..].trim_start_matches(['.', ' ']).to_string()))
}

/// Referência fora dos padrões que as funções acima formatam: basta achar o
/// título e o ano (ou "s.d.", ou nenhum, se for página da internet). Ela
/// fica como escrita no Word, com chave para as citações.
fn literal(a: &mut Analisada, resto: &str, tem_url: bool) -> bool {
    let r = resto.trim().trim_end_matches('.').trim().to_string() + ".";
    let Some((titulo, depois)) = titulo_e_resto(&r) else { return false };
    if sem_marcas(&titulo).trim().is_empty() {
        return false;
    }
    let ano = match RE_ANO_G.captures_iter(&depois).last().or_else(|| RE_ANO_G.captures_iter(&titulo).last()) {
        Some(c) => format!("{}{}", &c[1], c.get(2).map_or("", |m| m.as_str())),
        None if RE_SD.is_match(&depois) || tem_url => "s.d.".to_string(),
        None => return false,
    };
    a.ano = ano;
    a.literal = true;
    true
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
    // Só o ano: "Santa Catarina, [2015]" perderia o local.
    let so_ano = !RE_ANO.replace_all(&depois, "").chars().any(char::is_alphabetic);
    if tem_url && depois.split_whitespace().count() <= 3 && so_ano {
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

re!(RE_CIT_PAR, r"\(\s*([\p{L}'’\- ;.&,]+?),?\s+(\d{4}[a-z]?)(?:,\s*p\.\s*(\d+(?:\s*[-–]\s*\d+)?))?\s*\)");
re!(RE_CIT_NARR, r"\b(\p{Lu}[\p{L}'’\-]+)(\s+et\s+al\.)?\s+\((\d{4}[a-z]?)(?:,\s*p\.\s*(\d+(?:\s*[-–]\s*\d+)?))?\s*\)");

re!(RE_PAGINA, r"\bp\.(\d)");
re!(RE_CIT_APUD, r"\(([^()]*\bapud\b[^()]*)\)");

/// NBR 10520:2023 (6.1.1): autor na chamada em maiúsculas e minúsculas
/// ("FULANO" → "Fulano", "ASSOCIAÇÃO BRASILEIRA DE ..." → "Associação
/// Brasileira de ..."). Palavra de até 4 letras fica em maiúsculas (sigla:
/// "IBGE", "ABNT"), a não ser que seja sobrenome na lista ("FULA, Exemplo").
fn autoria_abnt(autoria: &str, r: &Referencias) -> String {
    let sobrenome = |w: &str| {
        let d = dobrar(w);
        r.entradas.iter().any(|e| !e.entidade && e.sobrenomes.iter().any(|s| *s == d)) || r.textos_manuais.iter().any(|t| t.starts_with(&format!("{d}, ")))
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
/// "BELTRANO; SICRANO, 2012" → "Beltrano; Sicrano, 2012".
pub fn grafia_da_chamada(t: &str) -> String {
    RE_PAGINA.replace_all(&autoria_abnt(t, &Referencias::default()), "p. $1").into_owned()
}

/// Chamada que fica como texto, na grafia da NBR 10520:2023: autor em
/// maiúsculas e minúsculas e "p. 32" com espaço.
fn grafia_abnt(original: &str, autoria: &str, r: &Referencias, trocas: &mut Vec<(usize, usize, String)>, inicio: usize) {
    let novo = grafia_texto(original, autoria, r);
    if novo != ast::escape_markup(original).replace("et al\\.", "et al.") {
        trocas.push((inicio, inicio + original.len(), novo));
    }
}

/// A chamada na grafia da NBR 10520:2023, já como marcação Typst.
fn grafia_texto(original: &str, autoria: &str, r: &Referencias) -> String {
    // Autores separados por ";", não por "&" (NBR 10520:2023 6.1.3).
    let novo = RE_PAGINA.replace_all(&original.replacen(autoria, &autoria_abnt(autoria, r).replace(" & ", "; "), 1), "p. $1").into_owned();
    ast::escape_markup(&novo).replace("et al\\.", "et al.")
}

/// Código da citação ligada: `#cite`/`#pag` para entrada do .bib; para
/// referência mantida como escrita, o texto da chamada com link para ela.
fn codigo_ligado(r: &Referencias, k: &str, original: &str, autoria: &str, cite: String) -> String {
    if r.literais.contains(k) {
        format!("#link(<{k}>)[{}]", grafia_texto(original, autoria, r))
    } else {
        cite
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

/// Sobrenomes de uma chamada: separados por ";" (NBR 10520), "&", ",", " e ",
/// " y " ou " and ".
fn nomes_da_chamada(autoria: &str) -> Vec<String> {
    RE_SEP_CHAMADA.split(autoria).map(|n| dobrar(n.trim())).filter(|n| !n.is_empty()).collect()
}
re!(RE_SEP_CHAMADA, r"\s*[;&,]\s*|\s+(?:e|y|and)\s+");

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
    // Sigla da entidade ("ABNT" para "Associação Brasileira de Normas Técnicas").
    let sigla = |s: &str| -> String { s.split_whitespace().filter(|w| !PARTICULAS.contains(w)).filter_map(|w| w.chars().next()).collect() };
    r.textos_manuais.iter().any(|t| t.contains(nome) && t.contains(ano))
        || r.entradas.iter().any(|e| e.sobrenomes.iter().any(|s| s == nome || (s.contains(' ') && sigla(s) == nome)) && e.ano == ano)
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
        // "Fulano; Beltrano" (NBR 10520), "Fulano & Beltrano", "Fulano, Beltrano y
        // Homey" (APA); entidade com "e" no nome ("Instituto ... de Geografia
        // e Estatística") só se a divisão não achar nada.
        let mut nomes = nomes_da_chamada(autoria);
        if achar(r, &nomes, et_al, &c[2]).is_none() {
            let inteiro: Vec<String> = autoria.split(';').map(|n| dobrar(n.trim())).filter(|n| !n.is_empty()).collect();
            if achar(r, &inteiro, et_al, &c[2]).is_some() {
                nomes = inteiro;
            }
        }
        // Autoria longa que não é entidade da lista: fica como texto.
        let longa = nomes.iter().any(|n| n.split_whitespace().count() > 4) && achar(r, &nomes, et_al, &c[2]).is_none();
        if nomes.is_empty() || longa {
            let todo = c.get(0).unwrap();
            if !nomes.is_empty() && !na_lista_manual(r, &nomes[0], &c[2]) {
                orfas.push(format!("{} ({})", autoria.trim(), &c[2]));
                notas.push(format!("\"{}\": {}", todo.as_str(), sem_ref));
            } else {
                so_texto(todo.as_str(), "a referência dela ficou como texto, não reconhecida", notas);
            }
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
                let codigo = codigo_ligado(r, &k, todo.as_str(), &c[1], codigo);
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
    // "(Fulano, 1972 apud BELTRANO, 1993)": o ano no meio impede RE_CIT_PAR.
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
        let et_al = c.get(2).is_some();
        let ano = &c[3];
        // Nome de várias palavras antes do parêntese: "Associação Brasileira
        // de Normas Técnicas (2011)". Inícios possíveis, do mais curto ao
        // mais longo.
        let fim_nome = c.get(1).unwrap().end();
        let mut inicios = vec![c.get(1).unwrap().start()];
        let mut pos = inicios[0];
        while inicios.len() < 9 {
            let antes = texto[..pos].trim_end_matches(' ');
            if antes.len() == pos {
                break;
            }
            let w_ini = antes.rfind(' ').map_or(0, |i| i + 1);
            let w = &antes[w_ini..];
            let maiuscula = w.chars().next().is_some_and(char::is_uppercase)
                && w.trim_end_matches(',').chars().all(|x| x.is_alphabetic() || matches!(x, '-' | '\'' | '’'));
            let particula = PARTICULAS.contains(&w) || matches!(w, "&" | "y" | "and");
            if !(maiuscula || particula) {
                break;
            }
            pos = w_ini;
            if maiuscula {
                inicios.push(w_ini);
            }
        }
        let achado = inicios.iter().rev().find_map(|&i| {
            let nome = &texto[i..fim_nome];
            achar(r, &[dobrar(nome)], et_al, ano).or_else(|| achar(r, &nomes_da_chamada(nome), et_al, ano)).map(|k| (i, k))
        });
        match achado {
            Some((ini, k)) => {
                let codigo = match pagina(c.get(4)) {
                    Some(p) => format!("#pag(<{k}>, \"{p}\")"),
                    None => format!("#pag(<{k}>)"),
                };
                let codigo = codigo_ligado(r, &k, &texto[ini..todo.end()], &c[1], codigo);
                notas.push(format!("\"{}\": citação ligada à referência @{k}", &texto[ini..todo.end()]));
                trocas.push((ini, todo.end(), codigo));
            }
            None => {
                let na_lista = inicios.iter().rev().find(|&&i| na_lista_manual(r, &dobrar(&texto[i..fim_nome]), ano));
                let mais_longo = *inicios.last().unwrap();
                let entidade = ENTIDADES.contains(&dobrar(texto[mais_longo..].split_whitespace().next().unwrap_or("")).as_str());
                let ini = if entidade { mais_longo } else { inicios[0] };
                let citado = &texto[ini..todo.end()];
                if let Some(&i) = na_lista {
                    so_texto(&texto[i..todo.end()], "a referência dela ficou como texto, não reconhecida", notas);
                } else if entidade || c[1].chars().nth(1).is_some_and(|x| x.is_lowercase()) {
                    // Só avisa se parece mesmo nome próprio de autor.
                    orfas.push(format!("{} ({ano})", &texto[ini..fim_nome]));
                    notas.push(format!("\"{citado}\": {}", sem_ref));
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
        assert_eq!(autoria_abnt("FULANO", &r), "Fulano");
        assert_eq!(autoria_abnt("BELTRANO; SICRANO", &r), "Beltrano; Sicrano");
        assert_eq!(autoria_abnt("FULANO et al.", &r), "Fulano et al.");
        assert_eq!(autoria_abnt("ASSOCIAÇÃO FICTÍCIA DE EXEMPLOS TÉCNICOS", &r), "Associação Fictícia de Exemplos Técnicos");
        assert_eq!(autoria_abnt("XPTO", &r), "XPTO");
        assert_eq!(autoria_abnt("VON FULANO; BELTRANO-SICRANO", &r), "Von Fulano; Beltrano-Sicrano");
        assert_eq!(grafia_da_chamada("BELTRANO; SICRANO, 2012, p.3"), "Beltrano; Sicrano, 2012, p. 3");
    }

    #[test]
    fn iniciais_com_ponto() {
        assert_eq!(iniciais("S.M"), "S. M.");
        assert_eq!(iniciais("T"), "T.");
        assert_eq!(iniciais("Fulano M."), "Fulano M.");
        assert_eq!(iniciais("L. P. de"), "L. P. de");
    }

    #[test]
    fn segundo_autor_com_e() {
        let (a, _) = ler_autores("FULANO, M. S. T. e BELTRANO, M. L. V. S.").unwrap();
        assert_eq!(a.len(), 2);
    }

    #[test]
    fn livro() {
        let a = analisar(&br("FULANO, Exemplo da; BELTRANO, X. Y. **[Livro fictício]**: subtítulo de exemplo. 2. ed. Cidade Exemplo: Editora Fictícia, 2020.")).unwrap();
        assert_eq!(a.tipo, "book");
        assert_eq!(a.sobrenomes, vec!["fulano", "beltrano"]);
        assert!(a.campos.contains(&("title", "Livro fictício: subtítulo de exemplo".into())));
        assert!(a.campos.contains(&("edition", "2".into())));
        assert!(a.campos.contains(&("publisher", "Editora Fictícia".into())));
    }

    #[test]
    fn artigo_com_doi() {
        let a = analisar(&br("FULANO, Exemplo Um; BELTRANO, Exemplo dos. Artigo fictício. **[Revista Fictícia & Exemplo]**, Cidade Exemplo, v. 20, n. 2, p. 517-533, 2014. DOI: 10.0000/exemplo-ficticio.2014. Disponível em: https://x.org/a. Acesso em: 8 maio 2026.")).unwrap();
        assert_eq!(a.tipo, "article");
        assert!(a.campos.contains(&("pages", "517--533".into())));
        assert!(a.campos.contains(&("urldate", "2026-05-08".into())));
        assert!(a.campos.contains(&("doi", "10.0000/exemplo-ficticio.2014".into())));
    }

    #[test]
    fn tcc() {
        let a = analisar(&br("FULANO, Exemplo Um Dois de. **[Trabalho fictício]**. 2021. 35f. Trabalho de Conclusão de Curso (Graduação em Licenciatura em Matemática) - Universidade Federal de Exemplo, Cidade Exemplo, 2021.")).unwrap();
        assert_eq!(a.tipo, "thesis");
        assert!(a.campos.contains(&("address", "Cidade Exemplo".into())));
        assert!(a.campos.contains(&("pagetotal", "35".into())));
    }

    #[test]
    fn hierarquia_vai_em_organization() {
        let a = analisar(&br("FICTOLÂNDIA. Ministério dos Exemplos. **[Documento Fictício]**. Cidade Exemplo: Editora Fictícia, 2018.")).unwrap();
        assert!(a.campos.contains(&("organization", "Ministério dos Exemplos".into())));
        assert!(a.campos.contains(&("title", "Documento Fictício".into())));
        let b = analisar(&br("FICTOLÂNDIA, Ministério dos Exemplos, Secretaria de Testes. **[Manual Fictício]**. Cidade Exemplo: Editora Fictícia, 1999.")).unwrap();
        assert!(b.campos.contains(&("organization", "Ministério dos Exemplos. Secretaria de Testes".into())));
    }

    #[test]
    fn et_al_e_intervalo_de_meses() {
        let a = analisar(&br("FULANO, J. et al. **[Livro fictício]**. Cidade Exemplo: Editora Fictícia, 2001.")).unwrap();
        assert!(a.autores_bib.ends_with(" and others"));
        let b = analisar(&br("BELTRANO, A. Artigo fictício. **[Revista Fictícia]**, Cidade Exemplo, v. 2, n. 1, p. 1-9, jan./abr. 2014.")).unwrap();
        assert!(b.campos.contains(&("date", "2014-01".into())));
        assert!(b.campos.contains(&("note", "mês final: abr.".into())));
    }

    #[test]
    fn mantidas_como_escritas() {
        // Fora dos padrões formatados: fica como escrita, com autoria e ano.
        let a = analisar(&br("ASSOCIAÇÃO FICTÍCIA DE EXEMPLOS. **[Norma 0000]**: norma de exemplo. Cidade Exemplo, 2012b. 8p.")).unwrap();
        assert!(a.literal && a.entidade);
        assert_eq!(a.ano, "2012b");
        let b = analisar(&br("FULANO E BELTRANO, M.; SICRANO, R. Texto fictício. In: **[XXIII SIMPÓSIO FICTÍCIO DE EXEMPLOS]**, 2019, Cidade Exemplo.")).unwrap();
        assert_eq!(b.sobrenomes, vec!["fulano e beltrano".to_string(), "sicrano".to_string()]);
        // fora da norma: autores separados por vírgula
        let e = analisar(&br("Fulano, P.J., Beltrano, Y. Fictitious example paper. **[Fict J Examples]**., 1997, 15:76-81.")).unwrap();
        assert_eq!(e.sobrenomes, vec!["fulano".to_string(), "beltrano".to_string()]);
        assert_eq!(e.ano, "1997");
        // formatadas: entrada pelo título e organizador
        let c = analisar(&br("DICIONÁRIO de exemplos fictícios. Cidade Exemplo: Editora Fictícia, 2010.")).unwrap();
        assert!(!c.literal);
        assert_eq!(c.sobrenomes, vec!["dicionario".to_string()]);
        let d = analisar(&br("FULANO, Exemplo (org.). **[Coletânea fictícia]**. Cidade Exemplo: Editora Fictícia, 2011.")).unwrap();
        assert!(!d.literal && d.autores_bib.is_empty() && d.campos.iter().any(|(k, _)| *k == "editor"));
        // citação de exemplo entre aspas e instruções não são referência
        assert!(analisar(&br("“Segundo Fulano et al. (2024), o exemplo é fictício.”")).is_none());
        assert!(!parece_referencia("5.1.1.2 – Livro: um só autor"));
        assert!(!parece_referencia("title={A Fictitious Example Book},"));
    }

    #[test]
    fn autor_data_apa() {
        let a = analisar(&br("Fulano, C.M., Beltrano, D.J. & Sicrano, P. (1999) Libro ficticio de ejemplo. Ciudad Ejemplo: Editorial Ficticia.")).unwrap();
        assert!(a.literal);
        assert_eq!(a.ano, "1999");
        assert_eq!(a.sobrenomes, vec!["fulano".to_string(), "beltrano".to_string(), "sicrano".to_string()]);
        let b = analisar(&br("Fulano-Beltrano, A., Sicrano, L. S., & Mengano-Zutano, J. C. (2012). Artículo ficticio. *Revista Ficticia*, 2(1), 1-9.")).unwrap();
        assert_eq!(b.sobrenomes[0], "fulano-beltrano");
        let f = analisar(&br("Fuláno M., A. A. (2015). Libro ficticio. Ciudad Ejemplo: Editorial Ficticia.")).unwrap();
        assert_eq!(f.sobrenomes, vec!["fulano".to_string()]);
        let c = analisar(&br("Empresa Ficticia, SL. (s.f.). Texto de ejemplo. Fictolandia.")).unwrap();
        assert!(c.entidade);
        assert_eq!(c.ano, "s.d.");
        assert!(autor_data("FICTOLÂNDIA. Constituição (1900). Constituição da República Fictícia. Cidade Exemplo: Editora Fictícia, 1900.").is_none());
    }

    #[test]
    fn sem_negrito() {
        let a = analisar(&br("AUTOR, A. Título do livro fictício. 2. ed. Cidade Exemplo: Editora Exemplo, 2020.")).unwrap();
        assert_eq!(a.tipo, "book");
        assert!(a.campos.contains(&("title", "Título do livro fictício".into())));
        let b = analisar(&br("SOBRENOME, N. Título do artigo fictício. Revista Exemplo, Cidade Exemplo, v. 10, n. 2, p. 33-48, 2019.")).unwrap();
        assert_eq!(b.tipo, "article");
        assert!(b.campos.contains(&("journal", "Revista Exemplo".into())));
    }

    #[test]
    fn evento() {
        let a = analisar(&br("FULANO, Exemplo Um. Texto fictício. In: ENCONTRO FICTÍCIO DE EXEMPLOS, 12., 2016, Cidade Exemplo. **[Anais]** [...]. Cidade Exemplo: Editora Fictícia, 2016. p. 1-10.")).unwrap();
        assert_eq!(a.tipo, "inproceedings");
        assert!(a.campos.contains(&("eventtitle", "Encontro Fictício de Exemplos, 12.".into())), "{:?}", a.campos);
    }
}

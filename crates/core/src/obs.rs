//! Observações da conversão: cada uma ganha um número (W2T-0001), vai como
//! comentário `// W2T-0001 [tipo] texto` logo acima do ponto do .typ e é
//! reunida em `observacoes-conversao.typ`, com arquivo e linha.
//!
//! Durante a conversão as observações são registradas aqui (uma lista por
//! thread, zerada em `iniciar`) com um número provisório; `numerar` dá os
//! números definitivos na ordem em que aparecem nos arquivos.

use crate::ast;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::Path;

struct Registro {
    tipo: &'static str,
    texto: String,
    /// Texto do bloco (ou URL de imagem) acima do qual vai o comentário,
    /// para as que são posicionadas depois (`posicionar`).
    busca: Option<String>,
}

thread_local! {
    static REGS: RefCell<Vec<Registro>> = const { RefCell::new(Vec::new()) };
}

pub fn iniciar() {
    REGS.with(|r| r.borrow_mut().clear());
}

fn uma_linha(t: &str) -> String {
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    // `*/` fecharia o comentário em linha.
    t.replace("*/", "* /")
}

fn registrar(tipo: &'static str, texto: &str, busca: Option<String>) -> usize {
    REGS.with(|r| {
        let mut r = r.borrow_mut();
        r.push(Registro { tipo, texto: uma_linha(texto), busca });
        r.len()
    })
}

/// Textos registrados desde `iniciar`, que saem da lista.
pub(crate) fn tirar() -> Vec<String> {
    REGS.with(|r| r.borrow_mut().drain(..).map(|x| x.texto).collect())
}

/// Marca provisória; `numerar` a troca pelo número definitivo.
fn marca(k: usize) -> String {
    format!("W2T-?{k}?")
}

/// Comentário de linha, para ir num RawBlock acima do bloco.
pub fn linha(tipo: &'static str, texto: &str) -> String {
    let k = registrar(tipo, texto, None);
    format!("// {} [{tipo}] {}", marca(k), uma_linha(texto))
}

pub fn bloco(tipo: &'static str, texto: &str) -> Value {
    json!({"t": "RawBlock", "c": ["typst", linha(tipo, texto)]})
}

/// Comentário em linha (`/* */`), para dentro de nota de rodapé ou item de lista.
pub fn em_linha(tipo: &'static str, texto: &str) -> Value {
    let k = registrar(tipo, texto, None);
    json!({"t": "RawInline", "c": ["typst", format!("/* {} [{tipo}] {} */ ", marca(k), uma_linha(texto))]})
}

/// Observação sem ponto no texto (vai só para o arquivo).
pub fn geral(texto: &str) {
    registrar("geral", texto, None);
}

/// Observação a pôr acima do bloco que contém `busca` (texto ou URL de
/// imagem); se nenhum contiver, fica sem ponto no texto.
pub fn pendente(tipo: &'static str, texto: &str, busca: &str) {
    registrar(tipo, texto, Some(busca.to_string()));
}

/// Põe os comentários das observações pendentes acima do bloco (no nível mais
/// interno de Div) que contém o texto ou a URL buscada.
pub fn posicionar(blocos: &mut Vec<Value>) {
    let pendentes: Vec<(usize, String)> = REGS.with(|r| {
        r.borrow().iter().enumerate().filter_map(|(i, x)| x.busca.clone().map(|b| (i + 1, b))).collect()
    });
    for (k, busca) in pendentes {
        if inserir(blocos, k, &busca) {
            REGS.with(|r| r.borrow_mut()[k - 1].busca = None);
        }
    }
}

fn inserir(blocos: &mut Vec<Value>, k: usize, busca: &str) -> bool {
    let contem = |b: &Value| ast::block_text(b).contains(busca) || b.to_string().contains(&format!("\"{busca}\""));
    let Some(i) = blocos.iter().position(|b| ast::tag(b) != "RawBlock" && contem(b)) else {
        return false;
    };
    if ast::tag(&blocos[i]) == "Div" {
        if let Some(Value::Array(filhos)) = blocos[i].get_mut("c").and_then(|c| c.get_mut(1)) {
            if inserir(filhos, k, busca) {
                return true;
            }
        }
    }
    let (tipo, texto) = REGS.with(|r| {
        let r = r.borrow();
        (r[k - 1].tipo, r[k - 1].texto.clone())
    });
    blocos.insert(i, json!({"t": "RawBlock", "c": ["typst", format!("// {} [{tipo}] {texto}", marca(k))]}));
    true
}

/// Troca as marcas provisórias pelos números definitivos, na ordem dos
/// arquivos e das linhas, e grava `observacoes-conversao.typ`. `arquivos`:
/// (caminho relativo, conteúdo), na ordem de leitura do documento. Devolve os
/// conteúdos renumerados.
pub fn numerar(pasta: &Path, mut arquivos: Vec<(String, String)>, origem: &str) -> std::io::Result<Vec<(String, String)>> {
    let regs = REGS.with(|r| std::mem::take(&mut *r.borrow_mut()));
    let re = regex::Regex::new(r"W2T-\?(\d+)\?").unwrap();
    let mut novo_de = vec![0usize; regs.len() + 1];
    let mut onde: Vec<Option<(String, usize)>> = vec![None; regs.len() + 1];
    let mut n = 0;
    for (nome, conteudo) in arquivos.iter_mut() {
        let mut saida = String::with_capacity(conteudo.len());
        for (i, l) in conteudo.lines().enumerate() {
            let l = re.replace_all(l, |c: &regex::Captures| {
                let k: usize = c[1].parse().unwrap();
                if novo_de[k] == 0 {
                    n += 1;
                    novo_de[k] = n;
                    onde[k] = Some((nome.clone(), i + 1));
                }
                format!("W2T-{:04}", novo_de[k])
            });
            saida.push_str(&l);
            saida.push('\n');
        }
        *conteudo = saida;
    }
    // As que não foram parar em nenhum arquivo vêm depois.
    for k in 1..=regs.len() {
        if novo_de[k] == 0 {
            n += 1;
            novo_de[k] = n;
        }
    }

    const ORDEM: [(&str, &str); 5] = [
        ("citação", "Citações"),
        ("referência", "Referências"),
        ("figura", "Figuras"),
        ("legenda", "Legendas"),
        ("geral", "Gerais (sem ponto no texto)"),
    ];
    // Texto do usuário vai como string Typst: nada nele vira marcação.
    let st = |t: &str| format!("#\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\""));
    let mut doc = format!(
        "// Gerado pelo word2typ: observações da conversão de {}.\n\
         #set page(paper: \"a4\", margin: 2cm)\n\
         #set text(lang: \"pt\", size: 10pt)\n\
         #set par(justify: false)\n\
         = Observações da conversão\n\n\
         Arquivo convertido: {}\n\n\
         Cada observação tem um número (W2T-0001...). No .typ, o mesmo número aparece num \
         comentário logo acima do ponto a conferir: procure-o com a busca do editor.\n\n\
         As citações e referências estão todas aqui, não só as que deram problema: o \
         word2typ as reconhece por padrões de texto e convém conferir.\n",
        uma_linha(origem),
        st(origem)
    );
    let conta = |tipo: &str, trecho: &str| regs.iter().filter(|r| r.tipo == tipo && r.texto.contains(trecho)).count();
    let (cit, refs) = (conta("citação", ""), conta("referência", ""));
    if cit + refs > 0 {
        doc += &format!(
            "\n*Resumo:* {cit} citação(ões): {} ligada(s) à lista, {} sem referência correspondente, {} como texto; \
             {} referência(s): {} formatada(s) pelo abntyp, {} mantida(s) como escritas e {} não reconhecida(s); \
             {} parágrafo(s) que não parecem referência.\n",
            conta("citação", "ligada à referência"),
            conta("citação", "SEM referência") + conta("citação", "não há lista"),
            conta("citação", "fica como texto"),
            refs - conta("referência", "não parece referência"),
            conta("referência", ": reconhecida"),
            conta("referência", "fica como escrita no Word"),
            conta("referência", "NÃO reconhecida"),
            conta("referência", "não parece referência"),
        );
    }
    let mut idx: Vec<usize> = (1..=regs.len()).collect();
    idx.sort_by_key(|&k| novo_de[k]);
    for (tipo, titulo) in ORDEM {
        let deste: Vec<usize> = idx.iter().copied().filter(|&k| regs[k - 1].tipo == tipo).collect();
        if deste.is_empty() {
            continue;
        }
        doc += &format!("\n== {titulo} ({})\n\n", deste.len());
        for k in deste {
            let lugar = match &onde[k] {
                Some((arq, l)) => format!(" — `{arq}:{l}`"),
                None => String::new(),
            };
            doc += &format!("- *W2T-{:04}*{lugar}: {}\n", novo_de[k], st(&regs[k - 1].texto));
        }
    }
    std::fs::write(pasta.join("observacoes-conversao.typ"), doc)?;
    Ok(arquivos)
}

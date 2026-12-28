//! Núcleo do word2typ: lê .docx com o pandoc, aplica as regras do modo
//! escolhido (ferrmat ou ABNT), gera o .typ e compila o PDF.

pub mod abnt;
pub mod ast;
pub mod caixa;
pub mod comum;
pub mod compile;
pub mod docx;
pub mod ferrmat;
pub mod obs;
pub mod pandoc;
pub mod referencias;
pub mod relatorio;
pub mod word;
mod xml;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;

pub use abnt::{Metadados, TipoAbnt};
pub use ferrmat::{NivelCaixas, Sugestao};

/// Saída escolhida pelo usuário.
#[derive(Debug, Clone)]
pub enum Modo {
    /// `escolhas`: id da sugestão → aceitar/recusar (tela de revisão).
    Ferrmat { nivel: NivelCaixas, escolhas: std::collections::HashMap<usize, bool> },
    Abnt { tipo: TipoAbnt, meta: Metadados, fonte: String },
}

#[derive(Debug, Clone)]
pub struct Opcoes {
    pub entrada: PathBuf,
    /// Pasta onde ficam `documento.typ`, `capitulos/`, `figuras/`,
    /// `observacoes-conversao.typ` e `documento.pdf`.
    pub pasta_saida: PathBuf,
    pub modo: Modo,
    pub gerar_pdf: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resultado {
    pub typ: PathBuf,
    pub pdf: Option<PathBuf>,
    /// `observacoes-conversao.pdf` (ou `.typ`, sem PDF).
    pub observacoes: PathBuf,
    pub sugestoes: Vec<Sugestao>,
    pub avisos: Vec<String>,
    /// O que corrigir, conferir e o que foi feito.
    pub relatorio: Vec<relatorio::Achado>,
    /// Avisos do compilador Typst (também em `avisos`).
    pub avisos_typst: Vec<String>,
    /// Número de páginas do PDF (0 se o PDF não foi gerado).
    pub paginas: usize,
    /// Documento compilado, para a pré-visualização (não vai para o JSON).
    #[serde(skip)]
    pub documento: Option<typst_layout::PagedDocument>,
}

fn meta_texto(meta: &Value, chave: &str) -> Option<String> {
    let v = meta.get(chave)?;
    let texto = match ast::tag(v) {
        "MetaInlines" => ast::inlines_text(ast::content(v)),
        "MetaString" => ast::content(v).as_str()?.to_string(),
        "MetaList" => ast::content(v)
            .as_array()?
            .iter()
            .map(|x| ast::inlines_text(ast::content(x)))
            .collect::<Vec<_>>()
            .join("; "),
        _ => return None,
    };
    let t = texto.trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// Imagens EMF, WMF, TIFF... (comuns em Word antigo) não abrem no Typst e
/// impedem a compilação. Cada uma passa a apontar para um SVG de aviso, o que
/// mantém a figura, a legenda e a numeração no lugar.
/// Converte uma imagem que o Typst não lê: EMF e WMF viram SVG, TIFF e BMP
/// viram PNG, gravados ao lado com a extensão acrescentada. Devolve a
/// extensão nova, ou `None` se não deu.
fn converter_imagem(caminho: &Path, ext: &str) -> Option<&'static str> {
    match ext {
        "emf" | "wmf" => {
            let bytes = std::fs::read(caminho).ok()?;
            let bytes = if ext == "wmf" { wmf_ajustado(&bytes) } else { emf_recorte_ajustado(emf_sem_emf_mais(&bytes)) };
            let svg = metafile::to_svg(&bytes, Default::default()).ok()?.svg;
            std::fs::write(format!("{}.svg", caminho.display()), svg).ok()?;
            Some("svg")
        }
        "tif" | "tiff" | "bmp" => {
            let img = image::open(caminho).ok()?;
            img.save_with_format(format!("{}.png", caminho.display()), image::ImageFormat::Png).ok()?;
            Some("png")
        }
        _ => None,
    }
}

/// Dois ajustes no WMF para o conversor (metafile 1.0):
/// - sem o cabeçalho "placeable" (22 bytes): com ele, o desenho sai deslocado
///   quando a origem da janela não é zero; sem ele, a caixa vem do próprio
///   desenho (o tamanho na página vem do .docx);
/// - a paleta (CREATEPALETTE) não ocupa lugar na tabela de objetos do
///   conversor e os objetos seguintes ficam com o número errado ("invalid
///   object handle"): ela vira uma caneta nula, que ocupa o lugar, e
///   SELECTPALETTE/REALIZEPALETTE saem.
fn wmf_ajustado(b: &[u8]) -> Vec<u8> {
    let u16_ = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_ = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut i = if b.len() >= 22 && u32_(0) == 0x9AC6_CDD7 { 22 } else { 0 };
    if b.len() < i + 18 {
        return b.to_vec();
    }
    let cab = u16_(i + 2) as usize * 2;
    if cab < 18 || b.len() < i + cab {
        return b.to_vec();
    }
    let mut out = b[i..i + cab].to_vec();
    i += cab;
    while i + 6 <= b.len() {
        let tam = u32_(i) as usize * 2;
        let funcao = u16_(i + 4);
        if tam < 6 || i + tam > b.len() {
            return b.to_vec();
        }
        match funcao {
            // META_CREATEPALETTE → META_CREATEPENINDIRECT (PS_NULL)
            0x00F7 => out.extend_from_slice(&[8, 0, 0, 0, 0xFA, 0x02, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            // META_SELECTPALETTE, META_REALIZEPALETTE
            0x0234 | 0x0035 => {}
            _ => out.extend_from_slice(&b[i..i + tam]),
        }
        i += tam;
    }
    let palavras = (out.len() / 2) as u32;
    out[6..10].copy_from_slice(&palavras.to_le_bytes());
    out
}

/// EMR_STRETCHDIBITS com recorte da origem um pouco maior que o bitmap (o
/// Office grava assim: 1216 de largura para um bitmap de 1215): o conversor
/// recusa a imagem inteira. O recorte é limitado ao tamanho do bitmap.
fn emf_recorte_ajustado(mut b: Vec<u8>) -> Vec<u8> {
    let le = |b: &[u8], i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut i = 0;
    while i + 8 <= b.len() {
        let tipo = le(&b, i);
        let tam = le(&b, i + 4) as usize;
        if tam < 8 || i + tam > b.len() {
            break;
        }
        // EMR_STRETCHDIBITS: xSrc 32, ySrc 36, cxSrc 40, cySrc 44, offBmiSrc 48.
        if tipo == 81 && tam >= 80 {
            let bmi = i + le(&b, i + 48) as usize;
            if bmi + 12 <= i + tam {
                let (w, h) = (le(&b, bmi + 4), le(&b, bmi + 8).abs());
                let (xs, ys) = (le(&b, i + 32), le(&b, i + 36));
                let cx = le(&b, i + 40).min(w - xs).max(0);
                let cy = le(&b, i + 44).min(h - ys).max(0);
                b[i + 40..i + 44].copy_from_slice(&cx.to_le_bytes());
                b[i + 44..i + 48].copy_from_slice(&cy.to_le_bytes());
            }
        }
        i += tam;
    }
    b
}

/// EMF+ "dual" (o que o Office grava): os registros EMF+ vão em comentários
/// e repetem o desenho dos registros EMF comuns. O conversor ainda não
/// desenha o texto do EMF+, então ficam só os registros comuns, que trazem
/// tudo. Arquivo só EMF+ (sem desenho comum) ou que não é EMF fica como está.
fn emf_sem_emf_mais(b: &[u8]) -> Vec<u8> {
    let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    if b.len() < 88 || u(0) != 1 || &b[40..44] != b" EMF" {
        return b.to_vec();
    }
    let mut out = Vec::with_capacity(b.len());
    let (mut i, mut n, mut tirados) = (0usize, 0u32, 0u32);
    while i + 8 <= b.len() {
        let (tipo, tam) = (u(i), u(i + 4) as usize);
        if tam < 8 || i + tam > b.len() {
            return b.to_vec();
        }
        // EMR_COMMENT (70) com a assinatura "EMF+"
        if tipo == 70 && tam >= 16 && u(i + 12) == 0x2B46_4D45 {
            tirados += 1;
        } else {
            out.extend_from_slice(&b[i..i + tam]);
            n += 1;
        }
        i += tam;
    }
    // Só cabeçalho e fim: era EMF+ puro.
    if tirados == 0 || n <= 3 {
        return b.to_vec();
    }
    let total = out.len() as u32;
    out[48..52].copy_from_slice(&total.to_le_bytes());
    out[52..56].copy_from_slice(&n.to_le_bytes());
    out
}

fn trocar_imagens_sem_suporte(v: &mut Value, pasta: &Path) -> Vec<String> {
    const LIDOS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "svg", "webp", "pdf"];
    let mut trocadas = Vec::new();
    fn visitar(v: &mut Value, pasta: &Path, lidos: &[&str], trocadas: &mut Vec<String>) {
        match v {
            Value::Array(a) => a.iter_mut().for_each(|x| visitar(x, pasta, lidos, trocadas)),
            Value::Object(o) => {
                if o.get("t").and_then(Value::as_str) == Some("Image") {
                    if let Some(url) = o.get("c").and_then(|c| c[2][0].as_str()).map(String::from) {
                        let ext = Path::new(&url).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                        if !lidos.contains(&ext.as_str()) && !url.starts_with("http") {
                            if let Some(novo) = converter_imagem(&pasta.join(&url), &ext) {
                                o.get_mut("c").unwrap()[2][0] = Value::String(format!("{url}.{novo}"));
                                obs::pendente(
                                    "figura",
                                    &format!("imagem {} convertida para {}: confira se o desenho saiu completo", ext.to_uppercase(), novo.to_uppercase()),
                                    &format!("{url}.{novo}"),
                                );
                                // Sem largura no .docx (objeto OLE), vale a do SVG; a
                                // de mais de 14 cm `comum::limitar_imagens` reduz.
                                let largura = std::fs::read_to_string(pasta.join(format!("{url}.{novo}")))
                                    .ok()
                                    .and_then(|svg| svg.split("width=\"").nth(1)?.split('"').next()?.parse::<f64>().ok());
                                if let (Some(w), Some(Value::Array(kv))) = (largura, o.get_mut("c").and_then(|c| c[0].get_mut(2))) {
                                    if !kv.iter().any(|p| p[0] == "width") {
                                        kv.push(serde_json::json!(["width", format!("{:.2}in", w / 96.0)]));
                                    }
                                }
                                o.values_mut().for_each(|x| visitar(x, pasta, lidos, trocadas));
                                return;
                            }
                            let nome = Path::new(&url).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            let svg = format!(
                                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400\" height=\"120\"><rect x=\"1\" y=\"1\" width=\"398\" height=\"118\" fill=\"none\" stroke=\"black\" stroke-dasharray=\"6 4\"/><text x=\"200\" y=\"55\" font-size=\"16\" text-anchor=\"middle\" font-family=\"sans-serif\">Imagem {} não convertida</text><text x=\"200\" y=\"80\" font-size=\"12\" text-anchor=\"middle\" font-family=\"sans-serif\">{}</text></svg>",
                                ext.to_uppercase(),
                                nome.replace('&', "&amp;").replace('<', "&lt;")
                            );
                            let novo = format!("{url}.svg");
                            if std::fs::write(pasta.join(&novo), svg).is_ok() {
                                obs::pendente("figura", &format!("imagem {nome} não convertida: ficou um quadro de aviso; salve-a como PNG ou SVG no Word"), &novo);
                                o.get_mut("c").unwrap()[2][0] = Value::String(novo);
                                trocadas.push(nome);
                            }
                        }
                    }
                }
                o.values_mut().for_each(|x| visitar(x, pasta, lidos, trocadas));
            }
            _ => {}
        }
    }
    visitar(v, pasta, &LIDOS, &mut trocadas);
    trocadas
}

/// O pandoc extrai as imagens para `figuras/media/`; elas passam para
/// `figuras/`.
fn achatar_figuras(v: &mut Value, pasta: &Path) {
    let media = pasta.join("figuras").join("media");
    if let Ok(arqs) = std::fs::read_dir(&media) {
        for a in arqs.flatten() {
            let _ = std::fs::rename(a.path(), pasta.join("figuras").join(a.file_name()));
        }
        let _ = std::fs::remove_dir(&media);
    }
    fn visitar(v: &mut Value) {
        match v {
            Value::Array(a) => a.iter_mut().for_each(visitar),
            Value::Object(o) => {
                if o.get("t").and_then(Value::as_str) == Some("Image") {
                    if let Some(url) = o.get_mut("c").and_then(|c| c.get_mut(2)).and_then(|c| c.get_mut(0)) {
                        if let Some(resto) = url.as_str().and_then(|u| u.strip_prefix("figuras/media/")) {
                            *url = Value::String(format!("figuras/{resto}"));
                        }
                    }
                }
                o.values_mut().for_each(visitar);
            }
            _ => {}
        }
    }
    visitar(v);
}

/// Separa as seções primárias do texto (marcadas por `abnt::MARCA_CAPITULO`)
/// em `capitulos/NN-titulo.typ`, incluídos no principal com `#include`. Só
/// separa se `separar` e houver pelo menos dois capítulos; as marcas saem.
fn separar_capitulos(typ: &str, separar: bool) -> (String, Vec<(String, String)>) {
    let n = typ.lines().filter(|l| l.starts_with(abnt::MARCA_CAPITULO)).count();
    let mut principal = String::new();
    let mut capitulos: Vec<(String, String)> = Vec::new();
    let mut no_capitulo = false;
    // O arquivo incluído não enxerga os imports do principal.
    let imports: String = typ.lines().filter(|l| l.starts_with("#import ")).map(|l| format!("{l}\n")).collect();
    for l in typ.lines() {
        if let Some(titulo) = l.strip_prefix(abnt::MARCA_CAPITULO) {
            if separar && n >= 2 {
                let mut slug: String = referencias::dobrar(titulo)
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                while slug.contains("--") {
                    slug = slug.replace("--", "-");
                }
                let slug: String = slug.trim_matches('-').chars().take(40).collect();
                let slug = slug.trim_end_matches('-');
                let nome = format!("capitulos/{:02}-{}.typ", capitulos.len() + 1, if slug.is_empty() { "capitulo" } else { slug });
                principal += &format!("#include \"{nome}\"\n");
                capitulos.push((nome, format!("// Incluído por documento.typ. Observações da conversão: ../observacoes-conversao.typ\n{imports}")));
                no_capitulo = true;
            }
            continue;
        }
        if l == abnt::MARCA_PRINCIPAL {
            no_capitulo = false;
            continue;
        }
        match capitulos.last_mut() {
            // Caminho a partir da raiz do projeto (a pasta do documento.typ).
            Some((_, c)) if no_capitulo => {
                *c += &l.replace("image(\"figuras/", "image(\"/figuras/");
                *c += "\n";
            }
            _ => {
                principal += l;
                principal += "\n";
            }
        }
    }
    (principal, capitulos)
}

/// Converte um .docx conforme as opções.
pub fn converter(op: &Opcoes) -> Result<Resultado> {
    std::fs::create_dir_all(&op.pasta_saida)
        .with_context(|| format!("não foi possível criar {}", op.pasta_saida.display()))?;
    let pasta = op.pasta_saida.canonicalize()?;
    let entrada = op.entrada.canonicalize().with_context(|| format!("arquivo não encontrado: {}", op.entrada.display()))?;

    // Cópia do .docx com sombreamento, bordas e caixas de texto marcados como
    // estilos, para que o pandoc os preserve.
    let temp = pasta.join(".word2typ-entrada.docx");
    let lido = match docx::preparar(&entrada, &temp) {
        Ok(_) => pandoc::read_docx(&temp, &pasta),
        Err(_) => pandoc::read_docx(&entrada, &pasta),
    };
    let _ = std::fs::remove_file(&temp);
    let mut doc = lido?;
    obs::iniciar();
    achatar_figuras(&mut doc["blocks"], &pasta);
    let mut avisos = Vec::new();
    let trocadas = trocar_imagens_sem_suporte(&mut doc["blocks"], &pasta);
    if !trocadas.is_empty() {
        avisos.push(format!(
            "{} imagem(ns) em formato que o Typst não lê ({}) ficaram como um quadro de aviso no PDF; salve-as como PNG ou SVG no Word e converta de novo.",
            trocadas.len(),
            trocadas.join(", ")
        ));
    }
    let blocos: Vec<Value> = comum::normalizar(doc["blocks"].as_array().cloned().unwrap_or_default());
    let mut blocos = comum::tabelas_de_texto(blocos);
    let inferidos = comum::inferir_titulos(&mut blocos);
    if inferidos > 0 {
        avisos.push(format!(
            "O Word não usa estilos de título; {inferidos} parágrafo(s) curtos em negrito viraram títulos. Confira."
        ));
    }
    let blocos = comum::legendas(blocos);
    let orfas = comum::legendas_sem_ilustracao(&blocos);
    for l in &orfas {
        obs::pendente("legenda", &format!("legenda \"{l}\" sem imagem ou tabela ao lado: o Word pode ter ali um desenho, SmartArt ou gráfico que o conversor não lê"), l);
    }
    if !orfas.is_empty() {
        avisos.push(format!(
            "Legenda(s) sem imagem ou tabela ao lado: {}. O Word pode ter ali um desenho, SmartArt ou gráfico que o conversor não lê; insira a ilustração como imagem.",
            orfas.iter().map(|l| format!("\"{l}\"")).collect::<Vec<_>>().join("; ")
        ));
    }
    let props = docx::propriedades(&entrada);
    let titulo_docx = meta_texto(&doc["meta"], "title").or(props.titulo.clone());
    // Autor de uma palavra só ("ICET", "Usuário") é quem criou o modelo, não o autor.
    let autor_docx = meta_texto(&doc["meta"], "author").or(props.autor).filter(|a| a.split_whitespace().count() >= 2);

    let mut sugestoes = Vec::new();
    let (preambulo, novos_blocos) = match &op.modo {
        Modo::Ferrmat { nivel, escolhas } => {
            let versao = compile::versao_embutida("ferrmat").context("Ferrmat não está embutido")?;
            let mut blocos = blocos;
            // Se o Word já traz o autor logo abaixo do título, não repete no preâmbulo.
            let autor_no_texto = match (&autor_docx, blocos.first()) {
                (Some(a), Some(b)) => ast::block_text(b).trim() == a.trim(),
                _ => false,
            };
            if autor_no_texto {
                blocos.remove(0);
            }
            let (b, s) = ferrmat::transformar(blocos, *nivel, escolhas);
            sugestoes = s;
            (ferrmat::preambulo(&versao, titulo_docx.as_deref(), autor_docx.as_deref()), b)
        }
        Modo::Abnt { tipo, meta, fonte } => {
            let versao = compile::versao_embutida("abntyp").context("abntyp não está embutido")?;
            // Parágrafo com estilo Título no Word vale; o título das
            // propriedades do arquivo só se a capa não tiver um.
            let mut m = meta.clone();
            m.titulo = m.titulo.or(meta_texto(&doc["meta"], "title"));
            let (b, rel) = abnt::montar(blocos, *tipo, &m, fonte, &versao, autor_docx, props.titulo.clone());
            avisos.extend(rel.avisos);
            if let Some(bib) = rel.bib {
                std::fs::write(pasta.join("referencias.bib"), bib)?;
            }
            (String::new(), b)
        }
    };
    doc["blocks"] = Value::Array(comum::sem_links_quebrados(novos_blocos));
    comum::quebrar_palavras_longas(&mut doc["blocks"]);
    comum::limitar_imagens(&mut doc["blocks"]);
    if let Some(Value::Array(bs)) = doc.get_mut("blocks") {
        obs::posicionar(bs);
    }
    // O pandoc não precisa repetir título/autor: o preâmbulo cuida disso.
    doc["meta"] = Value::Object(Default::default());
    let corpo = pandoc::write_typst(&doc)?;

    let cabecalho = "// Observações da conversão (citações, referências, figuras...): veja\n\
                     // observacoes-conversao.typ. Cada uma tem um número (W2T-0001...), repetido\n\
                     // num comentário logo acima do ponto a conferir.\n";
    let completo = format!("{cabecalho}{preambulo}{corpo}");
    let separar = matches!(&op.modo, Modo::Abnt { tipo, .. } if *tipo != TipoAbnt::Artigo);
    let (principal, capitulos) = separar_capitulos(&completo, separar);
    let _ = std::fs::remove_dir_all(pasta.join("capitulos"));
    if !capitulos.is_empty() {
        std::fs::create_dir_all(pasta.join("capitulos"))?;
    }
    let mut arquivos = vec![("documento.typ".to_string(), principal)];
    arquivos.extend(capitulos);
    for (nome, conteudo) in &arquivos {
        std::fs::write(pasta.join(nome), conteudo)?;
    }
    let typ = pasta.join("documento.typ");

    let mut relatorio = relatorio::dos_avisos(&avisos);
    let mut avisos_typst = Vec::new();
    let mut documento = None;
    let pdf = if op.gerar_pdf {
        let c = compile::compilar(&pasta, &typ)?;
        avisos.extend(c.avisos.iter().cloned());
        avisos_typst = c.avisos;
        let caminho = pasta.join("documento.pdf");
        std::fs::write(&caminho, c.pdf)?;
        documento = Some(c.documento);
        Some(caminho)
    } else {
        None
    };
    // Números definitivos das observações e o arquivo que as reúne (os
    // avisos gerais também vão para lá).
    for a in &avisos {
        obs::geral(a);
    }
    let origem = entrada.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    for (nome, conteudo) in obs::numerar(&pasta, arquivos, &origem)? {
        std::fs::write(pasta.join(nome), conteudo)?;
    }
    // E em PDF, para ler direto (o app abre este).
    let mut observacoes = pasta.join("observacoes-conversao.typ");
    if op.gerar_pdf {
        let c = compile::compilar(&pasta, &observacoes)?;
        let caminho = pasta.join("observacoes-conversao.pdf");
        std::fs::write(&caminho, c.pdf)?;
        observacoes = caminho;
    }
    let paginas = documento.as_ref().map_or(0, |d| d.pages().len());

    if let Modo::Abnt { tipo, .. } = &op.modo {
        relatorio.splice(0..0, word::conferir(&entrada, *tipo)?);
    }
    let relatorio = relatorio::ordenar(relatorio);
    Ok(Resultado { typ, pdf, observacoes, sugestoes, avisos, relatorio, avisos_typst, paginas, documento })
}

/// Recompila um .typ já gerado (depois de o usuário editá-lo) e regrava o PDF
/// ao lado dele.
pub fn recompilar(typ: &Path) -> Result<compile::Compilado> {
    let typ = typ.canonicalize()?;
    let raiz = typ.parent().context("arquivo sem pasta")?;
    let c = compile::compilar(raiz, &typ)?;
    std::fs::write(typ.with_extension("pdf"), &c.pdf)?;
    Ok(c)
}

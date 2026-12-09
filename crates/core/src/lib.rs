//! Núcleo do word2typ: lê .docx com o pandoc, aplica as regras do modo
//! escolhido (ferrmat ou ABNT), gera o .typ e compila o PDF.

pub mod abnt;
pub mod ast;
pub mod caixa;
pub mod comum;
pub mod compile;
pub mod docx;
pub mod ferrmat;
pub mod pandoc;
pub mod referencias;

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
    /// Pasta onde ficam `documento.typ`, `midia/` e `documento.pdf`.
    pub pasta_saida: PathBuf,
    pub modo: Modo,
    pub gerar_pdf: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resultado {
    pub typ: PathBuf,
    pub pdf: Option<PathBuf>,
    pub sugestoes: Vec<Sugestao>,
    pub avisos: Vec<String>,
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
    let mut blocos: Vec<Value> = comum::normalizar(doc["blocks"].as_array().cloned().unwrap_or_default());
    let mut avisos = Vec::new();
    let inferidos = comum::inferir_titulos(&mut blocos);
    if inferidos > 0 {
        avisos.push(format!(
            "O Word não usa estilos de título; {inferidos} parágrafo(s) curtos em negrito viraram títulos. Confira."
        ));
    }
    let blocos = comum::legendas(blocos);
    let props = docx::propriedades(&entrada);
    let titulo_docx = meta_texto(&doc["meta"], "title").or(props.titulo);
    // Autor de uma palavra só ("ICET", "Usuário") é quem criou o modelo, não o autor.
    let autor_docx = meta_texto(&doc["meta"], "author").or(props.autor).filter(|a| a.split_whitespace().count() >= 2);

    let mut sugestoes = Vec::new();
    let (preambulo, novos_blocos) = match &op.modo {
        Modo::Ferrmat { nivel, escolhas } => {
            let versao = compile::versao_embutida("ferrmat").context("ferrmat não está embutido")?;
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
            let mut m = meta.clone();
            m.titulo = m.titulo.or(titulo_docx);
            if m.autores.is_empty() {
                m.autor = m.autor.or(autor_docx);
            }
            let (b, rel) = abnt::montar(blocos, *tipo, &m, fonte, &versao);
            avisos.extend(rel.avisos);
            if let Some(bib) = rel.bib {
                std::fs::write(pasta.join("referencias.bib"), bib)?;
            }
            (String::new(), b)
        }
    };
    doc["blocks"] = Value::Array(comum::sem_links_quebrados(novos_blocos));
    // O pandoc não precisa repetir título/autor: o preâmbulo cuida disso.
    doc["meta"] = Value::Object(Default::default());
    let corpo = pandoc::write_typst(&doc)?;

    let typ = pasta.join("documento.typ");
    std::fs::write(&typ, format!("{preambulo}{corpo}"))?;

    let mut documento = None;
    let pdf = if op.gerar_pdf {
        let c = compile::compilar(&pasta, &typ)?;
        avisos.extend(c.avisos);
        let caminho = pasta.join("documento.pdf");
        std::fs::write(&caminho, c.pdf)?;
        documento = Some(c.documento);
        Some(caminho)
    } else {
        None
    };
    let paginas = documento.as_ref().map_or(0, |d| d.pages().len());

    Ok(Resultado { typ, pdf, sugestoes, avisos, paginas, documento })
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

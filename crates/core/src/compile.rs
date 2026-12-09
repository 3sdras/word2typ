//! Compilação Typst → PDF dentro do app, com pacotes e fontes embutidos.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Result};
use include_dir::{include_dir, Dir};
use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst_layout::PagedDocument;
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::files::{FileLoader, FileStore};
use typst_kit::fonts::{self, FontStore};

/// Pacotes do Typst Universe embutidos no executável
/// (`assets/packages/<namespace>/<nome>/<versão>/`).
pub static PACOTES: Dir = include_dir!("$CARGO_MANIFEST_DIR/../../assets/packages");

/// Fontes extras embutidas (por exemplo, Linux Biolinum para o ferrmat).
static FONTES: Dir = include_dir!("$CARGO_MANIFEST_DIR/../../assets/fonts");

/// Versão embutida de um pacote `@preview/<nome>` (a mais nova, se houver várias).
pub fn versao_embutida(nome: &str) -> Option<String> {
    let dir = PACOTES.get_dir(format!("preview/{nome}"))?;
    let mut versoes: Vec<String> = dir
        .dirs()
        .filter_map(|d| d.path().file_name()?.to_str().map(String::from))
        .collect();
    versoes.sort_by_key(|v| v.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>());
    versoes.pop()
}

/// Carrega arquivos do projeto (pasta do documento) e dos pacotes embutidos.
struct Carregador {
    raiz: PathBuf,
}

impl FileLoader for Carregador {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        match id.root() {
            VirtualRoot::Project => {
                let caminho = id.vpath().realize(&self.raiz).map_err(|_| FileError::AccessDenied)?;
                std::fs::read(&caminho)
                    .map(Bytes::new)
                    .map_err(|e| FileError::from_io(e, &caminho))
            }
            VirtualRoot::Package(spec) => {
                let rel = format!(
                    "{}/{}/{}/{}",
                    spec.namespace,
                    spec.name,
                    spec.version,
                    id.vpath().get_without_slash()
                );
                PACOTES
                    .get_file(&rel)
                    .map(|f| Bytes::new(f.contents().to_vec()))
                    .ok_or_else(|| FileError::NotFound(PathBuf::from(rel)))
            }
        }
    }
}

struct Mundo {
    library: LazyHash<Library>,
    fontes: FontStore,
    arquivos: FileStore<Carregador>,
    principal: FileId,
}

impl World for Mundo {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        self.fontes.book()
    }
    fn main(&self) -> FileId {
        self.principal
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        self.arquivos.source(id)
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.arquivos.file(id)
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fontes.font(index)
    }
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        let hoje = typst_kit::datetime::Time::system();
        hoje.today(None)
    }
}

fn carregar_fontes() -> FontStore {
    let mut loja = FontStore::new();
    for f in FONTES.files() {
        let dados = Bytes::new(f.contents().to_vec());
        for fonte in Font::iter(dados) {
            let info = fonte.info().clone();
            loja.push((fonte, info));
        }
    }
    loja.extend(fonts::system());
    loja.extend(fonts::embedded());
    loja
}

/// Famílias de fontes disponíveis (sistema + embutidas), em ordem alfabética.
/// A interface usa esta lista para o usuário escolher a fonte ABNT.
pub fn fontes_disponiveis() -> Vec<String> {
    let loja = carregar_fontes();
    let mut nomes: Vec<String> = loja.book().families().map(|(n, _)| n.to_string()).collect();
    nomes.sort_by_key(|n| n.to_lowercase());
    nomes.dedup();
    nomes
}

/// Erro ou aviso do Typst já formatado para mostrar ao usuário.
fn formatar(mundo: &Mundo, d: &SourceDiagnostic) -> String {
    use typst::WorldExt;
    let local = d
        .span
        .id()
        .and_then(|id| {
            let src = mundo.source(id).ok()?;
            let range = mundo.range(d.span)?;
            let linha = src.lines().byte_to_line(range.start)? + 1;
            Some(format!("{}:{linha}: ", id.vpath().get_without_slash()))
        })
        .unwrap_or_default();
    let mut s = format!("{local}{}", d.message);
    for h in &d.hints {
        s.push_str(&format!("\n  dica: {}", h.v));
    }
    s
}

/// Resultado de uma compilação.
pub struct Compilado {
    pub pdf: Vec<u8>,
    pub avisos: Vec<String>,
    /// Documento paginado, para a pré-visualização.
    pub documento: PagedDocument,
}

/// Imagem PNG de uma página (contada a partir de 0), para a pré-visualização.
/// `escala` é pixels por ponto tipográfico (2.0 ≈ 144 dpi).
pub fn png_da_pagina(doc: &PagedDocument, pagina: usize, escala: f32) -> Option<Vec<u8>> {
    let page = doc.pages().get(pagina)?;
    let opcoes = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(escala as f64),
        render_bleed: false,
    };
    typst_render::render(page, &opcoes).encode_png().ok()
}

/// Compila `arquivo` (dentro de `raiz`) para PDF.
pub fn compilar(raiz: &Path, arquivo: &Path) -> Result<Compilado> {
    let vpath = VirtualPath::virtualize(raiz, arquivo).map_err(|e| anyhow!("{e:?}"))?;
    let principal = RootedPath::new(VirtualRoot::Project, vpath).intern();
    let mundo = Mundo {
        library: LazyHash::new(Library::default()),
        fontes: carregar_fontes(),
        arquivos: FileStore::new(Carregador { raiz: raiz.to_path_buf() }),
        principal,
    };
    let resultado = typst::compile::<PagedDocument>(&mundo);
    let avisos: Vec<String> = resultado.warnings.iter().map(|w| formatar(&mundo, w)).collect();
    let doc = resultado.output.map_err(|erros| {
        let msgs: Vec<String> = erros.iter().map(|e| formatar(&mundo, e)).collect();
        anyhow!("o Typst encontrou erros:\n{}", msgs.join("\n"))
    })?;
    let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).map_err(|erros| {
        let msgs: Vec<String> = erros.iter().map(|e| formatar(&mundo, e)).collect();
        anyhow!("erro ao gerar PDF:\n{}", msgs.join("\n"))
    })?;
    Ok(Compilado { pdf, avisos, documento: doc })
}

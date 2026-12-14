//! Testes de regressão: converte cada .docx de `tests/corpus/`, compila o PDF
//! e compara o .typ com o gabarito em `tests/gabaritos/`.
//!
//! Para atualizar os gabaritos depois de uma mudança intencional:
//!   WORD2TYP_ATUALIZAR=1 cargo test --test corpus
//!
//! A saída do pandoc muda entre versões; os gabaritos valem para a versão
//! registrada em `tests/gabaritos/PANDOC_VERSION`.

use std::path::{Path, PathBuf};
use std::process::Command;

use word2typ_core::{converter, Metadados, Modo, NivelCaixas, Opcoes, TipoAbnt};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn versao_pandoc() -> Option<String> {
    let out = Command::new(word2typ_core::pandoc::pandoc_path()).arg("--version").output().ok()?;
    String::from_utf8(out.stdout).ok()?.lines().next().map(String::from)
}

fn caso(nome: &str, docx: &str, modo: Modo) {
    let Some(versao) = versao_pandoc() else {
        eprintln!("pandoc não encontrado; teste {nome} ignorado");
        return;
    };
    let raiz = raiz();
    let saida = std::env::temp_dir().join(format!("word2typ-teste-{nome}"));
    let _ = std::fs::remove_dir_all(&saida);
    let r = converter(&Opcoes {
        entrada: raiz.join("tests/corpus").join(docx),
        pasta_saida: saida.clone(),
        modo,
        gerar_pdf: true,
    })
    .unwrap_or_else(|e| panic!("{nome}: {e:#}"));
    assert!(r.pdf.is_some(), "{nome}: PDF não gerado");

    // O principal seguido dos capítulos separados, se houver.
    let mut typ = std::fs::read_to_string(&r.typ).unwrap();
    let mut capitulos: Vec<PathBuf> = std::fs::read_dir(saida.join("capitulos"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    capitulos.sort();
    for c in capitulos {
        typ += &format!("// ===== capitulos/{} =====\n", c.file_name().unwrap().to_string_lossy());
        typ += &std::fs::read_to_string(&c).unwrap();
    }
    let gabarito = raiz.join("tests/gabaritos").join(format!("{nome}.typ"));
    let arquivo_versao = raiz.join("tests/gabaritos/PANDOC_VERSION");
    if std::env::var("WORD2TYP_ATUALIZAR").is_ok() {
        std::fs::write(&gabarito, &typ).unwrap();
        std::fs::write(&arquivo_versao, format!("{versao}\n")).unwrap();
        return;
    }
    let esperado_versao = std::fs::read_to_string(&arquivo_versao).unwrap_or_default();
    if esperado_versao.trim() != versao.trim() {
        eprintln!("{nome}: gabaritos feitos com {}; pandoc atual é {versao}. Só a compilação foi verificada.", esperado_versao.trim());
        return;
    }
    let esperado = std::fs::read_to_string(&gabarito)
        .unwrap_or_else(|_| panic!("{nome}: gabarito ausente; rode com WORD2TYP_ATUALIZAR=1"));
    assert_eq!(typ, esperado, "{nome}: .typ diferente do gabarito");
}

fn abnt(tipo: TipoAbnt) -> Modo {
    Modo::Abnt {
        tipo,
        meta: Metadados {
            instituicao: Some("Universidade Federal de Exemplo".into()),
            programa: Some("Programa de Pós-Graduação em Matemática".into()),
            local: Some("Cidade".into()),
            ano: Some(2026),
            orientador: Some("Prof. Dr. Orientador".into()),
            ..Default::default()
        },
        // Fonte embutida, para o teste não depender das fontes do sistema.
        fonte: "Libertinus Serif".into(),
    }
}

#[test]
fn ferrmat_apostila() {
    caso("ferrmat-apostila", "apostila.docx", Modo::Ferrmat { nivel: NivelCaixas::Equilibrado, escolhas: Default::default() });
}

#[test]
fn ferrmat_caixas_word() {
    caso("ferrmat-caixas-word", "caixas-word.docx", Modo::Ferrmat { nivel: NivelCaixas::Equilibrado, escolhas: Default::default() });
}

#[test]
fn ferrmat_sem_estilos() {
    caso("ferrmat-sem-estilos", "sem-estilos.docx", Modo::Ferrmat { nivel: NivelCaixas::Equilibrado, escolhas: Default::default() });
}

#[test]
fn abnt_dissertacao() {
    caso("abnt-dissertacao", "dissertacao.docx", abnt(TipoAbnt::Dissertacao));
}

#[test]
fn abnt_tese() {
    caso("abnt-tese", "dissertacao.docx", abnt(TipoAbnt::Tese));
}

#[test]
fn abnt_projeto() {
    caso("abnt-projeto", "dissertacao.docx", abnt(TipoAbnt::Projeto));
}

#[test]
fn abnt_relatorio() {
    caso("abnt-relatorio", "dissertacao.docx", abnt(TipoAbnt::Relatorio));
}

#[test]
fn abnt_artigo() {
    caso("abnt-artigo", "dissertacao.docx", abnt(TipoAbnt::Artigo));
}

#[test]
fn abnt_legendas() {
    caso("abnt-legendas", "legendas.docx", abnt(TipoAbnt::Tcc));
}

/// TCC feito no Word sem estilos: resumo e dedicatória antes do primeiro
/// título, legendas com estilo de título, figuras lado a lado, apêndices em
/// parágrafos soltos, marca-texto e capa em CAIXA ALTA.
#[test]
fn abnt_tcc_word() {
    let mut meta = Metadados::default();
    meta.autores = vec!["ANA MARIA DOS SANTOS".into(), "JOÃO PEDRO DA SILVA".into()];
    meta.instituicao = Some("UNIVERSIDADE FEDERAL DE EXEMPLO (UFE)".into());
    meta.local = Some("CIDADE – GO".into());
    meta.ano = Some(2026);
    caso("abnt-tcc-word", "tcc-word.docx", Modo::Abnt { tipo: TipoAbnt::Tcc, meta, fonte: "Libertinus Serif".into() });
}

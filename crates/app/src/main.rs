//! Interface gráfica do word2typ (Tauri 2).
//!
//! A interface (pasta `ui/`) chama os comandos abaixo com
//! `window.__TAURI__.core.invoke("nome", { ...argumentos })`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::State;
use typst_layout::PagedDocument;
use word2typ_core::relatorio::Achado;
use word2typ_core::{Metadados, Modo, NivelCaixas, Opcoes, Sugestao, TipoAbnt};

/// Último documento compilado, usado pela pré-visualização.
#[derive(Default)]
struct Estado {
    documento: Mutex<Option<PagedDocument>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pedido {
    entrada: String,
    /// Pasta de saída; vazio = "<nome>-typst" ao lado do .docx.
    pasta_saida: Option<String>,
    /// "ferrmat" ou "abnt".
    modo: String,
    /// "conservador" | "equilibrado" | "generoso".
    nivel: Option<String>,
    /// id da sugestão → aceitar/recusar.
    #[serde(default)]
    escolhas: HashMap<usize, bool>,
    /// "tcc" | "dissertacao" | "tese" | "academico" | "projeto" | "relatorio" | "artigo".
    tipo: Option<String>,
    fonte: Option<String>,
    #[serde(default)]
    meta: Metadados,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Resposta {
    typ: String,
    pdf: Option<String>,
    pasta: String,
    observacoes: String,
    sugestoes: Vec<Sugestao>,
    relatorio: Vec<Achado>,
    /// Do compilador Typst.
    avisos: Vec<String>,
    paginas: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Recompilado {
    avisos: Vec<String>,
    paginas: usize,
}

fn pasta_padrao(entrada: &Path) -> PathBuf {
    let nome = entrada.file_stem().unwrap_or_default().to_string_lossy();
    entrada.with_file_name(format!("{nome}-typst"))
}

fn texto_erro(e: anyhow_like::Erro) -> String {
    e.0
}

mod anyhow_like {
    /// Erro já formatado para a interface (com a cadeia de causas).
    pub struct Erro(pub String);
    impl<E: std::fmt::Display> From<E> for Erro {
        fn from(e: E) -> Self {
            Erro(format!("{e:#}"))
        }
    }
}

#[tauri::command]
async fn converter(estado: State<'_, Estado>, pedido: Pedido) -> Result<Resposta, String> {
    let entrada = PathBuf::from(&pedido.entrada);
    let pasta_saida = match pedido.pasta_saida.as_deref() {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => pasta_padrao(&entrada),
    };
    let modo = match pedido.modo.as_str() {
        "abnt" => Modo::Abnt {
            tipo: pedido
                .tipo
                .as_deref()
                .and_then(TipoAbnt::from_str)
                .unwrap_or(TipoAbnt::Tcc),
            meta: pedido.meta,
            fonte: pedido.fonte.unwrap_or_else(|| "Times New Roman".into()),
        },
        _ => Modo::Ferrmat {
            nivel: match pedido.nivel.as_deref() {
                Some("conservador") => NivelCaixas::Conservador,
                Some("generoso") => NivelCaixas::Generoso,
                _ => NivelCaixas::Equilibrado,
            },
            escolhas: pedido.escolhas,
        },
    };
    let opcoes = Opcoes { entrada, pasta_saida: pasta_saida.clone(), modo, gerar_pdf: true };
    // Conversão e compilação são pesadas: rodam fora da thread da interface.
    let mut r = tauri::async_runtime::spawn_blocking(move || word2typ_core::converter(&opcoes))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| texto_erro(e.into()))?;
    *estado.documento.lock().unwrap() = r.documento.take();
    Ok(Resposta {
        pasta: r.typ.parent().unwrap_or(&pasta_saida).display().to_string(),
        typ: r.typ.display().to_string(),
        pdf: r.pdf.map(|p| p.display().to_string()),
        observacoes: r.observacoes.display().to_string(),
        sugestoes: r.sugestoes,
        relatorio: r.relatorio,
        avisos: r.avisos_typst,
        paginas: r.paginas,
    })
}

#[derive(Serialize)]
struct RespostaWord {
    docx: String,
    relatorio: Vec<Achado>,
}

/// Gera um .docx novo na ABNT; sem pasta, fica ao lado do original.
#[tauri::command]
async fn converter_word(entrada: String, pasta: Option<String>, fonte: String, tipo: String) -> Result<RespostaWord, String> {
    let tipo = TipoAbnt::from_str(&tipo).unwrap_or(TipoAbnt::Tcc);
    let r = tauri::async_runtime::spawn_blocking(move || {
        word2typ_core::word::converter_word(Path::new(&entrada), pasta.as_deref().map(Path::new), &fonte, tipo)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| texto_erro(e.into()))?;
    Ok(RespostaWord { docx: r.docx.display().to_string(), relatorio: r.relatorio })
}

/// PNG de uma página (a partir de 0) como `data:` URL.
#[tauri::command]
async fn pagina(estado: State<'_, Estado>, n: usize, escala: Option<f32>) -> Result<String, String> {
    let doc = estado.documento.lock().unwrap().clone().ok_or("nenhum documento compilado")?;
    let escala = escala.unwrap_or(1.5);
    let png = tauri::async_runtime::spawn_blocking(move || word2typ_core::compile::png_da_pagina(&doc, n, escala))
        .await
        .map_err(|e| e.to_string())?
        .ok_or("página inexistente")?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

#[tauri::command]
async fn fontes() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(word2typ_core::compile::fontes_disponiveis)
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn ler_texto(caminho: String) -> Result<String, String> {
    std::fs::read_to_string(caminho).map_err(|e| e.to_string())
}

/// Salva o .typ editado e recompila (o PDF ao lado é regravado).
#[tauri::command]
async fn salvar_e_recompilar(estado: State<'_, Estado>, caminho: String, texto: String) -> Result<Recompilado, String> {
    std::fs::write(&caminho, texto).map_err(|e| e.to_string())?;
    let c = tauri::async_runtime::spawn_blocking(move || word2typ_core::recompilar(Path::new(&caminho)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| texto_erro(e.into()))?;
    let paginas = c.documento.pages().len();
    *estado.documento.lock().unwrap() = Some(c.documento);
    Ok(Recompilado { avisos: c.avisos, paginas })
}

/// Versão do pandoc encontrado, ou `None` se ele não estiver disponível.
#[tauri::command]
fn versao_pandoc() -> Option<String> {
    let out = std::process::Command::new(word2typ_core::pandoc::pandoc_path())
        .arg("--version")
        .output()
        .ok()?;
    String::from_utf8(out.stdout).ok()?.lines().next().map(String::from)
}

/// Arquivo passado na linha de comando (`word2typ-app arquivo.docx`) ou na
/// variável `WORD2TYP_ABRIR`, para abrir já carregado.
#[tauri::command]
fn arquivo_inicial() -> Option<String> {
    std::env::args()
        .skip(1)
        .find(|a| a.to_lowercase().ends_with(".docx"))
        .or_else(|| std::env::var("WORD2TYP_ABRIR").ok())
}

/// Abre um arquivo no programa padrão do sistema (PDF, por exemplo).
#[tauri::command]
fn abrir(caminho: String) -> Result<(), String> {
    tauri_plugin_opener::open_path(caminho, None::<&str>).map_err(|e| e.to_string())
}

/// Abre um endereço https:// no navegador (links da tela "Sobre").
#[tauri::command]
fn abrir_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("endereço inválido".into());
    }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Mostra o arquivo selecionado no gerenciador de arquivos.
#[tauri::command]
fn mostrar_na_pasta(caminho: String) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(caminho).map_err(|e| e.to_string())
}

/// Componente de terceiros mostrado na tela "Sobre".
#[derive(Serialize)]
struct Componente {
    nome: &'static str,
    versao: String,
    licenca: &'static str,
    url: &'static str,
}

#[derive(Serialize, Clone)]
struct TextoLicenca {
    titulo: String,
    texto: String,
}

#[derive(Serialize)]
struct Sobre {
    versao: &'static str,
    pandoc: Option<String>,
    componentes: Vec<Componente>,
    textos: Vec<TextoLicenca>,
}

/// Dados da tela "Sobre": versões e licenças de tudo o que vai no instalador.
/// Os textos das licenças vão compilados dentro do executável.
#[tauri::command]
fn sobre() -> Sobre {
    let pacote = |nome: &str| word2typ_core::compile::versao_embutida(nome).unwrap_or_default();
    let pandoc = versao_pandoc();
    let comp = |nome, versao: String, licenca, url| Componente { nome, versao, licenca, url };
    Sobre {
        versao: env!("CARGO_PKG_VERSION"),
        componentes: vec![
            comp("Typst (compilador)", "0.15.1".into(), "Apache-2.0", "https://github.com/typst/typst"),
            comp(
                "pandoc",
                pandoc.clone().unwrap_or_default().trim_start_matches("pandoc ").to_string(),
                "GPL-2.0-or-later (programa separado; código-fonte junto de cada release)",
                "https://github.com/jgm/pandoc",
            ),
            comp("abntyp", pacote("abntyp"), "MIT", "https://github.com/3sdras/abntyp"),
            comp("Ferrmat", pacote("ferrmat"), "MIT", "https://github.com/3sdras/ferrmat"),
            comp("CeTZ", pacote("cetz"), "LGPL-3.0-or-later", "https://github.com/cetz-package/cetz"),
            comp("Touying", pacote("touying"), "MIT", "https://github.com/touying-typ/touying"),
            comp("oxifmt", pacote("oxifmt"), "MIT ou Apache-2.0", "https://github.com/PgBiel/typst-oxifmt"),
            comp("uniwarn", pacote("uniwarn"), "MIT", "https://typst.app/universe/package/uniwarn"),
            comp(
                "Linux Biolinum e Linux Libertine",
                "5.3.0".into(),
                "GPL-2.0 com exceção de fontes ou OFL-1.1",
                "https://sourceforge.net/projects/linuxlibertine/",
            ),
            comp(
                "Fontes do Typst (New Computer Modern, Libertinus, DejaVu Sans Mono)",
                String::new(),
                "OFL-1.1 / GUST / Bitstream Vera",
                "https://github.com/typst/typst-assets",
            ),
            comp("Tauri", "2".into(), "MIT ou Apache-2.0", "https://tauri.app"),
        ],
        textos: [
            licencas_fixas(),
            licencas_dos_pacotes(),
        ]
        .concat(),
        pandoc,
    }
}

fn licencas_fixas() -> Vec<TextoLicenca> {
        vec![
            TextoLicenca { titulo: "word2typ (MIT)".into(), texto: include_str!("../../../LICENSE").into() },
            TextoLicenca { titulo: "Typst (Apache-2.0)".into(), texto: include_str!("../licencas/typst-LICENSE.txt").into() },
            TextoLicenca { titulo: "pandoc: direitos autorais".into(), texto: include_str!("../licencas/pandoc-COPYRIGHT.txt").into() },
            TextoLicenca { titulo: "pandoc: GPL-2.0".into(), texto: include_str!("../licencas/pandoc-COPYING.md").into() },
            TextoLicenca { titulo: "Linux Libertine/Biolinum".into(), texto: include_str!("../../../assets/fonts/licencas/LICENCE.txt").into() },
            TextoLicenca { titulo: "Linux Libertine/Biolinum: GPL com exceção de fontes".into(), texto: include_str!("../../../assets/fonts/licencas/GPL.txt").into() },
            TextoLicenca { titulo: "Linux Libertine/Biolinum: OFL-1.1".into(), texto: include_str!("../../../assets/fonts/licencas/OFL-1.1.txt").into() },
            TextoLicenca { titulo: "Bibliotecas Rust".into(), texto: include_str!("../licencas/rust-crates.txt").into() },
        ]
}

/// Licenças dos pacotes Typst embutidos, lidas dos próprios pacotes
/// (assim continuam certas quando scripts/vendor-packages.sh troca a versão).
fn licencas_dos_pacotes() -> Vec<TextoLicenca> {
    let mut out = Vec::new();
    let Some(preview) = word2typ_core::compile::PACOTES.get_dir("preview") else { return out };
    for dir in preview.dirs().flat_map(|p| p.dirs()) {
        let nome = dir.path().display().to_string().replace("preview/", "").replace('/', " ");
        for arq in dir.files() {
            let n = arq.path().file_name().unwrap_or_default().to_string_lossy();
            if n.starts_with("LICENSE") && n != "LICENSE-APACHE" {
                if let Some(texto) = arq.contents_utf8() {
                    out.push(TextoLicenca { titulo: nome.clone(), texto: texto.into() });
                }
            }
        }
    }
    out
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Estado::default())
        .invoke_handler(tauri::generate_handler![
            converter,
            converter_word,
            pagina,
            fontes,
            ler_texto,
            salvar_e_recompilar,
            versao_pandoc,
            abrir,
            mostrar_na_pasta,
            arquivo_inicial,
            sobre,
            abrir_url
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o word2typ");
}

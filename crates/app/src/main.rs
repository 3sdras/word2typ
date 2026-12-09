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
    /// "tcc" | "dissertacao" | "tese" | "projeto" | "relatorio" | "artigo".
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
    sugestoes: Vec<Sugestao>,
    avisos: Vec<String>,
    paginas: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Recompilado {
    avisos: Vec<String>,
    paginas: usize,
}

#[derive(Serialize)]
struct Propriedades {
    titulo: Option<String>,
    autor: Option<String>,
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
        sugestoes: r.sugestoes,
        avisos: r.avisos,
        paginas: r.paginas,
    })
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
fn propriedades(caminho: String) -> Propriedades {
    let p = word2typ_core::docx::propriedades(Path::new(&caminho));
    Propriedades { titulo: p.titulo, autor: p.autor }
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

/// Mostra o arquivo selecionado no gerenciador de arquivos.
#[tauri::command]
fn mostrar_na_pasta(caminho: String) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(caminho).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Estado::default())
        .invoke_handler(tauri::generate_handler![
            converter,
            pagina,
            fontes,
            propriedades,
            ler_texto,
            salvar_e_recompilar,
            versao_pandoc,
            abrir,
            mostrar_na_pasta,
            arquivo_inicial
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o word2typ");
}

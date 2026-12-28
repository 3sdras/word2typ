//! CLI de prova de conceito do word2typ.
//!
//! Exemplos:
//!   word2typ apostila.docx --modo ferrmat
//!   word2typ tese.docx --modo abnt --tipo dissertacao --instituicao "Universidade de Exemplo" --local Cidade

use std::path::PathBuf;
use std::process::ExitCode;

use word2typ_core::relatorio::{Achado, Nivel};
use word2typ_core::{converter, Metadados, Modo, NivelCaixas, Opcoes, TipoAbnt};

const AJUDA: &str = "\
uso: word2typ <arquivo.docx> [opções]

  --modo ferrmat|abnt|word   saída (padrão: ferrmat); word gera um .docx novo na ABNT
  --saida <pasta>            pasta de saída (padrão: <nome>-typst ao lado do .docx)
  --sem-pdf                  só gera o .typ

modo ferrmat:
  --caixas conservador|equilibrado|generoso   (padrão: equilibrado)

modo word:
  --tipo ...                 como no modo abnt; artigo e relatorio saem em espaço simples
  --fonte <nome>             fonte do texto (padrão: Times New Roman)
  --saida <pasta>            padrão: ao lado do original, como <nome>-abnt.docx

modo abnt:
  --tipo tcc|dissertacao|tese|academico|projeto|relatorio|artigo   (padrão: tcc)
  --fonte <nome>             fonte instalada (padrão: Times New Roman)
  --titulo, --subtitulo, --autor, --instituicao, --faculdade, --programa,
  --local, --ano, --orientador, --coorientador, --natureza, --objetivo
  --rotulo-orientador Orientador|Orientadora   palavra usada antes do nome
  --rotulo-coorientador Coorientador|Coorientadora
  --listar-fontes            mostra as fontes disponíveis e sai
";

fn main() -> ExitCode {
    match executar() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn mostrar_relatorio(achados: &[Achado]) {
    for (nivel, titulo) in [(Nivel::Corrigir, "Corrija"), (Nivel::Conferir, "Confira"), (Nivel::Feito, "Feito")] {
        let deste: Vec<_> = achados.iter().filter(|a| a.nivel == nivel).collect();
        if !deste.is_empty() {
            println!("\n{titulo}:");
        }
        for a in deste {
            println!("  - {}", a.texto);
            for i in &a.itens {
                println!("      {i}");
            }
        }
    }
}

fn executar() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{AJUDA}");
        return Ok(());
    }
    if args.iter().any(|a| a == "--listar-fontes") {
        for f in word2typ_core::compile::fontes_disponiveis() {
            println!("{f}");
        }
        return Ok(());
    }

    let mut entrada: Option<PathBuf> = None;
    let mut modo = "ferrmat".to_string();
    let mut saida: Option<PathBuf> = None;
    let mut gerar_pdf = true;
    let mut nivel = NivelCaixas::Equilibrado;
    let mut tipo = TipoAbnt::Tcc;
    let mut fonte = "Times New Roman".to_string();
    let mut meta = Metadados::default();

    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut valor = || it.next().ok_or_else(|| anyhow::anyhow!("falta valor para {a}"));
        match a.as_str() {
            "--modo" => modo = valor()?,
            "--saida" => saida = Some(valor()?.into()),
            "--sem-pdf" => gerar_pdf = false,
            "--caixas" => {
                nivel = match valor()?.as_str() {
                    "conservador" => NivelCaixas::Conservador,
                    "generoso" => NivelCaixas::Generoso,
                    _ => NivelCaixas::Equilibrado,
                }
            }
            "--tipo" => {
                let v = valor()?;
                tipo = TipoAbnt::from_str(&v).ok_or_else(|| anyhow::anyhow!("tipo desconhecido: {v}"))?;
            }
            "--fonte" => fonte = valor()?,
            "--titulo" => meta.titulo = Some(valor()?),
            "--subtitulo" => meta.subtitulo = Some(valor()?),
            "--autor" => meta.autores.push(valor()?), // repetível; ";" também separa
            "--instituicao" => meta.instituicao = Some(valor()?),
            "--faculdade" => meta.faculdade = Some(valor()?),
            "--programa" => meta.programa = Some(valor()?),
            "--local" => meta.local = Some(valor()?),
            "--ano" => meta.ano = Some(valor()?.parse()?),
            "--orientador" => meta.orientador = Some(valor()?),
            "--coorientador" => meta.coorientador = Some(valor()?),
            "--rotulo-orientador" => meta.rotulo_orientador = Some(valor()?),
            "--rotulo-coorientador" => meta.rotulo_coorientador = Some(valor()?),
            "--natureza" => meta.natureza = Some(valor()?),
            "--objetivo" => meta.objetivo = Some(valor()?),
            _ if a.starts_with("--") => anyhow::bail!("opção desconhecida: {a}"),
            _ => entrada = Some(a.into()),
        }
    }

    let entrada = entrada.ok_or_else(|| anyhow::anyhow!("informe o arquivo .docx"))?;
    if modo == "word" {
        let r = word2typ_core::word::converter_word(&entrada, saida.as_deref(), &fonte, tipo)?;
        println!("Word: {}", r.docx.display());
        mostrar_relatorio(&r.relatorio);
        return Ok(());
    }
    let pasta_saida = saida.unwrap_or_else(|| {
        let nome = entrada.file_stem().unwrap_or_default().to_string_lossy();
        entrada.with_file_name(format!("{nome}-typst"))
    });
    let modo = match modo.as_str() {
        "ferrmat" => Modo::Ferrmat { nivel, escolhas: Default::default() },
        "abnt" => Modo::Abnt { tipo, meta, fonte },
        m => anyhow::bail!("modo desconhecido: {m}"),
    };

    let r = converter(&Opcoes { entrada, pasta_saida, modo, gerar_pdf })?;
    println!("Typst: {}", r.typ.display());
    if let Some(p) = &r.pdf {
        println!("PDF:   {}", p.display());
    }
    println!("Observações: {}", r.observacoes.display());
    if !r.sugestoes.is_empty() {
        println!("\nCaixas inseridas ({}):", r.sugestoes.len());
        for s in &r.sugestoes {
            let marca = if s.aceita { "" } else { " [não inserida]" };
            println!("  - {}{marca} ({:?}, {}): {}", s.funcao, s.confianca, s.motivo, s.trecho);
        }
    }
    mostrar_relatorio(&r.relatorio);
    if !r.avisos_typst.is_empty() {
        println!("\nAvisos do Typst:");
        for a in &r.avisos_typst {
            println!("  - {a}");
        }
    }
    Ok(())
}

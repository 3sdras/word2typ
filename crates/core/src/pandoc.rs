//! Chamadas ao pandoc, usado só como leitor de .docx e escritor de Typst.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
use serde_json::Value;

/// Caminho do executável do pandoc.
///
/// Ordem: variável `WORD2TYP_PANDOC`, pandoc ao lado do executável do app
/// (o instalador o põe lá como `word2typ-pandoc`, para não colidir com um
/// pandoc do sistema em /usr/bin) e, por fim, `pandoc` no PATH.
pub fn pandoc_path() -> PathBuf {
    if let Ok(p) = std::env::var("WORD2TYP_PANDOC") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        let ext = if cfg!(windows) { ".exe" } else { "" };
        if let Some(dir) = exe.parent() {
            for name in ["word2typ-pandoc", "pandoc"] {
                let candidate = dir.join(format!("{name}{ext}"));
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }
    PathBuf::from("pandoc")
}

/// Lê o .docx e devolve a árvore do pandoc em JSON.
/// As imagens são extraídas para `<pasta_saida>/figuras/media/`, com caminhos
/// relativos (`lib::achatar_figuras` as passa para `figuras/`).
pub fn read_docx(docx: &Path, pasta_saida: &Path) -> Result<Value> {
    let out = Command::new(pandoc_path())
        .arg(docx)
        .args(["-f", "docx+styles", "-t", "json", "--extract-media=figuras"])
        .current_dir(pasta_saida)
        .output()
        .context("não foi possível executar o pandoc (instale-o ou defina WORD2TYP_PANDOC)")?;
    if !out.status.success() {
        bail!("pandoc falhou ao ler o .docx: {}", String::from_utf8_lossy(&out.stderr));
    }
    serde_json::from_slice(&out.stdout).context("saída JSON do pandoc inválida")
}

/// Converte a árvore (já transformada) em Typst, sem cabeçalho (só o corpo).
pub fn write_typst(doc: &Value) -> Result<String> {
    let mut child = Command::new(pandoc_path())
        .args(["-f", "json", "-t", "typst", "--wrap=preserve"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("não foi possível executar o pandoc")?;
    let input = serde_json::to_vec(doc)?;
    let mut stdin = child.stdin.take().expect("stdin configurado");
    // Escreve em outra thread para não travar se a saída encher o buffer.
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let out = child.wait_with_output()?;
    writer.join().expect("thread de escrita")?;
    if !out.status.success() {
        bail!("pandoc falhou ao gerar Typst: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8(out.stdout)?)
}

//! Saída para Word: converte os .docx de tests/corpus e confere a estrutura.

use std::io::Read;
use std::path::{Path, PathBuf};

use word2typ_core::word::converter_word;
use word2typ_core::TipoAbnt;

fn parte(docx: &Path, nome: &str) -> String {
    let mut z = zip::ZipArchive::new(std::fs::File::open(docx).unwrap()).unwrap();
    let mut s = String::new();
    z.by_name(nome).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn letras(xml: &str) -> String {
    let mut s = String::new();
    for t in xml.split("<w:t").skip(1).filter(|t| t.starts_with(['>', ' '])) {
        let ini = t.find('>').unwrap() + 1;
        let fim = t[ini..].find('<').unwrap();
        s.extend(t[ini..ini + fim].chars().filter(|c| c.is_alphabetic()));
    }
    s
}

fn corpus(nome: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus").join(nome)
}

fn pasta(nome: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("word-{nome}"));
    let _ = std::fs::remove_dir_all(&p);
    p
}

#[test]
fn original_intacto_e_texto_preservado() {
    let saida = pasta("preserva");
    for nome in ["apostila.docx", "caixas-word.docx", "dissertacao.docx", "legendas.docx", "sem-estilos.docx", "tcc-word.docx"] {
        let entrada = corpus(nome);
        let antes = std::fs::read(&entrada).unwrap();
        let r = converter_word(&entrada, Some(&saida), "Times New Roman", TipoAbnt::Tcc).unwrap();
        assert_eq!(antes, std::fs::read(&entrada).unwrap(), "{nome}: original alterado");
        let (a, b) = (letras(&parte(&entrada, "word/document.xml")), letras(&parte(&r.docx, "word/document.xml")));
        assert!(!parte(&r.docx, "word/document.xml").contains(r#"<w:jc w:val=""/>"#), "{nome}: o Word não abre alinhamento vazio");
        // Legendas podem mudar de lugar; nenhuma letra some.
        let ordenar = |s: &str| {
            let mut v: Vec<char> = s.chars().collect();
            v.sort();
            v
        };
        assert_eq!(ordenar(&a), ordenar(&b), "{nome}: texto perdido");
    }
}

#[test]
fn nao_sobrescreve_saida_anterior() {
    let saida = pasta("repete");
    let um = converter_word(&corpus("tcc-word.docx"), Some(&saida), "Arial", TipoAbnt::Tcc).unwrap().docx;
    let dois = converter_word(&corpus("tcc-word.docx"), Some(&saida), "Arial", TipoAbnt::Tcc).unwrap().docx;
    assert!(um.ends_with("tcc-word-abnt.docx") && dois.ends_with("tcc-word-abnt-2.docx"));
}

#[test]
fn formatacao_das_normas() {
    let saida = pasta("normas");
    let r = converter_word(&corpus("dissertacao.docx"), Some(&saida), "Times New Roman", TipoAbnt::Tcc).unwrap();
    let doc = parte(&r.docx, "word/document.xml");
    assert!(doc.contains(r#"<w:pgMar w:top="1701" w:right="1134" w:bottom="1134" w:left="1701""#));
    assert!(doc.contains(r#"<w:pStyle w:val="ABNTTexto"/>"#));
    assert!(!doc.contains(r##"w:val="#"##), "marca de estilo não trocada");
    assert!(parte(&r.docx, "word/numbering.xml").contains(r#"<w:lvlText w:val="%1.%2"/>"#));
    assert!(parte(&r.docx, "word/headerW2T1.xml").contains("PAGE"));
}

/// NBR 6022: espaço simples e texto corrido, sem página nova a cada seção.
#[test]
fn artigo_e_corrido() {
    let saida = pasta("artigo");
    let r = converter_word(&corpus("dissertacao.docx"), Some(&saida), "Arial", TipoAbnt::Artigo).unwrap();
    let estilos = parte(&r.docx, "word/styles.xml");
    assert!(!estilos.contains("w:pageBreakBefore") && !estilos.contains(r#"w:line="360""#));
}

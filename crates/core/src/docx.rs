//! Leitura direta do .docx (um zip) para o que o pandoc não entrega.

use std::io::Read;
use std::path::Path;

/// Título e autor gravados nas propriedades do arquivo (Arquivo → Propriedades).
#[derive(Debug, Default, Clone)]
pub struct Propriedades {
    pub titulo: Option<String>,
    pub autor: Option<String>,
}

fn tag(xml: &str, nome: &str) -> Option<String> {
    let ini = xml.find(&format!("<{nome}"))?;
    let resto = &xml[ini..];
    let abre = resto.find('>')? + 1;
    if resto[..abre].ends_with("/>") {
        return None;
    }
    let fim = resto.find(&format!("</{nome}>"))?;
    let v = resto[abre..fim].trim();
    let v = v
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    (!v.is_empty()).then_some(v)
}

pub fn propriedades(docx: &Path) -> Propriedades {
    let ler = || -> Option<String> {
        let f = std::fs::File::open(docx).ok()?;
        let mut z = zip::ZipArchive::new(f).ok()?;
        let mut core = z.by_name("docProps/core.xml").ok()?;
        let mut s = String::new();
        core.read_to_string(&mut s).ok()?;
        Some(s)
    };
    let Some(xml) = ler() else { return Propriedades::default() };
    Propriedades { titulo: tag(&xml, "dc:title"), autor: tag(&xml, "dc:creator") }
}

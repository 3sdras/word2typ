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

// ---------------------------------------------------------------------------
// Pré-processamento: marca no XML o que o pandoc descartaria.
// ---------------------------------------------------------------------------

use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::{Reader, Writer};
use std::io::Write;

/// Estilos que o app grava nos parágrafos para o pandoc (`+styles`) repassar.
pub const ESTILO_SOMBREADO: &str = "W2T Sombreado";
pub const ESTILO_BORDA: &str = "W2T Borda";
pub const ESTILO_CAIXA_TEXTO: &str = "W2T Caixa de texto";

fn id_estilo(nome: &str) -> String {
    nome.replace(' ', "")
}

fn attr(e: &BytesStart, nome: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == nome)
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

/// Decide a marca de um parágrafo a partir dos eventos dele.
fn marca_do_paragrafo(eventos: &[Event<'static>], dentro_caixa: bool) -> Option<&'static str> {
    let mut no_ppr = false;
    let mut profundidade_p = 0;
    let mut estilo_atual: Option<String> = None;
    let mut sombreado = false;
    let mut borda = false;
    for ev in eventos {
        match ev {
            Event::Start(e) | Event::Empty(e) => {
                let n = e.name();
                let n = n.as_ref();
                if n == b"w:p" {
                    profundidade_p += 1;
                }
                // Só olha o pPr do próprio parágrafo, não de parágrafos internos.
                if profundidade_p == 1 {
                    if n == b"w:pPr" && matches!(ev, Event::Start(_)) {
                        no_ppr = true;
                    }
                    if no_ppr {
                        match n {
                            b"w:pStyle" => estilo_atual = attr(e, b"w:val"),
                            b"w:shd" => {
                                let fill = attr(e, b"w:fill").unwrap_or_default().to_lowercase();
                                if !fill.is_empty() && fill != "auto" && fill != "ffffff" {
                                    sombreado = true;
                                }
                            }
                            b"w:pBdr" => borda = true,
                            _ => {}
                        }
                    }
                }
            }
            Event::End(e) => {
                let n = e.name();
                if n.as_ref() == b"w:pPr" && profundidade_p == 1 {
                    no_ppr = false;
                }
                if n.as_ref() == b"w:p" {
                    profundidade_p -= 1;
                }
            }
            _ => {}
        }
    }
    if let Some(e) = &estilo_atual {
        let e = e.to_lowercase();
        // Títulos e legendas mantêm o estilo original.
        if ["heading", "title", "titulo", "ttulo", "caption", "legenda", "list"].iter().any(|p| e.contains(p)) {
            return None;
        }
    }
    if dentro_caixa {
        Some(ESTILO_CAIXA_TEXTO)
    } else if sombreado {
        Some(ESTILO_SOMBREADO)
    } else if borda {
        Some(ESTILO_BORDA)
    } else {
        None
    }
}

/// Grava `w:pStyle = estilo` no parágrafo (primeiro evento é o `<w:p>`).
fn aplicar_estilo(eventos: Vec<Event<'static>>, estilo: &str) -> Vec<Event<'static>> {
    let id = id_estilo(estilo);
    let mut pstyle = BytesStart::new("w:pStyle");
    pstyle.push_attribute(("w:val", id.as_str()));
    let pstyle = Event::Empty(pstyle.into_owned());

    // Procura o pPr do nível de cima (logo depois do <w:p>).
    let tem_ppr = matches!(eventos.get(1), Some(Event::Start(e)) if e.name().as_ref() == b"w:pPr");
    let mut out = Vec::with_capacity(eventos.len() + 3);
    if !tem_ppr {
        let mut it = eventos.into_iter();
        out.push(it.next().unwrap());
        out.push(Event::Start(BytesStart::new("w:pPr")));
        out.push(pstyle);
        out.push(Event::End(BytesEnd::new("w:pPr")));
        out.extend(it);
        return out;
    }
    let mut feito = false;
    for (k, ev) in eventos.into_iter().enumerate() {
        if !feito && k > 1 {
            if let Event::Empty(e) = &ev {
                if e.name().as_ref() == b"w:pStyle" {
                    out.push(pstyle.clone());
                    feito = true;
                    continue;
                }
            }
        }
        let fim_ppr = matches!(&ev, Event::End(e) if e.name().as_ref() == b"w:pPr");
        out.push(ev);
        if k == 1 && !feito {
            // pStyle precisa ser o primeiro filho do pPr.
            out.push(pstyle.clone());
            feito = true;
        }
        let _ = fim_ppr;
    }
    // Se havia um pStyle antigo depois do nosso, ele precisa sair.
    let mut visto = false;
    out.retain(|ev| {
        if let Event::Empty(e) = ev {
            if e.name().as_ref() == b"w:pStyle" {
                if visto {
                    return false;
                }
                visto = true;
            }
        }
        true
    });
    out
}

/// Reescreve `word/document.xml`. Devolve o XML novo e quantos parágrafos marcou.
fn marcar_documento(xml: &str) -> anyhow::Result<(String, usize)> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Vec::new());
    // Pilha de parágrafos abertos (cada um acumula seus eventos).
    let mut pilha: Vec<(Vec<Event<'static>>, bool)> = Vec::new();
    let mut caixa = 0usize;
    // Dentro de <mc:Fallback>: cópia VML da mesma caixa; o conteúdo é ignorado.
    let mut fallback = 0usize;
    // Parágrafos tirados de caixas de texto: saem logo depois do parágrafo que
    // ancora a caixa (o pandoc descartaria o conteúdo de caixas de texto).
    let mut extraidos: Vec<Event<'static>> = Vec::new();
    let mut marcados = 0;

    loop {
        let ev = reader.read_event()?.into_owned();
        if matches!(ev, Event::Eof) {
            break;
        }
        match &ev {
            Event::Start(e) if e.name().as_ref() == b"w:txbxContent" => caixa += 1,
            Event::End(e) if e.name().as_ref() == b"w:txbxContent" => caixa = caixa.saturating_sub(1),
            Event::Start(e) if e.name().as_ref() == b"mc:Fallback" => fallback += 1,
            Event::End(e) if e.name().as_ref() == b"mc:Fallback" => fallback = fallback.saturating_sub(1),
            _ => {}
        }
        if let Event::Start(e) = &ev {
            if e.name().as_ref() == b"w:p" {
                pilha.push((vec![ev], caixa > 0));
                continue;
            }
        }
        let fecha_p = matches!(&ev, Event::End(e) if e.name().as_ref() == b"w:p");
        match pilha.last_mut() {
            Some((buf, _)) => buf.push(ev),
            None => writer.write_event(ev)?,
        }
        if fecha_p {
            if let Some((buf, dentro)) = pilha.pop() {
                let buf = match marca_do_paragrafo(&buf, dentro) {
                    Some(estilo) => {
                        marcados += 1;
                        aplicar_estilo(buf, estilo)
                    }
                    None => buf,
                };
                if dentro && !pilha.is_empty() {
                    if fallback == 0 {
                        extraidos.extend(buf);
                    }
                    continue;
                }
                match pilha.last_mut() {
                    Some((pai, _)) => pai.extend(buf),
                    None => {
                        for e in buf {
                            writer.write_event(e)?;
                        }
                        for e in extraidos.drain(..) {
                            writer.write_event(e)?;
                        }
                    }
                }
            }
        }
    }
    Ok((String::from_utf8(writer.into_inner())?, marcados))
}

/// Acrescenta a definição dos estilos do app em `word/styles.xml`.
fn registrar_estilos(xml: &str) -> String {
    let mut defs = String::new();
    for nome in [ESTILO_SOMBREADO, ESTILO_BORDA, ESTILO_CAIXA_TEXTO] {
        defs.push_str(&format!(
            r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="{}"><w:name w:val="{}"/></w:style>"#,
            id_estilo(nome),
            nome
        ));
    }
    match xml.rfind("</w:styles>") {
        Some(p) => format!("{}{}{}", &xml[..p], defs, &xml[p..]),
        None => xml.to_string(),
    }
}

/// Cria uma cópia do .docx em `destino` com os parágrafos marcados.
/// Devolve quantos parágrafos foram marcados (0 = cópia idêntica em conteúdo).
pub fn preparar(entrada: &Path, destino: &Path) -> anyhow::Result<usize> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(entrada)?)?;
    let mut saida = zip::ZipWriter::new(std::fs::File::create(destino)?);
    let opcoes = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut marcados = 0;
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let nome = f.name().to_string();
        let mut dados = Vec::new();
        f.read_to_end(&mut dados)?;
        let dados = match nome.as_str() {
            "word/document.xml" => {
                let (xml, n) = marcar_documento(std::str::from_utf8(&dados)?)?;
                marcados = n;
                xml.into_bytes()
            }
            "word/styles.xml" => registrar_estilos(std::str::from_utf8(&dados)?).into_bytes(),
            _ => dados,
        };
        saida.start_file(nome, opcoes)?;
        saida.write_all(&dados)?;
    }
    saida.finish()?;
    Ok(marcados)
}

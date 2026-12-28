//! Árvore XML mínima, sem perdas, para alterar as partes de um .docx.
//! Textos e atributos ficam escapados, como estão no arquivo.

use anyhow::{Context, Result};
use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Clone)]
pub enum No {
    El(El),
    /// Texto, comentário, declaração...: regravado como veio.
    Cru(String),
}

#[derive(Debug, Clone, Default)]
pub struct El {
    pub nome: String,
    pub attrs: Vec<(String, String)>,
    pub filhos: Vec<No>,
}

impl No {
    pub fn el(&self) -> Option<&El> {
        match self {
            No::El(e) => Some(e),
            No::Cru(_) => None,
        }
    }
    pub fn el_mut(&mut self) -> Option<&mut El> {
        match self {
            No::El(e) => Some(e),
            No::Cru(_) => None,
        }
    }
    pub fn e(&self, nome: &str) -> bool {
        self.el().is_some_and(|e| e.nome == nome)
    }
}

impl El {
    pub fn novo(nome: &str, attrs: &[(&str, &str)]) -> El {
        El { nome: nome.into(), attrs: attrs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), filhos: Vec::new() }
    }
    pub fn com(mut self, filhos: Vec<El>) -> El {
        self.filhos.extend(filhos.into_iter().map(No::El));
        self
    }
    pub fn attr(&self, nome: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == nome).map(|a| a.1.as_str())
    }
    pub fn por_attr(&mut self, nome: &str, valor: &str) {
        match self.attrs.iter_mut().find(|a| a.0 == nome) {
            Some(a) => a.1 = valor.into(),
            None => self.attrs.push((nome.into(), valor.into())),
        }
    }
    pub fn els(&self) -> impl Iterator<Item = &El> {
        self.filhos.iter().filter_map(No::el)
    }
    pub fn els_mut(&mut self) -> impl Iterator<Item = &mut El> {
        self.filhos.iter_mut().filter_map(No::el_mut)
    }
    pub fn filho(&self, nome: &str) -> Option<&El> {
        self.els().find(|e| e.nome == nome)
    }
    pub fn filho_mut(&mut self, nome: &str) -> Option<&mut El> {
        self.els_mut().find(|e| e.nome == nome)
    }
    /// `w:val` do filho `nome`.
    pub fn val(&self, nome: &str) -> Option<&str> {
        self.filho(nome)?.attr("w:val")
    }
    pub fn tirar(&mut self, nomes: &[&str]) {
        self.filhos.retain(|n| !n.el().is_some_and(|e| nomes.contains(&e.nome.as_str())));
    }
    /// Algum descendente satisfaz `f`?
    pub fn algum(&self, f: &dyn Fn(&El) -> bool) -> bool {
        self.els().any(|e| f(e) || e.algum(f))
    }
    pub fn tem(&self, nome: &str) -> bool {
        self.algum(&|e| e.nome == nome)
    }
    /// Aplica `f` a todos os descendentes.
    pub fn cada(&mut self, f: &mut dyn FnMut(&mut El)) {
        for e in self.els_mut() {
            f(e);
            e.cada(f);
        }
    }
    fn gravar(&self, s: &mut String) {
        s.push('<');
        s.push_str(&self.nome);
        for (a, v) in &self.attrs {
            s.push_str(&format!(" {a}=\"{}\"", v.replace('"', "&quot;")));
        }
        if self.filhos.is_empty() {
            s.push_str("/>");
            return;
        }
        s.push('>');
        for n in &self.filhos {
            match n {
                No::El(e) => e.gravar(s),
                No::Cru(t) => s.push_str(t),
            }
        }
        s.push_str(&format!("</{}>", self.nome));
    }
    /// Texto do documento (este elemento é a raiz sem nome de `ler`).
    pub fn texto_xml(&self) -> String {
        let mut s = String::new();
        for n in &self.filhos {
            match n {
                No::El(e) => e.gravar(&mut s),
                No::Cru(t) => s.push_str(t),
            }
        }
        s
    }
}

/// Lê um XML; devolve um elemento sem nome cujos filhos são a declaração e a raiz.
pub fn ler(xml: &str) -> Result<El> {
    let mut r = Reader::from_str(xml);
    let mut pilha = vec![El::default()];
    let abre = |e: &quick_xml::events::BytesStart| -> Result<El> {
        let mut el = El::novo(std::str::from_utf8(e.name().as_ref())?, &[]);
        for a in e.attributes() {
            let a = a?;
            el.attrs.push((std::str::from_utf8(a.key.as_ref())?.into(), std::str::from_utf8(&a.value)?.into()));
        }
        Ok(el)
    };
    loop {
        let ini = r.buffer_position() as usize;
        let ev = r.read_event()?;
        let fim = r.buffer_position() as usize;
        match ev {
            Event::Start(e) => pilha.push(abre(&e)?),
            Event::Empty(e) => {
                let el = abre(&e)?;
                pilha.last_mut().unwrap().filhos.push(No::El(el));
            }
            Event::End(_) => {
                let el = pilha.pop().context("XML malformado")?;
                pilha.last_mut().context("XML malformado")?.filhos.push(No::El(el));
            }
            Event::Eof => break,
            _ => pilha.last_mut().unwrap().filhos.push(No::Cru(xml[ini..fim].trim_start_matches('\u{feff}').into())),
        }
    }
    anyhow::ensure!(pilha.len() == 1, "XML malformado");
    Ok(pilha.pop().unwrap())
}

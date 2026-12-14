//! Funções auxiliares para manipular a árvore JSON do pandoc.
//!
//! Usamos `serde_json::Value` em vez de tipos fortes para não depender de uma
//! versão exata do formato do pandoc (a árvore muda pouco entre versões).

use serde_json::{json, Value};

/// Tipo do nó (`"Para"`, `"Header"`, `"Str"` ...).
pub fn tag(v: &Value) -> &str {
    v.get("t").and_then(Value::as_str).unwrap_or("")
}

/// Conteúdo do nó (campo `c`).
pub fn content(v: &Value) -> &Value {
    v.get("c").unwrap_or(&Value::Null)
}

/// Bloco de código Typst cru: o pandoc copia o texto sem alterar.
pub fn raw_typst(code: impl Into<String>) -> Value {
    json!({"t": "RawBlock", "c": ["typst", code.into()]})
}

pub fn para(inlines: Vec<Value>) -> Value {
    json!({"t": "Para", "c": inlines})
}

/// Junta o texto de uma lista de inlines (ignora formatação).
pub fn inlines_text(inlines: &Value) -> String {
    let mut out = String::new();
    if let Some(arr) = inlines.as_array() {
        for i in arr {
            inline_text(i, &mut out);
        }
    }
    out
}

fn inline_text(i: &Value, out: &mut String) {
    match tag(i) {
        "Str" => out.push_str(content(i).as_str().unwrap_or("")),
        "Space" | "SoftBreak" | "LineBreak" => out.push(' '),
        "Emph" | "Strong" | "Underline" | "Strikeout" | "SmallCaps" | "Superscript"
        | "Subscript" => {
            for x in content(i).as_array().into_iter().flatten() {
                inline_text(x, out);
            }
        }
        // [attr, inlines] ou [attr, inlines, target]
        "Span" | "Link" => {
            for x in content(i)[1].as_array().into_iter().flatten() {
                inline_text(x, out);
            }
        }
        "Quoted" => {
            out.push('"');
            for x in content(i)[1].as_array().into_iter().flatten() {
                inline_text(x, out);
            }
            out.push('"');
        }
        "Code" => out.push_str(content(i)[1].as_str().unwrap_or("")),
        "Math" => out.push_str(content(i)[1].as_str().unwrap_or("")),
        _ => {}
    }
}

/// Texto de um bloco (parágrafo, título ou cabeçalho simples).
pub fn block_text(b: &Value) -> String {
    match tag(b) {
        "Para" | "Plain" => inlines_text(content(b)),
        "Header" => inlines_text(&content(b)[2]),
        "Div" => content(b)[1]
            .as_array()
            .map(|bs| bs.iter().map(block_text).collect::<Vec<_>>().join(" "))
            .unwrap_or_default(),
        "BulletList" => content(b)
            .as_array()
            .map(|itens| itens.iter().flat_map(|i| i.as_array().cloned().unwrap_or_default()).map(|x| block_text(&x)).collect::<Vec<_>>().join(" "))
            .unwrap_or_default(),
        "OrderedList" => content(b)[1]
            .as_array()
            .map(|itens| itens.iter().flat_map(|i| i.as_array().cloned().unwrap_or_default()).map(|x| block_text(&x)).collect::<Vec<_>>().join(" "))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// Nível de um título, se o bloco for um título.
pub fn header_level(b: &Value) -> Option<u64> {
    (tag(b) == "Header").then(|| content(b)[0].as_u64()).flatten()
}

/// Nome do estilo do Word (extensão `+styles` do pandoc), se houver.
pub fn custom_style(b: &Value) -> Option<String> {
    if tag(b) != "Div" {
        return None;
    }
    let kvs = content(b)[0][2].as_array()?;
    kvs.iter().find_map(|kv| {
        (kv[0].as_str() == Some("custom-style")).then(|| kv[1].as_str().map(String::from))?
    })
}

/// Junta `Div`s vizinhos com o mesmo estilo do Word: o pandoc cria um por
/// parágrafo, mas para o usuário eles formam uma única caixa.
pub fn agrupar_estilos(blocks: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for b in blocks {
        if let (Some(e), Some(ultimo)) = (custom_style(&b), out.last_mut()) {
            if custom_style(ultimo).as_deref() == Some(e.as_str()) {
                let novos = div_blocks(&b);
                if let Some(Value::Array(dest)) = ultimo.get_mut("c").and_then(|c| c.get_mut(1)) {
                    dest.extend(novos);
                    continue;
                }
            }
        }
        out.push(b);
    }
    out
}

/// Blocos internos de um `Div`.
pub fn div_blocks(b: &Value) -> Vec<Value> {
    content(b)[1].as_array().cloned().unwrap_or_default()
}

/// Inlines de um parágrafo (`Para` ou `Plain`).
pub fn para_inlines(b: &Value) -> Option<&Vec<Value>> {
    matches!(tag(b), "Para" | "Plain").then(|| content(b).as_array()).flatten()
}

/// Se a tabela tiver exatamente uma célula, devolve os blocos dessa célula.
/// No Word, uma tabela 1×1 costuma ser usada para desenhar uma caixa.
pub fn single_cell_table(b: &Value) -> Option<Vec<Value>> {
    if tag(b) != "Table" {
        return None;
    }
    let c = content(b);
    // [attr, caption, colspecs, head, bodies, foot]
    if c[2].as_array()?.len() != 1 {
        return None;
    }
    let mut rows: Vec<&Value> = Vec::new();
    for r in c[3][1].as_array().into_iter().flatten() {
        rows.push(r);
    }
    for body in c[4].as_array().into_iter().flatten() {
        // [attr, rowheadcols, headrows, rows]
        for r in body[2].as_array().into_iter().flatten() {
            rows.push(r);
        }
        for r in body[3].as_array().into_iter().flatten() {
            rows.push(r);
        }
    }
    if rows.len() != 1 {
        return None;
    }
    let cells = rows[0][1].as_array()?;
    if cells.len() != 1 {
        return None;
    }
    // Cell: [attr, align, rowspan, colspan, blocks]
    cells[0][4].as_array().cloned()
}

/// Escapa texto para ser usado como conteúdo Typst (`[...]`).
pub fn escape_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(
            ch,
            '\\' | '#' | '[' | ']' | '*' | '_' | '$' | '@' | '<' | '>' | '`' | '~' | '/' | '=' | '-' | '+'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Escapa texto para uma string Typst (`"..."`).
pub fn escape_string(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Remove `n` palavras do início de uma lista de inlines, desembrulhando
/// negrito/itálico quando necessário. Também remove o espaço seguinte.
pub fn strip_leading_words(inlines: &[Value], mut n: usize) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut iter = inlines.iter().cloned().peekable();
    while n > 0 {
        let Some(i) = iter.next() else { break };
        match tag(&i) {
            "Str" => n -= 1,
            "Space" | "SoftBreak" => {}
            "Strong" | "Emph" | "Underline" => {
                let inner = content(&i).as_array().cloned().unwrap_or_default();
                let words = inner.iter().filter(|x| tag(x) == "Str").count();
                if words <= n {
                    n -= words;
                } else {
                    let rest = strip_leading_words(&inner, n);
                    n = 0;
                    out.push(json!({"t": tag(&i), "c": rest}));
                }
            }
            // Estilo de caractere do Word: [atributos, inlines].
            "Span" => {
                let inner = i["c"][1].as_array().cloned().unwrap_or_default();
                let rest = strip_leading_words(&inner, n);
                let tirou = inner.iter().filter(|x| tag(x) == "Str").count() - rest.iter().filter(|x| tag(x) == "Str").count();
                n = n.saturating_sub(tirou.max(1));
                if !rest.is_empty() {
                    out.push(json!({"t": "Span", "c": [i["c"][0].clone(), rest]}));
                }
            }
            _ => {
                out.push(i);
                break;
            }
        }
    }
    out.extend(iter);
    while out.first().map(|i| matches!(tag(i), "Space" | "SoftBreak")) == Some(true) {
        out.remove(0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_words_unwraps_strong() {
        let inl = vec![
            json!({"t":"Strong","c":[{"t":"Str","c":"Teorema"},{"t":"Space"},{"t":"Str","c":"1."}]}),
            json!({"t":"Space"}),
            json!({"t":"Str","c":"Texto"}),
        ];
        let out = strip_leading_words(&inl, 2);
        assert_eq!(inlines_text(&Value::Array(out)), "Texto");
    }
}

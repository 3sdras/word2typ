//! Regras aplicadas nos dois modos, antes das regras específicas.

use serde_json::{json, Value};

use crate::ast::{self, raw_typst};

/// Marca de fim de figura, para as regras seguintes reconhecerem a figura.
pub const FIM_FIGURA: &str = "] // fim da figura";

fn so_negrito(inl: &[Value]) -> bool {
    !inl.is_empty()
        && inl.iter().any(|x| ast::tag(x) == "Strong")
        && inl.iter().all(|x| matches!(ast::tag(x), "Strong" | "Space" | "SoftBreak"))
}

/// Em documentos sem nenhum estilo de título, parágrafos curtos inteiramente
/// em negrito viram títulos: nível 1 se estiverem em maiúsculas, senão 2.
/// Devolve quantos títulos foram criados.
pub fn inferir_titulos(blocks: &mut [Value]) -> usize {
    if blocks.iter().any(|b| ast::header_level(b).is_some()) {
        return 0;
    }
    // A capa e a folha de rosto feitas à mão (em negrito) não viram títulos:
    // começa depois da última linha de ano ("Dez. 2010") do topo.
    let topo = blocks.len().min(40);
    let instituicao = |b: &Value| {
        let t = ast::block_text(b).trim().to_lowercase();
        ["universidade", "faculdade", "centro universitário", "instituto federal"].iter().any(|i| t.starts_with(i))
    };
    let inicio = blocks[..topo]
        .iter()
        .rposition(|b| crate::abnt::ano_da_linha(ast::block_text(b).trim()).is_some())
        .filter(|&i| blocks[..i].iter().any(instituicao))
        .map_or(0, |i| i + 1);
    let mut n = 0;
    for b in blocks.iter_mut().skip(inicio) {
        // Título com borda no Word: um parágrafo só dentro do Div da borda.
        // (Não no topo: lá costuma ser o nome do periódico ou o título.)
        if n > 0 && ast::tag(b) == "Div" && ast::div_blocks(b).len() == 1 && ast::tag(&ast::div_blocks(b)[0]) == "Para" {
            let p = ast::div_blocks(b)[0].clone();
            if ast::para_inlines(&p).is_some_and(|i| so_negrito(i)) && ast::block_text(&p).split_whitespace().count() <= 12 {
                *b = p;
            }
        }
        let Some(inl) = ast::para_inlines(b) else { continue };
        if !so_negrito(inl) {
            continue;
        }
        let texto = ast::block_text(b).trim().to_string();
        let palavras = texto.split_whitespace().count();
        // Banca da folha de aprovação ("Prof(a). Dr. Nome") não é título.
        if palavras == 0 || palavras > 12 || texto.ends_with(['.', ',', ';']) || texto.to_lowercase().starts_with("prof")
            // Linha de sumário feito à mão ("INTRODUÇÃO 15").
            || (palavras >= 2 && texto.split_whitespace().last().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit())))
            || texto.contains("....")
            || texto.contains('…')
        {
            continue;
        }
        let letras: Vec<char> = texto.chars().filter(|c| c.is_alphabetic()).collect();
        let maiusculas = !letras.is_empty() && letras.iter().all(|c| c.is_uppercase());
        // "2.1 Figuras": o nível vem da numeração; senão, da caixa.
        let numero = texto.split_whitespace().next().unwrap_or("").trim_end_matches(['.', ')']);
        let partes = numero.split('.').count();
        let nivel = if !numero.is_empty() && numero.chars().all(|c| c.is_ascii_digit() || c == '.') && partes <= 5 {
            partes
        } else if maiusculas {
            1
        } else {
            2
        };
        // Desembrulha o negrito: o tema cuida do peso do título.
        let mut conteudo = Vec::new();
        for x in inl {
            if ast::tag(x) == "Strong" {
                conteudo.extend(ast::content(x).as_array().cloned().unwrap_or_default());
            } else {
                conteudo.push(x.clone());
            }
        }
        *b = json!({"t": "Header", "c": [nivel, ["", [], []], conteudo]});
        n += 1;
    }
    n
}

/// Tabela "desenhada" no Word com espaços ou tabulações (o pandoc entrega
/// cada linha como parágrafo): logo abaixo da legenda "Tabela N", linhas que
/// terminam com o mesmo número de valores numéricos ("16-20 anos 81 36,7")
/// viram tabela de verdade (NBR 14724 5.9). A primeira linha, de palavras,
/// é o cabeçalho: as últimas palavras dão nome às colunas de números.
pub fn tabelas_de_texto(blocks: Vec<Value>) -> Vec<Value> {
    fn numero(w: &str) -> bool {
        !w.is_empty() && w.chars().any(|c| c.is_ascii_digit()) && w.chars().all(|c| c.is_ascii_digit() || ",.%‰+-–".contains(c))
    }
    fn palavras(b: &Value) -> Option<Vec<String>> {
        let b = so_paragrafo(b);
        if !matches!(ast::tag(b), "Para" | "Plain") || ast::para_inlines(b)?.iter().any(|i| !matches!(ast::tag(i), "Str" | "Space" | "SoftBreak")) {
            return None;
        }
        let ws: Vec<String> = ast::block_text(b)
            .split_whitespace()
            .map(|w| w.replace(['\u{AD}', '\u{200B}'], ""))
            .filter(|w| !w.is_empty())
            .collect();
        (!ws.is_empty() && ws.len() <= 15).then_some(ws)
    }
    // Quantos valores numéricos no fim da linha (com texto antes deles).
    fn numeros_no_fim(ws: &[String]) -> usize {
        let k = ws.iter().rev().take_while(|w| numero(w)).count();
        if k < ws.len() { k } else { 0 }
    }
    let mut out: Vec<Value> = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        let leg = so_paragrafo(&blocks[i]);
        let legenda = e_legenda(leg).or_else(|| legenda_sem_estilo(leg));
        let de_tabela = legenda.as_deref().map_or(false, |l| matches!(l.split_whitespace().next().map(str::to_lowercase).as_deref(), Some("tabela" | "quadro")));
        if de_tabela && !blocks.get(i + 1).map_or(false, |b| ast::tag(b) == "Table") {
            let mut j = i + 1;
            while j < blocks.len() && ast::tag(&blocks[j]) == "HorizontalRule" {
                j += 1;
            }
            let cab = blocks.get(j).and_then(palavras).filter(|ws| numeros_no_fim(ws) == 0 && !ws.iter().any(|w| numero(w)));
            let mut linhas: Vec<Vec<String>> = Vec::new();
            let mut k = j + 1;
            while k < blocks.len() {
                match palavras(&blocks[k]) {
                    Some(ws) if numeros_no_fim(&ws) > 0 && linhas.first().map_or(true, |l| numeros_no_fim(l) == numeros_no_fim(&ws)) => linhas.push(ws),
                    _ => break,
                }
                k += 1;
            }
            let n = linhas.first().map_or(0, |l| numeros_no_fim(l));
            if let Some(cab) = cab.filter(|c| linhas.len() >= 2 && c.len() > n) {
                while k < blocks.len() && ast::tag(&blocks[k]) == "HorizontalRule" {
                    k += 1;
                }
                let celula = |t: &str| {
                    let mut inl = Vec::new();
                    for (x, w) in t.split_whitespace().enumerate() {
                        if x > 0 {
                            inl.push(json!({"t": "Space"}));
                        }
                        inl.push(json!({"t": "Str", "c": w}));
                    }
                    json!([["", [], []], {"t": "AlignDefault"}, 1, 1, [{"t": "Plain", "c": inl}]])
                };
                let linha = |ws: &[String]| {
                    let corte = ws.len() - n;
                    let mut cs = vec![celula(&ws[..corte].join(" "))];
                    cs.extend(ws[corte..].iter().map(|w| celula(w)));
                    json!([["", [], []], cs])
                };
                let mut alinh = vec![json!([{"t": "AlignLeft"}, {"t": "ColWidthDefault"}])];
                alinh.extend((0..n).map(|_| json!([{"t": "AlignRight"}, {"t": "ColWidthDefault"}])));
                out.push(blocks[i].clone());
                out.push(json!({"t": "Table", "c": [
                    ["", [], []],
                    [null, []],
                    alinh,
                    [["", [], []], [linha(&cab)]],
                    [[["", [], []], 0, [], linhas.iter().map(|l| linha(l)).collect::<Vec<_>>()]],
                    [["", [], []], []]
                ]}));
                i = k;
                continue;
            }
        }
        out.push(blocks[i].clone());
        i += 1;
    }
    out
}

/// O parágrafo de dentro de um Div de estilo (borda, sombreado) com um
/// parágrafo só; senão o próprio bloco.
fn so_paragrafo(b: &Value) -> &Value {
    if ast::tag(b) == "Div" {
        if let Some([p]) = ast::content(b)[1].as_array().map(Vec::as_slice) {
            if matches!(ast::tag(p), "Para" | "Plain") {
                return p;
            }
        }
    }
    b
}

fn e_legenda(b: &Value) -> Option<String> {
    let estilo = ast::custom_style(b)?.to_lowercase();
    if !(estilo.contains("caption") || estilo.contains("legenda")) {
        return None;
    }
    let t = ast::block_text(b).trim().to_string();
    // "Fonte: ..." e "Nota: ..." com estilo de legenda vão abaixo da
    // ilustração (NBR 14724 5.8), não são o título dela.
    (!e_fonte_ou_nota(&t)).then_some(t)
}

pub fn e_fonte_ou_nota(texto: &str) -> bool {
    let b = texto.trim_start().to_lowercase();
    ["fonte:", "fonte -", "fonte –", "fontes:", "nota:", "notas:"].iter().any(|p| b.starts_with(p))
}

/// Parágrafo comum que é uma legenda ("**Tabela 1 -** Habilidades"): só vale
/// com separador depois do número, para não pegar "Figura 3 mostra que...".
/// Quem chama só aceita se houver tabela ou imagem vizinha.
fn legenda_sem_estilo(b: &Value) -> Option<String> {
    if !matches!(ast::tag(b), "Para" | "Plain") {
        return None;
    }
    let t = ast::block_text(b).trim().to_string();
    let ws: Vec<&str> = t.split_whitespace().collect();
    if ws.len() < 3 || ws.len() > 40 {
        return None;
    }
    // "Quadro – Normas utilizadas" (sem número: o Typst numera).
    if rotulo_sem_numero(&ws) {
        return Some(t);
    }
    if !rotulo_em(&ws, 0) {
        return None;
    }
    let sep = ws[1].ends_with(['-', '–', '—', ':', '.']) || matches!(ws[2], "-" | "–" | "—" | ":");
    sep.then_some(t)
}

const ROTULOS: [&str; 10] =
    ["figura", "tabela", "quadro", "gráfico", "grafico", "ilustração", "imagem", "fig.", "fotografia", "mapa"];

/// A palavra `i` é um rótulo seguido de número ("Figura 3", "Gráfico 2 -")?
fn rotulo_em(ws: &[&str], i: usize) -> bool {
    let numero = ws.get(i + 1).map_or(false, |w| {
        // "1\u{ad}": hífen opcional colado ao número no Word.
        let w = w.trim_end_matches(['.', ':', '-', '–', '\u{ad}', '\u{200b}']);
        !w.is_empty() && w.chars().all(|c| c.is_ascii_digit() || c == '.')
    });
    numero && ROTULOS.contains(&ws[i].to_lowercase().as_str())
}

fn rotulo_sem_numero(ws: &[&str]) -> bool {
    ws.len() >= 3 && ROTULOS.contains(&ws[0].to_lowercase().as_str()) && matches!(ws[1], "-" | "–" | "—")
}

/// Texto que começa como legenda ("Figura 1 - ...") dividido em legendas, uma
/// por rótulo: "Figura 7 - A Figura 8 - B" → ["Figura 7 - A", "Figura 8 - B"].
pub fn partes_de_legenda(texto: &str) -> Option<Vec<String>> {
    let ws: Vec<&str> = texto.split_whitespace().collect();
    if ws.is_empty() || !rotulo_em(&ws, 0) {
        return None;
    }
    let inicios: Vec<usize> = (0..ws.len()).filter(|&i| rotulo_em(&ws, i)).collect();
    let mut partes = Vec::new();
    for (k, &ini) in inicios.iter().enumerate() {
        let fim = inicios.get(k + 1).copied().unwrap_or(ws.len());
        partes.push(ws[ini..fim].join(" "));
    }
    Some(partes)
}

/// "Figura 1 – Gráfico" → "Gráfico" (o Typst numera sozinho).
pub fn sem_rotulo(legenda: &str) -> String {
    let ws: Vec<&str> = legenda.split_whitespace().collect();
    if rotulo_sem_numero(&ws) {
        return ws[2..].join(" ");
    }
    if !ws.is_empty() && rotulo_em(&ws, 0) {
        let mut k = 2;
        while k < ws.len() && matches!(ws[k], "-" | "–" | "—" | ":" | ".") {
            k += 1;
        }
        let resto = ws[k.min(ws.len())..].join(" ");
        return resto.trim_start_matches(['-', '–', '—', ':', '.', ' ']).to_string();
    }
    legenda.to_string()
}

/// `kind` e `supplement` do #figure pelo rótulo da legenda: gráficos e quadros
/// têm numeração e lista próprias na ABNT (NBR 14724 4.2.1.9).
fn tipo_da_figura(legenda: &str, padrao: &str) -> String {
    let primeira = legenda.split_whitespace().next().unwrap_or("").to_lowercase();
    match primeira.as_str() {
        "gráfico" | "grafico" => "kind: \"grafico\", supplement: [Gráfico]".into(),
        "quadro" => "kind: \"quadro\", supplement: [Quadro]".into(),
        // Cada tipo de ilustração tem numeração própria (NBR 14724 5.8).
        "fotografia" | "mapa" | "desenho" | "esquema" | "fluxograma" | "organograma" | "planta" | "retrato" | "imagem"
            if padrao == "image" =>
        {
            let nome = legenda.split_whitespace().next().unwrap_or("");
            let mut cs = nome.chars();
            let nome: String = cs.next().into_iter().flat_map(char::to_uppercase).chain(cs.flat_map(char::to_lowercase)).collect();
            format!("kind: \"{primeira}\", supplement: [{nome}]")
        }
        // Tabela colada como imagem: continua tabela (numeração e lista de tabelas).
        "tabela" if padrao == "image" => "kind: table, supplement: [Tabela]".into(),
        _ => format!("kind: {padrao}"),
    }
}

/// Caminhos das imagens de um parágrafo só de imagens.
fn imagens_do_paragrafo(b: &Value) -> Vec<String> {
    if !so_imagem(b) {
        return vec![];
    }
    ast::para_inlines(b)
        .into_iter()
        .flatten()
        .filter(|i| ast::tag(i) == "Image")
        .filter_map(|i| ast::content(i)[2][0].as_str().map(String::from))
        .collect()
}

fn so_imagem(b: &Value) -> bool {
    ast::para_inlines(b).map_or(false, |inl| {
        inl.iter().any(|i| ast::tag(i) == "Image")
            && inl.iter().all(|i| matches!(ast::tag(i), "Image" | "Space" | "SoftBreak"))
    })
}

/// Aproxima a árvore de pandocs novos (3.2+) da forma que as regras esperam,
/// para o resultado não depender da versão:
/// - `Figure` com legenda vira legenda (Div "caption") + parágrafo da imagem;
/// - legenda embutida em `Table` sai para um Div "caption" antes da tabela;
/// - Divs de estilo dentro de itens de lista ("List Bullet") são desfeitos.
pub fn normalizar(blocks: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::with_capacity(blocks.len());
    for b in blocks {
        match ast::tag(&b) {
            "Figure" => {
                let c = ast::content(&b);
                // O pandoc toma o parágrafo de estilo Legenda logo abaixo da
                // imagem como legenda; se for "Fonte: ...", ele fica embaixo.
                let leg = legenda_como_div(&c[1][1]);
                let fonte_embaixo = leg.iter().all(|l| e_fonte_ou_nota(&ast::block_text(l))) && !leg.is_empty();
                if !fonte_embaixo {
                    out.extend(leg.iter().cloned());
                }
                for corpo in c[2].as_array().cloned().unwrap_or_default() {
                    // A imagem vem como Plain; as regras procuram Para.
                    if ast::tag(&corpo) == "Plain" {
                        out.push(ast::para(ast::content(&corpo).as_array().cloned().unwrap_or_default()));
                    } else {
                        out.extend(normalizar(vec![corpo]));
                    }
                }
                if fonte_embaixo {
                    out.extend(leg);
                }
            }
            "Table" => {
                let mut t = b.clone();
                let legenda = t["c"][1][1].take();
                t["c"][1] = json!([null, []]);
                out.extend(legenda_como_div(&legenda));
                out.push(t);
            }
            "Header" => {
                let texto = ast::block_text(&b);
                if texto.trim().is_empty() {
                    // Título vazio no Word (só um parágrafo em branco com estilo
                    // de título): viraria uma entrada vazia no sumário.
                    continue;
                }
                if partes_de_legenda(texto.trim()).is_some() {
                    // Legenda digitada com estilo de título ("Figura 1 - ...").
                    let inlines = ast::content(&b)[2].clone();
                    out.push(json!({"t": "Div", "c": [["", [], [["custom-style", "caption"]]], [{"t": "Para", "c": inlines}]]}));
                    continue;
                }
                out.push(b);
            }
            "Div" => {
                let mut d = b.clone();
                let filhos = d["c"][1].take().as_array().cloned().unwrap_or_default();
                d["c"][1] = Value::Array(normalizar(filhos));
                out.push(d);
            }
            "BulletList" | "OrderedList" => {
                let mut l = b.clone();
                let itens = if ast::tag(&b) == "BulletList" { &mut l["c"] } else { &mut l["c"][1] };
                if let Some(itens) = itens.as_array_mut() {
                    for item in itens.iter_mut() {
                        let blocos = item.as_array().cloned().unwrap_or_default();
                        *item = Value::Array(sem_divs_de_estilo(normalizar(blocos)));
                    }
                }
                out.push(l);
            }
            "BlockQuote" => {
                let filhos = ast::content(&b).as_array().cloned().unwrap_or_default();
                out.push(json!({"t": "BlockQuote", "c": normalizar(filhos)}));
            }
            _ => out.push(b),
        }
    }
    out
}

/// Blocos da legenda como um Div de estilo "caption" (vazio se não houver).
fn legenda_como_div(blocos: &Value) -> Vec<Value> {
    let blocos = blocos.as_array().cloned().unwrap_or_default();
    if blocos.is_empty() {
        return vec![];
    }
    if blocos.len() == 1 && e_legenda(&blocos[0]).is_some() {
        return blocos;
    }
    vec![json!({"t": "Div", "c": [["", [], [["custom-style", "caption"]]], blocos]})]
}

/// Troca Divs que só carregam um estilo do Word pelo conteúdo deles.
fn sem_divs_de_estilo(blocks: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::new();
    for b in blocks {
        let so_estilo = ast::tag(&b) == "Div"
            && ast::custom_style(&b).is_some()
            && b["c"][0][0].as_str() == Some("")
            && b["c"][0][1].as_array().map_or(true, |a| a.is_empty());
        if so_estilo {
            out.extend(sem_divs_de_estilo(ast::div_blocks(&b)));
        } else {
            out.push(b);
        }
    }
    out
}

/// Parágrafo de legenda com a imagem dentro ("[imagem] Figura 1 – Estrutura"):
/// vira a legenda, em cima, e a imagem, embaixo (NBR 14724 5.8).
fn imagem_e_legenda_separadas(blocks: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::with_capacity(blocks.len());
    for b in blocks {
        let paras = if ast::tag(&b) == "Div" && e_legenda(&b).is_some() { ast::div_blocks(&b) } else { vec![] };
        let com_imagem = paras.len() == 1
            && ast::para_inlines(&paras[0]).map_or(false, |inl| inl.iter().any(|i| ast::tag(i) == "Image"));
        if !com_imagem {
            out.push(b);
            continue;
        }
        let inl = ast::para_inlines(&paras[0]).cloned().unwrap_or_default();
        let (imgs, texto): (Vec<Value>, Vec<Value>) = inl.into_iter().partition(|i| ast::tag(i) == "Image");
        if partes_de_legenda(ast::inlines_text(&Value::Array(texto.clone())).trim()).is_none() {
            out.push(b);
            continue;
        }
        let mut leg = b.clone();
        leg["c"][1] = json!([{"t": "Para", "c": texto}]);
        out.push(leg);
        out.push(ast::para(imgs));
    }
    out
}

/// Legendas "Figura 2 – ..." que ficaram sem imagem ou tabela vizinha (o Word
/// tinha um desenho, SmartArt ou gráfico que o pandoc não extrai).
pub fn legendas_sem_ilustracao(blocks: &[Value]) -> Vec<String> {
    let mut v = Vec::new();
    for b in blocks {
        if ast::tag(b) == "Div" {
            if let Some(l) = e_legenda(b) {
                if partes_de_legenda(&l).is_some() {
                    v.push(l);
                }
            } else {
                v.extend(legendas_sem_ilustracao(&ast::div_blocks(b)));
            }
        }
    }
    v
}

/// Liga legendas do Word (estilo "Legenda"/"Caption") à figura ou tabela
/// vizinha: imagens viram `#figure(caption: ...)`, tabelas recebem a legenda.
pub fn legendas(blocks: Vec<Value>) -> Vec<Value> {
    let blocks = imagem_e_legenda_separadas(ast::agrupar_estilos(blocks));
    // Imagem com recuo no Word vira "citação" no pandoc; ilustração não é citação.
    let blocks: Vec<Value> = blocks
        .into_iter()
        .flat_map(|b| match ast::content(&b).as_array() {
            Some(c)
                if ast::tag(&b) == "BlockQuote"
                    && c.iter().any(so_imagem)
                    && c.iter().all(|x| {
                        so_imagem(x) || ast::block_text(x).trim().is_empty() || e_legenda(x).is_some() || legenda_sem_estilo(x).is_some() || e_fonte_ou_nota(&ast::block_text(x))
                    }) =>
            {
                c.clone()
            }
            _ => vec![b],
        })
        .collect();
    let mut out: Vec<Value> = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        let b = &blocks[i];
        // Legenda num parágrafo com borda/sombreamento (Div de estilo do word2typ).
        let interno = (ast::tag(b) == "Div" && ast::custom_style(b).map_or(false, |e| e.starts_with("W2T")))
            .then(|| ast::div_blocks(b))
            .filter(|v| v.len() == 1)
            .map(|mut v| v.remove(0));
        if let Some(leg) = e_legenda(b).or_else(|| legenda_sem_estilo(interno.as_ref().unwrap_or(b))) {
            let texto = sem_rotulo(&leg);
            // Legenda antes (padrão ABNT) ou depois da ilustração.
            // Parágrafos vazios entre a legenda e a ilustração não contam.
            let vazio = |x: &Value| matches!(ast::tag(x), "Para" | "Plain") && ast::block_text(x).trim().is_empty() && !so_imagem(x);
            let mut j = i + 1;
            while blocks.get(j).map_or(false, vazio) {
                j += 1;
            }
            let alvo = if blocks.get(j).map_or(false, |x| so_imagem(x) || ast::tag(x) == "Table") {
                Some(j)
            } else if out.last().map_or(false, |x| so_imagem(x) || ast::tag(x) == "Table") {
                Some(usize::MAX)
            } else {
                None
            };
            if let Some(pos) = alvo {
                let ilustracao = if pos == usize::MAX { out.pop().unwrap() } else { blocks[pos].clone() };
                // Várias legendas para várias imagens lado a lado no mesmo parágrafo.
                let partes = partes_de_legenda(&leg).unwrap_or_default();
                let imagens = imagens_do_paragrafo(&ilustracao);
                if partes.len() > 1 && partes.len() == imagens.len() {
                    let mut g = format!("#[\n#grid(columns: {}, gutter: 1em, align: bottom,\n", imagens.len());
                    for (img, leg) in imagens.iter().zip(&partes) {
                        g += &format!(
                            "  figure(image(\"{}\", width: 100%), {}, caption: [{}]),\n",
                            ast::escape_string(img),
                            tipo_da_figura(leg, "image"),
                            ast::escape_markup(&sem_rotulo(leg))
                        );
                    }
                    g += ")";
                    out.push(raw_typst(g));
                    out.push(raw_typst(FIM_FIGURA));
                    i = if pos == usize::MAX { i + 1 } else { pos + 1 };
                    continue;
                }
                // Envolve nós mesmos em #figure, em vez de usar a legenda de
                // tabela do pandoc, cuja saída muda entre versões.
                let tipo = if ast::tag(&ilustracao) == "Table" { "table" } else { "image" };
                out.push(raw_typst(format!(
                    "#figure({}, caption: [{}])[",
                    tipo_da_figura(&leg, tipo),
                    ast::escape_markup(&texto)
                )));
                out.push(ilustracao);
                out.push(raw_typst(FIM_FIGURA));
                i = if pos == usize::MAX { i + 1 } else { pos + 1 };
                continue;
            }
        }
        out.push(b.clone());
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn tabela_desenhada_com_espacos() {
        let p = |t: &str| {
            let mut inl = Vec::new();
            for (k, w) in t.split(' ').enumerate() {
                if k > 0 {
                    inl.push(serde_json::json!({"t": "Space"}));
                }
                inl.push(serde_json::json!({"t": "Str", "c": w}));
            }
            serde_json::json!({"t": "Para", "c": inl})
        };
        let v = super::tabelas_de_texto(vec![
            p("Tabela 1 – Faixa etária"),
            serde_json::json!({"t": "HorizontalRule"}),
            p("Idade Quantidade Porcentagem"),
            p("13-15 anos 26 12,8"),
            p("Acima de 25 anos 33 9,8"),
            p("Fonte: autores"),
        ]);
        assert_eq!(v.len(), 3);
        assert_eq!(crate::ast::tag(&v[1]), "Table");
        assert_eq!(v[1]["c"][2].as_array().unwrap().len(), 3);
    }

    use super::*;

    #[test]
    fn palavra_longa_ganha_ponto_de_quebra() {
        let mut v = json!([{"t": "Str", "c": "x".repeat(40)}, {"t": "Str", "c": "curta"}]);
        quebrar_palavras_longas(&mut v);
        assert_eq!(v[0]["c"].as_str().unwrap().matches('\u{200b}').count(), 2);
        assert_eq!(v[1]["c"], "curta");
    }

    #[test]
    fn tira_rotulo_da_legenda() {
        assert_eq!(sem_rotulo("Figura 1 – Gráfico de exemplo"), "Gráfico de exemplo");
        assert_eq!(sem_rotulo("Tabela 2: Notas"), "Notas");
        assert_eq!(sem_rotulo("Gráfico de pizza"), "Gráfico de pizza");
    }
}

/// Sequência longa sem espaço ("xxxxxxxxxxxx...") não tem onde quebrar e
/// passa da margem no Typst: ganha espaços de largura zero depois de "/",
/// ".", "_" etc., e a cada 15 caracteres se ainda for longa.
pub fn quebrar_palavras_longas(v: &mut Value) {
    const LONGA: usize = 30;
    fn quebrar(p: &str) -> String {
        // Endereço da web o Typst já quebra sozinho; espaço invisível só
        // atrapalharia quem copia o endereço do PDF.
        if p.chars().count() < LONGA || p.contains("://") || p.to_lowercase().starts_with("www.") {
            return p.to_string();
        }
        let n = p.chars().count();
        let mut com_pontos = String::new();
        for (i, c) in p.chars().enumerate() {
            com_pontos.push(c);
            if "/._?&=@:\\".contains(c) && i + 1 < n {
                com_pontos.push('\u{200b}');
            }
        }
        let mut out = String::new();
        let mut corrido = 0;
        for c in com_pontos.chars() {
            if c == '\u{200b}' || c == '-' {
                corrido = 0;
            } else if corrido == 15 {
                out.push('\u{200b}');
                corrido = 0;
            }
            out.push(c);
            if c != '\u{200b}' && c != '-' {
                corrido += 1;
            }
        }
        out
    }
    match v {
        Value::Array(a) => a.iter_mut().for_each(quebrar_palavras_longas),
        Value::Object(o) => match o.get("t").and_then(|t| t.as_str()) {
            Some("Str") => {
                if let Some(t) = o.get("c").and_then(|c| c.as_str()) {
                    if t.chars().count() >= LONGA {
                        let novo = t.split(' ').map(quebrar).collect::<Vec<_>>().join(" ");
                        o.insert("c".into(), Value::String(novo));
                    }
                }
            }
            // Radical vazio do Word (√ com o número digitado fora dele):
            // `sqrt()` não compila no Typst; `\surd 8` vira `sqrt(8)`.
            Some("Math") => {
                if let Some(Value::Array(c)) = o.get_mut("c") {
                    if let Some(t) = c.get(1).and_then(Value::as_str).filter(|t| t.contains("\\sqrt{}")) {
                        c[1] = Value::String(t.replace("\\sqrt{}", "\\surd "));
                    }
                }
            }
            // Código e Typst cru ficam como estão.
            Some("Code" | "CodeBlock" | "RawInline" | "RawBlock") => {}
            Some("Link" | "Image") => {
                if let Some(Value::Array(c)) = o.get_mut("c") {
                    c.iter_mut().take(2).for_each(quebrar_palavras_longas);
                }
            }
            _ => {
                if let Some(c) = o.get_mut("c") {
                    quebrar_palavras_longas(c);
                }
            }
        },
        _ => {}
    }
}

/// Imagem do Word quase da largura da área de texto do A4 com margens ABNT
/// (16 cm) passa da margem com o recuo de parágrafo: fica com 90% da coluna.
pub fn limitar_imagens(v: &mut Value) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(limitar_imagens),
        Value::Object(o) => {
            if o.get("t").and_then(|t| t.as_str()) == Some("Image") {
                if let Some(kv) = o.get_mut("c").and_then(|c| c.get_mut(0)).and_then(|a| a.get_mut(2)).and_then(|k| k.as_array_mut()) {
                    let cm = |x: &str| -> Option<f64> {
                        let (n, u) = x.split_at(x.find(|c: char| c.is_alphabetic())?);
                        let n: f64 = n.parse().ok()?;
                        Some(match u { "in" => n * 2.54, "cm" => n, "mm" => n / 10.0, "pt" => n / 28.35, _ => return None })
                    };
                    let larga = kv.iter().any(|p| p[0] == "width" && p[1].as_str().and_then(cm).is_some_and(|w| w > 14.0));
                    if larga {
                        kv.retain(|p| p[0] != "width" && p[0] != "height");
                        kv.push(json!(["width", "90%"]));
                    }
                }
            } else if let Some(c) = o.get_mut("c") {
                limitar_imagens(c);
            }
        }
        _ => {}
    }
}

/// Links internos ("#rótulo") para âncoras que não existem mais (por exemplo, o
/// sumário feito à mão no Word aponta para títulos que viraram legendas) viram
/// texto simples: no Typst, um link para rótulo inexistente é erro.
pub fn sem_links_quebrados(blocks: Vec<Value>) -> Vec<Value> {
    let mut ids = std::collections::HashSet::new();
    coletar_ids(&Value::Array(blocks.clone()), &mut ids);
    blocks.into_iter().map(|b| consertar(b, &ids)).collect()
}

fn coletar_ids(v: &Value, ids: &mut std::collections::HashSet<String>) {
    match v {
        Value::Object(o) => {
            if let (Some(t), Some(c)) = (o.get("t").and_then(|t| t.as_str()), o.get("c")) {
                let attr = match t {
                    "Header" => Some(&c[1]),
                    "Div" | "Span" | "Table" | "Figure" | "CodeBlock" | "Image" | "Link" | "Code" => Some(&c[0]),
                    _ => None,
                };
                if let Some(id) = attr.and_then(|a| a[0].as_str()).filter(|id| !id.is_empty()) {
                    ids.insert(id.to_string());
                }
            }
            for x in o.values() {
                coletar_ids(x, ids);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| coletar_ids(x, ids)),
        _ => {}
    }
}

fn consertar(v: Value, ids: &std::collections::HashSet<String>) -> Value {
    match v {
        Value::Array(a) => {
            let mut out = Vec::with_capacity(a.len());
            for x in a {
                let quebrado = ast::tag(&x) == "Link"
                    && x["c"][2][0].as_str().map_or(false, |u| u.starts_with('#') && !ids.contains(&u[1..]));
                if quebrado {
                    // Os filhos passam pela mesma regra (link dentro de link,
                    // comum no sumário feito à mão).
                    let filhos = consertar(x["c"][1].clone(), ids);
                    out.extend(filhos.as_array().cloned().unwrap_or_default());
                } else {
                    out.push(consertar(x, ids));
                }
            }
            Value::Array(out)
        }
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, x)| (k, consertar(x, ids))).collect()),
        x => x,
    }
}

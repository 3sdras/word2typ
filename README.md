# word2typ

Converte arquivos do Word (`.docx`) em **Typst** e **PDF**, com duas saídas:

- **Ferrmat**: para **documentos informais** (apostilas, notas de aula, listas de exercícios, materiais didáticos). Tema `tema-periodico-ardosia` e caixas (nota, dica, atenção, destaque, teorema, definição...) inseridas onde a heurística recomenda. Não use para TCC.
- **ABNT**: documento montado com o [abntyp](https://github.com/3sdras/abntyp): TCC, dissertação, tese, projeto de pesquisa, relatório técnico ou artigo. Para TCC, dissertação e tese o word2typ gera a folha de aprovação (NBR 14724), aproveitando data e banca do Word quando houver, e deixa escolher entre "Orientador" e "Orientadora" (idem para coorientador).

### Referências no modo ABNT

As referências do Word viram um arquivo `referencias.bib` ao lado do `.typ`, e o abntyp as formata pela NBR 6023 (estilo CSL do pacote). O word2typ reconhece livro, artigo de periódico, capítulo, trabalho em evento, TCC/dissertação/tese e página da internet, com ou sem o título em negrito. O que não for reconhecido com segurança (por exemplo, órgão com subordinação, como "BRASIL. Ministério da Educação.", "et al." e intervalo de meses) continua como texto, na mesma posição da lista, e aparece nos avisos. As citações do texto com autoria e ano que batem com uma única referência, como "(Santos, 2024, p. 11)" e "Rocha (2009, p. 205)", passam a apontar para ela; as que não têm referência na lista também aparecem nos avisos.

O compilador Typst e os pacotes ([abntyp](https://github.com/3sdras/abntyp), [Ferrmat](https://github.com/3sdras/ferrmat) e as dependências deles) vão **dentro** do programa: nada é baixado na hora de converter.

> Estado atual: **fase 4**. Interface gráfica e CLI prontas; os instaladores para Linux, macOS e Windows saem em [Releases](https://github.com/3sdras/word2typ/releases) (ainda sem assinatura digital).

## Instalação

Baixe o instalador do seu sistema em [Releases](https://github.com/3sdras/word2typ/releases). O pandoc já vai junto.

- **Windows**: `.msi` ou `-setup.exe`. Como o instalador não é assinado, o SmartScreen avisa: clique em *Mais informações > Executar assim mesmo*.
- **macOS**: `.dmg` (`aarch64` para Apple Silicon, `x64` para Intel). Na primeira vez, clique com o botão direito no app e escolha *Abrir* (ou rode `xattr -cr /Applications/word2typ.app`).
- **Linux**: `.AppImage` (qualquer distribuição), `.deb` ou `.rpm`.

## Interface gráfica

1. Arraste um `.docx` para a janela (ou clique para escolher).
2. Diga que documento é: **material didático (Ferrmat)**, com o nível de caixas, ou **trabalho acadêmico (ABNT)**, com o tipo. No acadêmico, escolha entre o **PDF pronto** (recomendado) e **o seu Word ajustado**.
3. Clique em **Converter**. O `.typ` e o PDF vão para a pasta `<nome>-typst`, ao lado do arquivo (dá para trocar).

Depois da conversão para PDF, as abas mostram o **relatório** do que corrigir e conferir, a **prévia** das páginas, as **caixas** sugeridas (desmarque as que não quiser e clique em *Aplicar escolhas*) e o **código** Typst (editável; *Salvar e recompilar* ou Ctrl+S).

## Uso (CLI)

```sh
# apostila com caixas (modo Ferrmat)
word2typ apostila.docx --modo ferrmat --caixas equilibrado

# dissertação no padrão ABNT
word2typ dissertacao.docx --modo abnt --tipo dissertacao \
  --instituicao "Universidade Federal de Exemplo" --programa "Programa de Exemplo" \
  --local "Cidade Exemplo" --orientador "Profa. Dra. Fulana de Tal" --rotulo-orientador Orientadora --fonte "Times New Roman"

# fontes que o programa enxerga (para escolher a fonte ABNT)
word2typ --listar-fontes
```

A saída fica em `<nome>-typst/`:

- `documento.typ` (o principal) e `documento.pdf`;
- `capitulos/01-introducao.typ`, `02-...`: no modo ABNT (menos artigo), cada seção primária do texto vira um arquivo, incluído no principal com `#include`; pré-textuais, referências, apêndices e anexos ficam no principal;
- `figuras/`: imagens extraídas do Word;
- `referencias.bib`: referências reconhecidas;
- `observacoes-conversao.typ` (e o PDF dele): tudo o que convém conferir, com número (W2T-0001...), arquivo e linha. O mesmo número aparece num comentário logo acima do ponto no .typ. Toda citação e toda referência reconhecida entram aí, não só as que deram problema, porque o reconhecimento é por padrões de texto.

Referências: as que seguem os padrões que o word2typ lê vão para `referencias.bib` e são formatadas pelo abntyp. As outras, se tiverem autoria e ano reconhecíveis, ficam como escritas no Word (mesma grafia e destaques), e as citações a elas ganham link. Parágrafos da seção que não parecem referência (instruções e exemplos de modelos) ficam como texto e são marcados nas observações.

`word2typ --help` lista todas as opções.

### Saída para Word (`--modo word`)

Na interface, escolha "Trabalho acadêmico (ABNT)" e "O meu Word ajustado". No terminal:

```sh
word2typ tcc.docx --modo word
```

Gera um `.docx` **novo**, `tcc-abnt.docx`, ao lado do original, que não é alterado (se o nome já existir, sai `tcc-abnt-2.docx`). Não usa Typst nem pandoc: é uma cópia do Word com a formatação das normas (NBR 14724, 6024, 6023, 10520, 6027 e IBGE), então equações, desenhos e comentários continuam lá.

- Página A4, margens 3/2 cm, fonte 12, entrelinha 1,5; número da página no alto à direita, só a partir do texto.
- Títulos numerados pelo próprio Word (o número digitado sai); referências, apêndices e anexos centralizados, sem número.
- Citação longa, legendas (acima, com travessão), fontes, notas de rodapé e referências com o espaçamento da norma. Tabela com legenda "Tabela" fica só com os traços do IBGE.
- Tudo vira estilo ("ABNT Texto", "ABNT Citação longa"...), para continuar editando no Word.
- `--tipo artigo` (NBR 6022) e `--tipo relatorio` (NBR 10719) saem em espaço simples; o artigo é corrido, sem página nova a cada seção.
- Não refaz capa, folha de rosto, texto das referências nem "(continua)" em tabelas. O que convém conferir aparece nos avisos.

### Relatório

Depois de cada conversão na ABNT, para PDF ou Word, o programa mostra o que corrigir, o que conferir e o que foi feito. São regras sobre o texto do Word, sem IA: citação sem referência na lista (e o ano que está lá, se o sobrenome bate), referência nunca citada, ilustração sem fonte, sem menção no texto ou com número repetido, e elemento obrigatório que falta para o tipo de trabalho.

### Como o modo ABNT trata o Word

- Tudo antes do primeiro título de nível 1 (capa e folha de rosto feitas à mão) é descartado: o abntyp gera os seus.
- Seções reconhecidas pelo título: **Resumo**, **Abstract**, **Resumen**/**Résumé** (com "Palavras-chave:" / "Keywords:"), **Agradecimentos**, **Dedicatória**, **Epígrafe**, **Referências**, **Apêndice A – ...**, **Anexo A – ...**. Sumário, índice e folha de aprovação feitos à mão são descartados; listas de ilustrações, tabelas e quadros são refeitas pelo abntyp, e listas de siglas e símbolos têm os itens aproveitados.
- Resumo com vários parágrafos é juntado em um só (NBR 6028); a referência do trabalho no topo do resumo vai para o campo próprio. "Resumo: texto..." na mesma linha e "Palavras-chave:" no fim do parágrafo do resumo também são reconhecidos.
- Artigo: o título em inglês logo abaixo do título (ou antes do "Abstract:") vai para `titulo-en`; a linha "DOI: ..." vai para `doi`; os nomes abaixo do título viram os autores, com a filiação da nota de rodapé (sem eles, vale o autor das propriedades do Word).
- Word sem estilos de título: linhas numeradas em maiúsculas ou negrito ("1 INTRODUÇÃO", "2.1 Método") e estilos próprios ("Seção Primária", "Título 2") viram títulos do nível da numeração.
- Numeração manual dos títulos ("1.2 Método") é removida; o abntyp numera sozinho.
- Citação recuada vira `citacao-longa`; "Fonte: ..." logo abaixo de figura ou tabela vira `fonte[...]` e "Nota: ..." vira `nota-figura[...]`; tabela legendada como "Quadro" vira `quadro()`; equação seguida de "(1)", mesmo digitada como texto comum, é destacada e numerada.
- Imagens EMF e WMF viram SVG e TIFF/BMP viram PNG dentro do próprio app (sem programa externo). Se a conversão falhar, um aviso fica no lugar da figura.
- Sequências longas sem espaço (endereços da web, "xxxxxxxx") ganham pontos de quebra invisíveis para não passar da margem.
- Tabelas usam o `tabela()` do abntyp: traços do padrão IBGE, sem bordas laterais, cabeçalho repetido e "(continua)" quando a tabela passa de página.

### Regras dos dois modos

- Word sem estilos de título: parágrafos curtos, inteiros em negrito, viram títulos (nível 1 se em MAIÚSCULAS). O programa avisa quando faz isso.
- Legendas no estilo "Legenda"/"Caption" ("Figura 1 – Gráfico") se juntam à imagem ou tabela vizinha num `#figure`; o rótulo "Figura 1 –" sai, porque o Typst numera sozinho.

### Como o modo Ferrmat escolhe as caixas

| Sinal no Word | Vira |
| --- | --- |
| Estilo de parágrafo "Nota", "Dica", "Atenção", "Destaque", "Citação intensa" | caixa correspondente |
| Tabela de uma única célula | `nota` (1ª linha em negrito vira título) |
| "Teorema 1.", "Definição 2.1 (Nome).", "Exemplo 3." ... | ambiente do Ferrmat |
| "Demonstração." até ∎ / □ / c.q.d. | `demonstracao` |
| "Nota:", "Dica:", "Atenção:", "Importante:" ... | caixa (confiança média) |
| Subseção "Resumo", "Síntese", "Pontos-chave" | `destaque` |
| Parágrafo com sombreamento ou borda | `destaque` |
| Caixa de texto do Word | `nota` (1ª linha curta vira título) |

`--caixas conservador` usa só os sinais fortes; `generoso` aceita todos; `equilibrado` (padrão) evita caixas fracas coladas umas nas outras.

## Compilar a partir do código

Para quem nunca usou Rust:

1. Instale o Rust pelo [rustup](https://rustup.rs) (Windows, macOS e Linux).
2. Instale o [pandoc](https://pandoc.org/installing.html) (versão 3.1 ou mais nova; os gabaritos de teste usam a 3.14, a mesma do instalador). O programa procura o pandoc, nesta ordem: variável `WORD2TYP_PANDOC`, ao lado do executável, no `PATH`.
3. Na pasta do projeto:

```sh
cargo build --release -p word2typ
./target/release/word2typ tests/corpus/apostila.docx
```

Interface gráfica: `cargo run --release -p word2typ-app`. No Linux, antes, instale as bibliotecas do Tauri (Ubuntu/Debian: `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev`); no macOS e no Windows não há passo extra ([guia do Tauri](https://v2.tauri.app/start/prerequisites/)). `cargo run -p word2typ-app -- arquivo.docx` já abre e converte o arquivo.

Testes: `cargo test`. Os testes de `crates/core/tests/corpus.rs` convertem cada `.docx` de `tests/corpus/`, compilam o PDF e comparam o `.typ` com `tests/gabaritos/`. Depois de uma mudança intencional, atualize os gabaritos com `WORD2TYP_ATUALIZAR=1 cargo test --test corpus` e revise o diff. Os gabaritos dependem da versão do pandoc (ver `tests/gabaritos/PANDOC_VERSION`).

### Gerar um release

O workflow `.github/workflows/release.yml` compila os instaladores nos três sistemas e os anexa a um release em **rascunho** (nada fica público até você clicar em *Publish release*). Para disparar:

1. Ajuste a versão em `crates/app/tauri.conf.json` (e nos `Cargo.toml`, se quiser).
2. Em *Actions > release > Run workflow*, ou com uma tag: `git tag v0.1.0 && git push origin v0.1.0`.

O pandoc embutido é baixado por `scripts/baixar-pandoc.sh`, na versão de `tests/gabaritos/PANDOC_VERSION`. Para testar o app com ele localmente: `scripts/baixar-pandoc.sh x86_64-unknown-linux-gnu` e `WORD2TYP_PANDOC=crates/app/binaries/word2typ-pandoc-x86_64-unknown-linux-gnu`. As licenças das bibliotecas Rust mostradas em *Sobre* são geradas por `scripts/licencas-rust.sh` (rode de novo ao mudar dependências).

Para atualizar os pacotes embutidos para a versão mais recente do GitHub: `scripts/vendor-packages.sh` (depois recompile).

## Estrutura

```
crates/core/   núcleo: leitura do .docx, regras dos modos, compilação Typst
crates/cli/    a linha de comando
crates/app/    a interface gráfica (Tauri): src/main.rs = comandos, ui/ = telas (HTML/CSS/JS)
assets/packages/  pacotes Typst embutidos (abntyp, ferrmat e dependências)
assets/fonts/     fontes embutidas (Linux Biolinum/Libertine, para o Ferrmat)
tests/corpus/     .docx de teste e o script que os gera
```

## Licenças

O word2typ é MIT. Componentes de terceiros:

- Compilador [Typst](https://github.com/typst/typst): Apache-2.0.
- abntyp e Ferrmat: MIT. cetz, oxifmt, touying, uniwarn: ver `LICENSE` em cada pasta de `assets/packages/preview/`.
- Linux Biolinum e Linux Libertine: GPL com exceção de fonte e SIL OFL 1.1 (`assets/fonts/licencas/`).
- [pandoc](https://github.com/jgm/pandoc) (distribuído junto nos instaladores, a partir da fase 4): GPL-2.0-or-later; código-fonte em <https://github.com/jgm/pandoc>.

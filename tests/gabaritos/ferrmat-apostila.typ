// Observações da conversão (citações, referências, figuras...): veja
// observacoes-conversao.typ. Cada uma tem um número (W2T-0001...), repetido
// num comentário logo acima do ponto a conferir.
// Gerado pelo word2typ. Modo: ferrmat (tema-periodico-ardosia).
#import "@preview/ferrmat:0.1.3": *
#set text(lang: "pt", region: "br")
#show: tema-periodico-ardosia.with(fonte: "Linux Biolinum O")

// Caixas nas cores da paleta ardósia, para combinar com o tema.
#let destaque = caixa.with(cor: paleta-ardosia.secundaria)
#let nota = caixa.with(cor: paleta-ardosia.primaria)
#let dica = caixa.with(cor: green.darken(20%))
#let atencao = caixa.with(cor: red.darken(10%), borda: "completa", raio: 4pt)

#align(center)[#text(size: 22pt, weight: "bold")[Álgebra Linear Básica]]
#align(center)[Prof. Fulano]
#v(1.5em)

= Vetores
<vetores>
Um vetor é um elemento de um espaço vetorial. Neste capítulo revisamos as operações básicas de soma e multiplicação por escalar.

Os vetores são usados para representar grandezas que possuem direção, sentido e módulo, como força e velocidade.

#definicao(titulo: [Espaço vetorial])[
Um conjunto V, munido de soma e multiplicação por escalares, é um espaço vetorial quando satisfaz os oito axiomas usuais.

]
#teorema[
Todo espaço vetorial tem uma base.

]
#demonstracao[
Seja V um espaço vetorial e considere o conjunto de todos os subconjuntos linearmente independentes de V, ordenado por inclusão.

Pelo lema de Zorn, existe um elemento maximal, que é uma base de V.

]
#exemplo[
O plano R2 é um espaço vetorial.

]
#atencao(titulo: [Atenção])[
não confunda vetor com ponto.

]
Cada ponto do plano pode ser associado a um vetor com origem em (0, 0).

Quando a origem é fixada, a correspondência entre pontos e vetores é biunívoca.

A soma de dois vetores corresponde à regra do paralelogramo.

#dica(titulo: [Dica])[
use a regra da mão direita.

]
#nota(titulo: [Curiosidade])[
O termo vetor foi popularizado no século XIX, com o trabalho de matemáticos como Hamilton e Grassmann.

]
#nota[
Esta nota resume a convenção de notação usada ao longo do texto.

]
#destaque(titulo: [Resumo])[
- Vetores possuem módulo, direção e sentido.

- A soma de vetores é associativa e comutativa.

- A multiplicação por escalar altera o módulo do vetor.

]
= Matrizes
<matrizes>
Uma matriz é uma tabela retangular de números organizada em linhas e colunas.

#figure(
  align(center)[#table(
    columns: (33.33%, 33.33%, 33.33%),
    align: (auto,auto,auto,),
    table.header([1], [2], [3],),
    table.hline(),
    [4], [5], [6],
  )]
  , kind: table
  )

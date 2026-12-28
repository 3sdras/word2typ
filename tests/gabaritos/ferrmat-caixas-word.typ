// Observações da conversão (citações, referências, figuras...): veja
// observacoes-conversao.typ. Cada uma tem um número (W2T-0001...), repetido
// num comentário logo acima do ponto a conferir.
// Gerado pelo word2typ. Modo: Ferrmat (tema-periodico-ardosia).
#import "@preview/ferrmat:0.1.3": *
#set text(lang: "pt", region: "br")
#show: tema-periodico-ardosia.with(fonte: "Linux Biolinum O")

// Caixas nas cores da paleta ardósia, para combinar com o tema.
#let destaque = caixa.with(cor: paleta-ardosia.secundaria)
#let nota = caixa.with(cor: paleta-ardosia.primaria)
#let dica = caixa.with(cor: green.darken(20%))
#let atencao = caixa.with(cor: red.darken(10%), borda: "completa", raio: 4pt)

#align(center)[#text(size: 22pt, weight: "bold")[Caixas desenhadas no Word]]
#align(center)[Prof. Fulano de Tal]
#v(1.5em)

= Caixas desenhadas no Word
<caixas-desenhadas-no-word>
Parágrafo normal antes da caixa sombreada.

#destaque[
Este parágrafo tem fundo colorido.

]
Parágrafo normal entre o fundo e a borda.

#destaque[
Este parágrafo tem borda.

]
Parágrafo normal antes da caixa de texto.

#nota(titulo: [Caixa de texto])[
Conteúdo dentro da caixa de texto.

]
Parágrafo final do documento.

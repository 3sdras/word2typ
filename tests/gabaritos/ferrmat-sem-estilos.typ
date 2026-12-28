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

#align(center)[#text(size: 22pt, weight: "bold")[Texto sem estilos de título]]
#align(center)[Prof. Fulano de Tal]
#v(1.5em)

= INTRODUÇÃO
Este documento foi escrito sem o uso de estilos de título, de modo que todas as seções aparecem apenas como parágrafos comuns com formatação direta.

A ausência de estilos dificulta a identificação automática da estrutura do texto, pois o leitor depende somente da aparência tipográfica.

== Contexto histórico
As primeiras discussões sobre a organização de textos científicos surgiram em meio à expansão das universidades europeias ao longo da Idade Média.

= CONCLUSÃO
Assim, a estrutura do documento depende da leitura humana, e não de marcas semânticas explícitas no arquivo.

#strong[Importante] lembrar que o texto continua aqui.

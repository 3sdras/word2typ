// Gerado pelo word2typ. Modo: ABNT (Projeto).
#import "@preview/abntyp:0.8.0": *
#show: projeto-pesquisa.with(
  titulo: "O ensino de álgebra linear com Typst",
  autor: "Maria da Silva",
  instituicao: "Universidade Federal de Exemplo",
  local: "Cidade",
  ano: 2026,
  tipo-projeto: "Projeto de pesquisa apresentado ao Programa de Pós-Graduação em Matemática.",
  orientador: "Prof. Dr. Orientador",
  fonte: "Libertinus Serif",
)
#project-cover()
#project-title-page()
#sumario()
= INTRODUÇÃO
<introdução>
O ensino de álgebra linear enfrenta desafios conceituais, sobretudo na passagem da manipulação algébrica para a abstração de espaços vetoriais.

Ferramentas de composição tipográfica podem auxiliar na organização do material, tornando as notas de aula mais claras para os estudantes.

== Objetivos
<objetivos>
Os objetivos deste trabalho são:

- analisar a clareza de apostilas de álgebra linear;

- comparar a produtividade de diferentes ferramentas de escrita;

- propor um fluxo de conversão de documentos Word para Typst.

= METODOLOGIA
<metodologia>
A pesquisa foi conduzida em duas etapas: revisão documental e aplicação de questionário a estudantes de graduação.

#citacao-longa[
A clareza de um texto científico depende da organização de suas definições, teoremas e demonstrações, que devem ser identificados de forma inequívoca pelo leitor #cite(<autor2020>, supplement: [p. 45]).

]
Os dados coletados foram organizados em planilhas e analisados de forma descritiva, com foco nas respostas mais recorrentes.

#box(image("midia/media/image1.png", height: 0.98425in, width: 1.9685in))

#fonte[
Elaborado pelo autor (2026).

]
#abnt-bibliography(read("referencias.bib"), completa: true)
#apendice("A", "Questionário")
Este apêndice apresenta o questionário aplicado aos estudantes participantes da pesquisa.

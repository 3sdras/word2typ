// Gerado pelo word2typ. Modo: ABNT (Relatorio).
#import "@preview/abntyp:0.8.0": *
#show: relatorio.with(
  titulo: "O ensino de álgebra linear com Typst",
  instituicao: "Universidade Federal de Exemplo",
  autores: ((name: "Maria da Silva"),),
  local: "Cidade",
  ano: 2026,
  fonte: "Libertinus Serif",
)
#report-cover()
#report-title-page()
#agradecimentos-relatorio[
Agradeço aos colegas do departamento de matemática pelo apoio durante a elaboração deste trabalho.

]
#resumo-relatorio(palavras-chave: ("álgebra", "ensino", "Typst",))[
Este trabalho investiga o uso da linguagem Typst na produção de material didático de álgebra linear, avaliando clareza e produtividade.

]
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
A clareza de um texto científico depende da organização de suas definições, teoremas e demonstrações, que devem ser identificados de forma inequívoca pelo leitor (AUTOR, 2020, p. 45).

]
Os dados coletados foram organizados em planilhas e analisados de forma descritiva, com foco nas respostas mais recorrentes.

#box(image("midia/media/image1.png", height: 0.98425in, width: 1.9685in))

#fonte[
Elaborado pelo autor (2026).

]
#secao("REFERÊNCIAS")
#[
#set par(first-line-indent: 0pt, justify: false, leading: 0.65em, spacing: 1.3em)
AUTOR, A. Título do livro sobre álgebra linear. 2. ed. São Paulo: Editora Exemplo, 2020.

SOBRENOME, N. Ensino de matemática com tecnologia. Revista Exemplo, Belo Horizonte, v. 10, n. 2, p. 33-48, 2019.

]
#apendice("A", "Questionário")
Este apêndice apresenta o questionário aplicado aos estudantes participantes da pesquisa.

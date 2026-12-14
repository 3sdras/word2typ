// Observações da conversão (citações, referências, figuras...): veja
// observacoes-conversao.typ. Cada uma tem um número (W2T-0001...), repetido
// num comentário logo acima do ponto a conferir.
// Gerado pelo word2typ. Modo: ABNT (Tese).
#import "@preview/abntyp:0.8.0": *
#show: dados.with(
  titulo: "O ensino de álgebra linear com Typst",
  autor: "Maria da Silva",
  instituicao: "Universidade Federal de Exemplo",
  programa: "Programa de Pós-Graduação em Matemática",
  local: "Cidade",
  ano: 2026,
  natureza: "Tese apresentada ao Programa de Pós-Graduação em Matemática",
  objetivo: "como requisito parcial para obtenção do título de Doutor.",
  orientador: "Prof. Dr. Orientador",
  palavras-chave: ("álgebra", "ensino", "Typst",),
  palavras-chave-en: ("algebra", "teaching", "Typst",),
)
#show: normas-abnt.with(fonte: "Libertinus Serif", frente-verso: true)
#capa()
#folha-rosto()
#folha-aprovacao(
  banca: ((nome: "Prof. Dr. Orientador", funcao: "Orientador – Presidente da banca"), (nome: ""), (nome: ""),),
)
#agradecimentos[
Agradeço aos colegas do departamento de matemática pelo apoio durante a elaboração deste trabalho.

]
#resumo[
Este trabalho investiga o uso da linguagem Typst na produção de material didático de álgebra linear, avaliando clareza e produtividade.

]
#resumo-en[
This work investigates the use of the Typst language in the production of teaching material for linear algebra, evaluating clarity and productivity.

]
#sumario()
#include "capitulos/01-introducao.typ"
#include "capitulos/02-metodologia.typ"
// W2T-0001 [referência] "AUTOR, A. Título do livro sobre álgebra linear. 2. ed. São Paulo: Editora Exemplo, 2020.": reconhecida, vai para referencias.bib como @autor2020; confira os campos lá e como saiu no PDF
// W2T-0002 [referência] "SOBRENOME, N. Ensino de matemática com tecnologia. Revista Exemplo, Belo Horizonte, v. 10,…": reconhecida, vai para referencias.bib como @sobrenome2019; confira os campos lá e como saiu no PDF
#abnt-bibliography(read("referencias.bib"), completa: true)
#apendice("A", "Questionário")
Este apêndice apresenta o questionário aplicado aos estudantes participantes da pesquisa.
// ===== capitulos/01-introducao.typ =====
// Incluído por documento.typ. Observações da conversão: ../observacoes-conversao.typ
#import "@preview/abntyp:0.8.0": *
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

// ===== capitulos/02-metodologia.typ =====
// Incluído por documento.typ. Observações da conversão: ../observacoes-conversao.typ
#import "@preview/abntyp:0.8.0": *
= METODOLOGIA
<metodologia>
A pesquisa foi conduzida em duas etapas: revisão documental e aplicação de questionário a estudantes de graduação.

#citacao-longa[
// W2T-0003 [citação] "(AUTOR, 2020, p. 45)": citação ligada à referência @autor2020
A clareza de um texto científico depende da organização de suas definições, teoremas e demonstrações, que devem ser identificados de forma inequívoca pelo leitor #cite(<autor2020>, supplement: [p. 45]).

]
Os dados coletados foram organizados em planilhas e analisados de forma descritiva, com foco nas respostas mais recorrentes.

#box(image("/figuras/image1.png", height: 0.98425in, width: 1.9685in))

#fonte[
Elaborado pelo autor (2026).

]

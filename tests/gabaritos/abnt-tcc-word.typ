// Observações da conversão (citações, referências, figuras...): veja
// observacoes-conversao.typ. Cada uma tem um número (W2T-0001...), repetido
// num comentário logo acima do ponto a conferir.
// Gerado pelo word2typ. Modo: ABNT (Tcc).
#import "@preview/abntyp:0.8.0": *
#show: dados.with(
  titulo: "Título fictício",
  subtitulo: "um trabalho de exemplo",
  autor: "Fulana dos Exemplos
Beltrano de Tal",
  instituicao: "Universidade Federal de Exemplo (UFE)",
  programa: "Licenciatura em Matemática",
  local: "Cidade – GO",
  ano: 2026,
  natureza: "Trabalho de Conclusão de Curso apresentado ao curso de Licenciatura em Matemática da Universidade Federal de Exemplo, como requisito para obtenção do título de Licenciada em Matemática.",
  orientador: "Profa. Dra. Sicrana de Tal",
  rotulo-orientador: "Orientadora",
  palavras-chave: ("Jogos", "Multiplicação", "Lúdico",),
)
#show: normas-abnt.with(fonte: "Libertinus Serif")
#capa()
#folha-rosto()
#folha-aprovacao(
  data: "10 de dezembro de 2026",
  banca: ((nome: "Sicrana de Tal", titulacao: "Profa. Dra.", funcao: "Orientadora e Presidente da Banca"), (nome: "", titulacao: "Prof. Ms.", funcao: "Professor Supervisor"), (nome: "", titulacao: "Prof. Dr.", funcao: "Professor Convidado"),),
)
#dedicatoria[
Aos nossos pais, pelo apoio de sempre.

]
#resumo[
Este trabalho propõe o uso de jogos para o ensino da multiplicação nos anos iniciais, discutindo sua aplicação em sala de aula.

]
#sumario()
#include "capitulos/01-introducao.typ"
#include "capitulos/02-resultados.typ"
// W2T-0001 [referência] "FULANO, A. Livro fictício. Cidade Exemplo: Editora Fictícia, 2020.": reconhecida, vai para referencias.bib como @fulano2020; confira os campos lá e como saiu no PDF
// W2T-0002 [referência] "BELTRANO, M. Outro livro fictício. Cidade Exemplo: Editora Fictícia, 2018.": reconhecida, vai para referencias.bib como @beltrano2018; confira os campos lá e como saiu no PDF
#abnt-bibliography(read("referencias.bib"), completa: true)
#apendice("A", "Questionário")
Escola Estadual Exemplo

\1. Quanto é 6 × 7?

REFERÊNCIAS:

FICTOLÂNDIA. Documento fictício. 2018.

#anexo("A", "Teste inicial")
Questão 1: calcule 8 × 9.
// ===== capitulos/01-introducao.typ =====
// Incluído por documento.typ. Observações da conversão: ../observacoes-conversao.typ
#import "@preview/abntyp:0.8.0": *
= INTRODUÇÃO
<introdução>
A multiplicação costuma ser um obstáculo para muitos estudantes. Os jogos podem tornar seu aprendizado mais leve.

Nesta pesquisa, aplicamos jogos de tabuleiro adaptados em duas turmas do ensino fundamental.

// ===== capitulos/02-resultados.typ =====
// Incluído por documento.typ. Observações da conversão: ../observacoes-conversao.typ
#import "@preview/abntyp:0.8.0": *
= RESULTADOS
<resultados>
Os resultados da aplicação são apresentados a seguir.

#figure(kind: "grafico", supplement: [Gráfico], caption: [Acertos por questão])[
#box(image("/figuras/image1.png", height: 1.9685in, width: 3.93701in))

] // fim da figura
#fonte[
Autoria própria

]
#[
#grid(columns: 2, gutter: 1em, align: bottom,
  figure(image("/figuras/image1.png", width: 100%), kind: image, caption: [Jogo na turma A]),
  figure(image("/figuras/image1.png", width: 100%), kind: image, caption: [Jogo na turma B]),
)
] // fim da figura
#fonte[
Autoria própria

]

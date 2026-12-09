// Gerado pelo word2typ. Modo: ABNT (Tcc).
#import "@preview/abntyp:0.8.0": *
#show: dados.with(
  titulo: "Matemática recreativa",
  subtitulo: "uma proposta didática",
  autor: "Ana Maria dos Santos
João Pedro da Silva",
  instituicao: "Universidade Federal de Exemplo (UFE)",
  local: "Cidade – GO",
  ano: 2026,
  natureza: "Trabalho de Conclusão de Curso apresentado ao curso de Licenciatura em Matemática da Universidade Federal de Exemplo, como requisito para obtenção do título de Licenciada em Matemática.",
  orientador: "Profa. Dra. Maria Souza",
  rotulo-orientador: "Orientadora",
  palavras-chave: ("Jogos", "Multiplicação", "Lúdico",),
)
#show: normas-abnt.with(fonte: "Libertinus Serif")
#capa()
#folha-rosto()
#folha-aprovacao(
  data: "10 de dezembro de 2026",
  banca: ((nome: "Maria Souza", titulacao: "Prof(a). Dra.", funcao: "Orientadora e Presidente da Banca"), (nome: "", titulacao: "Prof. Ms.", funcao: "Professor Supervisor"), (nome: "", titulacao: "Prof. Dr.", funcao: "Professor Convidado"),),
)
#dedicatoria[
Aos nossos pais, pelo apoio de sempre.

]
#resumo[
Este trabalho propõe o uso de jogos para o ensino da multiplicação nos anos iniciais, discutindo sua aplicação em sala de aula.

]
#sumario()
= INTRODUÇÃO
<introdução>
A multiplicação costuma ser um obstáculo para muitos estudantes. Os jogos podem tornar seu aprendizado mais leve.

Nesta pesquisa, aplicamos jogos de tabuleiro adaptados em duas turmas do ensino fundamental.

= RESULTADOS
<resultados>
Os resultados da aplicação são apresentados a seguir.

#figure(kind: "grafico", supplement: [Gráfico], caption: [Acertos por questão])[
#box(image("midia/media/image1.png", height: 1.9685in, width: 3.93701in))

] // fim da figura
#fonte[
Autoria própria

]
#[
#grid(columns: 2, gutter: 1em, align: bottom,
  figure(image("midia/media/image1.png", width: 100%), kind: image, caption: [Jogo na turma A]),
  figure(image("midia/media/image1.png", width: 100%), kind: image, caption: [Jogo na turma B]),
)
] // fim da figura
#fonte[
Autoria própria

]
#secao("REFERÊNCIAS")
#[
#set par(first-line-indent: 0pt, justify: false, leading: 0.65em, spacing: 1.3em)
SILVA, A. Jogos na escola. São Paulo: Ática, 2020.

SOUZA, M. Matemática lúdica. Rio de Janeiro: LTC, 2018.

]
#apendice("A", "Questionário")
Escola Estadual Exemplo

\1. Quanto é 6 × 7?

REFERÊNCIAS:

BRASIL. BNCC. 2018.

#anexo("A", "Teste inicial")
Questão 1: calcule 8 × 9.

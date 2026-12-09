// Gerado pelo word2typ. Modo: ABNT (Tcc).
#import "@preview/abntyp:0.8.0": *
#show: dados.with(
  titulo: "Legendas de figuras e tabelas",
  autor: "Prof. Fulano",
  instituicao: "Universidade Federal de Exemplo",
  programa: "Programa de Pós-Graduação em Matemática",
  local: "Cidade",
  ano: 2026,
  natureza: "Trabalho de Conclusão de Curso apresentado ao Programa de Pós-Graduação em Matemática",
  objetivo: "como requisito parcial para obtenção do grau de bacharel.",
  orientador: "Prof. Dr. Orientador",
)
#show: normas-abnt.with(fonte: "Libertinus Serif")
#capa()
#folha-rosto()
#sumario()
= Resultados
<resultados>
Os resultados obtidos são apresentados a seguir.

#figure(kind: image, caption: [Gráfico de exemplo])[
#image("midia/media/image1.png", width: 1.5748031496062993in, height: 0.7874015748031497in)

] // fim da figura
#fonte[
Elaborado pelo autor (2026).

]
A tabela a seguir resume as notas registradas.

#figure(kind: table, caption: [Notas da turma])[
#align(center)[#table(
  columns: 2,
  align: (col, row) => (auto,auto,).at(col),
  inset: 6pt,
  [Estudante], [Nota],
  [Ana],
  [8,5],
  [Bruno],
  [7,0],
)
]

] // fim da figura
#fonte[
Dados da pesquisa (2026).

]

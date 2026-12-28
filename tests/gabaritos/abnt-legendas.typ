// Observações da conversão (citações, referências, figuras...): veja
// observacoes-conversao.typ. Cada uma tem um número (W2T-0001...), repetido
// num comentário logo acima do ponto a conferir.
// Gerado pelo word2typ. Modo: ABNT (Tcc).
#import "@preview/abntyp:0.8.0": *
#show: dados.with(
  titulo: "Legendas de figuras e tabelas",
  autor: "Prof. Fulano de Tal",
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
#folha-aprovacao(
  banca: ((nome: "Prof. Dr. Orientador", funcao: "Orientador – Presidente da banca"), (nome: ""), (nome: ""),),
)
#sumario()
= Resultados
<resultados>
Os resultados obtidos são apresentados a seguir.

#figure(kind: image, caption: [Gráfico de exemplo])[
#box(image("figuras/image1.png", height: 0.7874in, width: 1.5748in))

] // fim da figura
#fonte[
Elaborado pelo autor (2026).

]
A tabela a seguir resume as notas registradas.

#figure(kind: table, caption: [Notas da turma])[
#[
#set par(first-line-indent: 0pt)
#tabela(
  columns: 2,
  [
Estudante
  ],
  [
Nota
  ],
  [
Ana
  ],
  [
8,5
  ],
  [
Bruno
  ],
  [
7,0
  ],
)
] // fim da tabela
] // fim da figura
#fonte[
Dados da pesquisa (2026).

]

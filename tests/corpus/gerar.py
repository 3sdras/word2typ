"""Gera o corpus de documentos Word (.docx) de teste para o word2typ.

Uso: python3 gerar.py
Os arquivos são gravados no mesmo diretório deste script.
Requer: python-docx (pip install python-docx).
"""

import struct
import zlib
from pathlib import Path

from docx import Document
from docx.enum.style import WD_STYLE_TYPE
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.shared import Cm, Pt

DIR = Path(__file__).resolve().parent


def _png_bytes(largura: int = 200, altura: int = 100) -> bytes:
    """Gera um PNG RGB simples (gradiente) sem depender de Pillow."""
    linhas = []
    for y in range(altura):
        linha = bytearray([0])  # filtro "None"
        for x in range(largura):
            linha += bytes((x * 255 // largura, y * 255 // altura, 128))
        linhas.append(bytes(linha))
    raw = b"".join(linhas)

    def bloco(tipo: bytes, dados: bytes) -> bytes:
        crc = zlib.crc32(tipo + dados) & 0xFFFFFFFF
        return struct.pack(">I", len(dados)) + tipo + dados + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", largura, altura, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + bloco(b"IHDR", ihdr)
        + bloco(b"IDAT", zlib.compress(raw, 9))
        + bloco(b"IEND", b"")
    )


def _propriedades(doc: Document, titulo: str, autor: str) -> None:
    doc.core_properties.title = titulo
    doc.core_properties.author = autor


def gerar_apostila() -> Path:
    doc = Document()
    _propriedades(doc, "Álgebra Linear Básica", "Prof. Fulano")

    doc.add_paragraph("Álgebra Linear Básica", style="Title")
    doc.add_paragraph("Prof. Fulano")

    doc.add_heading("Vetores", level=1)
    doc.add_paragraph(
        "Um vetor é um elemento de um espaço vetorial. Neste capítulo revisamos "
        "as operações básicas de soma e multiplicação por escalar."
    )
    doc.add_paragraph(
        "Os vetores são usados para representar grandezas que possuem direção, "
        "sentido e módulo, como força e velocidade."
    )

    p = doc.add_paragraph()
    r = p.add_run("Definição 1.1 (Espaço vetorial).")
    r.bold = True
    p.add_run(
        " Um conjunto V, munido de soma e multiplicação por escalares, é um "
        "espaço vetorial quando satisfaz os oito axiomas usuais."
    )

    doc.add_paragraph("Teorema 1. Todo espaço vetorial tem uma base.")
    doc.add_paragraph(
        "Demonstração. Seja V um espaço vetorial e considere o conjunto de todos "
        "os subconjuntos linearmente independentes de V, ordenado por inclusão."
    )
    doc.add_paragraph(
        "Pelo lema de Zorn, existe um elemento maximal, que é uma base de V. ∎"
    )

    doc.add_paragraph("Exemplo 2. O plano R2 é um espaço vetorial.")
    doc.add_paragraph("Atenção: não confunda vetor com ponto.")

    doc.add_paragraph(
        "Cada ponto do plano pode ser associado a um vetor com origem em (0, 0)."
    )
    doc.add_paragraph(
        "Quando a origem é fixada, a correspondência entre pontos e vetores é biunívoca."
    )
    doc.add_paragraph(
        "A soma de dois vetores corresponde à regra do paralelogramo."
    )
    doc.add_paragraph("Dica: use a regra da mão direita.")

    tabela_curiosidade = doc.add_table(rows=1, cols=1)
    tabela_curiosidade.style = "Table Grid"
    celula = tabela_curiosidade.cell(0, 0)
    primeiro = celula.paragraphs[0]
    rc = primeiro.add_run("Curiosidade")
    rc.bold = True
    celula.add_paragraph(
        "O termo vetor foi popularizado no século XIX, com o trabalho de "
        "matemáticos como Hamilton e Grassmann."
    )

    estilo_nota = doc.styles.add_style("Nota", WD_STYLE_TYPE.PARAGRAPH)
    estilo_nota.base_style = doc.styles["Normal"]
    estilo_nota.font.italic = True
    estilo_nota.font.size = Pt(10)
    doc.add_paragraph(
        "Esta nota resume a convenção de notação usada ao longo do texto.",
        style="Nota",
    )

    doc.add_heading("Resumo", level=2)
    for item in (
        "Vetores possuem módulo, direção e sentido.",
        "A soma de vetores é associativa e comutativa.",
        "A multiplicação por escalar altera o módulo do vetor.",
    ):
        doc.add_paragraph(item, style="List Bullet")

    doc.add_heading("Matrizes", level=1)
    doc.add_paragraph(
        "Uma matriz é uma tabela retangular de números organizada em linhas e colunas."
    )
    tabela = doc.add_table(rows=2, cols=3)
    tabela.style = "Table Grid"
    valores = [["1", "2", "3"], ["4", "5", "6"]]
    for i, linha in enumerate(valores):
        for j, valor in enumerate(linha):
            tabela.cell(i, j).text = valor

    destino = DIR / "apostila.docx"
    doc.save(destino)
    return destino


def gerar_dissertacao() -> Path:
    doc = Document()
    _propriedades(
        doc,
        "O ensino de álgebra linear com Typst",
        "Maria da Silva",
    )

    capa = [
        ("UNIVERSIDADE FEDERAL EXEMPLO", True),
        ("Maria da Silva", False),
        ("O ensino de álgebra linear com Typst", True),
        ("Belo Horizonte", False),
        ("2026", False),
    ]
    for texto, negrito in capa:
        p = doc.add_paragraph()
        p.alignment = WD_ALIGN_PARAGRAPH.CENTER
        run = p.add_run(texto)
        run.bold = negrito

    doc.add_heading("RESUMO", level=1)
    doc.add_paragraph(
        "Este trabalho investiga o uso da linguagem Typst na produção de material "
        "didático de álgebra linear, avaliando clareza e produtividade."
    )
    doc.add_paragraph("Palavras-chave: álgebra; ensino; Typst.")

    doc.add_heading("ABSTRACT", level=1)
    doc.add_paragraph(
        "This work investigates the use of the Typst language in the production of "
        "teaching material for linear algebra, evaluating clarity and productivity."
    )
    doc.add_paragraph("Keywords: algebra; teaching; Typst.")

    doc.add_heading("SUMÁRIO", level=1)
    for linha in (
        "1 INTRODUÇÃO ........................................ 12",
        "1.1 Objetivos ........................................ 13",
        "2 METODOLOGIA ....................................... 15",
        "REFERÊNCIAS ......................................... 20",
        "APÊNDICE A – Questionário ........................... 22",
    ):
        doc.add_paragraph(linha)

    doc.add_heading("AGRADECIMENTOS", level=1)
    doc.add_paragraph(
        "Agradeço aos colegas do departamento de matemática pelo apoio durante "
        "a elaboração deste trabalho."
    )

    doc.add_heading("1 INTRODUÇÃO", level=1)
    doc.add_paragraph(
        "O ensino de álgebra linear enfrenta desafios conceituais, sobretudo na "
        "passagem da manipulação algébrica para a abstração de espaços vetoriais."
    )
    doc.add_paragraph(
        "Ferramentas de composição tipográfica podem auxiliar na organização do "
        "material, tornando as notas de aula mais claras para os estudantes."
    )

    doc.add_heading("1.1 Objetivos", level=2)
    doc.add_paragraph("Os objetivos deste trabalho são:")
    for item in (
        "analisar a clareza de apostilas de álgebra linear;",
        "comparar a produtividade de diferentes ferramentas de escrita;",
        "propor um fluxo de conversão de documentos Word para Typst.",
    ):
        doc.add_paragraph(item, style="List Bullet")

    doc.add_heading("2 METODOLOGIA", level=1)
    doc.add_paragraph(
        "A pesquisa foi conduzida em duas etapas: revisão documental e aplicação "
        "de questionário a estudantes de graduação."
    )

    citacao = doc.add_paragraph()
    citacao.paragraph_format.left_indent = Cm(4)
    rq = citacao.add_run(
        "A clareza de um texto científico depende da organização de suas "
        "definições, teoremas e demonstrações, que devem ser identificados "
        "de forma inequívoca pelo leitor (AUTOR, 2020, p. 45)."
    )
    rq.font.size = Pt(10)

    doc.add_paragraph(
        "Os dados coletados foram organizados em planilhas e analisados de forma "
        "descritiva, com foco nas respostas mais recorrentes."
    )

    doc.add_picture(str(DIR / "_figura_tmp.png"), width=Cm(5))
    doc.paragraphs[-1].alignment = WD_ALIGN_PARAGRAPH.CENTER
    fonte = doc.add_paragraph("Fonte: Elaborado pelo autor (2026).")
    fonte.alignment = WD_ALIGN_PARAGRAPH.CENTER

    doc.add_heading("REFERÊNCIAS", level=1)
    doc.add_paragraph(
        "AUTOR, A. Título do livro sobre álgebra linear. 2. ed. São Paulo: "
        "Editora Exemplo, 2020."
    )
    doc.add_paragraph(
        "SOBRENOME, N. Ensino de matemática com tecnologia. Revista Exemplo, "
        "Belo Horizonte, v. 10, n. 2, p. 33-48, 2019."
    )

    doc.add_heading("APÊNDICE A – Questionário", level=1)
    doc.add_paragraph(
        "Este apêndice apresenta o questionário aplicado aos estudantes participantes "
        "da pesquisa."
    )

    destino = DIR / "dissertacao.docx"
    doc.save(destino)
    return destino


def main() -> None:
    figura = DIR / "_figura_tmp.png"
    figura.write_bytes(_png_bytes(200, 100))
    try:
        for funcao in (gerar_apostila, gerar_dissertacao):
            destino = funcao()
            print(f"{destino.name}: {destino.stat().st_size} bytes")
    finally:
        figura.unlink(missing_ok=True)


if __name__ == "__main__":
    main()

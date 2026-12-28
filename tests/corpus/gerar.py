"""Gera o corpus de documentos Word (.docx) de teste para o word2typ.

Uso: python3 gerar.py
Os arquivos são gravados no mesmo diretório deste script.
Requer: python-docx (pip install python-docx).
"""

import io
import struct
import zlib
from pathlib import Path

from docx import Document
from docx.enum.style import WD_STYLE_TYPE
from docx.enum.text import WD_ALIGN_PARAGRAPH, WD_COLOR_INDEX
from docx.oxml import OxmlElement, parse_xml
from docx.oxml.ns import qn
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
    _propriedades(doc, "Álgebra Linear Básica", "Prof. Fulano de Tal")

    doc.add_paragraph("Álgebra Linear Básica", style="Title")
    doc.add_paragraph("Prof. Fulano de Tal")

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
        "matemáticos de várias épocas."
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
        "Título fictício de exemplo com Typst",
        "Fulana de Tal",
    )

    capa = [
        ("UNIVERSIDADE FEDERAL EXEMPLO", True),
        ("Fulana de Tal", False),
        ("Título fictício de exemplo com Typst", True),
        ("Cidade Exemplo", False),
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
        "AUTOR, A. Título do livro fictício. 2. ed. Cidade Exemplo: "
        "Editora Exemplo, 2020."
    )
    doc.add_paragraph(
        "SOBRENOME, N. Título do artigo fictício. Revista Exemplo, "
        "Cidade Exemplo, v. 10, n. 2, p. 33-48, 2019."
    )

    doc.add_heading("APÊNDICE A – Questionário", level=1)
    doc.add_paragraph(
        "Este apêndice apresenta o questionário aplicado aos estudantes participantes "
        "da pesquisa."
    )

    destino = DIR / "dissertacao.docx"
    doc.save(destino)
    return destino


_CAIXA_TEXTO_VML = """
<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
     xmlns:v="urn:schemas-microsoft-com:vml"
     xmlns:o="urn:schemas-microsoft-com:office:office">
  <w:pict>
    <v:shape id="CaixaTexto1" type="#_x0000_t202" filled="f" stroked="t"
             style="position:relative;width:260pt;height:70pt;z-index:1">
      <v:textbox>
        <w:txbxContent>
          <w:p><w:r><w:t>Caixa de texto</w:t></w:r></w:p>
          <w:p><w:r><w:t>Conteúdo dentro da caixa de texto.</w:t></w:r></w:p>
        </w:txbxContent>
      </v:textbox>
    </v:shape>
  </w:pict>
</w:r>
"""


def gerar_caixas() -> Path:
    doc = Document()
    _propriedades(doc, "Caixas desenhadas no Word", "Prof. Fulano de Tal")

    doc.add_heading("Caixas desenhadas no Word", level=1)
    doc.add_paragraph("Parágrafo normal antes da caixa sombreada.")

    sombreado = doc.add_paragraph("Este parágrafo tem fundo colorido.")
    shd = OxmlElement("w:shd")
    shd.set(qn("w:val"), "clear")
    shd.set(qn("w:color"), "auto")
    shd.set(qn("w:fill"), "D9E2F3")
    sombreado._p.get_or_add_pPr().append(shd)

    doc.add_paragraph("Parágrafo normal entre o fundo e a borda.")

    com_borda = doc.add_paragraph("Este parágrafo tem borda.")
    pbdr = OxmlElement("w:pBdr")
    for lado in ("top", "left", "bottom", "right"):
        el = OxmlElement(f"w:{lado}")
        el.set(qn("w:val"), "single")
        el.set(qn("w:sz"), "4")
        el.set(qn("w:space"), "4")
        el.set(qn("w:color"), "auto")
        pbdr.append(el)
    com_borda._p.get_or_add_pPr().append(pbdr)

    doc.add_paragraph("Parágrafo normal antes da caixa de texto.")

    paragrafo_caixa = doc.add_paragraph()
    paragrafo_caixa._p.append(parse_xml(_CAIXA_TEXTO_VML))

    doc.add_paragraph("Parágrafo final do documento.")

    destino = DIR / "caixas-word.docx"
    doc.save(destino)
    return destino


def gerar_sem_estilos() -> Path:
    doc = Document()
    _propriedades(doc, "Texto sem estilos de título", "Prof. Fulano de Tal")

    def negrito(texto: str) -> None:
        doc.add_paragraph().add_run(texto).bold = True

    negrito("INTRODUÇÃO")
    doc.add_paragraph(
        "Este documento foi escrito sem o uso de estilos de título, de modo que "
        "todas as seções aparecem apenas como parágrafos comuns com formatação direta."
    )
    doc.add_paragraph(
        "A ausência de estilos dificulta a identificação automática da estrutura "
        "do texto, pois o leitor depende somente da aparência tipográfica."
    )

    negrito("Contexto histórico")
    doc.add_paragraph(
        "As primeiras discussões sobre a organização de textos científicos surgiram "
        "em meio à expansão das universidades europeias ao longo da Idade Média."
    )

    negrito("CONCLUSÃO")
    doc.add_paragraph(
        "Assim, a estrutura do documento depende da leitura humana, e não de marcas "
        "semânticas explícitas no arquivo."
    )

    p = doc.add_paragraph()
    p.add_run("Importante").bold = True
    p.add_run(" lembrar que o texto continua aqui.")

    destino = DIR / "sem-estilos.docx"
    doc.save(destino)
    return destino


def _garantir_estilo_legenda(doc: Document):
    try:
        return doc.styles["Caption"]
    except KeyError:
        estilo = doc.styles.add_style("Caption", WD_STYLE_TYPE.PARAGRAPH)
        estilo.base_style = doc.styles["Normal"]
        estilo.font.italic = True
        estilo.font.size = Pt(9)
        return estilo


def gerar_legendas() -> Path:
    doc = Document()
    _propriedades(doc, "Legendas de figuras e tabelas", "Prof. Fulano de Tal")
    _garantir_estilo_legenda(doc)

    doc.add_heading("Resultados", level=1)
    doc.add_paragraph("Os resultados obtidos são apresentados a seguir.")

    doc.add_paragraph("Figura 1 – Gráfico de exemplo", style="Caption")
    doc.add_picture(str(DIR / "_figura_tmp.png"), width=Cm(4))
    doc.paragraphs[-1].alignment = WD_ALIGN_PARAGRAPH.CENTER
    doc.add_paragraph("Fonte: Elaborado pelo autor (2026).")

    doc.add_paragraph("A tabela a seguir resume as notas registradas.")
    doc.add_paragraph("Tabela 1 – Notas da turma", style="Caption")
    tabela = doc.add_table(rows=3, cols=2)
    tabela.style = "Table Grid"
    valores = [["Estudante", "Nota"], ["Ana", "8,5"], ["Bruno", "7,0"]]
    for i, linha in enumerate(valores):
        for j, valor in enumerate(linha):
            tabela.cell(i, j).text = valor
    doc.add_paragraph("Fonte: Dados da pesquisa (2026).")

    destino = DIR / "legendas.docx"
    doc.save(destino)
    return destino


def gerar_tcc_word() -> Path:
    """TCC típico feito no Word sem estrutura: capa e seções em parágrafos comuns."""
    doc = Document()
    _propriedades(
        doc,
        "TÍTULO FICTÍCIO: UM TRABALHO DE EXEMPLO",
        "FULANA DOS EXEMPLOS",
    )
    _garantir_estilo_legenda(doc)

    def centro(texto: str) -> None:
        p = doc.add_paragraph()
        p.alignment = WD_ALIGN_PARAGRAPH.CENTER
        p.add_run(texto)

    def negrito(texto: str = "") -> None:
        p = doc.add_paragraph()
        if texto:
            p.add_run(texto).bold = True
        else:
            # parágrafo vazio, mas com marca de negrito
            p.paragraph_format.space_after = Pt(0)
            p.add_run("").bold = True

    def figuras(paragrafo, larguras_cm) -> None:
        for i, largura in enumerate(larguras_cm):
            if i:
                paragrafo.add_run(" ")
            paragrafo.add_run().add_picture(
                io.BytesIO(_png_bytes(200, 100)), width=Cm(largura)
            )

    # 1. Capa feita à mão
    for texto in (
        "UNIVERSIDADE FEDERAL DE EXEMPLO (UFE)",
        "LICENCIATURA EM MATEMÁTICA",
        "FULANA DOS EXEMPLOS",
        "BELTRANO DE TAL",
        "TÍTULO FICTÍCIO: UM TRABALHO DE EXEMPLO",
        "CIDADE – GO",
        "2026",
    ):
        centro(texto)

    # 2. Folha de rosto feita à mão
    for texto in (
        "FULANA DOS EXEMPLOS",
        "BELTRANO DE TAL",
        "TÍTULO FICTÍCIO: UM TRABALHO DE EXEMPLO",
    ):
        centro(texto)
    natureza = doc.add_paragraph(
        "Trabalho de Conclusão de Curso apresentado ao curso de Licenciatura em "
        "Matemática da Universidade Federal de Exemplo, como requisito para "
        "obtenção do título de Licenciada em Matemática."
    )
    natureza.paragraph_format.left_indent = Cm(8)
    doc.add_paragraph("Orientadora: Profa. Dra. Sicrana de Tal")

    # 2b. Folha de aprovação feita à mão (como nos modelos de curso)
    doc.add_paragraph(
        "Trabalho aprovado pelo curso de Licenciatura em Matemática, em "
        "10 de dezembro de 2026, pela banca examinadora constituída pelos professores:"
    )
    for texto in (
        "Prof (a). Dra. Sicrana de Tal",
        "Orientadora e Presidente da Banca",
        "Prof. Ms. ………….",
        "Professor Supervisor",
        "Prof . Dr. ……….",
        "Professor Convidado",
    ):
        centro(texto)

    # 3. Resumo
    negrito("RESUMO")
    doc.add_paragraph(
        "Este trabalho propõe o uso de jogos para o ensino da multiplicação nos "
        "anos iniciais, discutindo sua aplicação em sala de aula."
    )
    doc.add_paragraph("Palavras-chave: Jogos; Multiplicação; Lúdico.")

    # 4. Dedicatória
    negrito("DEDICATÓRIA")
    doc.add_paragraph("Aos nossos pais, pelo apoio de sempre.")
    for _ in range(3):
        doc.add_paragraph()

    # 5. Agradecimentos vazios
    negrito("AGRADECIMENTOS")
    for _ in range(4):
        negrito()

    # 6. Sumário digitado à mão
    negrito("SUMÁRIO")
    for linha in (
        "1 INTRODUÇÃO ........................................ 5",
        "2 RESULTADOS ........................................ 7",
        "APÊNDICE A – Questionário ........................... 9",
    ):
        doc.add_paragraph(linha)

    # 7. Introdução
    doc.add_heading("INTRODUÇÃO", level=1)
    doc.add_paragraph(
        "A multiplicação costuma ser um obstáculo para muitos estudantes. Os jogos "
        "podem tornar seu aprendizado mais leve."
    )
    p = doc.add_paragraph("Nesta pesquisa, aplicamos ")
    p.add_run("jogos de tabuleiro adaptados").font.highlight_color = (
        WD_COLOR_INDEX.YELLOW
    )
    p.add_run(" em duas turmas do ensino fundamental.")

    # 8. Heading 2 vazio
    doc.add_heading("", level=2)

    # 9. Resultados
    doc.add_heading("1. RESULTADOS", level=1)
    doc.add_paragraph("Os resultados da aplicação são apresentados a seguir.")

    # 10. Título de figura em Heading 3 + figura + fonte
    h = doc.add_heading(level=3)
    h.add_run("Gráfico 1").bold = True
    h.add_run(" - Acertos por questão")
    figuras(doc.add_paragraph(), [10])
    doc.add_paragraph("Fonte: Autoria própria")

    # 11. Duas figuras no mesmo parágrafo
    doc.add_heading("Figura 1 - Jogo na turma A Figura 2 - Jogo na turma B", level=3)
    figuras(doc.add_paragraph(), [6, 6])
    doc.add_paragraph("Fonte: Autoria própria Fonte: Autoria própria")

    # 12. Referências
    doc.add_heading("2. REFERÊNCIAS BIBLIOGRÁFICAS", level=1)
    doc.add_paragraph("FULANO, A. Livro fictício. Cidade Exemplo: Editora Fictícia, 2020.")
    doc.add_paragraph("BELTRANO, M. Outro livro fictício. Cidade Exemplo: Editora Fictícia, 2018.")

    # 13. Anexos/apêndices
    doc.add_heading("ANEXOS/APÊNDICES", level=1)

    # 14. Apêndice com tabela de uma célula
    negrito("Apêndice A - Questionário")
    tabela = doc.add_table(rows=1, cols=1)
    tabela.style = "Table Grid"
    celula = tabela.cell(0, 0)
    celula.paragraphs[0].add_run("Escola Estadual Exemplo")
    celula.add_paragraph("1. Quanto é 6 × 7?")
    celula.add_paragraph("REFERÊNCIAS:")
    celula.add_paragraph("FICTOLÂNDIA. Documento fictício. 2018.")

    # 15. Anexo
    negrito("Anexo A - Teste inicial")
    doc.add_paragraph("Questão 1: calcule 8 × 9.")

    destino = DIR / "tcc-word.docx"
    doc.save(destino)
    return destino


def main() -> None:
    figura = DIR / "_figura_tmp.png"
    figura.write_bytes(_png_bytes(200, 100))
    try:
        for funcao in (
            gerar_apostila,
            gerar_dissertacao,
            gerar_caixas,
            gerar_sem_estilos,
            gerar_legendas,
            gerar_tcc_word,
        ):
            destino = funcao()
            print(f"{destino.name}: {destino.stat().st_size} bytes")
    finally:
        figura.unlink(missing_ok=True)


if __name__ == "__main__":
    main()

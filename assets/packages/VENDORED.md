# Pacotes embutidos

Gerado por scripts/vendor-packages.sh. Não edite os pacotes à mão.

- abntyp 0.8.0 (commit af132834ef0cba89028e9a21b54d2af9b405dcfe)
- ferrmat 0.1.3 (commit b2fde0aa3345586bbbfebaf5820e1677e35cd181)

## Dependências (copiadas do repositório typst/packages)

- cetz 0.4.0 (usado pelo ferrmat; pasta `gallery/` removida)
- oxifmt 1.0.0 (usado pelo cetz)
- touying 0.7.4 (usado pelo abntyp, modelo de slides)
- uniwarn 0.1.1 (usado pelo touying)

Este script não atualiza estas: se uma nova versão do abntyp/ferrmat pedir outra
versão, copie-a de https://github.com/typst/packages/tree/main/packages/preview
e atualize esta lista no script.

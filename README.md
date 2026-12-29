<div align="center">
  <img src="images/icon.webp" alt="Caderno Digital" width="128" height="128" />
  <h1>Caderno Digital</h1>
  <p>
    Organiza os teus cadernos, apontamentos e ideias num só lugar, com a liberdade de escrever e desenhar à mão ou com o teclado, como num caderno físico.
  </p>
  <p>
    <a href="https://leosousa155.github.io/Caderno-Digital/"><strong>Site oficial e downloads</strong></a>
  </p>

  [![CI](https://github.com/LeoSousa155/Caderno-Digital/actions/workflows/ci.yml/badge.svg)](https://github.com/LeoSousa155/Caderno-Digital/actions/workflows/ci.yml)
  [![Release](https://github.com/LeoSousa155/Caderno-Digital/actions/workflows/release.yml/badge.svg)](https://github.com/LeoSousa155/Caderno-Digital/actions/workflows/release.yml)
  [![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
</div>

---

## Aspeto da Aplicação

![Estante de cadernos com capas personalizadas e grupos](images/estante.png)

![Caderno aberto em vista dupla com ferramentas de escrita e desenho](images/caderno.png)

## Funcionalidades

- **Estante e Etiquetas de Cadernos**: Organização visual em estante de madeira com pesquisa por nome, reordenação por setas laterais, capas customizáveis (cor sólida, desenho vetorial ou imagem), etiquetas múltiplas por caderno, filtragem por etiqueta, importação/exportação de cadernos e exportação para PDF.
- **Vista Dupla e Página Única**: Paginação 1-indexed com criação automática de pares de páginas, dimensões lógicas fixas (ajustadas ao maior caderno existente) com escala uniforme automática ao espaço disponível, textura procedural de papel, efeito sutil de *ghosting* do verso da folha e animação de abertura e viragem de página. O modo de página única adapta-se automaticamente em janelas estreitas ou em *split screen* e navega uma página de cada vez.
- **Personalização de Papel e Modo Escuro**: Suporte a folhas **Pautadas**, **Quadriculadas**, **Pontilhadas**, **Partitura (Musical)**, **Isométricas**, **Método Cornell** e **Em branco**, com ajuste de idade do papel, ruído/fibras, espaçamento entre linhas, margem, temas de papel (incluindo variantes escuras) e temas de aparência da estante.
- **Ferramentas de Escrita e Desenho**:
  - **Caneta** com suavização Catmull-Rom, espessura configurável e paleta de cores favoritas.
  - **Marcador (highlighter)** que destaca o fundo sem tapar o traço já escrito.
  - **Borracha com 2 modos**: apagar apenas a área sobreposta pelo pincel (modo padrão) ou apagar o traço inteiro.
  - **Formas Geométricas**: linha reta, retângulo, círculo e seta, com opção de contorno ou preenchimento.
  - **Tabela Automática**: define linhas e colunas na barra, desenha a tabela na folha e redimensiona células arrastando as divisórias.
  - **Inserção de Imagens**: a partir do *clipboard*, de um botão na barra ou do menu de contexto.
  - **Texto por Teclado**: fontes do sistema, tamanho, cor, negrito, sublinhado, riscado, links externos clicáveis e caixa de seleção com alças para mover e redimensionar mesmo durante a edição.
- **Seleção, Transformação e Movimentação**: Seleção por retângulo, seleção por laço, `Ctrl+A`, ferramenta **Mover**, copiar/colar seleção entre páginas (`Ctrl+C` / `Ctrl+V`, colando diretamente em modo de transformação), transformação com `Ctrl+T` (mover, rodar e escalar) e histórico completo de **Undo / Redo** (`Ctrl+Z` / `Ctrl+Shift+Z`).
- **Guardar e Exportar**: autosave configurável, indicador de alterações por guardar, feedback visual ao guardar, formato binário compacto `.cdnb` (com compressão Deflate e leitura retrocompatível de JSON legado) e exportação de páginas individuais, seleção ou caderno completo para PDF.
- **Definições, Idiomas e Ajuda**: janela de Definições com autosave, temas e seletor de idioma (**Português**, **English**, **Español**), além de menu de Ajuda com guia de utilização e atalhos.
- **Atualizações Automáticas**: Verificação de novas versões no GitHub Releases com notificação integrada na aplicação e registo persistente da versão instalada.
- **Instalador Windows (MSI)**: Instalação por utilizador com atalho no menu Iniciar e escolha da pasta onde guardar os cadernos durante a instalação (configurável também nas Definições da aplicação).

## Atalhos de Teclado

| Atalho | Ação / Ferramenta |
| :--- | :--- |
| `C` | Caneta |
| `H` | Marcador (highlight) |
| `B` | Borracha |
| `T` | Texto |
| `F` | Formas Geométricas |
| `S` | Seleção por Retângulo |
| `L` | Seleção por Laço |
| `M` | Mover elementos selecionados |
| `Ctrl+S` | Guardar caderno |
| `Ctrl+C` / `Ctrl+V` | Copiar / colar seleção entre páginas (em modo de transformação) |
| `Ctrl+V` (sem seleção copiada) | Colar imagem do clipboard |
| `Ctrl+T` | Transformar seleção (mover, rodar, escalar) |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Desfazer / Refazer |
| `Ctrl+A` / `Del` | Selecionar tudo na página / Apagar seleção |
| `Esc` | Fechar caixa de texto / popups |
| `F11` | Alternar ecrã inteiro |
| `◀` / `▶` (Setas) | Página anterior / seguinte |

---

## Arquitetura (Cargo Workspace)

Aplicação desktop multiplataforma escrita **100% em Rust**, com arquitetura **MVVM** e separação entre modelo, ViewModels e interface:

- [`crates/core_model`](crates/core_model): Entidades de domínio (`Notebook`, `Page`, `PageNumber` 1-indexed, `Stroke`, `TextBlock`, `TableElement`, `PageImage`, `PaperStyle`, `CoverStyle`) e camada de persistência (`NotebookStore`, `JsonFileNotebookStore`, `InMemoryNotebookStore`) e codec binário compacto `.cdnb`.
- [`crates/core_vm`](crates/core_vm): ViewModels (`LibraryViewModel`, `NotebookViewModel`), comandos, histórico Undo/Redo, ferramentas, animações e `GhostingResolver`.
- [`crates/app_ui`](crates/app_ui): Interface gráfica em `eframe` / `egui` organizada em módulos (`app`, `bookshelf_ui`, `cover_editor`, `notebook_view`, `ribbon_ui`, `book_renderer`, `fonts`, `textures`, `i18n`, `icons`, `pdf_export`, `updater`).

---

## Pré-requisitos e Compilação

### Windows (MSVC)

- **Rust** (toolchain `x86_64-pc-windows-msvc`)
- **Visual Studio / Build Tools com C++ (MSVC)** instalado (necessário para `link.exe` e `rc.exe`).

```powershell
# No Developer PowerShell for VS (ou após carregar vcvars64.bat):
cargo test --workspace
cargo build --workspace
cargo run -p app_ui
```

Se estiver num terminal PowerShell normal, carregue o ambiente MSVC antes:

```powershell
cmd /c '"C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat" && cargo test --workspace'
cmd /c '"C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat" && cargo build --release -p app_ui'
```

### Linux (Ubuntu / Debian)

```bash
sudo apt-get update
sudo apt-get install -y libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev libgtk-3-dev
cargo test --workspace
cargo run -p app_ui
```

---

## Instalação e Desinstalação

Os instaladores são gerados automaticamente pelo workflow de release:

- **Windows (`.msi`)**: instalação por utilizador em `%LOCALAPPDATA%\Programs\CadernoDigital`, com escolha da pasta dos cadernos durante a instalação. Para desinstalar, usar **Definições > Aplicações > Caderno Digital** ou o atalho **Desinstalar Caderno Digital** no menu Iniciar.
- **Linux Debian/Ubuntu (`.deb`)**: instalar com `sudo apt install ./CadernoDigital-linux-x86_64.deb`. Para desinstalar, usar `sudo apt remove caderno-digital`, o gestor de aplicações da distribuição, ou o comando `caderno-digital-uninstall`.
- **macOS (`.pkg`)**: instala `Caderno Digital.app` em `/Applications`. Para desinstalar, arrastar a aplicação para o Lixo ou executar `/Applications/Desinstalar Caderno Digital.command` (permite escolher se os cadernos e configurações também são removidos).

Os ficheiros-fonte dos instaladores estão organizados em [`packaging/`](packaging/) (`windows/CadernoDigital.wxs`, `linux/build_deb.sh`, `macos/build_pkg.sh`) e as builds são geradas no GitHub Actions.

---

## CI/CD e Releases

- **CI** ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)): Executa `cargo test --workspace` em Windows e Ubuntu a cada `push` ou `pull_request` que altere código do projeto. Alterações exclusivas ao site (`site/**`) e ao workflow de publicação não disparam o CI.
- **Site** ([`.github/workflows/pages.yml`](.github/workflows/pages.yml)): Publica a pasta [`site/`](site/) no GitHub Pages sempre que há alterações em `site/` na branch `main` (ou por execução manual). O site é estático, sem build step, e os botões de download apontam sempre para a versão estável mais recente dos Releases.
- **Release** ([`.github/workflows/release.yml`](.github/workflows/release.yml)): Ao criar uma tag `v*` (ex.: `v0.1.0`), compila os binários de release, gera instaladores `.msi` (Windows, WiX Toolset), `.deb` (Linux, `dpkg-deb`) e `.pkg` (macOS, `pkgbuild`) e publica automaticamente no GitHub Releases.

## Histórico de Alterações

Consultar [`CHANGELOG.md`](CHANGELOG.md) para o registo detalhado de novidades, alterações e correções.

## Licença

Distribuído sob a licença [Apache 2.0](LICENSE).

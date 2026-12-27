# Changelog

Todas as alterações relevantes do **Caderno Digital** são documentadas neste ficheiro.
O formato segue [Keep a Changelog](https://keepachangelog.com/pt-PT/1.1.0/) e o projeto segue
[Versionamento Semântico](https://semver.org/lang/pt/).

## [0.3.0] - 2026-12-27

### Adicionado
- **Navegação página a página em modo único**: as setas `←` / `→` avançam e retrocedem uma página de cada vez na vista de página única, sincronizadas com a página em foco.
- **Tamanho lógico fixo com escala uniforme**: as páginas têm dimensões lógicas fixas ajustadas ao maior caderno existente (900×930), escaladas uniformemente em qualquer janela ou monitor para não cortar notas antigas e aproveitar melhor o ecrã.
- **Copiar/colar seleção em modo de transformação**: `Ctrl+C` copia traços, textos, tabelas e imagens selecionados; `Ctrl+V` cola-os noutra página diretamente em modo de transformação (mover, escalar, rodar), com novos IDs e suporte a Undo/Redo. Também disponível no menu Editar, menu de contexto e barra de ferramentas.
- **Transformação de tabelas** no modo Transformar (`Ctrl+T`).

### Corrigido
- **Atalhos `Ctrl+C` / `Ctrl+V`**: passam a funcionar mesmo quando o backend converte as teclas em eventos de clipboard do sistema, incluindo o fallback para colar imagens quando o clipboard não tem texto.
- **Exportação PDF**: dimensões e escala uniformes de acordo com o novo formato lógico da página.

## [0.2.0] - 2026-12-25

### Adicionado

#### Guardar, exportação e formato de ficheiro
- **Autosave configurável**: o salvamento automático pode ser ativado ou desativado nas Definições.
- **Feedback visual de guardar**: mensagem verde no ecrã ao guardar manualmente o caderno.
- **Indicador de alterações por guardar**: sinal visual no título/interface quando existem mudanças ainda não persistidas.
- **Formato binário compacto `.cdnb`**: substituição do JSON por um formato binário com cabeçalho `CDNB`, versão própria e compressão Deflate, mantendo compatibilidade de leitura com ficheiros `.json` legados e com versões anteriores do formato.
- **Exportação para PDF**: modal de exportação que permite escolher páginas individuais, um conjunto selecionado de páginas ou o caderno inteiro.
- **Exportar e importar cadernos na estante**: opções no menu do cartão e na barra da estante para partilhar e receber cadernos (`.cdnb` ou `.json`), com geração de novos IDs e validação de erros.

#### Estante e organização
- **Layout responsivo com quebra de linha**: os cartões reorganizam-se automaticamente em novas linhas conforme a largura disponível.
- **Etiquetas múltiplas por caderno**: o antigo grupo único foi substituído por etiquetas (tags) múltiplas, editáveis no editor de propriedades, com filtragem por etiqueta na estante. O indicador de grupo por baixo do nome do caderno foi removido.
- **Fundo e suporte da estante**: o nome do caderno fica sobre a tábua de suporte e o padrão de madeira faz tiling correto entre linhas, sem que a linha superior reduza o espaço da inferior.
- **Limite de nomes longos**: comprimento máximo do título limitado a 48 caracteres, com truncagem visual na estante e na barra de ferramentas do caderno para nunca empurrar ou fazer sair do ecrã os seletores de ferramentas.
- **Reordenar cadernos**: setas de ordenação colocadas nas laterais do nome do caderno, substituindo a etiqueta de movimento com botões.

#### Janela, aparência e idiomas
- **Abrir maximizado por defeito**: a janela inicia maximizada, com modo de ecrã inteiro disponível (`F11`).
- **Visualização de página única (split screen)**: novo modo de vista “Única” com deteção automática da largura da janela, escolhendo entre página única e vista dupla para aproveitar o espaço em ecrãs divididos.
- **Modo escuro e temas**: temas de papel (incluindo variantes escuras), tema de aparência da estante e opção de modo escuro persistidos na configuração.
- **Janela de Definições com idiomas**: seletor de idioma integrado com **Português**, **English** e **Español**, além de opções de autosave, tema de papel, tema da estante e pasta de dados.
- **Menu de Ajuda**: menu superior com guia simples de utilização e lista de atalhos.

#### Ferramentas de desenho e edição
- **Marcador (highlight)**: destaca o fundo do papel sem sobrepor o traço já escrito a caneta.
- **Formas com contorno ou preenchidas**: opção na barra de ferramentas para alternar entre apenas contorno e figura preenchida.
- **Ferramenta de tabela automática**: definição de linhas e colunas na barra, desenho da tabela por arrasto na folha e ajuste da posição das divisórias para redimensionar células.
- **Transformação (`Ctrl+T`)**: mover, rodar e escalar desenhos/seleção, acessível pelo atalho, pelo menu **Editar** e pelo separador de Seleção.
- **Suporte a links externos**: deteção e abertura de URLs (`http://`, `https://`, `www.`) dentro dos blocos de texto.

#### Imagens, menu de contexto e ícones
- **Inserção de imagens**: a partir da área de transferência (`Ctrl+V` ou *clipboard*), de um botão na barra de ferramentas ou do menu de contexto.
- **Menu de contexto com botão direito**: opções da ferramenta atual e atalhos úteis (incluindo inserir imagem).
- **Novos ícones das ferramentas**: `T` clássico para Texto, ícone de borracha, formas com quadrado sobreposto por círculo e ícone de laço próprio para seleção por laço.
- **Botões de navegação e ordem melhorados**: botões de mudar de página e de reordenar mais apelativos, com ícones em vez de simples quadrados com triângulos.

### Alterado
- **Borracha por área como padrão**: o modo de apagar por área passou a ser o comportamento predefinido da borracha.
- **Arquitetura MVVM**: novos módulos `codec` (formato binário), `i18n` (textos multi-idioma), `icons` (ícones vetoriais) e `pdf_export` (gerador/exportador PDF); entidades de tabela, imagem e seleção passaram a fazer parte do modelo e dos ViewModels.
- **Interface do caderno**: barra de ferramentas reorganizada por separadores, com seletores de ferramentas protegidos contra nomes longos de cadernos.
- **Configuração persistente**: `AppConfig` passou a guardar idioma, tema de papel, tema da estante, modo escuro e estado do autosave de forma retrocompatível.

### Corrigido
- **Ponta da seta**: corrigida a assimetria dos dois lados da ponta da seta.
- **Caixa de texto**: fecha corretamente ao pressionar `Esc` ou ao mudar de ferramenta.
- **Caixas de texto vazias**: são removidas automaticamente, evitando blocos invisíveis acumulados (por exemplo, após `Ctrl+A`).
- **Menu de contexto do cartão na estante**: corrigido o crash `changed layer_id during the frame` ao abrir o menu de opções do caderno e aceder às suas propriedades.

## [0.1.3] - 2026-12-18

- Instaladores multiplataforma (MSI, `.deb`, `.pkg`) e corrigido o atualizador automático, ícone e arranque.

## [0.1.1] - 2026-12-18

- Publicação direta do executável Windows e builds macOS/ARM64.

## [0.1.0] - 2026-12-18

- Versão inicial: estante, caderno em vista dupla, ferramentas de desenho, formas, borracha por área, caixas de texto, atualização automática e CI/CD.

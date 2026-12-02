# Contexto do projeto

## Resumo

Este projeto fornece um gerenciador local de mods `.zip` do BeamNG.drive em PowerShell e Rust para Windows.
O objetivo é ativar ou desativar mods sem extrair nem executar seus arquivos: na versão Rust, ZIPs ativos ficam diretamente na raiz da pasta `mods` ou diretamente em uma subpasta gerenciada; ZIPs desativados ficam em uma pasta separada.

O script `organizar-mods-beamng.ps1` permanece como implementação de referência. A versão compilada fica em `rust/beamng-mods`; ela não substitui nem modifica o script.

## Estado atual

- Implementado: interface gráfica WinForms.
- Implementado: modo interativo de terminal.
- Implementado: detecção automática da pasta `mods` em `%LOCALAPPDATA%\BeamNG.drive`.
- Implementado: seleção manual de pasta ativa e pasta de desativados.
- Implementado: reconhecimento seguro de arquivos ZIP.
- Implementado: classificação aproximada dos mods por categoria.
- Implementado: prévia de origem, destino e conflitos.
- Implementado: modo `-WhatIf` sem alterações.
- Implementado: miniaturas extraídas em memória dos ZIPs.
- Implementado: proteção contra conflito de nomes e sobrescrita.
- Implementado: GUI Rust com catálogo incremental e leitura em segundo plano.
- Implementado: testes unitários Rust sem dependência de uma instalação real do BeamNG.
- Não há código de instalação ou empacotamento.

## Arquivos principais

- `organizar-mods-beamng.ps1`: implementação completa do catálogo, classificação, terminal e GUI.
- `rust/beamng-mods`: aplicação compilada Rust; mantenha comportamento e mensagens alinhados ao script de referência.
- `README.md`: requisitos, uso, segurança, comportamento e limitações.
- `.mcp.json`: configuração MCP usada pelo ambiente.
- `.vscode/mcp.json`: configuração MCP específica do VS Code.
- `CLAUDE.md`: instruções persistentes para agentes de código.

## Escopo funcional

### Entradas

O script aceita:

- `-ModsPath`: caminho explícito da pasta ativa `mods`.
- `-DisabledPath`: caminho opcional da pasta de desativados.
- `-Gui`: inicia a interface WinForms.
- `-WhatIf`: simula todas as mudanças sem criar pastas nem mover arquivos.

A aplicação Rust aceita `--mods-path`, `--disabled-path` e `--what-if`. Sem `--mods-path`, resolve candidatos e permite seleção na GUI; não há modo de terminal interativo Rust.

Quando `-ModsPath` não é informado, o script procura candidatos em `%LOCALAPPDATA%\BeamNG.drive`.
Se houver vários candidatos, pede ao usuário que escolha uma pasta.

### Estados exibidos

- `Ativo`: ZIP reconhecido diretamente na raiz da pasta ativa ou diretamente em uma das subpastas gerenciadas da versão Rust.
- `Desativado`: ZIP diretamente na pasta de desativados ou diretamente em uma subpasta dela.
- `Ignorado`: ZIP ilegível, bloqueado ou sem estrutura reconhecida.

Na versão Rust, somente a raiz e estas subpastas ativas de primeiro nível são percorridas: `Configs e carrocerias`, `Graficos`, `Mapas`, `Mecanica-gameplay`, `Mods de graficos`, `Pecas e upgrades`, `Sons`, `UI-HUD` e `Veiculos completos`. ZIPs em `repo`, `unpacked`, outras pastas ou níveis mais profundos não são lidos nem movidos. O estado `Em subpasta (revisar)` não é usado nesse catálogo. A paridade com o `.ps1` diverge de propósito nesse ponto para corresponder ao layout real carregado pelo jogo; o `.ps1` não deve ser alterado como parte desse comportamento Rust.

### Reconhecimento de mods

Um ZIP é elegível somente quando contém ao menos um dos critérios:

- `mod_info/*/info.json`.
- Caminhos internos reconhecíveis como `vehicles/`, `levels/`, `ui/`, `art/`, `lua/`, `gameplay/` ou `settings/`.

A inspeção usa `System.IO.Compression.ZipFile`.
No máximo cinco arquivos `info.json` são lidos por ZIP e metadados acima de 1 MiB são ignorados.
Nenhum ZIP é extraído para disco e nenhum conteúdo é executado.

### Categorias

As categorias fixas são:

- `Veiculos completos`
- `Configs e carrocerias`
- `Pecas e upgrades`
- `Mapas`
- `Graficos`
- `Sons`
- `UI-HUD`
- `Mecanica-gameplay`
- `Outros`

A classificação combina nome do arquivo, metadados internos e caminhos do ZIP.
Ela é heurística: em caso de dúvida, usa `Outros` ou `-` para itens não reconhecidos.

## Arquitetura do script

O script é procedural e organizado em funções PowerShell.

- `Resolve-ModsDirectory`: resolve ou solicita a pasta ativa.
- `Resolve-DisabledDirectory`: calcula e valida a pasta de desativados.
- `Read-ModArchive`: lê entradas e metadados sem extrair.
- `Get-ModClassification`: aplica regras heurísticas de categoria.
- `Get-ModCatalog`: monta o catálogo de arquivos conhecidos.
- `Invoke-ModStateChange`: planeja, prevê e executa movimentações.
- `Start-ModManager`: executa o fluxo de terminal.
- `Start-ModManagerGui`: constrói e controla a interface WinForms.
- `Get-ModThumbnail`: busca miniaturas diretamente dentro do ZIP.
- `Show-ModChangePreview`: mostra conflitos e confirmação antes da movimentação.

Funções relacionadas à GUI dependem de STA, `System.Windows.Forms` e `System.Drawing`.

## Invariantes de segurança

Preservar estas regras em alterações futuras:

1. Mover apenas `.zip` reconhecidos.
2. Nunca mover itens com estado `Ignorado`.
3. Nunca usar sobrescrita ou `-Force`.
4. Abortar um movimento quando o destino já existe.
5. Tratar conflitos entre vários itens selecionados como sem alteração.
6. Validar que a pasta de desativados fique fora da pasta ativa e de suas subpastas.
7. Na versão Rust, considerar ativo somente um ZIP reconhecido diretamente na raiz da pasta ativa ou diretamente em uma das subpastas gerenciadas acima; não percorrer outras subpastas nem níveis mais profundos. Ao desativar, preservar a subpasta no armazenamento desativado; ao reativar, restaurar a subpasta de origem ou usar a raiz quando o ZIP desativado não tiver subpasta.
8. Não alterar configuração interna do jogo.
9. Não iniciar o BeamNG.drive.
10. Não excluir arquivos permanentemente.
11. No modo `-WhatIf`, não criar pasta, mover arquivo nem pedir confirmação.
12. Ler metadados e miniaturas em memória; não executar ou extrair conteúdo.
13. Na versão Rust, criar destinos sem sobrescrita, inclusive quando o destino surge depois da prévia.
14. No modo `--what-if`, não criar pastas nem alterar arquivos; mostrar a prévia sem solicitar `SIM`.
15. Antes de movimentar na versão Rust, bloquear se `BeamNG.drive.x64.exe` estiver em execução ou se não for possível verificar o processo. `--what-if` permanece permitido.
16. Nunca ler, editar ou mover `db.json`; a prévia Rust deve avisar: “O jogo mantém o estado dos mods em db.json. Faça backup dele e feche o BeamNG.drive antes de mover.”

## Interface atual

A GUI permite:

- Buscar pelo nome do ZIP.
- Filtrar por categoria e estado.
- Selecionar/desmarcar itens visíveis.
- Ativar ou desativar selecionados.
- Visualizar miniatura ou placeholder `MOD`.
- Conferir origem, destino e conflitos antes da ação.
- Exibir e filtrar pela subpasta (`Raiz` ou nome da pasta).
- Confirmar movimentação digitando exatamente `SIM`.

Os botões são implementados com `DataGridView`, `ComboBox`, `TextBox`, `Button`, diálogos WinForms e handlers de eventos PowerShell.

## Como executar

Modo terminal:

```powershell
& '.\organizar-mods-beamng.ps1' -ModsPath 'E:\Beamng Drive Configs\current\mods'
```

Modo GUI:

```powershell
& '.\organizar-mods-beamng.ps1' -ModsPath 'E:\Beamng Drive Configs\current\mods' -Gui
```

Se necessário, iniciar GUI em STA:

```powershell
powershell.exe -STA -NoProfile -File '.\organizar-mods-beamng.ps1' -ModsPath 'E:\Beamng Drive Configs\current\mods' -Gui
```

Simulação:

```powershell
& '.\organizar-mods-beamng.ps1' -ModsPath 'E:\Beamng Drive Configs\current\mods' -Gui -WhatIf
```

## Requisitos e compatibilidade

- Windows.
- PowerShell 5.1 ou posterior.
- Sessão STA para a GUI.
- `System.IO.Compression.FileSystem`.
- `System.Windows.Forms`.
- `System.Drawing`.

O script PowerShell continua sem módulos externos. A aplicação Rust usa somente as crates declaradas em `rust/beamng-mods/Cargo.toml`; não adicionar dependências que baixem ou executem conteúdo dos ZIPs.

## Diretrizes para alterações

- Mantenha tudo funcional em Windows PowerShell 5.1.
- Preserve compatibilidade com a sintaxe disponível nessa versão; não presumir recursos exclusivos do PowerShell 7.
- Prefira alterações localizadas no script único.
- Atualize `README.md` quando comandos, estados, categorias ou comportamentos mudarem.
- Trate nomes, caminhos e arquivos como sensíveis a maiúsculas/minúsculas somente quando necessário; use comparação ordinal ignorando maiúsculas para caminhos locais no Windows.
- Preserve mensagens e nomes de estado em português.
- Evite alterações que possam mover arquivos automaticamente sem prévia e confirmação.
- Não use extração de ZIP, execução de arquivos internos, rede ou downloads.
- Não introduza testes que dependam da instalação real do BeamNG ou de arquivos pessoais do usuário.
- Para validação manual segura, use pastas temporárias e arquivos ZIP sintéticos com `-WhatIf`.

## Limitações conhecidas

- O script não verifica se a pasta ativa selecionada é realmente usada pela instalação do BeamNG.
- A classificação de categorias é heurística.
- A interface não monitora mudanças externas feitas na pasta enquanto está aberta.
- O script não faz download de miniaturas nem usa metadados externos.
- Não percorre recursivamente todas as subpastas fora das categorias conhecidas.
- Não há rollback automático caso um lote misto termine parcialmente com erros individuais.
- A aplicação Rust não oferece o menu de terminal do PowerShell; suas miniaturas são limitadas a PNG/JPEG e carregadas sob demanda.

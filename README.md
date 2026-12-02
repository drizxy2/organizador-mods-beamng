# Gerenciador de mods do BeamNG.drive

Gerenciador em PowerShell para escolher quais mods `.zip` ficam na pasta ativa do BeamNG.drive. Os ZIPs ativos ficam diretamente na pasta `mods`; os desativados ficam, por padrão, em uma pasta irmã chamada `mods-desativados`.

## Requisitos

- Windows com PowerShell 5.1 ou mais recente.
- Nenhum módulo ou pacote externo.

## Executar e escolher a pasta

Informe a pasta `mods` que o jogo usa:

```powershell
& '.\organizar-mods-beamng.ps1' -ModsPath 'E:\Beamng Drive Configs\current\mods'
```

O caminho de desativados padrão será `E:\Beamng Drive Configs\current\mods-desativados`. Para escolher outro destino, use `-DisabledPath`:

```powershell
& '.\organizar-mods-beamng.ps1' `
  -ModsPath 'E:\Beamng Drive Configs\current\mods' `
  -DisabledPath 'E:\BeamNG Mods arquivados'
```

Sem `-ModsPath`, o script procura em `%LOCALAPPDATA%\BeamNG.drive`. Se houver várias pastas candidatas, mostra uma lista para você escolher; se não encontrar nenhuma, pede o caminho. A pasta informada deve ser a pasta ativa configurada para o seu jogo.

## Interface grafica

Inicie a janela com `-Gui`:

```powershell
& '.\organizar-mods-beamng.ps1' `
  -ModsPath 'E:\Beamng Drive Configs\current\mods' `
  -Gui
```

No Windows PowerShell, a sessao normalmente ja e STA. Se o script avisar que a sessao nao e STA, inicie uma janela STA explicitamente:

```powershell
powershell.exe -STA -NoProfile -File '.\organizar-mods-beamng.ps1' `
  -ModsPath 'E:\Beamng Drive Configs\current\mods' `
  -Gui
```

A GUI permite filtrar por categoria e estado, buscar pelo nome do ZIP, marcar mods individualmente e selecionar ou desmarcar todos os itens visiveis. Os botoes de ativar/desativar usam a mesma previa de origem, destino e conflitos do menu de terminal. Para mover, digite exatamente `SIM`; com `-WhatIf`, a GUI mostra a simulacao sem mover arquivos nem pedir essa confirmacao.

A interface usa Segoe UI 9,5 em uma janela clara, com busca e filtros em uma unica barra superior e a grade preenchendo o espaco restante. O estado aparece colorido: verde para **Ativo**, cinza para **Desativado**, ambar para **Em subpasta (revisar)** e vermelho para **Ignorado**. ZIPs de mesmo nome encontrados nas pastas ativa e desativada recebem destaque ambar claro e a dica “Mesmo nome existe na outra pasta”. A barra inferior mostra a quantidade de itens visiveis e selecionados e, em `-WhatIf`, informa que nenhuma alteracao sera feita.

As miniaturas sao lidas em memoria diretamente dos ZIPs, sem extracao ou execucao, priorizando `mod_info/*/icon.*`. Quando nao ha uma imagem suportada ou a imagem e invalida, a lista mostra um placeholder `MOD`. Nenhuma imagem e buscada na internet.

Para conferir a previa sem mover arquivos, use `-WhatIf` junto com `-Gui`:

```powershell
& '.\organizar-mods-beamng.ps1' `
  -ModsPath 'E:\Beamng Drive Configs\current\mods' `
  -Gui `
  -WhatIf
```

O placeholder e gerado localmente; ele nao e baixado nem extraido de outro arquivo.

Para continuar usando a alternativa de terminal, execute o script sem `-Gui`:

```powershell
& '.\organizar-mods-beamng.ps1' -ModsPath 'E:\Beamng Drive Configs\current\mods'
```

Se a política local bloquear scripts, a permissão pode ser concedida somente à janela atual do PowerShell:

```powershell
Set-ExecutionPolicy -Scope Process Bypass -Force
```

## Menu

O menu lista os ZIPs reconhecidos com número, nome, estado e categoria:

- **Ativo**: ZIP diretamente na pasta `mods`.
- **Desativado**: ZIP diretamente na pasta `mods-desativados`.
- **Em subpasta (revisar)**: ZIP encontrado em uma pasta de categorias dentro de `mods`. O script não presume que esteja ativo e só o move se você selecionar uma ação.
- **Ignorado**: ZIP inválido, bloqueado ou sem estrutura reconhecível de mod do BeamNG; nunca é movido.

Escolha ativar/desativar seleções ou aplicar a ação a todos os itens elegíveis. Para selecionar vários, informe números, vírgulas e intervalos, por exemplo `1,3,5-7`. A prévia mostra origem, destino e conflitos antes de qualquer movimentação. Para prosseguir, digite exatamente `SIM`; qualquer outra resposta cancela.

## Exemplos

Simular a ativação dos mods selecionados:

```powershell
& '.\organizar-mods-beamng.ps1' -ModsPath 'E:\Beamng Drive Configs\current\mods' -WhatIf
```

No menu, escolha **Ativar mod(s) selecionado(s)**, selecione os números e revise as linhas `WHATIF`. A simulação não cria pastas, não move arquivos e não pede a confirmação `SIM`.

Para ativar todos os desativados e itens que estão em subpastas, escolha a opção 3 e confirme `SIM`. Para desativar todos os ZIPs ativos na raiz, escolha a opção 4 e confirme `SIM`. Essas opções também podem ser simuladas com `-WhatIf`.

## Segurança, comportamento e limitações

- Só são elegíveis arquivos `.zip` com metadados `mod_info/*/info.json` ou caminhos internos reconhecíveis do BeamNG, como `vehicles/`, `levels/`, `ui/`, `art/`, `lua/`, `gameplay/` e `settings/`.
- O conteúdo dos ZIPs é inspecionado sem extração e sem execução. No máximo cinco arquivos `info.json` por ZIP são lidos; metadados acima de 1 MiB são ignorados.
- O script considera ativo apenas um ZIP diretamente na pasta `mods` informada. ZIPs em subpastas de categorias aparecem como “Em subpasta (revisar)”. Outras subpastas não são percorridas.
- A suposição operacional é que a pasta `mods` informada é a pasta ativa do jogo e que os ZIPs mantidos diretamente nela são os selecionados para carregamento. O script não altera configurações do BeamNG e não verifica como cada versão carrega conteúdo de subpastas; confirme o caminho ativo no jogo.
- O armazenamento de desativados fica fora da pasta ativa, por padrão ao lado dela. Pode ser definido com `-DisabledPath`, mas não pode ficar dentro da pasta ativa.
- O script nunca usa `-Force` para mover. Se um destino já existir, ou se vários itens selecionados disputarem o mesmo nome de destino, todos os envolvidos são deixados intactos e o conflito aparece na prévia.
- Erros de leitura e movimentação são avisados individualmente; outros mods podem continuar sendo processados. Nada além dos ZIPs reconhecidos selecionados é movido.
- O jogo não é iniciado automaticamente. O script não extrai arquivos nem os exclui permanentemente; ele só move ZIPs reconhecidos entre a pasta ativa, o armazenamento desativado e as subpastas legadas quando você confirma.

## Versao compilada em Rust

A alternativa Rust fica em `rust\beamng-mods`. O script PowerShell continua intacto e serve como especificacao de referencia.

### Teste rapido e seguro

Para experimentar a GUI sem preparar pastas ou ZIPs manualmente, dê duplo clique em `testar-demo.cmd` na raiz do projeto. Se necessário, ele compila a aplicação e abre uma demonstração com mods sintéticos em uma nova pasta dentro de `%TEMP%`. O cache e as correções manuais também ficam isolados nessa pasta. A janela mostra o caminho temporário e indica o modo DEMO; qualquer confirmação move apenas esses arquivos de teste. A pasta não é apagada automaticamente.

### Requisitos e compilacao

- Windows 10 ou mais recente.
- Rust e Cargo instalados.
- As crates declaradas no projeto devem estar disponiveis localmente. O programa nao acessa a rede nem baixa conteudo.

Na raiz do projeto:

```powershell
cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml
```

O executavel sera `.\rust\beamng-mods\target\release\beamng-mods.exe`.
No Windows, a versao release abre como aplicacao grafica sem manter uma janela de console; quando executada a partir de um terminal, conecta-se ao console pai para preservar a saida de comandos como `--help`, `--dump-keys` e `--dump-tags`.

### Uso

```powershell
& '.\rust\beamng-mods\target\release\beamng-mods.exe' `
  --mods-path 'E:\Beamng Drive Configs\current\mods'
```

Argumentos opcionais:

```text
--mods-path CAMINHO       Pasta ativa; sem esta opcao, procura em %LOCALAPPDATA%\BeamNG.drive
--disabled-path CAMINHO   Pasta de desativados; por padrao, mods-desativados ao lado da ativa
--what-if                 Mostra a previa sem criar pastas, mover arquivos ou pedir confirmacao
--timing                  Emite tempos de inicializacao e varredura em stderr
--dump-keys               Imprime em stdout JSON Lines com ZIPs, caminhos info.json lidos e chaves de primeiro nivel
--dump-tags               Imprime em stdout JSON Lines com os ZIPs e etiquetas calculadas; somente leitura, requer --mods-path
--report-etiquetas        Gera report-etiquetas.txt e report-etiquetas.csv no diretorio atual, recursivamente; somente leitura, requer --mods-path
--demo                    Abre uma GUI de teste com ZIPs sintéticos isolados em %TEMP%
--demo-large              Cria exatamente 200 ZIPs BeamNG sintéticos em %TEMP%, incluindo dois com payloads de 120 MiB
```

Sem `--mods-path`, um candidato encontrado abre diretamente; havendo varios, a GUI permite escolher. Sem candidatos, use **Escolher pasta...**. A versao Rust nao tem menu de terminal interativo. A janela abre enquanto leitura de diretorios, ZIPs e miniaturas ocorre em segundo plano, e o catalogo aparece incrementalmente. Os ZIPs sao processados em paralelo por Rayon, com numero de workers limitado para manter a interface responsiva, e cada arquivo e aberto uma vez por varredura. A fila de eventos e consumida em lotes por quadro. O cache persistente de miniaturas redimensionadas fica em `%LOCALAPPDATA%\BeamNG-Mod-Manager\thumbnail-cache` e e invalidado quando tamanho ou data de modificacao do ZIP muda. Miniaturas PNG/JPEG sao lidas sem extracao ou execucao, decodificadas em segundo plano e enviadas a GPU apenas para linhas visiveis na lista ou o item selecionado no painel de detalhes. A lista usa miniaturas 32×32; ao selecionar uma linha, o painel de detalhes pode exibir a imagem em tamanho maior. `--timing` informa em `stderr` o tempo ate a chamada nativa, primeiro quadro e primeira linha, varredura de diretorios, leitura de ZIP por arquivo, decodificacao e envio de miniaturas, quantidade de ZIPs, workers utilizados e bytes lidos. O tempo do primeiro quadro e medido no fim do callback de atualizacao da GUI, nao no momento de apresentacao pelo compositor. Sem essa opcao nao ha saida de metricas. A aplicacao nao le nem altera `db.json`; o campo de leitura desse arquivo e intencionalmente inexistente. `--dump-keys` exige `--mods-path`, nao abre a GUI e imprime um objeto JSON por ZIP em `stdout`, incluindo se ha `mod_info/*/info.json`, `vehicles/*/info.json`, se titulo/autor/versao estao ausentes e os caminhos/chaves dos arquivos efetivamente lidos (respeitado o limite de cinco entradas e 1 MiB), além do tipo dos valores de primeiro nivel e dos caminhos de `version` aninhados; nao imprime valores dos metadados.

Para a demonstração maior, execute a versão compilada com o modo explícito:

```powershell
cargo run --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- --demo-large
```

O programa imprime o caminho exato da raiz timestampada em `%TEMP%`. A árvore contém exatamente 200 ZIPs sintéticos reconhecíveis, com tamanhos pequenos variados e dois arquivos com payloads armazenados de 120 MiB; as pastas `mods` e `mods-desativados` são irmãs no mesmo volume. Nada é removido automaticamente: feche a GUI e confira cuidadosamente a raiz exibida antes de excluir manualmente a demonstração. O arquivo ativo `demo-conflict.zip` tem um destino homônimo já pré-semeado em `mods-desativados`: na GUI, filtre por **Ativo**, busque `demo-conflict.zip`, marque a entrada ativa e escolha **Desativar selecionados**; a prévia deve mostrar o conflito e impedir a movimentação. As movimentações no mesmo volume são renomeações atômicas e podem terminar quase instantaneamente mesmo para ZIPs grandes; esta demonstração não garante uma janela de tempo para cancelar durante uma cópia.

`--report-etiquetas` requer `--mods-path` e cria `report-etiquetas.txt` e `report-etiquetas.csv` no diretorio atual, desde que os dois destinos fiquem fora das pastas ativa e `mods-desativados` e ainda nao existam. Percorre recursivamente todos os `.zip` nessas duas arvores (quando a pasta de desativados existe), inspeciona cada arquivo individualmente e registra nome, pasta atual, categoria heuristica, etiquetas, evidencias e sinalizadores de itens sem etiquetas, ambiguos (tres ou mais etiquetas), divergencias entre pasta/categoria/etiqueta, arquivos ilegiveis e duplicados confirmados por nome, tamanho, hash e comparacao byte a byte. O texto inclui contagens e resumo; o CSV contem uma linha por ZIP. ZIPs ilegiveis tambem aparecem com o erro. O modo nao altera arquivos nas arvores de mods, nao extrai ZIPs e nao le `db.json`.

A lista mostra título (com o nome do ZIP em menor destaque), autor, versão, categoria/subpasta, etiquetas, estado e tamanho. As linhas são compactas; clicar no estado abre a mesma prévia de movimentação e nunca move diretamente. O checkbox no cabeçalho marca ou desmarca os itens reconhecidos visíveis. Os cabeçalhos ordenam a lista; a busca ignora maiúsculas/minúsculas e acentos simples e considera título, nome do arquivo, autor e tags. O painel lateral de detalhes é redimensionável e recolhível; mostra tags, descrição selecionável, propriedades locais e caminho completo copiável. Metadados de `mod_info/*/info.json` são lidos sem extração, limitados a cinco entradas de até 1 MiB cada. `vehicles/<pasta>/info.json` é usado somente como fallback de título, autor e descrição. Descrições têm marcação HTML/BBCode básica removida e limite de 4.000 caracteres.

A GUI Rust usa modo escuro com linhas alternadas, miniaturas arredondadas e filtros compactos. Busca, Categoria e Estado ficam na linha superior; Subpasta, O que muda e Incluir secundárias ficam no menu **Filtros**, e os filtros ativos aparecem como chips removíveis. **Ferramentas** reúne revisão de cópias extras, organização por categoria e ações em lote. A barra inferior contextual aparece somente com itens selecionados e oferece ativar, desativar, mover para a categoria e limpar seleção. O painel de detalhes inicia recolhido, abre ao clicar em uma linha e pode ser fechado no próprio painel.

A GUI também exibe a coluna **O que muda**, com uma etiqueta principal e até duas secundárias substanciais, em ordem de prioridade: Mapa, Veículo, Gráfico, Mecânica, UI, Som, Biblioteca e Outros. Texturas, materiais e sons que acompanham um veículo, mapa ou peça não recebem etiquetas independentes. **Veículo** é reservado a ZIPs que adicionam um veículo próprio em `vehicles/<nome>/`, fora de `common` e dos veículos base; trailers com conteúdo próprio de veículo também são reconhecidos. Peças e motores de veículos existentes são **Mecânica**. Arquivos `.jbeam` de peças em `vehicles/common/` também são **Mecânica** e não bastam para marcar **Biblioteca**; essa etiqueta exige uma tag explícita de biblioteca ou caminhos compartilhados em `lua/common/` ou `lua/ge/extensions/`, sem conteúdo próprio classificado. Dependências declaradas, sozinhas, não classificam o mod como biblioteca. Quando nenhuma etiqueta específica é identificada, a principal é **Outros**, nunca vazia. A etiqueta principal aparece em destaque e as secundárias em texto menor. O filtro considera a principal por padrão; **Incluir secundárias** amplia a busca. A classificação combina `tags` e caminhos internos do ZIP. O resultado calculado é armazenado em `%LOCALAPPDATA%\BeamNG-Mod-Manager\what-changes-cache.json`, validado por versão do classificador, tamanho e data/hora de modificação. Correções manuais ficam em `what-changes-overrides.json`, nunca em `db.json`, e acompanham os ZIPs quando são movidos. O painel de detalhes começa recolhido para dar mais espaço à lista e abre ao clicar em uma linha; as ações do filtro afetam todos os resultados visíveis, enquanto as ações por seleção usam as caixas marcadas. A GUI informa quantos itens marcados estão fora do filtro atual.

O filtro **Duplicados** considera nome e tamanho como candidatos e confirma conteúdo pelo hash e comparação dos bytes. **Revisar cópias extras** mantém uma cópia ativa e apresenta a origem e o destino de cada cópia extra antes de movê-la para `mods-desativados`; essa ação exige digitar `SIM`. Todas as movimentações — por seleção, estado da linha, categoria ou lote de itens visíveis — usam uma prévia modal centralizada, que bloqueia a lista ao fundo, mostra quantidade, tamanho total, caminhos relativos (com caminhos completos em tooltip), conflitos e erros. Até nove itens, um clique confirma; dez ou mais e revisão de cópias extras exigem `SIM`. Itens com conflito ficam intactos; os demais itens sem conflito podem prosseguir após a mesma prévia e confirmação `SIM`. Se nenhum item puder ser movido, a prévia explica o bloqueio e permite apenas fechar. **Resumo por grupo** apresenta, recolhido por padrão, os ativos e desativados por categoria, subpasta e etiqueta. Ao desativar uma **Biblioteca**, a prévia lista dependências declaradas e possíveis correspondências de metadados; é preciso marcar a confirmação adicional. **Organizar por categoria** usa a mesma prévia, preserva o estado atual do mod e organiza ativos dentro de `mods` e desativados dentro de `mods-desativados`. Conflitos de nome deixam todos os itens envolvidos intactos, sem impedir a movimentação dos outros itens sem conflito. Cabeçalhos e células compartilham a mesma largura e alinhamento; ordenação usa texto simples, e células truncadas mostram seu conteúdo completo em tooltip. A imagem maior do painel de detalhes só é carregada após solicitação.
O modal distingue **Prévia** de **Movimentação concluída**: antes da confirmação, três badges resumem itens prontos, conflitos ignorados e tamanho; cada linha mostra status em pílula, caminho `origem → destino` e motivo do conflito. Após a execução, o campo `SIM` desaparece e o resultado mostra quantos foram movidos, ignorados por conflito e falharam; há apenas o botão **Concluir**.
Quando presentes no `info.json`, `version_string`, `current_version_id`, `resource_version_id` e `automationversion` são aceitos como variações de versão, e `username` como fallback de autor. Os valores podem ser texto, número ou item de lista; a comparação das chaves ignora maiúsculas.

Na versao Rust, ZIPs reconhecidos diretamente na raiz e diretamente em `Configs e carrocerias`, `Graficos`, `Mapas`, `Mecanica-gameplay`, `Mods de graficos`, `Pecas e upgrades`, `Sons`, `UI-HUD` e `Veiculos completos` aparecem como **Ativo**. A leitura nao e recursiva: outras subpastas, inclusive `repo` e `unpacked`, sao ignoradas. A lista e os detalhes exibem **Subpasta** (`Raiz` ou o nome da pasta), e ha um filtro por esse campo. ZIPs desativados podem ficar na raiz ou em uma subpasta de primeiro nivel; ao reativar, voltam para essa mesma subpasta. Ao desativar um ZIP de uma categoria, a pasta correspondente e criada no armazenamento de desativados somente quando a movimentacao e confirmada. O estado **Em subpasta (revisar)** nao e usado nessa versao; essa divergencia em relacao ao PowerShell e intencional para corresponder ao layout carregado pelo jogo.

Antes de confirmar qualquer movimentacao, a previa mostra a origem, o destino e os conflitos, e exibe o aviso: “O jogo mantém o estado dos mods em db.json. Faça backup dele e feche o BeamNG.drive antes de mover.” A movimentacao e bloqueada se `BeamNG.drive.x64.exe` estiver em execucao ou se nao for possivel verificar o processo; o estado e verificado novamente antes de cada arquivo e o lote para se o jogo abrir no meio. `--what-if` continua permitido com o jogo aberto e nao cria pastas.

Na GUI Rust, a validação e a movimentação rodam em segundo plano; a prévia mostra a fase, a contagem e os bytes do arquivo atual. É possível pedir cancelamento, aplicado entre blocos de 1 MiB durante cópia ou antes do próximo arquivo; uma renomeação atômica no mesmo volume termina antes de aceitar o cancelamento. Fechar a janela durante a operação pede confirmação: o cancelamento seguro aguarda o worker terminar e apresentar os resultados, ou o usuário pode continuar a operação. Conflitos na pré-validação deixam intactos apenas os itens envolvidos; os demais itens sem conflito podem ser movimentados após confirmação. ZIPs inválidos detectados na pré-validação continuam bloqueando o lote inteiro; uma falha durante a movimentação interrompe os itens restantes sem desfazer os que já foram concluídos. No mesmo volume, a aplicação usa uma operação nativa sem substituição. Entre volumes, copia em blocos para um temporário exclusivo com identidade da operação, sincroniza e valida o ZIP antes de promovê-lo sem substituir destinos existentes.

Cada movimentação real grava um journal JSON externo às pastas de mods, em `%LOCALAPPDATA%\BeamNG-Mod-Manager\journal` no Windows (ou o equivalente de configuração em sistemas Unix). Se o local do journal não puder ser determinado ou gravado, a movimentação é recusada antes de alterar arquivos. O journal registra a operação e a transição de cada item. Na inicialização, a GUI inspeciona journals em modo somente leitura e abre um relatório dispensável apenas quando há operações incompletas, mostrando origem, destino, temporário registrado e estado detectado de presença (presente, ausente ou indisponível); operações concluídas não geram aviso. A inspeção não retoma movimentos, não sobrescreve destinos, não apaga a única cópia e não limpa temporários que não tenham identidade própria comprovada. Limitações intermediárias podem permanecer após uma interrupção abrupta e devem ser conferidas manualmente. Arquivos `.beamng-mods-*.part` criados pelo aplicativo podem ser revisados pelo usuário, mas não são limpos automaticamente pela recuperação.

O benchmark reproduzível de movimentação usa apenas 176 ZIPs sintéticos e fica ignorado na suíte normal. Para executar e imprimir a comparação do algoritmo anterior (cópia) com o atual:

```powershell
cargo test --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml synthetic_move_benchmark_176 -- --ignored --nocapture
```

Diferencas intencionais adicionais: nao ha menu de terminal Rust e as miniaturas suportadas pela versao compilada sao PNG/JPEG. ZIPs invalidos aparecem como ignorados com a causa de leitura.

Validacao:

```powershell
cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check
cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings
cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml
cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml
```

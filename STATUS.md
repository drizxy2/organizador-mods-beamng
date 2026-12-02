# Status — Organizador de MODS

**Estado do projeto: Implementado (aguardando teste)**

## Preparação da prerelease v0.2.6
- Estado: Implementado (aguardando teste).
- Feito: badges de resumo, callout do `db.json`, cards neutros com status e motivo do conflito, caminhos em uma linha e estados separados para prévia e resultado; após a operação, o modal mostra contagens finais e somente **Concluir**.
- Versão: `Cargo.toml`/`Cargo.lock` atualizados para `0.2.6`; o changelog e o README de distribuição registram a revisão parcial de conflitos e os estados separados do modal.
- Validação após o bump: `cargo fmt` e `cargo fmt -- --check` passaram; Clippy offline com `-D warnings` passou; testes offline passaram (51 da biblioteca + 20 da GUI; 71 aprovados, 1 benchmark ignorado; doc-tests: 0); build release offline, `cargo metadata` (versão `0.2.6`) e `git diff --check` passaram.
- Assets preparados: `dist\beamng-mods-v0.2.6.exe` (6.707.712 bytes; SHA-256 `8bf0f634218862d0e9fb5db813581ab3054657ac80f2c0708173dce19a834508`) e `dist\beamng-mods-v0.2.6-win64.zip` (3.069.787 bytes; SHA-256 `ef86cf5ef12a1d9e32368fb5fe68fa4d2bb563e07a8f22f8c8ac02433e08a70b`); ZIP contém somente `beamng-mods.exe`, `README-uso.txt` e `CHANGELOG.md` na raiz; ambos os hashes foram verificados contra os arquivos.
- Escopo: testes unitários usam fixtures sintéticas; GUI/demo não foi iniciada; nenhuma pasta real de mods, journal real ou `db.json` foi acessado.
- Pendente: publicação da prerelease e teste visual do usuário usando somente `--demo`; a versão não deve ser marcada estável antes da validação manual.
- Git: tag e release `v0.2.6` ainda não criadas; não será feito push da branch `master`.
- Notion: dry-run mostrou 0 alterações planejadas no checklist (8/11, 72%); sync live bloqueado pela regra de escopo, que exige uma alteração planejada real.

## Organização parcial diante de conflitos — correção local
- Estado: Implementado (aguardando teste).
- Feito: prévia lista conflitos; a execução seleciona somente planos sem conflito, deixando cada destino já ocupado ou duplicado sem alteração.
- Validação: `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml` e `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passaram; Clippy offline com `-D warnings` passou; `cargo test --manifest-path .\rust\beamng-mods\Cargo.toml --offline` passou (51 testes da biblioteca + 20 da GUI; 71 passaram, 1 benchmark ignorado; doc-tests: 0); build release offline e `git diff --check` passaram.
- Escopo: testes usam fixtures/caminhos sintéticos; nenhuma GUI/demo foi iniciada e nenhum mod real, journal do usuário ou `db.json` foi acessado. Nenhum asset foi atualizado.
- Pendente: teste manual do usuário; a correção foi commitada localmente em `9716b1d`, sem publicação.
- Notion: dry-run mostrou 0 alterações de checklist (8/11, 72%); sync live permanece bloqueado pela regra de escopo.

## Validação local do teste de responsividade — 2026-12-02
- Estado: Implementado (aguardando teste).
- Feito: aplicado `cargo fmt`; o teste de responsividade agora segura o worker com canais sincronizados enquanto processa frames, e só libera/consome eventos depois; elimina a dependência dos sleeps para provar que o loop de GUI segue responsivo.
- Diagnóstico: `--help` do executável v0.2.5 saiu com código 0; uma execução completa anterior teve uma falha temporal nesse teste, que passou cinco execuções isoladas antes da sincronização determinística.
- Validação: `cargo fmt` e `cargo fmt -- --check` passaram; `cargo clippy --offline -- -D warnings` passou; `cargo test --offline` passou (51 testes da biblioteca + 18 da GUI; 69 passaram, 1 benchmark ignorado; doc-tests: 0); `cargo build --release --offline` passou; `git diff --check` passou; `dist\beamng-mods-v0.2.5.exe --help` saiu com código 0.
- Escopo: não iniciei GUI nem `--demo`; não acessei mods reais, journal real ou `db.json`. Testes de journal na suíte usam fixtures sintéticas.
- Pendente: validação manual da interface continua pendente. O dry-run do Notion mostrou 0 alterações de checklist (8/11, 72%); sync live permanece bloqueado pela regra de escopo.

## Clareza da prévia — prerelease v0.2.5 publicada
- Estado: Implementado (aguardando teste); prerelease publicada em https://github.com/drizxy2/organizador-mods-beamng/releases/tag/v0.2.5.
- Feito: `Organizar por categoria` preserva Ativo/Desativado e escolhe a árvore correspondente; conflitos contam itens bloqueados, dizem que zero serão movidos, escondem o campo `SIM` e oferecem apenas fechar; cada linha separa nome/estado e origem/destino.
- Segurança preservada: conflitos continuam bloqueando o lote inteiro; movimentação segue pela mesma prévia e worker, sem mudança nas guardas de processo, validação ZIP, não sobrescrita ou journal.
- Validação offline: fmt, Clippy (`-D warnings`), 69 testes (1 benchmark ignorado), build release e `git diff --check` passaram.
- Assets publicados: `beamng-mods-v0.2.5.exe` (6.709.760 bytes; SHA-256 `1763a3a2067af6c72da0d0c527f27e3cdf3367e6853c96bb3fb62cb9644e9f37`) e `beamng-mods-v0.2.5-win64.zip` (3.068.947 bytes; SHA-256 `2aa63ab28bafa4b490a596625e89440c42599bac3aec751c0730c30c70c524cc`); ambos conferem com `SHA256SUMS.txt`. O ZIP contém `beamng-mods.exe`, `README-uso.txt` e `CHANGELOG.md` na raiz.
- Escopo: testes sintéticos com caminhos temporários; GUI não foi iniciada. Nenhuma pasta real de mods, journal real ou `db.json` foi acessado.
- Pendente: validação manual da prévia usando somente `--demo`; esta versão continua prerelease e não foi marcada estável.
- Notion: dry-run inicial mostrou 0 alterações de checklist (8/11, 72%); sync live permanece bloqueado pela regra de escopo.

## Correções da GUI — prerelease v0.2.4 publicada
- Estado: Implementado (aguardando teste); prerelease publicada em https://github.com/drizxy2/organizador-mods-beamng/releases/tag/v0.2.4.
- Feito: relatório de journal agora aparece somente para operações incompletas e pode ser dispensado; journals concluídos não geram aviso na inicialização.
- Feito: estados desconhecidos no journal continuam marcados para revisão e não desaparecem com o novo filtro.
- Feito: executável release Windows usa subsistema GUI, sem janela de console extra; comandos chamados de um terminal tentam conectar-se ao console pai para preservar saída.
- Escopo de validação: testes unitários sintéticos e `--help`; a GUI não foi iniciada contra os caminhos da captura, e pasta real de mods/`db.json` não foram acessados.
- Validação automatizada: fmt, Clippy offline (`-D warnings`), 67 testes (1 benchmark ignorado), build release offline, `--help` visível no terminal e PE subsystem 2 passaram; `git diff --check` passou.
- Assets publicados: `beamng-mods-v0.2.4.exe` (6.692.352 bytes; SHA-256 `fcf91d8ac92a208154c8fe44e44a3d1a0b516ec7609bdd12ea1cad52a6d05772`) e `beamng-mods-v0.2.4-win64.zip` (3.062.377 bytes; SHA-256 `ceb6bfc0b4a2c9098a7b73565be311f3b828f03600b1ba48d028a2a120b1ecb2`); ambos conferem com `SHA256SUMS.txt`. O ZIP contém `beamng-mods.exe`, `README-uso.txt` e `CHANGELOG.md` na raiz.
- Pendente: validar manualmente a abertura da GUI release em `--demo`; esta versão continua prerelease, sem marcar estável.
- Notion: dry-run mostrou 0 alterações de checklist (8/11, 72%); sync live bloqueado por não haver alteração planejada real.

## Reformulação da GUI Rust — 2026-12-02
- Estado: Implementado (aguardando teste).
- Feito: prévia modal centralizada com resumo, caminhos relativos e tooltips completos; confirmação simples até 9 itens e `SIM` a partir de 10, em conflitos e na revisão de cópias extras; barra contextual, menu Ferramentas, filtros com chips e linhas compactas.
- Segurança preservada: toda movimentação continua passando pela mesma prévia e worker, incluindo validação dos ZIPs, bloqueio quando BeamNG está aberto, destino sem sobrescrita e journal; `db.json` não é acessado.
- Escopo de teste: fixtures/ZIPs sintéticos da demonstração e testes unitários; nenhuma pasta real de mods ou `db.json` real deve ser acessado.
- Validação offline: `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check`, Clippy com `-D warnings` e build release passaram; `cargo test` passou (66 testes, 1 benchmark ignorado; inclui dois testes GUI novos).
- Pendente: conferir manualmente a nova GUI em `--demo` com os ZIPs sintéticos; teste E2E com o BeamNG real continua pendente. Nenhum mod real, caminho real de mods ou `db.json` foi acessado.
- Notion: dry-run mostrou 0 alterações de checklist (8/11, 72%); sync live permanece bloqueado pela regra de escopo.

## Prerelease v0.2.3 — 2026-12-02
- Estado: Implementado (aguardando teste); release GitHub `v0.2.3` criada como prerelease, sem marcar como estável.
- A GUI Rust foi redesenhada com prévia modal centralizada, resumo e caminhos relativos, tooltips completos, barra contextual, menu Ferramentas, filtros em chips e linhas compactas; o fluxo comum de confirmação foi simplificado, preservando confirmações explícitas para conflitos e revisão de cópias extras.
- Validação offline: fmt, Clippy (`-D warnings`), 66 testes (1 benchmark ignorado) e build release passaram.
- Assets anexados: `dist\beamng-mods-v0.2.3.exe` (6.692.352 bytes; SHA-256 `aa0461789b94f408f7595a2181b25fd5f4ef1648d216b5ff7171d72e62b94dcd`), `dist\beamng-mods-v0.2.3-win64.zip` (3.062.110 bytes; SHA-256 `b4a4bb6952aed2a5f52960891954bb7d9fa1e6bf6ed85a569b5525c322027156`) e `dist\SHA256SUMS.txt` (578 bytes; SHA-256 `8605e17168e4ccf59b49a64c1487ebb956a448824edf3475bdb237c2428b0548`). Os hashes do executável e ZIP conferem com o arquivo de somas; o ZIP contém somente `beamng-mods.exe`, `README-uso.txt` e `CHANGELOG.md` na raiz.
- Pendente: conferência manual da GUI em `--demo` e teste E2E com o BeamNG.drive real; ambos permanecem pendentes. Nenhum mod real, caminho real de mods ou `db.json` foi acessado.
- Notion: dry-run mostrou 0 alterações de checklist (8/11, 72%); sync live bloqueado pela regra de escopo, que exige uma alteração planejada real.

## Release candidate 0.2.1-rc.2 — 2026-12-02
- Estado: Implementado (aguardando teste); versão candidata, não estável.
- Descrição da página do GitHub simplificada para destacar a maior rapidez das operações.
- Versão atualizada para `0.2.1-rc.2` em `Cargo.toml` e `Cargo.lock`; changelog registra as mudanças e validações desta entrega.
- Validação offline: `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passou; `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passou; `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou (51 testes da biblioteca + 13 da GUI; 1 benchmark da biblioteca ignorado); `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou.
- Artefatos: `dist\beamng-mods-v0.2.1-rc.2.exe` (SHA-256 `49660051193826e0239dc0e764ea789b9fdb2eebb22c6399ddbb013179fe2315`) e `dist\beamng-mods-v0.2.1-rc.2-win64.zip` (SHA-256 atualizado `8244b8f7d81ad37304f8f10c5b0c6ee44be82c01f99ef7393e85a67609d3e6c1`). O ZIP contém somente `beamng-mods.exe`, `README-uso.txt` e `CHANGELOG.md`; `README-uso.txt` destaca a melhora de velocidade e explica que movimentações entre volumes ainda exigem cópia. O asset `dist\SHA256SUMS.txt` foi atualizado; executável standalone e tag não mudaram.
- Pendente: revisão humana das heurísticas e E2E com BeamNG real. Nenhum mod real, caminho real de mods ou `db.json` foi acessado; a demonstração de 200 ZIPs não foi gerada.
- Notion: dry-run do projeto mostrou 0 alterações de checklist (8/11, 72%). Sync live bloqueado pela regra de escopo, que exige uma alteração planejada real; marcos existentes foram preservados.

## Execução do plano de desempenho — 2026-12-02
- Estado desta alteração: Implementado (aguardando teste). O executável publicado `dist\beamng-mods-v0.2.0-rc.2.exe` não foi substituído; será necessário compilar a fonte atualizada para testar a nova GUI.
- Feito: GUI executa pré-validação e movimentação em worker, com progresso por fase/arquivo/bytes. Cancelamento ocorre entre blocos de 1 MiB na cópia e entre arquivos; renomeação atômica não é interrompida. Fechar a janela durante operação oferece confirmação, cancelamento seguro e espera pelo resultado, além da opção de manter a janela aberta.
- Feito: o estado de `BeamNG.drive.x64.exe` é verificado antes da validação e antes de cada arquivo; se o jogo abrir no meio do lote, o arquivo atual é bloqueado e os restantes são apresentados como não tentados. Conflitos e ZIPs inválidos na pré-validação continuam abortando o lote inteiro; falha em execução não desfaz itens concluídos.
- Feito: journal JSON em `%LOCALAPPDATA%\BeamNG-Mod-Manager\journal`, externo às pastas de mods, com identidade e estado por item. A inspeção somente leitura mostra origem, destino, temporário registrado e estado de presença (presente/ausente/indisponível); não retoma nem limpa automaticamente. Se a atualização do journal falhar antes da cópia, nenhum temporário é criado.
- Movimento e journal — testes preexistentes: conflito detectado no pré-voo bloqueia o lote; cancelamento entre arquivos; destino já existente e movimentos concorrentes preservam a origem; transições básicas do journal e inspeção repetida são somente leitura.
- Movimento e journal — testes adicionados: (a) destino criado após o pré-voo não é sobrescrito; (b) cancelamento após bloco de cópia remove o temporário parcial, preserva a origem e registra cancelamento; (c) falha injetada após promoção preserva origem e destino completo e registra `PromotedSourceRemains`; (d) guarda de fechamento adia a saída até o worker terminar e permite manter a janela aberta; (e) processo que passa de ausente para ativo no meio do lote interrompe antes do próximo movimento e deixa os itens restantes não tentados.
- Journal GUI — teste adicionado confirma que a inspeção mostra origem/destino/temporário e presença detectada, distingue destino ausente e não altera o conteúdo do journal ou dos arquivos sintéticos.
- Etiquetas — testes adicionados com ZIPs sintéticos usando evidências de caminho: `cleartrailer` → Veículo, `volumetric_smoke` → Gráfico, `roadwave` → UI, `tow_jobs` → Mecânica, `KickerRacingTires` → Gráfico; Gráfico fica antes de Mecânica quando ambas as evidências estão presentes e a versão do cache foi incrementada para recalcular etiquetas antigas.
- Feito: `--demo-large` gera exatamente 200 ZIPs BeamNG sintéticos em diretórios irmãos `%TEMP%`, com tamanhos variados, dois payloads armazenados de 120 MiB e destino preexistente `demo-conflict.zip` (footprint estimado em ~262 MiB). A suíte valida plano, contagem, reconhecimento e conflito em escala reduzida; a geração completa não foi executada. Nenhum fixture é removido automaticamente; no mesmo volume, renomeações podem ser instantâneas e não garantem oportunidade de cancelar.
- Feito: testes de recuperação também cobrem estados anterior à movimentação, temporário parcial/completo, promoção, conclusão, temporário preexistente sem identidade própria e falha do journal antes da movimentação. Temporários próprios podem permanecer após encerramento abrupto e são exibidos para revisão manual, nunca removidos automaticamente.
- Benchmark sintético reproduzível: `cargo test --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml synthetic_move_benchmark_176 -- --ignored --nocapture`. Em Windows x64, Cargo/rustc 1.100.0, dois ensaios com 176 ZIPs por variante (46.137.344 bytes de payload; 46.172.016 bytes compactados): algoritmo de cópia anterior (`create_new` + `io::copy` + `sync_all`) vs movimento candidato no mesmo volume: 803 ms vs 157 ms e 816 ms vs 149 ms. Validação de ambos os conjuntos: 48 ms e 47 ms. Fixtures somente sintéticas, removidas ao final; métrica representa transferência no disco local, não o E2E com mods reais.
- Validação final nesta atualização: `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passou; `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passou; `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou (51 testes da biblioteca + 13 da GUI; 1 benchmark da biblioteca ignorado); `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou.
- Pendente: teste manual da responsividade/fechamento/fluxo da GUI usando a demonstração sintética, revisão humana das heurísticas e E2E com BeamNG real antes de qualquer versão estável. Nenhum mod real, pasta real de mods ou `db.json` foi acessado.
- Git: alterações registradas em commits locais; a árvore de trabalho ficará limpa após este registro. Nenhum push, tag ou release foi feito.
- Notion: dry-run de `sync-notion.ps1 -Project "Organizador de MODS"` após esta atualização mostrou 0 alterações de checklist (8/11, 72%; plano SHA-256 `c75617aa0a0fd4392887a19af81a8c527102b66282da2cb869fd19ecb5e8383e`). Sync live bloqueado pela regra de escopo: nenhuma alteração planejada no checklist; itens já marcados foram preservados.

## Release candidate 0.2.0-rc.2 — 2026-12-01
- Estado desta entrega: Implementado (aguardando teste); não é uma versão estável.
- Feito: classificação de `lua/ge/extensions/` como Biblioteca quando não há conteúdo próprio, etiqueta principal `Outros` para itens sem evidência suficiente e invalidação do cache de etiquetas; README e changelog atualizados.
- Validação: `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passou; `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passou; `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou (38 testes da biblioteca + 9 da GUI); `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou.
- Artefatos conferidos: `dist\beamng-mods-v0.2.0-rc.2.exe` (SHA-256 `4f47e6eb91e2f8ae391fc9c04ad415c737589da3948b06243c2c17dda245b538`) e `dist\beamng-mods-v0.2.0-rc.2-win64.zip` (SHA-256 `11407a6f51d0e8a457133be68b21543007fdee2dc6dee39b1e375b157c83aaff`); pacote contém somente executável, `README-uso.txt` e `CHANGELOG.md`. `dist\SHA256SUMS.txt` registra os dois hashes.
- Pendente: revisão manual das heurísticas e teste E2E com o BeamNG real continuam exigidos antes de qualquer versão estável.
- Segurança/escopo: nenhum mod real ou `db.json` foi lido, modificado ou movido nesta tarefa; relatórios locais permanecem fora do pacote e do Git.
- Notion: dry-run do projeto após esta atualização mostrou 0 alterações de checklist; sync live não executado porque a regra exige uma alteração planejada real.

## Release candidate 0.2.0-rc.1 — 2026-12-01
- Estado desta entrega: Implementado (aguardando teste); sem tag estável.
- Versão SemVer: `0.2.0-rc.1`, por incluir o relatório CSV/texto e ajustes de interface/classificação compatíveis; a revisão de heurística e o E2E real ainda exigem validação.
- Corrigida a barra inferior: a linha de ações agora rola horizontalmente e o resumo por grupo tem altura limitada. Causa: a linha `horizontal_wrapped` expandia o painel inferior em várias linhas e podia comprimir a área da lista.
- Corrigida a etiqueta Biblioteca: `vehicles/common/` sozinho não é evidência de biblioteca; peças `.jbeam` compartilhadas recebem Mecânica. Causa: qualquer caminho comum era tratado como sinal de biblioteca, embora o jogo use essa pasta também para peças normais.
- Relatório somente leitura: `docs/report-etiquetas.csv` e `docs/report-etiquetas.txt`; 193 ZIPs inspecionados, 0 ilegíveis, 11 sem etiqueta, 5 ambíguos, 16 grupos/32 arquivos duplicados exatos. O CSV sinaliza divergências de pasta/categoria/etiqueta. Não houve alteração nos ZIPs originais nem leitura de `db.json`.
- Validação: `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passou; `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passou; `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou (37 testes da biblioteca + 9 da GUI); `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou.
- WhatIf: `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml what_if_does_not_create_destination_or_move_source` — esperado: manter origem e não criar destino; resultado: 1 teste passou.
- Fixture descartável: 17 cópias de ZIPs reais; 16 cópias em categorias foram desativadas/reativadas sem alterar bytes, o conflito de destino duplicado preservou ambas as cópias e marcadores locais de `db.json`, `repo` e `unpacked` permaneceram intactos. Os 17 originais foram verificados por SHA-256 contra as cópias; fixture removida depois.
- Artefatos verificados: `dist\beamng-mods-v0.2.0-rc.1.exe` (SHA-256 `D2CFBD575692FA31501EF450A327B27040FEDFD3B6AFC4EC3052F86DEC229E7C`) e `dist\beamng-mods-v0.2.0-rc.1-win64.zip` (somente executável, `README-uso.txt` e `CHANGELOG.md`).
- Pendente: conferência manual dos sinalizadores do relatório e teste E2E com o BeamNG real; nenhum teste real do jogo foi executado.
- Notion: dry-run do projeto após esta atualização mostrou 0 alterações de checklist; sync live não executado porque a regra exige uma alteração planejada real.
- Git: nenhum commit/tag RC criado. Na inspeção final havia alterações de usuário preexistentes e caminhos protegidos staged fora desta tarefa; o índice não foi alterado para evitar incluí-los.

## Milestone 1: Versão PowerShell
- [x] 🤖 Script [organizar-mods-beamng.ps1](organizar-mods-beamng.ps1) com GUI WinForms
- [x] 🤖 GUI redesenhada

## Milestone 2: Port para Rust
- [x] 🤖 Port Rust criado (rust/beamng-mods)
- [x] 👤 Abertura rápida aprovada
- [x] 🤖 Mais informações por mod, como no menu de mods do jogo

## Milestone 3: Entrega
- [x] 🤖 Testes
- [x] 🤖 Documentação
- [x] 🤖 Executável final

## Não verificado
- Validação E2E com uma instalação real do BeamNG.drive não foi executada.
- A GUI e a varredura foram medidas em seis execuções de release com 120 ZIPs sintéticos; nenhum arquivo pessoal foi usado.
- A leitura de `db.json` permanece proibida e não foi feita.
- Build release, Clippy, formatação e 30 testes unitários Rust passaram nesta sessão.

## Próximos milestones pendentes
- [ ] 👤 Relatório de etiquetas nos 193 mods reais e conferência da heurística
- [x] 🤖 Correções da barra inferior e da etiqueta Biblioteca
- [ ] 👤 Teste E2E com o BeamNG real

## Verificação da regra permanente — 2026-11-30
- Estado desta alteração: Implementado (aguardando teste).
- Feito: regra permanente adicionada às instruções do Copilot e à memória Serena; hook compartilhado configurado para o caminho completo do script e falha registrada no log estabelecido.
- Escopo: a atualização desta tarefa nos cinco repositórios fica restrita a este bloco; nenhuma marca de checklist ou conteúdo fora dele foi alterado.
- Testes: fmt/clippy/testes/build da aplicação não executados (nenhum código da aplicação foi alterado); `bash -n` do hook e parser PowerShell passaram. Dry-run pós-ajuste passou (exit 0). Contagens desejadas de STATUS.md: PETCONSULTA 2/13 (15%), Clip Guard 6/12 (50%), K-OPT / ADA 3/9 (33%), Organizador de MODS 8/11 (72%) e Mod IA 13/24 (54%), todos Em andamento. Caixas atuais do Notion, contadas nos blocos `to_do` diretos dos planos: PETCONSULTA 2/13, Clip Guard 8/14, K-OPT / ADA 3/9, Organizador de MODS 8/8 e Mod IA 10/28.
- Simulação: a tarefa falsa e desmarcada “SIMULAÇÃO FICTÍCIA — Implementado (aguardando teste)” foi proposta desmarcada; Organizador de MODS ficou 8/12 (66%) => Em andamento, sem mapear essa tarefa para “Concluído”. A seção temporária foi removida e o hash foi restaurado exatamente (D094EA94B31470471913061BDD760ABBD112D75AE1C20B0E036FAAB31D5F4F5D). Teste sintético em memória de `Get-ProjectStatus` com uma tarefa marcada retornou 1/1 (100%) => Implementado (aguardando teste), nunca “Concluído”.
- Hook pós-commit: `bash -n` passou; o caminho de falha foi validado só na cópia temporária com stub. O marcador seguro e a saída 23 foram registrados no log temporário; o hook copiado retornou 0. Hook real não executado; log real intacto.
- Verificação dos hooks (2026-12-01): os cinco repositórios usam `D:\APPS\git\.githooks\post-commit`; as chamadas já incluem `powershell.exe -NoProfile -ExecutionPolicy Bypass -File`. Dry-run com `-DryRun` nos cinco projetos retornou exit 0; sem sync live ou push. Nenhuma alteração no hook foi necessária.
- Pendente/bloqueado: sincronização real não executada; permanece bloqueada pelas alterações preexistentes e não relacionadas nos working trees, pois o script sincroniza os cinco projetos sem opção de escopo individual. Nenhum marco [x] foi alterado.

## Etiquetas principais e alinhamento da GUI — 2026-11-30
- Estado desta alteração: Implementado (aguardando teste).
- Feito: cabeçalhos e células alinhados; glifos substituídos; tooltips preservam texto completo; etiqueta principal e até duas secundárias com prioridade/filtro atualizados.
- Relatório `report-etiquetas.txt` regenerado fora do Git em leitura somente; 193 ZIPs catalogados, 16 grupos duplicados exatos e nenhuma falha de leitura.
- Validação Rust offline: `cargo fmt -- --check`, `cargo clippy -- -D warnings`, 44 testes e build release passaram após a correção da classificação de veículos base.
- Leitura de pastas reais limitada a catálogo/relatório; nenhum arquivo de mod foi alterado e `db.json` não foi lido.
- Sync do Notion em dry-run: 8/11 (72%), sem mudanças no checklist. Sync live bloqueado por alterações preexistentes fora desta tarefa; nenhum push executado.

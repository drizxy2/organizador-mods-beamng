# Status — Organizador de MODS

**Estado do projeto: Em testes**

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
- [ ] 🤖 Correções da barra inferior e da etiqueta Biblioteca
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

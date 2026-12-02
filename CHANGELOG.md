# Changelog

## Unreleased

## 0.2.6 — 2026-12-02

### Changed
- Ao organizar por categoria, conflitos deixam intactos apenas os itens envolvidos; outros itens sem conflito podem prosseguir pela mesma prévia e confirmação.
- A prévia informa quantos itens podem ser movidos e exige `SIM` quando o lote contém conflitos, mas oferece apenas fechar se nenhum item for movível.
- O modal separa prévia e resultado, destaca status e motivos dos conflitos e apresenta contagens finais de itens movidos, conflitos ignorados e falhas.

### Validation
- Formatação, Clippy (`-D warnings`), 71 testes (1 benchmark ignorado), build release offline e `git diff --check` passaram.
- A publicação permanece prerelease até validação no jogo real; nenhum arquivo real de mods ou `db.json` foi acessado.

## 0.2.5 — 2026-12-02

### Fixed
- `Organizar por categoria` preserva o estado de cada mod: desativados continuam em `mods-desativados` e ativos continuam em `mods`, inclusive em seleções mistas.
- A prévia de conflitos informa a quantidade bloqueada e que nenhum item será movido; oculta o campo `SIM` e oferece apenas fechar, pois lote bloqueado não pode ser confirmado.
- As linhas da prévia agora separam nome/estado e origem/destino em colunas compactas, mantendo caminhos completos nos tooltips.

### Validation
- `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passou.
- `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passou.
- `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou (69 testes; 1 benchmark ignorado).
- `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou.
- Revisão manual da GUI em `--demo` e teste E2E com BeamNG real permanecem pendentes; esta publicação é uma prerelease até validação do usuário.

## 0.2.4 — 2026-12-02

### Fixed
- A inicialização da GUI não exibe mais journals concluídos como operações incompletas; o relatório somente leitura aparece apenas para operações que exigem revisão (inclusive estados desconhecidos) e pode ser fechado.
- A versão release no Windows não abre uma janela de console junto da GUI; comandos executados em terminal continuam conectados ao console pai.

### Validation
- `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passou.
- `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passou.
- `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou (67 testes; 1 benchmark ignorado).
- `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou; `--help` permaneceu visível no terminal e o executável PE usa subsystem GUI (2).
- Revisão manual da GUI em `--demo` e teste E2E com BeamNG real permanecem pendentes; esta publicação é uma prerelease até validação do usuário.

## 0.2.3 — 2026-12-02

### Changed
- A prévia de movimentação é modal, centralizada e bloqueia a lista; resume quantidade/tamanho e mostra caminhos relativos com tooltip dos caminhos completos, conflitos e erros destacados e o aviso sobre `db.json`/BeamNG.
- A confirmação digitada `SIM` fica reservada para lotes de 10 ou mais itens, conflitos e revisão de cópias extras; conflitos continuam bloqueando qualquer movimentação.
- Ações por seleção aparecem em uma barra contextual; seleção de itens visíveis foi movida para o checkbox do cabeçalho, e Ferramentas reúne revisão de duplicatas, organização por categoria e ações em lote.
- Busca, categoria e estado compartilham uma linha; os filtros adicionais ficam no menu Filtros e filtros ativos podem ser limpos individualmente por chips.
- Linhas mais compactas, etiqueta de estado clicável que abre a prévia e categoria/subpasta reunidas em uma coluna.

### Validation
- `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passou.
- `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passou.
- `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou (66 testes; 1 benchmark da biblioteca ignorado).
- `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passou.
- Revisão manual da GUI em `--demo` e teste E2E com BeamNG real permanecem pendentes; esta publicação será uma prerelease até validação do usuário.

## 0.2.1-rc.2 — 2026-12-02

### Changed
- A GUI Rust executa a pré-validação e a movimentação em segundo plano, com progresso por fase/arquivo, bytes do item atual, cancelamento cooperativo em cópias por blocos de 1 MiB e resultados individuais.
- Fechar a janela durante uma movimentação agora exige uma escolha explícita; o cancelamento aguarda o worker terminar e expor o resultado, e o usuário pode manter a janela aberta.
- O estado do BeamNG é verificado antes da validação e antes de cada arquivo; se o jogo iniciar no meio do lote, os itens restantes ficam como não tentados.
- Movimentações no mesmo volume usam um primitivo sem substituição; entre volumes, usam cópia temporária exclusiva, sincronização, validação do ZIP e promoção sem substituir destinos.
- Conflitos e ZIPs inválidos na pré-validação continuam abortando o lote; falhas durante a movimentação interrompem os itens restantes sem rollback dos itens já concluídos.
- Foi adicionado um journal local externo às pastas de mods, com identificação por operação e transição por item. A inicialização apenas inspeciona journals e mostra origem, destino, temporários e presença detectada em modo somente leitura; não há retomada, limpeza automática ou apagamento da única cópia.
- A prioridade das etiquetas agora coloca Gráfico antes de Mecânica; trailers próprios podem ser identificados como Veículo. O cache de etiquetas foi invalidado para recalcular os resultados.
- `--demo-large` cria 200 ZIPs sintéticos em `%TEMP%`, incluindo dois payloads de 120 MiB e um conflito de destino previamente gerado; nenhum arquivo é removido automaticamente.
- O harness de benchmark ignora ZIPs reais e foi medido somente com fixtures sintéticas. Os resultados ficam registrados em `STATUS.md`.

### Validation
- `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passed.
- `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passed.
- `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passed (51 library tests + 13 GUI tests; 1 library benchmark ignored).
- `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passed.
- Real BeamNG.drive end-to-end testing and manual heuristic review remain pending; this is not a stable release.

## 0.2.0-rc.2 — 2026-12-01

### Fixed
- `lua/ge/extensions/` sem conteúdo próprio de veículo, mapa, UI ou gráfico agora é classificado como Biblioteca.
- Mods sem evidência suficiente recebem a etiqueta Outros em vez de uma etiqueta vazia.
- O cache de etiquetas foi invalidado para recalcular os resultados com as regras atualizadas.

### Validation
- `cargo fmt --manifest-path .\rust\beamng-mods\Cargo.toml -- --check` passed.
- `cargo clippy --offline --manifest-path .\rust\beamng-mods\Cargo.toml -- -D warnings` passed.
- `cargo test --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passed (38 library tests + 9 GUI tests).
- `cargo build --release --offline --manifest-path .\rust\beamng-mods\Cargo.toml` passed.
- Real BeamNG.drive end-to-end testing and manual heuristic review remain pending; this is not a stable release.

## 0.2.0-rc.1 — 2026-12-01

### Added
- `--report-etiquetas` now creates a text summary and a CSV with current category, heuristic labels, evidence, and review flags.
- The report flags unlabeled and ambiguous items, folder/category/label divergences, unreadable ZIPs, and confirmed exact duplicates.
- The footer action row scrolls horizontally at narrow window widths, and the group summary is height-bounded.

### Fixed
- `vehicles/common/` is no longer treated as library evidence by itself. Shared `.jbeam` parts are labeled `Mecânica`; explicit library metadata or `lua/common/` remains valid library evidence.
- ZIPs containing only shared vehicle parts are categorized as `Pecas e upgrades`, not as complete vehicles.

### Validation
- Rust formatting, Clippy, unit tests, release build, and the disposable fixture checks are recorded in `STATUS.md`.
- The release remains a candidate; real BeamNG.drive end-to-end testing and heuristic review are pending.

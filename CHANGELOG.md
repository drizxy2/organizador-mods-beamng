# Changelog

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

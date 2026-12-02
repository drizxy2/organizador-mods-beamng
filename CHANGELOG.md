# Changelog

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

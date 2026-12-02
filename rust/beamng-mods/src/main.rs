#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use beamng_mods::{
    candidate_mods_paths, canonical_what_changes, create_zip, default_journal_directory,
    destination_path, duplicate_groups, execute_moves_with_progress_and_journal, find_conflicts,
    inspect_info_json_keys, inspect_journals, inspect_mod_with_metrics, inspect_mod_with_source,
    inspect_mod_with_thumbnail, inspect_mod_with_thumbnail_and_metrics,
    matches_what_changes_filter, validate_disabled_path, JournalInspection, ModItem, ModState,
    MoveBatchResult, MoveOutcome, MoveProgress, SourceState, CATEGORIES, MANAGED_FOLDERS,
    WHAT_CHANGES_TAGS,
};
use eframe::egui;
use egui::{Color32, RichText, TextureHandle};
use rayon::prelude::*;
use rayon::ThreadPoolBuilder;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const STATE_REVIEW: Color32 = Color32::from_rgb(180, 83, 9);
const STATE_IGNORED: Color32 = Color32::from_rgb(185, 28, 28);
const APP_BACKGROUND: Color32 = Color32::from_rgb(30, 37, 43);
const TABLE_HEADER_BACKGROUND: Color32 = Color32::from_rgb(23, 29, 34);
const TABLE_ROW_ODD: Color32 = Color32::from_rgb(35, 43, 50);
const TABLE_ROW_EVEN: Color32 = Color32::from_rgb(41, 50, 58);
const TABLE_ROW_SELECTED: Color32 = Color32::from_rgb(48, 65, 78);
const FIELD_BACKGROUND: Color32 = Color32::from_rgb(20, 25, 29);
const CONTROL_BORDER: Color32 = Color32::from_rgb(56, 66, 75);
const PRIMARY_TEXT: Color32 = Color32::from_rgb(226, 232, 240);
const MUTED_TEXT: Color32 = Color32::from_rgb(148, 163, 184);
const FOOTER_BACKGROUND: Color32 = Color32::from_rgb(220, 226, 231);
const FOOTER_TEXT: Color32 = Color32::from_rgb(30, 37, 43);
const DUPLICATE_ACCENT: Color32 = Color32::from_rgb(245, 158, 11);
const ACTION_BLUE: Color32 = Color32::from_rgb(33, 150, 243);
const ACTION_GREEN: Color32 = Color32::from_rgb(76, 175, 80);
const ACTION_CORAL: Color32 = Color32::from_rgb(229, 115, 115);
const ACTION_SLATE: Color32 = Color32::from_rgb(84, 110, 122);
const ACTION_SECONDARY: Color32 = Color32::from_rgb(241, 245, 249);
const PREVIEW_READY: Color32 = Color32::from_rgb(134, 239, 172);
const PREVIEW_CONFLICT: Color32 = Color32::from_rgb(253, 186, 116);
const PREVIEW_FAILURE: Color32 = Color32::from_rgb(252, 165, 165);
const PREVIEW_NEUTRAL: Color32 = Color32::from_rgb(203, 213, 225);
const PLACEHOLDER_BACKGROUND: Color32 = Color32::from_rgb(226, 232, 240);
const MAX_THUMBNAIL_MEMORY_BYTES: usize = 32 * 1024 * 1024;
const MAX_PENDING_THUMBNAIL_BYTES: usize = 64 * 1024 * 1024;
const MAX_SCAN_EVENTS_PER_FRAME: usize = 32;
const WHAT_CHANGES_CACHE_VERSION: u64 = 4;

fn apply_dark_theme(context: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(PRIMARY_TEXT);
    visuals.panel_fill = APP_BACKGROUND;
    visuals.window_fill = APP_BACKGROUND;
    visuals.extreme_bg_color = FIELD_BACKGROUND;
    visuals.faint_bg_color = TABLE_ROW_ODD;
    visuals.selection.bg_fill = Color32::from_rgb(48, 83, 112);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, PRIMARY_TEXT);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, CONTROL_BORDER);
    visuals.widgets.noninteractive.bg_fill = TABLE_ROW_ODD;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, CONTROL_BORDER);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, PRIMARY_TEXT);
    visuals.widgets.inactive.bg_fill = FIELD_BACKGROUND;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, CONTROL_BORDER);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, PRIMARY_TEXT);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(56, 66, 75);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, MUTED_TEXT);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.bg_fill = Color32::from_rgb(48, 83, 112);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACTION_BLUE);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.open.bg_fill = TABLE_HEADER_BACKGROUND;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, CONTROL_BORDER);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, PRIMARY_TEXT);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.rounding = egui::Rounding::same(4.0_f32);
    }
    context.set_visuals(visuals);
}

fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    fill: Color32,
    text: Color32,
    border: Color32,
) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).color(text))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0_f32, border)),
    )
}

fn footer_action_row(
    ui: &mut egui::Ui,
    add_content: impl FnOnce(&mut egui::Ui),
) -> (egui::Rect, egui::Vec2) {
    let output = egui::ScrollArea::horizontal()
        .id_salt("footer-actions")
        .auto_shrink([false, true])
        .show(ui, |ui| ui.horizontal(add_content));
    (output.inner_rect, output.content_size)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortColumn {
    Title,
    Author,
    Version,
    Category,
    WhatChanges,
    State,
    Size,
}

fn dump_tag_report(args: &Args) -> Result<(), String> {
    let active = args
        .mods_path
        .as_ref()
        .ok_or("--dump-tags requer --mods-path CAMINHO.")?;
    if !active.is_dir() {
        return Err(format!(
            "A pasta de mods informada nao existe ou nao esta acessivel: {}",
            active.display()
        ));
    }
    let default_disabled = active
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("mods-desativados");
    let disabled = args.disabled_path.as_ref().unwrap_or(&default_disabled);
    let disabled = validate_disabled_path(active, disabled)?;
    let (candidates, errors) = collect_zip_candidates(active, &disabled);
    for error in errors {
        println!("{}", serde_json::json!({"type": "error", "error": error}));
    }
    for candidate in candidates {
        match inspect_mod_with_source(&candidate.path, candidate.source_state) {
            Ok(item) => println!(
                "{}",
                serde_json::json!({
                    "type": "mod",
                    "name": item.name,
                    "path": item.path.display().to_string(),
                    "state": item.state.label(),
                    "size_bytes": item.size_bytes,
                    "what_changes": item.what_changes,
                })
            ),
            Err(error) => println!(
                "{}",
                serde_json::json!({
                    "type": "mod",
                    "name": candidate.path.file_name().unwrap_or_default().to_string_lossy(),
                    "path": candidate.path.display().to_string(),
                    "error": error,
                })
            ),
        }
    }
    Ok(())
}

#[derive(Clone)]
struct ReportCandidate {
    path: PathBuf,
    current_subfolder: String,
    source_state: SourceState,
}

struct ReportEntry {
    path: PathBuf,
    name: String,
    current_subfolder: String,
    size_bytes: u64,
    item: Option<ModItem>,
    error: Option<String>,
}

fn collect_recursive_zip_candidates(
    active: &Path,
    disabled: &Path,
) -> Result<Vec<ReportCandidate>, String> {
    let mut candidates = Vec::new();
    for (root, tree_label, source_state) in [
        (active, "Ativa", SourceState::Active),
        (disabled, "Desativados", SourceState::Disabled),
    ] {
        if !root.is_dir() {
            continue;
        }
        let mut pending = vec![root.to_path_buf()];
        while let Some(directory) = pending.pop() {
            let entries = std::fs::read_dir(&directory).map_err(|error| {
                format!("Nao foi possivel listar '{}': {error}", directory.display())
            })?;
            for entry in entries {
                let entry = entry.map_err(|error| {
                    format!(
                        "Nao foi possivel ler uma entrada em '{}': {error}",
                        directory.display()
                    )
                })?;
                let file_type = entry.file_type().map_err(|error| {
                    format!(
                        "Nao foi possivel verificar '{}': {error}",
                        entry.path().display()
                    )
                })?;
                let path = entry.path();
                if file_type.is_dir() {
                    pending.push(path);
                } else if file_type.is_file()
                    && path
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
                {
                    let relative_parent = path
                        .parent()
                        .and_then(|parent| parent.strip_prefix(root).ok())
                        .filter(|relative| !relative.as_os_str().is_empty())
                        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|| "Raiz".to_owned());
                    candidates.push(ReportCandidate {
                        path,
                        current_subfolder: format!("{tree_label}/{relative_parent}"),
                        source_state,
                    });
                }
            }
        }
    }
    candidates.sort_by_key(|candidate| candidate.path.to_string_lossy().to_lowercase());
    Ok(candidates)
}

fn inspect_report_candidates(candidates: Vec<ReportCandidate>) -> Vec<ReportEntry> {
    candidates
        .into_iter()
        .map(|candidate| {
            let name = candidate
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let size_bytes = std::fs::metadata(&candidate.path)
                .map(|metadata| metadata.len())
                .unwrap_or_default();
            match inspect_mod_with_source(&candidate.path, candidate.source_state) {
                Ok(mut item) => {
                    item.subfolder = Some(candidate.current_subfolder.clone());
                    ReportEntry {
                        path: candidate.path,
                        name,
                        current_subfolder: candidate.current_subfolder,
                        size_bytes,
                        item: Some(item),
                        error: None,
                    }
                }
                Err(error) => ReportEntry {
                    path: candidate.path,
                    name,
                    current_subfolder: candidate.current_subfolder,
                    size_bytes,
                    item: None,
                    error: Some(format!("ZIP ilegivel: {error}")),
                },
            }
        })
        .collect()
}

fn report_cell(value: &str) -> String {
    value
        .chars()
        .map(|character| match character {
            '\r' | '\n' | '\t' => ' ',
            '|' => '/',
            character if character.is_control() => ' ',
            character => character,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn report_reason(entry: &ReportEntry) -> String {
    if let Some(error) = &entry.error {
        return report_cell(error);
    }
    let Some(item) = &entry.item else {
        return "ZIP nao inspecionado.".to_owned();
    };
    let mut reasons = item.what_changes_evidence.clone();
    if !item.recognized {
        reasons.push(format!("estrutura nao reconhecida: {}", item.evidence));
    }
    if item.what_changes.is_empty() {
        reasons.push("nenhuma etiqueta automatica reconhecida".to_owned());
    }
    if !item.evidence.is_empty() {
        reasons.push(format!("categoria: {}", item.evidence));
    }
    if let Some(folder) = report_folder_category(entry) {
        if folder != item.category {
            reasons.push(format!(
                "pasta '{}' diverge da categoria heuristica '{}'",
                folder, item.category
            ));
        }
        let expected = expected_tags_for_category(folder);
        if !expected.is_empty()
            && !expected
                .iter()
                .any(|tag| item.what_changes.iter().any(|label| label == tag))
        {
            reasons.push(format!(
                "pasta '{}' normalmente sugere etiqueta {}",
                folder,
                expected.join("/")
            ));
        }
    }
    let expected = expected_tags_for_category(&item.category);
    if !expected.is_empty()
        && !expected
            .iter()
            .any(|tag| item.what_changes.iter().any(|label| label == tag))
    {
        reasons.push(format!(
            "categoria '{}' diverge das etiquetas calculadas",
            item.category
        ));
    }
    if reasons.is_empty() {
        reasons.push("sem tags info.json ou caminhos classificaveis".to_owned());
    }
    report_cell(&reasons.join("; "))
}

fn report_folder_category(entry: &ReportEntry) -> Option<&'static str> {
    let folder = entry.current_subfolder.rsplit('/').next()?;
    MANAGED_FOLDERS
        .iter()
        .copied()
        .find(|category| *category == folder)
}

fn expected_tags_for_category(category: &str) -> &'static [&'static str] {
    match category {
        "Veiculos completos" => &["Veículo"],
        "Configs e carrocerias" => &["Veículo", "Mecânica"],
        "Pecas e upgrades" => &["Mecânica"],
        "Mapas" => &["Mapa"],
        "Graficos" | "Mods de graficos" => &["Gráfico"],
        "Sons" => &["Som"],
        "UI-HUD" => &["UI"],
        "Mecanica-gameplay" => &["Mecânica"],
        _ => &[],
    }
}

fn report_flags(entry: &ReportEntry, is_duplicate: bool) -> Vec<&'static str> {
    let mut flags = Vec::new();
    let Some(item) = &entry.item else {
        flags.push("ZIP ilegível");
        return flags;
    };
    if item.what_changes.is_empty() {
        flags.push("sem etiqueta");
    }
    if item.what_changes.len() >= 3 {
        flags.push("ambíguo (3+ etiquetas)");
    }
    if let Some(folder) = report_folder_category(entry) {
        if folder != item.category {
            flags.push("divergência pasta/categoria");
        }
        let expected = expected_tags_for_category(folder);
        if !expected.is_empty()
            && !expected
                .iter()
                .any(|tag| item.what_changes.iter().any(|label| label == tag))
        {
            flags.push("divergência pasta/etiqueta");
        }
    }
    let expected = expected_tags_for_category(&item.category);
    if !expected.is_empty()
        && !expected
            .iter()
            .any(|tag| item.what_changes.iter().any(|label| label == tag))
    {
        flags.push("divergência categoria/etiqueta");
    }
    if is_duplicate {
        flags.push("duplicado exato");
    }
    flags
}

fn csv_cell(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn render_tag_csv(entries: &[ReportEntry], duplicate_paths: &HashSet<PathBuf>) -> String {
    let mut csv = String::from(
        "\"arquivo_zip\",\"pasta_atual\",\"categoria_atual\",\"etiquetas_heuristicas\",\"motivo\",\"sinalizadores\"\n",
    );
    for entry in entries {
        let category = entry
            .item
            .as_ref()
            .map(|item| item.category.as_str())
            .unwrap_or("—");
        let labels = entry
            .item
            .as_ref()
            .map(|item| item.what_changes.join("; "))
            .unwrap_or_default();
        let flags = report_flags(entry, duplicate_paths.contains(&entry.path)).join("; ");
        let reason = report_reason(entry);
        let row = [
            entry.name.as_str(),
            entry.current_subfolder.as_str(),
            category,
            labels.as_str(),
            reason.as_str(),
            flags.as_str(),
        ];
        csv.push_str(
            &row.iter()
                .map(|value| csv_cell(value))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push('\n');
    }
    csv
}

fn render_tag_report(entries: &[ReportEntry]) -> String {
    let mut report = String::new();
    report.push_str("Relatorio de etiquetas BeamNG.drive\n");
    report.push_str("Somente leitura; os ZIPs nao foram extraidos nem executados.\n\n");
    let inspected_count = entries.iter().filter(|entry| entry.item.is_some()).count();
    let unlabelled_count = entries
        .iter()
        .filter(|entry| {
            entry
                .item
                .as_ref()
                .is_none_or(|item| item.what_changes.is_empty())
        })
        .count();
    let ambiguous_count = entries
        .iter()
        .filter(|entry| {
            entry
                .item
                .as_ref()
                .is_some_and(|item| item.what_changes.len() >= 3)
        })
        .count();
    let duplicate_groups = duplicate_groups(
        &entries
            .iter()
            .filter_map(|entry| entry.item.clone())
            .collect::<Vec<_>>(),
    );
    let duplicate_paths: HashSet<_> = duplicate_groups.iter().flatten().cloned().collect();
    let folder_divergence_count = entries
        .iter()
        .filter(|entry| {
            report_flags(entry, duplicate_paths.contains(&entry.path))
                .iter()
                .any(|flag| {
                    flag.starts_with("divergência pasta/") || flag == &"divergência pasta/categoria"
                })
        })
        .count();
    report.push_str(&format!(
        "RESUMO\nZIPs: {} | inspecionados: {} | ilegiveis: {} | sem etiqueta: {} | ambiguos (3+ etiquetas): {} | divergencias pasta/categoria/etiqueta: {} | grupos duplicados exatos: {} | arquivos duplicados: {}\n\n",
        entries.len(),
        inspected_count,
        entries.len().saturating_sub(inspected_count),
        unlabelled_count,
        ambiguous_count,
        folder_divergence_count,
        duplicate_groups.len(),
        duplicate_paths.len()
    ));
    report.push_str("ARQUIVOS\n");
    report.push_str("arquivo.zip | pasta atual | categoria atual | etiquetas heuristicas | motivo | sinalizadores\n");
    for entry in entries {
        let category = entry
            .item
            .as_ref()
            .map(|item| item.category.as_str())
            .unwrap_or("—");
        let labels = entry
            .item
            .as_ref()
            .map(|item| item.what_changes.join(", "))
            .filter(|labels| !labels.is_empty())
            .unwrap_or_else(|| "Sem etiquetas".to_owned());
        let flags = report_flags(entry, duplicate_paths.contains(&entry.path)).join(", ");
        report.push_str(&format!(
            "{} | {} | {} | {} | {} | {}\n",
            report_cell(&entry.name),
            report_cell(&entry.current_subfolder),
            report_cell(category),
            report_cell(&labels),
            report_reason(entry),
            report_cell(&flags)
        ));
    }

    report.push_str("\nCONTAGENS POR ETIQUETA\n");
    let mut counts: BTreeMap<&str, usize> =
        WHAT_CHANGES_TAGS.iter().map(|label| (*label, 0)).collect();
    for item in entries.iter().filter_map(|entry| entry.item.as_ref()) {
        for label in &item.what_changes {
            *counts.entry(label).or_default() += 1;
        }
    }
    for (label, count) in counts {
        report.push_str(&format!("{label}: {count}\n"));
    }

    report.push_str("\nSEM ETIQUETAS\n");
    let unlabelled: Vec<_> = entries
        .iter()
        .filter(|entry| {
            entry
                .item
                .as_ref()
                .is_none_or(|item| item.what_changes.is_empty())
        })
        .collect();
    if unlabelled.is_empty() {
        report.push_str("Nenhum.\n");
    } else {
        for entry in unlabelled {
            report.push_str(&format!(
                "{} | {} | {}\n",
                report_cell(&entry.name),
                report_cell(&entry.current_subfolder),
                report_reason(entry)
            ));
        }
    }

    report.push_str("\nTRES OU MAIS ETIQUETAS\n");
    let many_labels: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            entry
                .item
                .as_ref()
                .filter(|item| item.what_changes.len() >= 3)
                .map(|item| (entry, item))
        })
        .collect();
    if many_labels.is_empty() {
        report.push_str("Nenhum.\n");
    } else {
        for (entry, item) in many_labels {
            report.push_str(&format!(
                "{} | {} | {} | {}\n",
                report_cell(&entry.name),
                report_cell(&entry.current_subfolder),
                report_cell(&item.what_changes.join(", ")),
                report_reason(entry)
            ));
        }
    }

    report.push_str("\nDUPLICADOS EXATOS\n");
    if duplicate_groups.is_empty() {
        report.push_str("Nenhum.\n");
    } else {
        for group in duplicate_groups {
            let group_entries: Vec<_> = group
                .iter()
                .filter_map(|path| entries.iter().find(|entry| &entry.path == path))
                .collect();
            if let Some(first) = group_entries.first() {
                report.push_str(&format!(
                    "{} ({} bytes): {}\n",
                    report_cell(&first.name),
                    first.size_bytes,
                    group_entries
                        .iter()
                        .map(|entry| report_cell(&entry.current_subfolder))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
        report.push_str("Grupos confirmados por nome, tamanho, hash e comparacao dos bytes.\n");
    }
    report
}

fn output_is_outside_tree(output: &Path, tree: &Path) -> Result<bool, String> {
    let output_parent = output
        .parent()
        .ok_or_else(|| "Caminho do relatorio sem pasta pai.".to_owned())?
        .canonicalize()
        .map_err(|error| format!("Nao foi possivel resolver a pasta do relatorio: {error}"))?;
    let output_path = output_parent.join(
        output
            .file_name()
            .ok_or_else(|| "Caminho do relatorio sem nome de arquivo.".to_owned())?,
    );
    let tree_path = tree
        .canonicalize()
        .map_err(|error| format!("Nao foi possivel resolver '{}': {error}", tree.display()))?;
    let output_text = output_path.to_string_lossy().to_lowercase();
    let tree_text = tree_path.to_string_lossy().to_lowercase();
    let prefix = format!("{}{}", tree_text.trim_end_matches('\\'), '\\');
    Ok(output_text != tree_text && !output_text.starts_with(&prefix))
}

fn write_recursive_tag_report(args: &Args) -> Result<(), String> {
    let active = args
        .mods_path
        .as_ref()
        .ok_or("--report-etiquetas requer --mods-path CAMINHO.")?;
    if !active.is_dir() {
        return Err(format!("Pasta ativa invalida: {}", active.display()));
    }
    let default_disabled = active
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("mods-desativados");
    let disabled = args.disabled_path.as_ref().unwrap_or(&default_disabled);
    let disabled = validate_disabled_path(active, disabled)?;
    if disabled.exists() && !disabled.is_dir() {
        return Err(format!(
            "A pasta de desativados nao e um diretorio: {}",
            disabled.display()
        ));
    }
    let output = std::env::current_dir()
        .map_err(|error| error.to_string())?
        .join("report-etiquetas.txt");
    let csv_output = output.with_extension("csv");
    if !output_is_outside_tree(&output, active)? {
        return Err("O relatorio nao pode ser escrito dentro da pasta ativa.".to_owned());
    }
    if !output_is_outside_tree(&csv_output, active)? {
        return Err("O CSV nao pode ser escrito dentro da pasta ativa.".to_owned());
    }
    if disabled.is_dir() && !output_is_outside_tree(&output, &disabled)? {
        return Err("O relatorio nao pode ser escrito dentro de mods-desativados.".to_owned());
    }
    if disabled.is_dir() && !output_is_outside_tree(&csv_output, &disabled)? {
        return Err("O CSV nao pode ser escrito dentro de mods-desativados.".to_owned());
    }
    if output.exists() || csv_output.exists() {
        return Err(
            "Os arquivos report-etiquetas.txt/CSV ja existem; nenhum foi sobrescrito.".to_owned(),
        );
    }
    let candidates = collect_recursive_zip_candidates(active, &disabled)?;
    let entries = inspect_report_candidates(candidates);
    let report = render_tag_report(&entries);
    let duplicate_groups = duplicate_groups(
        &entries
            .iter()
            .filter_map(|entry| entry.item.clone())
            .collect::<Vec<_>>(),
    );
    let duplicate_paths: HashSet<_> = duplicate_groups.iter().flatten().cloned().collect();
    let csv = render_tag_csv(&entries, &duplicate_paths);
    let mut output_file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)
        .map_err(|error| format!("Nao foi possivel criar '{}': {error}", output.display()))?;
    output_file
        .write_all(report.as_bytes())
        .map_err(|error| format!("Nao foi possivel escrever '{}': {error}", output.display()))?;
    let mut csv_file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&csv_output)
        .map_err(|error| format!("Nao foi possivel criar '{}': {error}", csv_output.display()))?;
    csv_file.write_all(csv.as_bytes()).map_err(|error| {
        format!(
            "Nao foi possivel escrever '{}': {error}",
            csv_output.display()
        )
    })?;
    println!(
        "Relatorio e CSV criados em: {} ({} ZIPs)",
        output.display(),
        entries.len()
    );
    Ok(())
}

fn main() -> eframe::Result<()> {
    attach_parent_console();
    let timing_started = Instant::now();
    let mut args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    if args.report_etiquetas {
        if args.demo || args.large_demo || args.what_if || args.dump_keys || args.dump_tags {
            eprintln!("--report-etiquetas nao pode ser combinado com outros modos de leitura.");
            std::process::exit(2);
        }
        if let Err(error) = write_recursive_tag_report(&args) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.demo && args.large_demo {
        eprintln!("Use apenas um modo de demonstração: --demo ou --demo-large.");
        std::process::exit(2);
    }
    if args.demo || args.large_demo {
        let prepare = if args.large_demo {
            prepare_large_demo(&mut args)
        } else {
            prepare_demo(&mut args)
        };
        if let Err(error) = prepare {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
    if args.dump_keys {
        if let Err(error) = dump_info_json_keys(&args) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.dump_tags {
        if let Err(message) = dump_tag_report(&args) {
            eprintln!("{message}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let window_title = if args.demo {
        "Gerenciador de mods do BeamNG.drive — DEMO temporária"
    } else {
        "Gerenciador de mods do BeamNG.drive"
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(window_title)
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([1000.0, 640.0]),
        ..Default::default()
    };
    if args.timing {
        eprintln!(
            "[timing] run_native_call_us={}",
            timing_started.elapsed().as_micros()
        );
    }
    eframe::run_native(
        window_title,
        options,
        Box::new(move |creation_context| {
            Ok(Box::new(ManagerApp::new(
                creation_context,
                args,
                timing_started,
            )))
        }),
    )
}

#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }

    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn attach_parent_console() {}

#[derive(Default)]
struct Args {
    mods_path: Option<PathBuf>,
    disabled_path: Option<PathBuf>,
    what_if: bool,
    timing: bool,
    dump_keys: bool,
    dump_tags: bool,
    report_etiquetas: bool,
    demo: bool,
    large_demo: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let input: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < input.len() {
        let argument = input[index].as_str();
        index += 1;
        match argument {
            "--mods-path" => {
                args.mods_path = Some(PathBuf::from(
                    input
                        .get(index)
                        .ok_or("--mods-path requer um caminho.")?
                        .as_str(),
                ));
                index += 1;
            }
            "--disabled-path" => {
                args.disabled_path = Some(PathBuf::from(
                    input
                        .get(index)
                        .ok_or("--disabled-path requer um caminho.")?
                        .as_str(),
                ));
                index += 1;
            }
            "--what-if" => args.what_if = true,
            "--timing" => args.timing = true,
            "--dump-keys" => args.dump_keys = true,
            "--dump-tags" => args.dump_tags = true,
            "--report-etiquetas" => args.report_etiquetas = true,
            "--demo" => args.demo = true,
            "--demo-large" => args.large_demo = true,
            "-h" | "--help" => {
                println!(
                    "Uso: beamng-mods [--mods-path CAMINHO] [--disabled-path CAMINHO] [--what-if] [--timing] [--dump-keys] [--dump-tags] [--report-etiquetas] [--demo | --demo-large]"
                );
                std::process::exit(0);
            }
            unknown => return Err(format!("Argumento desconhecido: {unknown}")),
        }
    }
    Ok(args)
}

fn prepare_demo(args: &mut Args) -> Result<(), String> {
    validate_demo_args(args)?;
    let root = new_demo_root("beamng-mods-demo")?;
    prepare_demo_at(args, &root, create_demo_fixtures(&root)?)
}

fn prepare_large_demo(args: &mut Args) -> Result<(), String> {
    validate_demo_args(args)?;
    let root = new_demo_root("beamng-mods-large-demo")?;
    let (mods, disabled) = create_large_demo_fixtures(&root)?;
    args.large_demo = false;
    args.demo = true;
    prepare_demo_at(args, &root, (mods, disabled))
}

fn validate_demo_args(args: &Args) -> Result<(), String> {
    if args.mods_path.is_some() || args.disabled_path.is_some() {
        return Err(
            "O modo de demonstração nao pode ser combinado com --mods-path ou --disabled-path."
                .to_owned(),
        );
    }
    Ok(())
}

fn new_demo_root(prefix: &str) -> Result<PathBuf, String> {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let root = std::env::temp_dir().join(format!("{prefix}-{}-{timestamp}", std::process::id()));
    std::fs::create_dir(&root)
        .map_err(|error| format!("Nao foi possivel criar uma raiz temporaria nova: {error}"))?;
    Ok(root)
}

fn prepare_demo_at(
    args: &mut Args,
    root: &Path,
    fixtures: (PathBuf, PathBuf),
) -> Result<(), String> {
    let (mods, disabled) = fixtures;
    std::env::set_var("LOCALAPPDATA", root.join("appdata"));
    args.mods_path = Some(mods);
    args.disabled_path = Some(disabled);
    eprintln!(
        "[demo] Apenas ZIPs sinteticos em pasta temporaria: {}",
        root.display()
    );
    eprintln!("[demo] Nenhum arquivo sera removido automaticamente.");
    Ok(())
}

#[derive(Clone, Debug)]
struct LargeDemoSpec {
    name: String,
    entry_path: String,
    payload_bytes: u64,
    disabled: bool,
}

fn large_demo_specs(
    large_payload_bytes: u64,
    small_payload_base: u64,
    small_payload_step: u64,
) -> Vec<LargeDemoSpec> {
    let mut specs = Vec::with_capacity(200);
    for index in 0..196 {
        specs.push(LargeDemoSpec {
            name: format!("large-demo-{index:03}.zip"),
            entry_path: format!("vehicles/demo-{index:03}/main.dae"),
            payload_bytes: small_payload_base + (index as u64 % 7) * small_payload_step,
            disabled: index % 2 == 1,
        });
    }
    specs.push(LargeDemoSpec {
        name: "large-demo-196.zip".to_owned(),
        entry_path: "vehicles/demo-large-a/main.dae".to_owned(),
        payload_bytes: large_payload_bytes,
        disabled: false,
    });
    specs.push(LargeDemoSpec {
        name: "large-demo-197.zip".to_owned(),
        entry_path: "vehicles/demo-large-b/main.dae".to_owned(),
        payload_bytes: large_payload_bytes,
        disabled: true,
    });
    for disabled in [false, true] {
        specs.push(LargeDemoSpec {
            name: "demo-conflict.zip".to_owned(),
            entry_path: "vehicles/demo-conflict/main.dae".to_owned(),
            payload_bytes: small_payload_base,
            disabled,
        });
    }
    specs
}

fn create_large_demo_fixtures(root: &Path) -> Result<(PathBuf, PathBuf), String> {
    create_large_demo_fixtures_with_sizes(root, 120 * 1024 * 1024, 64 * 1024, 16 * 1024)
}

fn create_large_demo_fixtures_with_sizes(
    root: &Path,
    large_payload_bytes: u64,
    small_payload_base: u64,
    small_payload_step: u64,
) -> Result<(PathBuf, PathBuf), String> {
    let mods = root.join("mods");
    let disabled = root.join("mods-desativados");
    std::fs::create_dir_all(&mods).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&disabled).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(root.join("appdata")).map_err(|error| error.to_string())?;
    for spec in large_demo_specs(large_payload_bytes, small_payload_base, small_payload_step) {
        let directory = if spec.disabled { &disabled } else { &mods };
        write_synthetic_demo_zip(&directory.join(&spec.name), &spec)?;
    }
    Ok((mods, disabled))
}

fn write_synthetic_demo_zip(path: &Path, spec: &LargeDemoSpec) -> Result<(), String> {
    let file = File::create(path).map_err(|error| error.to_string())?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer
        .start_file(&spec.entry_path, options)
        .map_err(|error| error.to_string())?;
    let mut remaining = spec.payload_bytes;
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut state = spec
        .name
        .bytes()
        .fold(0x9e3779b97f4a7c15_u64, |state, byte| {
            state.rotate_left(7) ^ u64::from(byte)
        });
    while remaining > 0 {
        let count = remaining.min(buffer.len() as u64) as usize;
        for byte in &mut buffer[..count] {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = state as u8;
        }
        writer
            .write_all(&buffer[..count])
            .map_err(|error| error.to_string())?;
        remaining -= count as u64;
    }
    writer.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn create_demo_fixtures(root: &Path) -> Result<(PathBuf, PathBuf), String> {
    let mods = root.join("mods");
    let disabled = root.join("mods-desativados");
    std::fs::create_dir_all(mods.join("Graficos")).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(mods.join("Veiculos completos")).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&disabled).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(root.join("appdata")).map_err(|error| error.to_string())?;

    let duplicate_source = root.join("duplicate-source.zip");
    create_zip(
        &duplicate_source,
        &[(
            "mod_info/demo/info.json",
            br#"{"title":"Duplicado de demonstracao","tags":["UI"]}"#,
        )],
    )?;
    std::fs::copy(
        &duplicate_source,
        mods.join("Graficos").join("duplicate.zip"),
    )
    .map_err(|error| error.to_string())?;
    std::fs::copy(
        &duplicate_source,
        mods.join("Veiculos completos").join("duplicate.zip"),
    )
    .map_err(|error| error.to_string())?;

    create_zip(
        &mods.join("demo-library.zip"),
        &[(
            "mod_info/library/info.json",
            br#"{"title":"Demo Library","tags":["Biblioteca"]}"#,
        )],
    )?;
    create_zip(
        &mods.join("dependent-mod.zip"),
        &[(
            "mod_info/dependent/info.json",
            br#"{"title":"Dependent Demo Mod","dependencies":["Demo Library"]}"#,
        )],
    )?;
    create_zip(
        &mods.join("ui-demo.zip"),
        &[
            (
                "mod_info/ui/info.json",
                br#"{"title":"Demo UI","tags":["UI"]}"#,
            ),
            ("ui/modules/demo.js", b"synthetic demo only"),
        ],
    )?;
    create_zip(
        &mods.join("path-tags-demo.zip"),
        &[
            ("vehicles/demo/main.dae", b""),
            ("vehicles/common/shared.jbeam", b""),
            ("levels/demo/main.level.json", b""),
            ("ui/modules/demo.js", b""),
            ("art/demo/materials.json", b""),
            ("art/sound/demo.ogg", b""),
            ("lua/vehicle/extensions/demo.lua", b""),
        ],
    )?;
    Ok((mods, disabled))
}

fn dump_info_json_keys(args: &Args) -> Result<(), String> {
    let active = args
        .mods_path
        .as_ref()
        .ok_or("--dump-keys requer --mods-path CAMINHO.")?;
    if !active.is_dir() {
        return Err(format!(
            "A pasta de mods informada nao existe ou nao esta acessivel: {}",
            active.display()
        ));
    }
    let default_disabled = active
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("mods-desativados");
    let disabled = args.disabled_path.as_ref().unwrap_or(&default_disabled);
    let disabled = validate_disabled_path(active, disabled)?;
    let (candidates, errors) = collect_zip_candidates(active, &disabled);
    for error in errors {
        println!(
            "{}",
            serde_json::json!({
                "type": "error",
                "error": error,
            })
        );
    }
    for candidate in candidates {
        let record = match inspect_info_json_keys(&candidate.path) {
            Ok(archive) => serde_json::json!({
                "type": "zip",
                "zip": candidate.path.display().to_string(),
                "has_mod_info": archive.has_mod_info,
                "has_vehicle_info": archive.has_vehicle_info,
                "missing_title": !archive.has_title,
                "missing_author": !archive.has_author,
                "missing_version": !archive.has_version,
                "info_json_read": archive.files.iter().map(|file| serde_json::json!({
                    "path": file.path.as_str(),
                    "keys": &file.keys,
                    "value_types": &file.value_types,
                    "nested_version_fields": &file.nested_version_fields,
                    "parsed": file.parsed,
                })).collect::<Vec<_>>(),
            }),
            Err(error) => serde_json::json!({
                "type": "zip",
                "zip": candidate.path.display().to_string(),
                "has_mod_info": false,
                "has_vehicle_info": false,
                "missing_title": true,
                "missing_author": true,
                "missing_version": true,
                "info_json_read": [],
                "error": error,
            }),
        };
        println!("{record}");
    }
    Ok(())
}

#[derive(Clone)]
struct PlannedMove {
    item: ModItem,
    destination: PathBuf,
    status: String,
    conflict: bool,
    same_path: bool,
}

enum ScanEvent {
    Candidates(Vec<PathBuf>),
    Items(Vec<ScannedItem>),
    Thumbnail(PathBuf, Option<egui::ColorImage>),
    DetailThumbnail(PathBuf, Option<egui::ColorImage>),
    Done(ScanMetrics),
    Error(String),
}

struct ScannedItem {
    item: ModItem,
}

struct ThumbnailJob {
    path: PathBuf,
    metadata: Option<std::fs::Metadata>,
    cached: bool,
    bytes: Option<Vec<u8>>,
    reserved_bytes: usize,
}

struct ThumbnailBudget {
    pending_bytes: Mutex<usize>,
    available: std::sync::Condvar,
}

impl ThumbnailBudget {
    fn new() -> Self {
        Self {
            pending_bytes: Mutex::new(0),
            available: std::sync::Condvar::new(),
        }
    }

    fn reserve(&self, bytes: usize) -> bool {
        if bytes > MAX_PENDING_THUMBNAIL_BYTES {
            return false;
        }
        let mut pending = self.pending_bytes.lock().expect("limite de miniaturas");
        while pending.saturating_add(bytes) > MAX_PENDING_THUMBNAIL_BYTES {
            pending = self.available.wait(pending).expect("limite de miniaturas");
        }
        *pending += bytes;
        true
    }

    fn release(&self, bytes: usize) {
        let mut pending = self.pending_bytes.lock().expect("limite de miniaturas");
        *pending = pending.saturating_sub(bytes);
        self.available.notify_all();
    }
}

struct ScanMetrics {
    zip_count: usize,
    worker_count: usize,
    directory_scan_us: u128,
    catalog_scan_ms: u128,
    duration_ms: u128,
    zip_read_ms: u128,
    thumbnail_decode_work_us: u128,
    thumbnail_phase_ms: u128,
    thumbnail_cache_hits: usize,
    thumbnail_cache_misses: usize,
    bytes_read: u64,
    missing_title: usize,
    missing_author: usize,
    missing_version: usize,
    zip_durations: Vec<(u128, String)>,
}

#[derive(Clone)]
struct WhatChangesCacheEntry {
    version: u64,
    size_bytes: u64,
    modified_nanos: u128,
    tags: Vec<String>,
}

#[derive(Clone)]
struct ScanCandidate {
    path: PathBuf,
    source_state: SourceState,
    subfolder: Option<String>,
}

#[derive(Default)]
struct OperationCloseGuard {
    confirmation_pending: bool,
    close_after_operation: bool,
}

impl OperationCloseGuard {
    fn intercept_close_request(&mut self, operation_active: bool) -> bool {
        if operation_active {
            self.confirmation_pending = true;
            true
        } else {
            false
        }
    }

    fn confirm_cancel_and_close(&mut self, operation_active: bool) -> bool {
        if operation_active {
            self.close_after_operation = true;
            self.confirmation_pending = true;
            true
        } else {
            self.confirmation_pending = false;
            false
        }
    }

    fn continue_operation(&mut self) {
        self.confirmation_pending = false;
        self.close_after_operation = false;
    }

    fn finish_operation(&mut self) {
        self.close_after_operation = false;
    }
}

struct ManagerApp {
    args: Args,
    scan_context: egui::Context,
    active_directory: Option<PathBuf>,
    disabled_directory: Option<PathBuf>,
    candidates: Vec<PathBuf>,
    candidate_scan_pending: bool,
    selected_candidate: usize,
    items: Vec<ModItem>,
    selected: HashSet<PathBuf>,
    scan_receiver: Option<Receiver<ScanEvent>>,
    scan_sender: Option<mpsc::SyncSender<ScanEvent>>,
    scan_total: usize,
    scan_complete: bool,
    scan_error: Option<String>,
    search: String,
    category_filter: String,
    state_filter: String,
    subfolder_filter: String,
    what_changes_filter: String,
    include_secondary_tags: bool,
    visible_indices_cache: Vec<usize>,
    cached_search: String,
    cached_category_filter: String,
    cached_state_filter: String,
    cached_subfolder_filter: String,
    cached_what_changes_filter: String,
    cached_include_secondary_tags: bool,
    visible_cache_dirty: bool,
    sort_column: SortColumn,
    sort_ascending: bool,
    cached_sort_column: SortColumn,
    cached_sort_ascending: bool,
    column_widths: [f32; 7],
    column_resize_origin: Option<(usize, f32)>,
    duplicate_paths_cache: HashSet<PathBuf>,
    duplicate_cache_dirty: bool,
    what_changes_cache: HashMap<String, WhatChangesCacheEntry>,
    tag_overrides: HashMap<String, Vec<String>>,
    thumbnail_cache: HashMap<PathBuf, TextureHandle>,
    detail_thumbnail_cache: HashMap<PathBuf, TextureHandle>,
    detail_thumbnail_loading: HashSet<PathBuf>,
    detail_thumbnail_missing: HashSet<PathBuf>,
    thumbnail_images: HashMap<PathBuf, egui::ColorImage>,
    thumbnail_memory_bytes: usize,
    thumbnail_loading: HashSet<PathBuf>,
    thumbnail_missing: HashSet<PathBuf>,
    preview: Option<PreviewState>,
    operation_receiver: Option<Receiver<MoveWorkerEvent>>,
    operation_cancel: Option<Arc<AtomicBool>>,
    operation_progress: Option<MoveProgress>,
    operation_summary: Option<String>,
    operation_result: Option<OperationResultSummary>,
    journal_inspections: Vec<JournalInspection>,
    journal_report_open: bool,
    journal_report_error: Option<String>,
    close_guard: OperationCloseGuard,
    toast: Option<String>,
    details_open: bool,
    detail_path: Option<PathBuf>,
    timing_started: Instant,
    window_drawn_reported: bool,
    first_row_reported: bool,
}

impl ManagerApp {
    fn new(context: &eframe::CreationContext<'_>, args: Args, timing_started: Instant) -> Self {
        apply_dark_theme(&context.egui_ctx);
        let active_directory = args.mods_path.clone();
        let candidate_scan_pending = active_directory.is_none();
        let (candidate_sender, candidate_receiver) = mpsc::sync_channel(1);
        let (journal_inspections, journal_report_error) =
            match default_journal_directory() {
                Some(directory) => match inspect_journals(&directory) {
                    Ok(inspections) => (inspections, None),
                    Err(error) => (Vec::new(), Some(error)),
                },
                None => (
                    Vec::new(),
                    Some("LOCALAPPDATA/XDG_CONFIG_HOME nao esta definido; o journal nao pode ser localizado.".to_owned()),
                ),
            };
        let journal_report_open = journal_inspections_needing_attention(&journal_inspections)
            .next()
            .is_some();
        let mut app = Self {
            args,
            scan_context: context.egui_ctx.clone(),
            active_directory,
            disabled_directory: None,
            candidates: Vec::new(),
            candidate_scan_pending,
            selected_candidate: 0,
            items: Vec::new(),
            selected: HashSet::new(),
            scan_receiver: candidate_scan_pending.then_some(candidate_receiver),
            scan_sender: candidate_scan_pending.then_some(candidate_sender.clone()),
            scan_total: 0,
            scan_complete: false,
            scan_error: None,
            search: String::new(),
            category_filter: "Todas".to_owned(),
            state_filter: "Todos".to_owned(),
            subfolder_filter: "Todas".to_owned(),
            what_changes_filter: "Todas".to_owned(),
            include_secondary_tags: false,
            visible_indices_cache: Vec::new(),
            cached_search: String::new(),
            cached_category_filter: String::new(),
            cached_state_filter: String::new(),
            cached_subfolder_filter: String::new(),
            cached_what_changes_filter: String::new(),
            cached_include_secondary_tags: false,
            visible_cache_dirty: true,
            sort_column: SortColumn::Title,
            sort_ascending: true,
            cached_sort_column: SortColumn::Title,
            cached_sort_ascending: true,
            column_widths: [200.0, 88.0, 65.0, 210.0, 220.0, 90.0, 70.0],
            column_resize_origin: None,
            duplicate_paths_cache: HashSet::new(),
            duplicate_cache_dirty: true,
            what_changes_cache: load_what_changes_cache(),
            tag_overrides: load_tag_overrides(),
            thumbnail_cache: HashMap::new(),
            detail_thumbnail_cache: HashMap::new(),
            detail_thumbnail_loading: HashSet::new(),
            detail_thumbnail_missing: HashSet::new(),
            thumbnail_images: HashMap::new(),
            thumbnail_memory_bytes: 0,
            thumbnail_loading: HashSet::new(),
            thumbnail_missing: HashSet::new(),
            preview: None,
            operation_receiver: None,
            operation_cancel: None,
            operation_progress: None,
            operation_summary: None,
            operation_result: None,
            journal_inspections,
            journal_report_open,
            journal_report_error,
            close_guard: OperationCloseGuard::default(),
            toast: None,
            details_open: false,
            detail_path: None,
            timing_started,
            window_drawn_reported: false,
            first_row_reported: false,
        };
        if app.active_directory.is_some() {
            app.begin_scan();
        } else {
            let repaint_context = app.scan_context.clone();
            thread::spawn(move || {
                let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
                let candidates = candidate_mods_paths(local_app_data.as_deref());
                let _ = candidate_sender.send(ScanEvent::Candidates(candidates));
                repaint_context.request_repaint();
            });
        }
        app
    }

    fn begin_scan(&mut self) {
        let Some(active) = self.active_directory.clone() else {
            return;
        };
        self.candidate_scan_pending = false;
        if !active.is_dir() {
            self.scan_error = Some(format!(
                "A pasta informada nao existe ou nao esta acessivel: {}",
                active.display()
            ));
            self.scan_complete = true;
            return;
        }
        let default_disabled = active
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("mods-desativados");
        let requested_disabled = self
            .args
            .disabled_path
            .as_ref()
            .unwrap_or(&default_disabled);
        match validate_disabled_path(&active, requested_disabled) {
            Ok(path) => self.disabled_directory = Some(path),
            Err(error) => {
                self.scan_error = Some(error);
                self.scan_complete = true;
                return;
            }
        }
        self.items.clear();
        self.selected.clear();
        self.thumbnail_images.clear();
        self.thumbnail_memory_bytes = 0;
        self.thumbnail_loading.clear();
        self.thumbnail_cache.clear();
        self.detail_thumbnail_cache.clear();
        self.detail_thumbnail_loading.clear();
        self.detail_thumbnail_missing.clear();
        self.thumbnail_missing.clear();
        self.visible_cache_dirty = true;
        self.duplicate_cache_dirty = true;
        self.duplicate_paths_cache.clear();
        self.scan_total = 0;
        self.scan_complete = false;
        self.scan_error = None;
        let disabled = self.disabled_directory.clone().unwrap_or_default();
        let (sender, receiver) = mpsc::sync_channel(64);
        self.scan_sender = Some(sender.clone());
        self.scan_receiver = Some(receiver);
        let timing_enabled = self.args.timing;
        let thumbnail_cache_directory = thumbnail_cache_directory();
        let repaint_context = self.scan_context.clone();
        thread::spawn(move || {
            let scan_started = Instant::now();
            let directory_scan_started = Instant::now();
            let (candidates, scan_errors) = collect_zip_candidates(&active, &disabled);
            let directory_scan_us = directory_scan_started.elapsed().as_micros();
            for error in scan_errors {
                if sender.send(ScanEvent::Error(error)).is_err() {
                    return;
                }
            }
            let zip_count = candidates.len();
            let candidates = Arc::new(candidates);
            let next_candidate = AtomicUsize::new(0);
            let first_batch_sent = AtomicBool::new(false);
            let worker_count = thread::available_parallelism()
                .map(usize::from)
                .unwrap_or(1)
                .min(zip_count.max(1))
                .min(4);
            let worker_results = Mutex::new(Vec::with_capacity(worker_count));
            let pool = Arc::new(
                ThreadPoolBuilder::new()
                    .num_threads(worker_count)
                    .build()
                    .expect("pool de leitura dos mods"),
            );
            let thumbnail_pool = Arc::new(
                ThreadPoolBuilder::new()
                    .num_threads(worker_count.min(2))
                    .build()
                    .expect("pool de miniaturas"),
            );
            let (thumbnail_job_sender, thumbnail_job_receiver) =
                mpsc::sync_channel::<ThumbnailJob>(128);
            let thumbnail_budget = Arc::new(ThumbnailBudget::new());
            let thumbnail_decode_work_us = Arc::new(AtomicUsize::new(0));
            let decode_work_counter = Arc::clone(&thumbnail_decode_work_us);
            let thumbnail_events = sender.clone();
            let thumbnail_repaint = repaint_context.clone();
            let decode_cache_directory = thumbnail_cache_directory.clone();
            let decode_thumbnail_budget = Arc::clone(&thumbnail_budget);
            let thumbnail_thread = thread::spawn(move || {
                let phase_started = Instant::now();
                let thumbnail_job_receiver = Mutex::new(thumbnail_job_receiver);
                thumbnail_pool.install(|| {
                    std::iter::from_fn(|| {
                        thumbnail_job_receiver
                            .lock()
                            .expect("fila de miniaturas")
                            .recv()
                            .ok()
                    })
                    .par_bridge()
                    .for_each(|job| {
                        let image = if job.cached {
                            job.metadata.as_ref().and_then(|metadata| {
                                load_cached_thumbnail(
                                    &job.path,
                                    metadata,
                                    decode_cache_directory.as_deref(),
                                )
                            })
                        } else if let Some(bytes) = job.bytes {
                            let decode_started = Instant::now();
                            let image = thumbnail_color_image(&bytes);
                            decode_work_counter.fetch_add(
                                decode_started.elapsed().as_micros() as usize,
                                Ordering::Relaxed,
                            );
                            if let (Some(image), Some(metadata), Some(cache_directory)) = (
                                &image,
                                job.metadata.as_ref(),
                                decode_cache_directory.as_deref(),
                            ) {
                                save_cached_thumbnail(&job.path, metadata, image, cache_directory);
                            }
                            image
                        } else {
                            None
                        };
                        let _ = thumbnail_events.send(ScanEvent::Thumbnail(job.path, image));
                        decode_thumbnail_budget.release(job.reserved_bytes);
                        thumbnail_repaint.request_repaint();
                    });
                });
                (
                    decode_work_counter.load(Ordering::Relaxed) as u128,
                    phase_started.elapsed().as_millis(),
                )
            });
            pool.scope(|scope| {
                for _ in 0..worker_count {
                    let sender = sender.clone();
                    let candidates = Arc::clone(&candidates);
                    let next_candidate = &next_candidate;
                    let first_batch_sent = &first_batch_sent;
                    let repaint_context = repaint_context.clone();
                    let thumbnail_cache_directory = thumbnail_cache_directory.clone();
                    let thumbnail_budget = Arc::clone(&thumbnail_budget);
                    let thumbnail_job_sender = thumbnail_job_sender.clone();
                    let worker_results = &worker_results;
                    scope.spawn(move |_| {
                        let mut bytes_read = 0;
                        let mut zip_work_ms = 0;
                        let mut thumbnail_cache_hits = 0;
                        let mut thumbnail_cache_misses = 0;
                        let mut missing_title = 0;
                        let mut missing_author = 0;
                        let mut missing_version = 0;
                        let mut zip_durations = Vec::new();
                        let mut batch = Vec::with_capacity(50);
                        let mut last_sent = Instant::now();
                        loop {
                            let index = next_candidate.fetch_add(1, Ordering::Relaxed);
                            let Some(candidate) = candidates.get(index) else {
                                break;
                            };
                            let filename = candidate
                                .path
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let zip_started = Instant::now();
                            let metadata = std::fs::metadata(&candidate.path).ok();
                            let cache_hit = metadata.as_ref().is_some_and(|metadata| {
                                cached_thumbnail_is_valid(
                                    &candidate.path,
                                    metadata,
                                    thumbnail_cache_directory.as_deref(),
                                )
                            });
                            if cache_hit {
                                thumbnail_cache_hits += 1;
                            } else {
                                thumbnail_cache_misses += 1;
                            }
                            let (inspection, zip_bytes_read) = if cache_hit {
                                let (inspection, bytes) = if timing_enabled {
                                    inspect_mod_with_metrics(
                                        &candidate.path,
                                        candidate.source_state,
                                    )
                                } else {
                                    (
                                        inspect_mod_with_source(
                                            &candidate.path,
                                            candidate.source_state,
                                        ),
                                        0,
                                    )
                                };
                                (inspection.map(|item| (item, None)), bytes)
                            } else if timing_enabled {
                                inspect_mod_with_thumbnail_and_metrics(
                                    &candidate.path,
                                    candidate.source_state,
                                )
                            } else {
                                (
                                    inspect_mod_with_thumbnail(
                                        &candidate.path,
                                        candidate.source_state,
                                    ),
                                    0,
                                )
                            };
                            bytes_read += zip_bytes_read;
                            let zip_elapsed = zip_started.elapsed();
                            zip_work_ms += zip_elapsed.as_millis();
                            if timing_enabled {
                                zip_durations.push((zip_elapsed.as_micros(), filename.clone()));
                            }
                            let (item, extracted_thumbnail) = match inspection {
                                Ok((mut item, thumbnail)) => {
                                    item.subfolder.clone_from(&candidate.subfolder);
                                    (item, thumbnail)
                                }
                                Err(error) => (
                                    ModItem {
                                        path: candidate.path.clone(),
                                        subfolder: candidate.subfolder.clone(),
                                        name: filename.clone(),
                                        title: candidate
                                            .path
                                            .file_stem()
                                            .map(|name| name.to_string_lossy().into_owned())
                                            .unwrap_or_default(),
                                        has_title_metadata: false,
                                        author: None,
                                        version: None,
                                        tag_line: None,
                                        description: String::new(),
                                        tags: Vec::new(),
                                        what_changes: Vec::new(),
                                        what_changes_evidence: Vec::new(),
                                        dependencies: Vec::new(),
                                        resource_version: None,
                                        last_update: None,
                                        size_bytes: metadata
                                            .as_ref()
                                            .map(|metadata| metadata.len())
                                            .unwrap_or_default(),
                                        modified: None,
                                        modified_nanos: 0,
                                        zip_entries: 0,
                                        category: "-".to_owned(),
                                        state: ModState::Ignored,
                                        source_state: candidate.source_state,
                                        recognized: false,
                                        evidence: format!(
                                            "ZIP invalido ou bloqueado; nao sera movido. {error}"
                                        ),
                                    },
                                    None,
                                ),
                            };
                            missing_title += usize::from(!item.has_title_metadata);
                            missing_author += usize::from(item.author.is_none());
                            missing_version += usize::from(item.version.is_none());
                            let needs_thumbnail = item.recognized;
                            batch.push(ScannedItem { item });
                            let first_batch = first_batch_sent
                                .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
                                .is_ok();
                            if first_batch
                                || batch.len() >= 50
                                || last_sent.elapsed() >= std::time::Duration::from_millis(100)
                            {
                                if sender
                                    .send(ScanEvent::Items(std::mem::take(&mut batch)))
                                    .is_err()
                                {
                                    break;
                                }
                                repaint_context.request_repaint();
                                batch = Vec::with_capacity(50);
                                last_sent = Instant::now();
                            }
                            if needs_thumbnail {
                                let (thumbnail_bytes, reserved_bytes) = if cache_hit {
                                    (None, 0)
                                } else {
                                    match extracted_thumbnail {
                                        Some(bytes) if thumbnail_budget.reserve(bytes.len()) => {
                                            let reserved_bytes = bytes.len();
                                            (Some(bytes), reserved_bytes)
                                        }
                                        _ => (None, 0),
                                    }
                                };
                                let _ = thumbnail_job_sender.send(ThumbnailJob {
                                    path: candidate.path.clone(),
                                    metadata,
                                    cached: cache_hit,
                                    bytes: thumbnail_bytes,
                                    reserved_bytes,
                                });
                            }
                        }
                        if !batch.is_empty() && sender.send(ScanEvent::Items(batch)).is_ok() {
                            repaint_context.request_repaint();
                        }
                        let result = (
                            bytes_read,
                            zip_work_ms,
                            thumbnail_cache_hits,
                            thumbnail_cache_misses,
                            missing_title,
                            missing_author,
                            missing_version,
                            zip_durations,
                        );
                        worker_results
                            .lock()
                            .expect("resultados de leitura")
                            .push(result);
                    });
                }
            });
            let catalog_scan_ms = scan_started.elapsed().as_millis();
            drop(thumbnail_job_sender);
            let (thumbnail_decode_work_us_value, thumbnail_phase_ms) =
                thumbnail_thread.join().unwrap_or_default();
            let worker_results = worker_results.into_inner().expect("resultados de leitura");
            let mut metrics = ScanMetrics {
                zip_count,
                worker_count,
                directory_scan_us,
                catalog_scan_ms,
                duration_ms: 0,
                zip_read_ms: 0,
                thumbnail_decode_work_us: 0,
                thumbnail_phase_ms: 0,
                thumbnail_cache_hits: 0,
                thumbnail_cache_misses: 0,
                bytes_read: 0,
                missing_title: 0,
                missing_author: 0,
                missing_version: 0,
                zip_durations: Vec::new(),
            };
            for result in worker_results {
                metrics.bytes_read += result.0;
                metrics.zip_read_ms += result.1;
                metrics.thumbnail_cache_hits += result.2;
                metrics.thumbnail_cache_misses += result.3;
                metrics.missing_title += result.4;
                metrics.missing_author += result.5;
                metrics.missing_version += result.6;
                metrics.zip_durations.extend(result.7);
            }
            metrics
                .zip_durations
                .sort_by_key(|entry| std::cmp::Reverse(entry.0));
            metrics.thumbnail_decode_work_us = thumbnail_decode_work_us_value;
            metrics.thumbnail_phase_ms = thumbnail_phase_ms;
            metrics.duration_ms = scan_started.elapsed().as_millis();
            let _ = sender.send(ScanEvent::Done(metrics));
            repaint_context.request_repaint();
        });
    }

    fn receive_scan_events(&mut self, context: &egui::Context) {
        if self.scan_receiver.is_none() {
            return;
        }
        let mut start_scan = false;
        let mut processed_events = 0;
        loop {
            if processed_events == MAX_SCAN_EVENTS_PER_FRAME {
                context.request_repaint();
                break;
            }
            let event = match self
                .scan_receiver
                .as_ref()
                .expect("fila de eventos de varredura")
                .try_recv()
            {
                Ok(event) => event,
                Err(_) => break,
            };
            processed_events += 1;
            match event {
                ScanEvent::Candidates(candidates) => {
                    self.candidates = candidates;
                    self.candidate_scan_pending = false;
                    self.scan_complete = true;
                    if self.candidates.len() == 1 {
                        self.active_directory = self.candidates.first().cloned();
                        start_scan = true;
                    }
                }
                ScanEvent::Items(items) => {
                    for mut scanned in items {
                        self.apply_tag_cache(&mut scanned.item);
                        self.items.push(scanned.item);
                    }
                    self.visible_cache_dirty = true;
                    self.duplicate_cache_dirty = true;
                    if let Err(error) = save_what_changes_cache(&self.what_changes_cache) {
                        self.scan_error =
                            Some(format!("Falha ao salvar cache de etiquetas: {error}"));
                    }
                }
                ScanEvent::Thumbnail(path, thumbnail) => {
                    self.thumbnail_loading.remove(&path);
                    if let Some(thumbnail) = thumbnail {
                        let image_bytes = thumbnail.pixels.len() * 4;
                        while self.thumbnail_memory_bytes + image_bytes > MAX_THUMBNAIL_MEMORY_BYTES
                        {
                            let Some(oldest_path) = self.thumbnail_images.keys().next().cloned()
                            else {
                                break;
                            };
                            if let Some(oldest) = self.thumbnail_images.remove(&oldest_path) {
                                self.thumbnail_memory_bytes -= oldest.pixels.len() * 4;
                            }
                        }
                        if image_bytes <= MAX_THUMBNAIL_MEMORY_BYTES {
                            self.thumbnail_memory_bytes += image_bytes;
                            self.thumbnail_images.insert(path.clone(), thumbnail);
                            self.thumbnail_missing.remove(&path);
                        } else {
                            self.thumbnail_missing.insert(path);
                        }
                    } else {
                        self.thumbnail_missing.insert(path);
                    }
                    context.request_repaint();
                }
                ScanEvent::DetailThumbnail(path, thumbnail) => {
                    self.detail_thumbnail_loading.remove(&path);
                    if let Some(image) = thumbnail {
                        self.detail_thumbnail_cache.insert(
                            path.to_path_buf(),
                            context.load_texture(
                                format!("detail-{}", path.display()),
                                image,
                                egui::TextureOptions::LINEAR,
                            ),
                        );
                        self.detail_thumbnail_missing.remove(&path);
                    } else {
                        self.detail_thumbnail_missing.insert(path);
                    }
                    context.request_repaint();
                }
                ScanEvent::Done(metrics) => {
                    self.scan_total = metrics.zip_count;
                    self.scan_complete = true;
                    self.visible_cache_dirty = true;
                    self.duplicate_cache_dirty = true;
                    self.items.sort_by_key(|item| {
                        (
                            item.name.to_lowercase(),
                            item.path
                                .parent()
                                .unwrap_or(Path::new(""))
                                .to_string_lossy()
                                .to_lowercase(),
                        )
                    });
                    if self.args.timing {
                        eprintln!(
                            "[timing] directory_scan_us={} catalog_scan_ms={} thumbnail_phase_ms={} full_scan_ms={} zip_work_ms={} zip_count={} workers={} bytes_read={} thumbnail_decode_work_us={} thumbnail_cache_hits={} thumbnail_cache_misses={} missing_title={} missing_author={} missing_version={}",
                            metrics.directory_scan_us,
                            metrics.catalog_scan_ms,
                            metrics.thumbnail_phase_ms,
                            metrics.duration_ms,
                            metrics.zip_read_ms,
                            metrics.zip_count,
                            metrics.worker_count,
                            metrics.bytes_read,
                            metrics.thumbnail_decode_work_us,
                            metrics.thumbnail_cache_hits,
                            metrics.thumbnail_cache_misses,
                            metrics.missing_title,
                            metrics.missing_author,
                            metrics.missing_version
                        );
                        for (duration_us, name) in metrics.zip_durations {
                            eprintln!("[timing] zip_read_us={} name={}", duration_us, name);
                        }
                        let mut counts: HashMap<(String, String), usize> = HashMap::new();
                        for item in &self.items {
                            *counts
                                .entry((
                                    item.state.label().to_owned(),
                                    subfolder_label(item).to_owned(),
                                ))
                                .or_default() += 1;
                        }
                        let mut counts: Vec<_> = counts.into_iter().collect();
                        counts.sort();
                        for ((state, subfolder), count) in counts {
                            eprintln!(
                                "[catalog] state={state} subfolder={subfolder} count={count}"
                            );
                        }
                    }
                }
                ScanEvent::Error(error) => self.scan_error = Some(error),
            }
        }
        if start_scan {
            self.begin_scan();
            return;
        }
        if !self.scan_complete {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn apply_tag_cache(&mut self, item: &mut ModItem) {
        let key = normalized_item_path(&item.path);
        let computed_tags = item.what_changes.clone();
        if let Some(cached) = self.what_changes_cache.get(&key) {
            if cached_tags_match(item, cached) {
                item.what_changes.clone_from(&cached.tags);
            }
        }
        self.what_changes_cache.insert(
            key.clone(),
            WhatChangesCacheEntry {
                version: WHAT_CHANGES_CACHE_VERSION,
                size_bytes: item.size_bytes,
                modified_nanos: item.modified_nanos,
                tags: computed_tags,
            },
        );
        if let Some(overrides) = self.tag_overrides.get(&key) {
            item.what_changes = canonical_what_changes(overrides);
        }
    }

    fn visible_state_counts(&self) -> (usize, usize) {
        self.visible_indices_cache
            .iter()
            .fold((0, 0), |mut counts, index| {
                match self.items[*index].state {
                    ModState::Active => counts.0 += 1,
                    ModState::Disabled => counts.1 += 1,
                    ModState::Ignored => {}
                }
                counts
            })
    }

    fn visible_group_counts(&self) -> Vec<(String, usize, usize)> {
        let mut counts: HashMap<(String, String), (usize, usize)> = HashMap::new();
        for index in &self.visible_indices_cache {
            let item = &self.items[*index];
            let mut groups = vec![
                ("Categoria".to_owned(), item.category.clone()),
                ("Subpasta".to_owned(), subfolder_label(item).to_owned()),
            ];
            groups.extend(
                item.what_changes
                    .iter()
                    .map(|tag| ("O que muda".to_owned(), tag.clone())),
            );
            for group in groups {
                let count = counts.entry(group).or_default();
                match item.state {
                    ModState::Active => count.0 += 1,
                    ModState::Disabled => count.1 += 1,
                    ModState::Ignored => {}
                }
            }
        }
        let mut counts: Vec<_> = counts
            .into_iter()
            .map(|((kind, value), (active, disabled))| {
                (format!("{kind} {value}"), active, disabled)
            })
            .collect();
        counts.sort_by(|left, right| left.0.cmp(&right.0));
        counts
    }

    fn update_manual_tags(&mut self, path: &Path, tags: Option<Vec<String>>) {
        let key = normalized_item_path(path);
        let mut overrides = self.tag_overrides.clone();
        if let Some(tags) = &tags {
            overrides.insert(key.clone(), tags.clone());
        } else {
            overrides.remove(&key);
        }
        match save_tag_overrides(&overrides) {
            Ok(()) => {
                self.tag_overrides = overrides;
                let automatic_tags = self
                    .what_changes_cache
                    .get(&key)
                    .map(|entry| entry.tags.clone())
                    .unwrap_or_default();
                if let Some(item) = self.items.iter_mut().find(|item| item.path == path) {
                    item.what_changes = tags.unwrap_or(automatic_tags);
                }
                self.visible_cache_dirty = true;
                self.toast =
                    Some("Etiquetas salvas no arquivo de correcoes do aplicativo.".to_owned());
            }
            Err(error) => {
                self.toast = Some(format!("Falha ao salvar etiquetas: {error}"));
            }
        }
    }

    fn remap_moved_overrides(&mut self, moves: &[(PathBuf, PathBuf)]) -> Result<(), String> {
        let mut overrides = self.tag_overrides.clone();
        let mut changed = false;
        for (source, destination) in moves {
            let source_key = normalized_item_path(source);
            let destination_key = normalized_item_path(destination);
            if let Some(tags) = overrides.remove(&source_key) {
                overrides.insert(destination_key, tags);
                changed = true;
            }
        }
        if changed {
            save_tag_overrides(&overrides)?;
            self.tag_overrides = overrides;
        }
        Ok(())
    }

    fn refresh_catalog_caches(&mut self) {
        if self.duplicate_cache_dirty && self.scan_complete {
            self.duplicate_paths_cache = duplicate_groups(&self.items)
                .into_iter()
                .flatten()
                .collect();
            self.duplicate_cache_dirty = false;
        }

        let filters_changed = self.cached_search != self.search
            || self.cached_category_filter != self.category_filter
            || self.cached_state_filter != self.state_filter
            || self.cached_subfolder_filter != self.subfolder_filter
            || self.cached_what_changes_filter != self.what_changes_filter
            || self.cached_include_secondary_tags != self.include_secondary_tags
            || self.cached_sort_column != self.sort_column
            || self.cached_sort_ascending != self.sort_ascending;
        if self.visible_cache_dirty || filters_changed {
            let search = fold_search(&self.search);
            self.visible_indices_cache = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| {
                    (self.category_filter == "Todas" || item.category == self.category_filter)
                        && (self.state_filter == "Todos"
                            || self.state_filter == "Duplicados"
                                && self.duplicate_paths_cache.contains(&item.path)
                            || item.state.label() == self.state_filter)
                        && (self.subfolder_filter == "Todas"
                            || subfolder_label(item) == self.subfolder_filter)
                        && matches_what_changes_filter(
                            &item.what_changes,
                            &self.what_changes_filter,
                            self.include_secondary_tags,
                        )
                        && (search.is_empty()
                            || [
                                item.title.as_str(),
                                item.name.as_str(),
                                item.author.as_deref().unwrap_or(""),
                            ]
                            .into_iter()
                            .chain(item.tags.iter().map(String::as_str))
                            .chain(item.what_changes.iter().map(String::as_str))
                            .any(|value| fold_search(value).contains(&search)))
                })
                .map(|(index, _)| index)
                .collect();
            self.visible_indices_cache.sort_by(|left, right| {
                let left_item = &self.items[*left];
                let right_item = &self.items[*right];
                let ordering = match self.sort_column {
                    SortColumn::Title => {
                        fold_search(&left_item.title).cmp(&fold_search(&right_item.title))
                    }
                    SortColumn::Author => fold_search(left_item.author.as_deref().unwrap_or(""))
                        .cmp(&fold_search(right_item.author.as_deref().unwrap_or(""))),
                    SortColumn::Version => fold_search(left_item.version.as_deref().unwrap_or(""))
                        .cmp(&fold_search(right_item.version.as_deref().unwrap_or(""))),
                    SortColumn::Category => left_item
                        .category
                        .cmp(&right_item.category)
                        .then_with(|| subfolder_label(left_item).cmp(subfolder_label(right_item))),
                    SortColumn::WhatChanges => left_item
                        .what_changes
                        .join(", ")
                        .cmp(&right_item.what_changes.join(", ")),
                    SortColumn::State => left_item.state.label().cmp(right_item.state.label()),
                    SortColumn::Size => left_item.size_bytes.cmp(&right_item.size_bytes),
                };
                let ordering = if self.sort_ascending {
                    ordering
                } else {
                    ordering.reverse()
                };
                ordering.then_with(|| left_item.name.cmp(&right_item.name))
            });
            self.cached_search.clone_from(&self.search);
            self.cached_category_filter
                .clone_from(&self.category_filter);
            self.cached_state_filter.clone_from(&self.state_filter);
            self.cached_subfolder_filter
                .clone_from(&self.subfolder_filter);
            self.cached_what_changes_filter
                .clone_from(&self.what_changes_filter);
            self.cached_include_secondary_tags = self.include_secondary_tags;
            self.cached_sort_column = self.sort_column;
            self.cached_sort_ascending = self.sort_ascending;
            self.visible_cache_dirty = false;
        }
    }

    fn selected_items(&self, action: SourceState) -> Vec<ModItem> {
        self.items
            .iter()
            .filter(|item| {
                item.recognized
                    && self.selected.contains(&item.path)
                    && item.state.source() != Some(action)
            })
            .cloned()
            .collect()
    }

    fn open_preview(&mut self, action: SourceState) {
        let candidates = self.selected_items(action);
        self.open_preview_for_items(
            action,
            candidates,
            false,
            false,
            format!("{} selecionados", action_label(action)),
        );
    }

    fn open_filter_preview(&mut self, action: SourceState) {
        let candidates = self
            .visible_indices_cache
            .iter()
            .filter_map(|index| self.items.get(*index))
            .filter(|item| item.recognized && item.state.source() != Some(action))
            .cloned()
            .collect();
        self.open_preview_for_items(
            action,
            candidates,
            false,
            false,
            format!("{} todos visíveis", action_label(action)),
        );
    }

    fn open_category_preview(&mut self) {
        let candidates: Vec<_> = self
            .items
            .iter()
            .filter(|item| item.recognized && self.selected.contains(&item.path))
            .filter(|item| {
                let category_folder = (item.category != "Outros").then_some(item.category.as_str());
                item.subfolder.as_deref() != category_folder
            })
            .cloned()
            .collect();
        self.open_preview_for_items(
            SourceState::Active,
            candidates,
            true,
            false,
            "Mover para a categoria".to_owned(),
        );
    }

    fn open_visible_category_preview(&mut self) {
        let candidates: Vec<_> = self
            .visible_indices_cache
            .iter()
            .filter_map(|index| self.items.get(*index))
            .filter(|item| item.recognized)
            .filter(|item| {
                let category_folder = (item.category != "Outros").then_some(item.category.as_str());
                item.subfolder.as_deref() != category_folder
            })
            .cloned()
            .collect();
        self.open_preview_for_items(
            SourceState::Active,
            candidates,
            true,
            false,
            "Organizar por categoria".to_owned(),
        );
    }

    fn open_duplicate_preview(&mut self) {
        let mut candidates = Vec::new();
        for group in duplicate_groups(&self.items) {
            let active: Vec<_> = group
                .iter()
                .filter_map(|path| self.items.iter().find(|item| &item.path == path))
                .filter(|item| item.source_state == SourceState::Active)
                .collect();
            if let Some(keeper_path) = active.first().map(|item| item.path.clone()) {
                candidates.extend(
                    active
                        .into_iter()
                        .filter(|item| item.path != keeper_path)
                        .cloned(),
                );
            }
        }
        if candidates.is_empty() {
            self.toast = Some("Nao ha copias extras ativas para desativar.".to_owned());
            return;
        }
        self.open_preview_for_items(
            SourceState::Disabled,
            candidates,
            false,
            true,
            "Revisar cópias extras".to_owned(),
        );
    }

    fn open_item_preview(&mut self, item: ModItem, action: SourceState) {
        let title = format!("{} mod", action_label(action));
        self.open_preview_for_items(action, vec![item], false, false, title);
    }

    fn open_preview_for_items(
        &mut self,
        action: SourceState,
        candidates: Vec<ModItem>,
        organize_by_category: bool,
        duplicate_review: bool,
        title: String,
    ) {
        if candidates.is_empty() {
            self.toast = Some("Nenhum mod elegivel corresponde a esta acao.".to_owned());
            return;
        }
        let Some(active) = self.active_directory.as_ref() else {
            return;
        };
        let default_target_directory = match action {
            SourceState::Active => active,
            SourceState::Disabled => self.disabled_directory.as_ref().unwrap_or(active),
        };
        let conflicts = if organize_by_category {
            HashSet::new()
        } else {
            find_conflicts(&candidates, action)
        };
        let planned_subfolders: HashMap<PathBuf, Option<String>> = candidates
            .iter()
            .map(|item| {
                let subfolder = if organize_by_category && item.category != "Outros" {
                    Some(item.category.clone())
                } else if organize_by_category {
                    None
                } else {
                    item.subfolder.clone()
                };
                (item.path.clone(), subfolder)
            })
            .collect();
        let mut destinations: HashMap<String, usize> = HashMap::new();
        let mut planned_destinations = HashMap::with_capacity(candidates.len());
        for item in &candidates {
            let target_directory = if organize_by_category {
                let Some(directory) = category_target_directory(
                    item.source_state,
                    active,
                    self.disabled_directory.as_deref(),
                ) else {
                    self.toast = Some(
                        "A pasta de desativados não está disponível para organizar estes mods."
                            .to_owned(),
                    );
                    return;
                };
                directory
            } else {
                default_target_directory
            };
            let destination_subfolder = planned_subfolders
                .get(&item.path)
                .and_then(Option::as_deref);
            let destination =
                match destination_path(target_directory, destination_subfolder, &item.name) {
                    Ok(path) => path,
                    Err(error) => {
                        self.toast = Some(format!("Destino inválido: {error}"));
                        return;
                    }
                };
            *destinations
                .entry(destination_conflict_key(&destination))
                .or_default() += 1;
            planned_destinations.insert(item.path.clone(), destination);
        }
        let duplicate_names: HashSet<_> = destinations
            .into_iter()
            .filter(|(_, count)| *count > 1)
            .map(|(name, _)| name)
            .collect();
        let mut plans = Vec::with_capacity(candidates.len());
        for item in candidates {
            let Some(destination) = planned_destinations.remove(&item.path) else {
                self.toast =
                    Some("Não foi possível montar todos os destinos da prévia.".to_owned());
                return;
            };
            let same_path = item.path.to_string_lossy().to_lowercase()
                == destination.to_string_lossy().to_lowercase();
            let preexisting = !same_path && destination.exists();
            let selected_conflict =
                duplicate_names.contains(&destination_conflict_key(&destination));
            let source_conflict = conflicts.contains(&item.path);
            let conflict = preexisting || selected_conflict || source_conflict;
            let status = if same_path {
                "Ja esta nesse estado".to_owned()
            } else if preexisting {
                "Conflito: já existe um arquivo com o mesmo nome no destino".to_owned()
            } else if selected_conflict {
                "Conflito: mais de um item aponta para o mesmo destino".to_owned()
            } else if source_conflict {
                "Conflito: cópias com o mesmo nome disputam o destino".to_owned()
            } else if self.args.what_if {
                "WHATIF: simular movimento".to_owned()
            } else {
                "Mover".to_owned()
            };
            plans.push(PlannedMove {
                item,
                destination,
                status,
                conflict,
                same_path,
            });
        }
        let dependency_warnings = dependency_warnings(&self.items, &plans, action);
        let confirmation_required = typed_confirmation_required(
            plans.iter().filter(|plan| !plan.same_path).count(),
            plans.iter().any(|plan| plan.conflict),
            duplicate_review,
        );
        self.operation_progress = None;
        self.operation_summary = None;
        self.operation_result = None;
        self.preview = Some(PreviewState {
            title,
            plans,
            dependency_warnings,
            confirmation: String::new(),
            dependency_confirmed: false,
            confirmation_required,
        });
    }

    fn execute_preview(&mut self) {
        let Some(preview) = self.preview.as_ref() else {
            return;
        };
        if self.args.what_if {
            return;
        }
        let moves: Vec<_> = preview
            .plans
            .iter()
            .filter(|plan| plan_can_move(plan.conflict, plan.same_path))
            .map(|plan| (plan.item.path.clone(), plan.destination.clone()))
            .collect();
        if moves.is_empty() {
            self.toast = Some("Nenhuma movimentacao possivel; nada foi alterado.".to_owned());
            return;
        }
        if self.operation_receiver.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let context = self.scan_context.clone();
        thread::spawn(move || {
            let mut last_update = Instant::now();
            let journal_directory = default_journal_directory();
            let result = if let Some(journal_directory) = journal_directory {
                execute_moves_with_progress_and_journal(
                    &moves,
                    false,
                    beamng_is_running,
                    || worker_cancel.load(Ordering::Relaxed),
                    |progress| {
                        if last_update.elapsed().as_millis() >= 100
                            || progress.phase != beamng_mods::MovePhase::Moving
                            || progress.current_bytes == progress.total_bytes
                        {
                            last_update = Instant::now();
                            let _ = sender.send(MoveWorkerEvent::Progress(progress));
                            context.request_repaint();
                        }
                    },
                    Some(&journal_directory),
                )
            } else {
                Err("Diretorio do journal indisponivel; nenhum arquivo foi movido.".to_owned())
            };
            let _ = sender.send(MoveWorkerEvent::Finished(result));
            context.request_repaint();
        });
        self.operation_receiver = Some(receiver);
        self.operation_cancel = Some(cancel);
        self.operation_progress = None;
        self.operation_result = None;
        self.operation_summary = Some("Preparando a operação…".to_owned());
    }

    fn receive_operation_events(&mut self, context: &egui::Context) {
        let Some(receiver) = self.operation_receiver.as_ref() else {
            return;
        };
        let events: Vec<_> = receiver.try_iter().collect();
        let mut finished = false;
        let mut moved = Vec::new();
        for event in events {
            match event {
                MoveWorkerEvent::Progress(progress) => {
                    self.operation_progress = Some(progress);
                }
                MoveWorkerEvent::Finished(result) => {
                    finished = true;
                    match result {
                        Ok(result) => {
                            let ignored_conflicts = self
                                .preview
                                .as_ref()
                                .map(|preview| {
                                    preview.plans.iter().filter(|plan| plan.conflict).count()
                                })
                                .unwrap_or_default();
                            let mut final_result = summarize_move_outcomes(
                                ignored_conflicts,
                                result.items.iter().map(|item| &item.outcome),
                            );
                            if let Some(preview) = self.preview.as_mut() {
                                for item_result in result.items {
                                    if let Some(plan) = preview
                                        .plans
                                        .iter_mut()
                                        .find(|plan| plan.item.path == item_result.source)
                                    {
                                        match item_result.outcome {
                                            MoveOutcome::Moved => {
                                                plan.status = "Movido".to_owned();
                                                moved.push((
                                                    item_result.source,
                                                    item_result.destination,
                                                ));
                                            }
                                            MoveOutcome::Failed(error) => {
                                                plan.status = format!("Falha: {error}");
                                            }
                                            MoveOutcome::Cancelled => {
                                                plan.status =
                                                    "Cancelado antes deste arquivo".to_owned();
                                            }
                                            MoveOutcome::NotAttempted => {
                                                plan.status =
                                                    "Não tentado: operação interrompida".to_owned();
                                            }
                                        }
                                    }
                                }
                            }
                            if result.cancelled {
                                final_result.detail = Some(
                                    "Cancelamento solicitado; itens restantes não foram movidos."
                                        .to_owned(),
                                );
                            }
                            self.operation_summary =
                                Some(operation_result_summary_text(&final_result));
                            self.operation_result = Some(final_result);
                        }
                        Err(error) => {
                            let (ignored_conflicts, movable_count) = self
                                .preview
                                .as_ref()
                                .map(|preview| {
                                    (
                                        preview.plans.iter().filter(|plan| plan.conflict).count(),
                                        preview
                                            .plans
                                            .iter()
                                            .filter(|plan| {
                                                plan_can_move(plan.conflict, plan.same_path)
                                            })
                                            .count(),
                                    )
                                })
                                .unwrap_or_default();
                            let final_result = OperationResultSummary {
                                ignored_conflicts,
                                failed: movable_count,
                                detail: Some(format!("Pré-validação interrompida: {error}")),
                                ..OperationResultSummary::default()
                            };
                            self.operation_summary =
                                Some(operation_result_summary_text(&final_result));
                            self.operation_result = Some(final_result);
                            if let Some(preview) = self.preview.as_mut() {
                                for plan in &mut preview.plans {
                                    if plan_can_move(plan.conflict, plan.same_path) {
                                        plan.status = format!("Falha na pré-validação: {error}");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if finished {
            self.operation_receiver = None;
            self.operation_cancel = None;
            self.close_guard.finish_operation();
            if !moved.is_empty() {
                if let Err(error) = self.remap_moved_overrides(&moved) {
                    let detail = format!(
                        "Arquivos movidos, mas falhou ao atualizar correções manuais: {error}"
                    );
                    self.operation_summary = Some(format!(
                        "{} | {detail}",
                        self.operation_summary.as_deref().unwrap_or_default()
                    ));
                    if let Some(result) = self.operation_result.as_mut() {
                        result.detail = Some(detail);
                    }
                }
                if self.active_directory.is_some() {
                    self.begin_scan();
                }
            }
        } else if self.operation_receiver.is_some() {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn load_thumbnail(&mut self, context: &egui::Context, item: &ModItem) {
        if self.thumbnail_cache.contains_key(&item.path)
            || self.thumbnail_missing.contains(&item.path)
            || !item.recognized
        {
            return;
        }

        let Some(image) = self.thumbnail_images.remove(&item.path) else {
            if self.scan_complete && self.thumbnail_loading.insert(item.path.clone()) {
                if let Some(sender) = self.scan_sender.clone() {
                    let path = item.path.clone();
                    let name = item.name.clone();
                    let cache_directory = thumbnail_cache_directory();
                    let repaint_context = context.clone();
                    let timing_enabled = self.args.timing;
                    thread::spawn(move || {
                        let started = Instant::now();
                        let thumbnail = std::fs::metadata(&path).ok().and_then(|metadata| {
                            load_cached_thumbnail(&path, &metadata, cache_directory.as_deref())
                        });
                        if timing_enabled {
                            eprintln!(
                                "[timing] thumbnail_cache_load_us={} name={}",
                                started.elapsed().as_micros(),
                                name
                            );
                        }
                        if sender.send(ScanEvent::Thumbnail(path, thumbnail)).is_ok() {
                            repaint_context.request_repaint();
                        }
                    });
                } else {
                    self.thumbnail_loading.remove(&item.path);
                    self.thumbnail_missing.insert(item.path.clone());
                }
            }
            return;
        };
        self.thumbnail_memory_bytes -= image.pixels.len() * 4;
        let upload_started = Instant::now();
        self.thumbnail_cache.insert(
            item.path.clone(),
            context.load_texture(
                item.path.to_string_lossy(),
                image,
                egui::TextureOptions::LINEAR,
            ),
        );
        if self.args.timing {
            eprintln!(
                "[timing] thumbnail_upload_us={} name={}",
                upload_started.elapsed().as_micros(),
                item.name
            );
        }
    }

    fn request_detail_thumbnail(&mut self, context: &egui::Context, item: &ModItem) {
        if self.detail_thumbnail_cache.contains_key(&item.path)
            || self.detail_thumbnail_missing.contains(&item.path)
            || !self.detail_thumbnail_loading.insert(item.path.clone())
        {
            return;
        }
        let Some(sender) = self.scan_sender.clone() else {
            self.detail_thumbnail_loading.remove(&item.path);
            self.detail_thumbnail_missing.insert(item.path.clone());
            return;
        };
        let path = item.path.clone();
        let source_state = item.source_state;
        let repaint_context = context.clone();
        thread::spawn(move || {
            let image = inspect_mod_with_thumbnail(&path, source_state)
                .ok()
                .and_then(|(_, bytes)| bytes)
                .and_then(|bytes| thumbnail_color_image_with_limit(&bytes, 1024));
            if sender.send(ScanEvent::DetailThumbnail(path, image)).is_ok() {
                repaint_context.request_repaint();
            }
        });
    }

    fn sort_header(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        column: SortColumn,
        column_index: usize,
    ) {
        let width = self.column_widths[column_index];
        let text = if self.sort_column == column {
            format!(
                "{label} [{}]",
                if self.sort_ascending { "A-Z" } else { "Z-A" }
            )
        } else {
            label.to_owned()
        };
        let response = ui.allocate_ui_with_layout(
            egui::vec2(width, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let label_response = ui
                    .add_sized(
                        [width - 6.0, 22.0],
                        egui::Label::new(text)
                            .sense(egui::Sense::click())
                            .selectable(false)
                            .truncate(),
                    )
                    .on_hover_text(
                        "Clique para ordenar; arraste o divisor à direita para redimensionar.",
                    );
                let resize = ui
                    .allocate_response(egui::vec2(6.0, 22.0), egui::Sense::drag())
                    .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                    .on_hover_text("Arraste para redimensionar esta coluna.");
                (label_response, resize)
            },
        );
        let (response, resize) = response.inner;
        if response.clicked() {
            if self.sort_column == column {
                self.sort_ascending = !self.sort_ascending;
            } else {
                self.sort_column = column;
                self.sort_ascending = true;
            }
            self.visible_cache_dirty = true;
        }
        if resize.drag_started() {
            self.column_resize_origin = Some((column_index, width));
        }
        if resize.dragged() {
            if let Some((index, initial_width)) = self.column_resize_origin {
                if index == column_index {
                    self.column_widths[index] =
                        (initial_width + resize.drag_delta().x).clamp(48.0, 420.0);
                }
            }
        }
        if resize.drag_stopped() {
            self.column_resize_origin = None;
        }
    }
}

struct PreviewState {
    title: String,
    plans: Vec<PlannedMove>,
    dependency_warnings: Vec<(String, bool)>,
    confirmation: String,
    dependency_confirmed: bool,
    confirmation_required: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct OperationResultSummary {
    moved: usize,
    ignored_conflicts: usize,
    failed: usize,
    cancelled: usize,
    not_attempted: usize,
    detail: Option<String>,
}

enum MoveWorkerEvent {
    Progress(MoveProgress),
    Finished(Result<MoveBatchResult, String>),
}

fn summarize_move_outcomes<'a>(
    ignored_conflicts: usize,
    outcomes: impl IntoIterator<Item = &'a MoveOutcome>,
) -> OperationResultSummary {
    let mut summary = OperationResultSummary {
        ignored_conflicts,
        ..OperationResultSummary::default()
    };
    for outcome in outcomes {
        match outcome {
            MoveOutcome::Moved => summary.moved += 1,
            MoveOutcome::Failed(_) => summary.failed += 1,
            MoveOutcome::Cancelled => summary.cancelled += 1,
            MoveOutcome::NotAttempted => summary.not_attempted += 1,
        }
    }
    summary
}

fn operation_result_summary_text(summary: &OperationResultSummary) -> String {
    format!(
        "{} movidos | {} ignorados por conflito | {} falhas",
        summary.moved, summary.ignored_conflicts, summary.failed
    )
}

fn collect_zip_candidates(active: &Path, disabled: &Path) -> (Vec<ScanCandidate>, Vec<String>) {
    let managed_folders: HashSet<String> = MANAGED_FOLDERS
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    let no_child_directories = HashSet::new();
    let (mut candidates, active_folders, mut errors) =
        read_source_directory(active, SourceState::Active, None, Some(&managed_folders));
    for (directory, subfolder) in active_folders {
        let (mut directory_candidates, _, mut directory_errors) = read_source_directory(
            &directory,
            SourceState::Active,
            Some(subfolder),
            Some(&no_child_directories),
        );
        candidates.append(&mut directory_candidates);
        errors.append(&mut directory_errors);
    }
    if disabled.is_dir() {
        let (mut disabled_candidates, disabled_folders, mut directory_errors) =
            read_source_directory(disabled, SourceState::Disabled, None, None);
        candidates.append(&mut disabled_candidates);
        errors.append(&mut directory_errors);
        for (directory, subfolder) in disabled_folders {
            let (mut directory_candidates, _, mut directory_errors) = read_source_directory(
                &directory,
                SourceState::Disabled,
                Some(subfolder),
                Some(&no_child_directories),
            );
            candidates.append(&mut directory_candidates);
            errors.append(&mut directory_errors);
        }
    }
    let mut seen = HashSet::new();
    candidates.retain(|candidate| seen.insert(candidate.path.to_string_lossy().to_lowercase()));
    candidates.sort_by_key(|candidate| candidate.path.to_string_lossy().to_lowercase());
    (candidates, errors)
}

fn read_source_directory(
    directory: &Path,
    source_state: SourceState,
    subfolder: Option<String>,
    child_directory_filter: Option<&HashSet<String>>,
) -> (Vec<ScanCandidate>, Vec<(PathBuf, String)>, Vec<String>) {
    let mut candidates = Vec::new();
    let mut child_directories = Vec::new();
    let mut errors = Vec::new();
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            errors.push(format!(
                "Nao foi possivel listar '{}': {error}",
                directory.display()
            ));
            return (candidates, child_directories, errors);
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                errors.push(format!(
                    "Falha ao consultar uma entrada em '{}': {error}",
                    directory.display()
                ));
                continue;
            }
        };
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) => {
                errors.push(format!("Falha ao consultar '{}': {error}", path.display()));
                continue;
            }
        };
        if file_type.is_file()
            && path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
        {
            candidates.push(ScanCandidate {
                path,
                source_state,
                subfolder: subfolder.clone(),
            });
        } else if file_type.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if child_directory_filter.is_none_or(|filter| filter.contains(&name.to_lowercase())) {
                child_directories.push((path, name));
            }
        }
    }
    (candidates, child_directories, errors)
}

fn beamng_is_running() -> Result<bool, String> {
    let output = Command::new("tasklist")
        .args([
            "/FI",
            "IMAGENAME eq BeamNG.drive.x64.exe",
            "/FO",
            "CSV",
            "/NH",
        ])
        .output()
        .map_err(|error| {
            format!("Nao foi possivel verificar se o jogo esta em execucao: {error}")
        })?;
    if !output.status.success() {
        return Err(format!(
            "Falha ao verificar se BeamNG.drive.x64.exe esta em execucao: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).lines().any(|line| {
        line.split(',').next().is_some_and(|name| {
            name.trim()
                .trim_matches('"')
                .eq_ignore_ascii_case("BeamNG.drive.x64.exe")
        })
    }))
}

const THUMBNAIL_CACHE_MAGIC: &[u8; 8] = b"BMTN0001";
const THUMBNAIL_CACHE_MAX_BYTES: u64 = 8 + 8 + 16 + 4 + 32_768 + 4 + 4 + 320 * 320 * 4;

fn thumbnail_cache_directory() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|path| path.join("BeamNG-Mod-Manager").join("thumbnail-cache"))
}

fn manager_data_directory() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|path| path.join("BeamNG-Mod-Manager"))
}

fn what_changes_cache_path() -> Option<PathBuf> {
    manager_data_directory().map(|path| path.join("what-changes-cache.json"))
}

fn tag_overrides_path() -> Option<PathBuf> {
    manager_data_directory().map(|path| path.join("what-changes-overrides.json"))
}

fn normalized_item_path(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn cached_tags_match(item: &ModItem, cached: &WhatChangesCacheEntry) -> bool {
    cached.version == WHAT_CHANGES_CACHE_VERSION
        && cached.size_bytes == item.size_bytes
        && cached.modified_nanos == item.modified_nanos
}

fn load_what_changes_cache() -> HashMap<String, WhatChangesCacheEntry> {
    let Some(path) = what_changes_cache_path() else {
        return HashMap::new();
    };
    let contents = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return HashMap::new(),
        Err(error) => {
            eprintln!("Nao foi possivel ler o cache de etiquetas: {error}");
            return HashMap::new();
        }
    };
    let value: serde_json::Value = match serde_json::from_str(&contents) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("Cache de etiquetas invalido; sera recalculado: {error}");
            return HashMap::new();
        }
    };
    let Some(object) = value.as_object() else {
        eprintln!("Cache de etiquetas invalido; sera recalculado.");
        return HashMap::new();
    };
    object
        .iter()
        .filter_map(|(path, entry)| {
            Some((
                path.clone(),
                WhatChangesCacheEntry {
                    version: entry.get("version")?.as_u64()?,
                    size_bytes: entry.get("size_bytes")?.as_u64()?,
                    modified_nanos: entry.get("modified_nanos")?.as_str()?.parse().ok()?,
                    tags: entry
                        .get("tags")?
                        .as_array()?
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .collect(),
                },
            ))
        })
        .collect()
}

fn save_what_changes_cache(cache: &HashMap<String, WhatChangesCacheEntry>) -> Result<(), String> {
    let Some(path) = what_changes_cache_path() else {
        return Ok(());
    };
    let parent = path
        .parent()
        .ok_or_else(|| "Pasta do cache de etiquetas invalida.".to_owned())?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let value: serde_json::Map<String, serde_json::Value> = cache
        .iter()
        .map(|(key, entry)| {
            (
                key.clone(),
                serde_json::json!({
                    "version": entry.version,
                    "size_bytes": entry.size_bytes,
                    "modified_nanos": entry.modified_nanos.to_string(),
                    "tags": entry.tags,
                }),
            )
        })
        .collect();
    std::fs::write(path, serde_json::Value::Object(value).to_string())
        .map_err(|error| error.to_string())
}

fn load_tag_overrides() -> HashMap<String, Vec<String>> {
    let Some(path) = tag_overrides_path() else {
        return HashMap::new();
    };
    let contents = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return HashMap::new(),
        Err(error) => {
            eprintln!("Nao foi possivel ler as correcoes manuais de etiquetas: {error}");
            return HashMap::new();
        }
    };
    let value: serde_json::Value = match serde_json::from_str(&contents) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("Arquivo de correcoes manuais de etiquetas invalido: {error}");
            return HashMap::new();
        }
    };
    let Some(object) = value.as_object() else {
        eprintln!("Arquivo de correcoes manuais de etiquetas invalido.");
        return HashMap::new();
    };
    object
        .iter()
        .filter_map(|(path, tags)| {
            let tags: Vec<_> = tags
                .as_array()?
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .filter(|tag| WHAT_CHANGES_TAGS.contains(&tag.as_str()))
                .collect();
            Some((path.clone(), canonical_what_changes(&tags)))
        })
        .collect()
}

fn save_tag_overrides(overrides: &HashMap<String, Vec<String>>) -> Result<(), String> {
    let Some(path) = tag_overrides_path() else {
        return Err(
            "LOCALAPPDATA nao esta definido; nao foi possivel salvar etiquetas.".to_owned(),
        );
    };
    let parent = path
        .parent()
        .ok_or_else(|| "Pasta de correcoes manuais invalida.".to_owned())?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let value: serde_json::Map<String, serde_json::Value> = overrides
        .iter()
        .map(|(key, tags)| (key.clone(), serde_json::json!(tags)))
        .collect();
    std::fs::write(path, serde_json::Value::Object(value).to_string())
        .map_err(|error| error.to_string())
}

fn thumbnail_cache_path(path: &Path, cache_directory: &Path) -> PathBuf {
    let normalized = path.to_string_lossy().to_lowercase();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    normalized.hash(&mut hasher);
    cache_directory.join(format!("{:016x}.rgba", hasher.finish()))
}

fn modified_nanos(metadata: &std::fs::Metadata) -> u128 {
    metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or_default()
}

fn cached_thumbnail_is_valid(
    source_path: &Path,
    source_metadata: &std::fs::Metadata,
    cache_directory: Option<&Path>,
) -> bool {
    let Some(cache_directory) = cache_directory else {
        return false;
    };
    let cache_path = thumbnail_cache_path(source_path, cache_directory);
    let Ok(cache_metadata) = std::fs::metadata(&cache_path) else {
        return false;
    };
    if cache_metadata.len() > THUMBNAIL_CACHE_MAX_BYTES || cache_metadata.len() < 44 {
        return false;
    }
    let Ok(mut file) = File::open(cache_path) else {
        return false;
    };
    let mut fixed_header = [0; 36];
    if file.read_exact(&mut fixed_header).is_err()
        || &fixed_header[..8] != THUMBNAIL_CACHE_MAGIC
        || u64::from_le_bytes(fixed_header[8..16].try_into().unwrap()) != source_metadata.len()
        || u128::from_le_bytes(fixed_header[16..32].try_into().unwrap())
            != modified_nanos(source_metadata)
    {
        return false;
    }
    let path_length = u32::from_le_bytes(fixed_header[32..36].try_into().unwrap()) as usize;
    if path_length > 32_768 {
        return false;
    }
    let mut cached_path = vec![0; path_length + 8];
    if file.read_exact(&mut cached_path).is_err()
        || cached_path.get(..path_length)
            != Some(source_path.to_string_lossy().to_lowercase().as_bytes())
    {
        return false;
    }
    let width = u32::from_le_bytes(
        cached_path[path_length..path_length + 4]
            .try_into()
            .unwrap(),
    );
    let height = u32::from_le_bytes(
        cached_path[path_length + 4..path_length + 8]
            .try_into()
            .unwrap(),
    );
    if width == 0 || height == 0 || width > 320 || height > 320 {
        return false;
    }
    let Some(pixel_bytes) = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
    else {
        return false;
    };
    let Some(expected_length) = 44u64
        .checked_add(path_length as u64)
        .and_then(|header| header.checked_add(pixel_bytes))
    else {
        return false;
    };
    cache_metadata.len() == expected_length
}

fn load_cached_thumbnail(
    source_path: &Path,
    source_metadata: &std::fs::Metadata,
    cache_directory: Option<&Path>,
) -> Option<egui::ColorImage> {
    let cache_path = thumbnail_cache_path(source_path, cache_directory?);
    let cache_metadata = std::fs::metadata(&cache_path).ok()?;
    if cache_metadata.len() > THUMBNAIL_CACHE_MAX_BYTES || cache_metadata.len() < 44 {
        return None;
    }
    let mut contents = Vec::with_capacity(cache_metadata.len() as usize);
    File::open(cache_path)
        .ok()?
        .read_to_end(&mut contents)
        .ok()?;
    if contents.get(..8)? != THUMBNAIL_CACHE_MAGIC {
        return None;
    }
    let source_size = u64::from_le_bytes(contents.get(8..16)?.try_into().ok()?);
    let source_modified = u128::from_le_bytes(contents.get(16..32)?.try_into().ok()?);
    let path_length = u32::from_le_bytes(contents.get(32..36)?.try_into().ok()?) as usize;
    if source_size != source_metadata.len()
        || source_modified != modified_nanos(source_metadata)
        || path_length > 32_768
    {
        return None;
    }
    let expected_path = source_path.to_string_lossy().to_lowercase();
    let path_end = 36usize.checked_add(path_length)?;
    if contents.get(36..path_end)? != expected_path.as_bytes() {
        return None;
    }
    let width = u32::from_le_bytes(contents.get(path_end..path_end + 4)?.try_into().ok()?);
    let height = u32::from_le_bytes(contents.get(path_end + 4..path_end + 8)?.try_into().ok()?);
    if width == 0 || height == 0 || width > 320 || height > 320 {
        return None;
    }
    let pixels = contents.get(path_end + 8..)?;
    if pixels.len() != width as usize * height as usize * 4 {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        pixels,
    ))
}

fn save_cached_thumbnail(
    source_path: &Path,
    source_metadata: &std::fs::Metadata,
    image: &egui::ColorImage,
    cache_directory: &Path,
) {
    if image.size[0] == 0 || image.size[1] == 0 || image.size.iter().any(|size| *size > 320) {
        return;
    }
    let normalized_path = source_path.to_string_lossy().to_lowercase();
    let Ok(path_bytes_length) = u32::try_from(normalized_path.len()) else {
        return;
    };
    if path_bytes_length > 32_768 {
        return;
    }
    if std::fs::create_dir_all(cache_directory).is_err() {
        return;
    }
    let cache_path = thumbnail_cache_path(source_path, cache_directory);
    let Ok(mut file) = File::create(cache_path) else {
        return;
    };
    let width = image.size[0] as u32;
    let height = image.size[1] as u32;
    let mut pixels = Vec::with_capacity(image.pixels.len() * 4);
    for pixel in &image.pixels {
        pixels.extend_from_slice(&pixel.to_array());
    }
    let _ = file
        .write_all(THUMBNAIL_CACHE_MAGIC)
        .and_then(|()| file.write_all(&source_metadata.len().to_le_bytes()))
        .and_then(|()| file.write_all(&modified_nanos(source_metadata).to_le_bytes()))
        .and_then(|()| file.write_all(&path_bytes_length.to_le_bytes()))
        .and_then(|()| file.write_all(normalized_path.as_bytes()))
        .and_then(|()| file.write_all(&width.to_le_bytes()))
        .and_then(|()| file.write_all(&height.to_le_bytes()))
        .and_then(|()| file.write_all(&pixels));
}

fn thumbnail_color_image(bytes: &[u8]) -> Option<egui::ColorImage> {
    thumbnail_color_image_with_limit(bytes, 320)
}

fn thumbnail_color_image_with_limit(
    bytes: &[u8],
    maximum_dimension: u32,
) -> Option<egui::ColorImage> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    let mut reader = reader;
    reader.limits(limits);
    let image = reader.decode().ok()?;
    if image.width() == 0
        || image.height() == 0
        || u64::from(image.width()) * u64::from(image.height()) > 16_777_216
    {
        return None;
    }
    let thumbnail = image
        .thumbnail(maximum_dimension, maximum_dimension)
        .to_rgba8();
    let size = [thumbnail.width() as usize, thumbnail.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        thumbnail.as_raw(),
    ))
}

fn fold_search(value: &str) -> String {
    value
        .chars()
        .flat_map(char::to_lowercase)
        .map(|character| match character {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            other => other,
        })
        .collect()
}

fn draw_placeholder(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().rect_filled(rect, 4.0, PLACEHOLDER_BACKGROUND);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "MOD",
        egui::FontId::proportional(10.0),
        FOOTER_TEXT,
    );
}

fn placeholder_preview(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(160.0, 100.0), egui::Sense::hover());
        draw_placeholder(ui, rect);
    });
}

fn add_list_cell(ui: &mut egui::Ui, width: f32, text: &str) {
    let _response = ui
        .add_sized(
            [width, 38.0],
            egui::Label::new(text).truncate().selectable(false),
        )
        .on_hover_text(text);
}

fn add_what_changes_cell(ui: &mut egui::Ui, width: f32, tags: &[String]) {
    let response = ui.allocate_ui_with_layout(
        egui::vec2(width, 38.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            if let Some(primary) = tags.first() {
                ui.add_sized(
                    [width, 20.0],
                    egui::Label::new(RichText::new(primary).strong().color(Color32::WHITE))
                        .truncate()
                        .selectable(false),
                );
            }
            if tags.len() > 1 {
                ui.add_sized(
                    [width, 16.0],
                    egui::Label::new(
                        RichText::new(tags[1..].join(", "))
                            .size(11.0)
                            .color(MUTED_TEXT),
                    )
                    .truncate()
                    .selectable(false),
                );
            }
        },
    );
    response.response.on_hover_text(tags.join(", "));
}

fn draw_search_icon(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::hover());
    let painter = ui.painter();
    let center = rect.center() - egui::vec2(1.0, 1.0);
    painter.circle_stroke(center, 5.0_f32, egui::Stroke::new(1.6_f32, MUTED_TEXT));
    painter.line_segment(
        [center + egui::vec2(3.5, 3.5), center + egui::vec2(7.0, 7.0)],
        egui::Stroke::new(1.6_f32, MUTED_TEXT),
    );
}

fn custom_checkbox(ui: &mut egui::Ui, checked: &mut bool, enabled: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let (target_rect, response) =
            ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
        if response.clicked() {
            *checked = !*checked;
        }
        let rect = egui::Rect::from_center_size(target_rect.center(), egui::vec2(18.0, 18.0));
        let painter = ui.painter();
        let border = if response.hovered() {
            Color32::WHITE
        } else {
            MUTED_TEXT
        };
        painter.rect_filled(
            rect,
            3.0,
            if *checked {
                ACTION_BLUE
            } else {
                Color32::TRANSPARENT
            },
        );
        painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.2_f32, border));
        if *checked {
            painter.line_segment(
                [
                    rect.left_top() + egui::vec2(4.0, 9.0),
                    rect.left_top() + egui::vec2(7.0, 12.0),
                ],
                egui::Stroke::new(1.6_f32, Color32::WHITE),
            );
            painter.line_segment(
                [
                    rect.left_top() + egui::vec2(7.0, 12.0),
                    rect.left_top() + egui::vec2(14.0, 5.0),
                ],
                egui::Stroke::new(1.6_f32, Color32::WHITE),
            );
        }
        response
    })
    .inner
}

fn subfolder_label(item: &ModItem) -> &str {
    item.subfolder.as_deref().unwrap_or("Raiz")
}

fn property_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.add(egui::Label::new(label).selectable(false));
    ui.add(egui::Label::new(value).selectable(false).truncate());
    ui.end_row();
}

fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1_024.0 && unit < UNITS.len() - 1 {
        value /= 1_024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn typed_confirmation_required(
    moving_count: usize,
    has_conflicts: bool,
    reviewing_duplicates: bool,
) -> bool {
    moving_count >= 10 || has_conflicts || reviewing_duplicates
}

fn same_path_component(left: Component<'_>, right: Component<'_>) -> bool {
    match (left, right) {
        (Component::Prefix(left), Component::Prefix(right)) => left
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&right.as_os_str().to_string_lossy()),
        (Component::RootDir, Component::RootDir) | (Component::CurDir, Component::CurDir) => true,
        (Component::Normal(left), Component::Normal(right)) => left
            .to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy()),
        (Component::ParentDir, Component::ParentDir) => true,
        _ => false,
    }
}

fn path_relative_to_mods(path: &Path, mods: &Path) -> String {
    let base: Vec<_> = mods.components().collect();
    let target: Vec<_> = path.components().collect();
    let mut common = 0;
    while common < base.len()
        && common < target.len()
        && same_path_component(base[common], target[common])
    {
        common += 1;
    }

    let mut relative = PathBuf::new();
    for component in &base[common..] {
        if matches!(component, Component::Normal(_)) {
            relative.push("..");
        } else {
            return path.display().to_string();
        }
    }
    for component in &target[common..] {
        match component {
            Component::Normal(value) => relative.push(value),
            Component::ParentDir => relative.push(".."),
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir => return path.display().to_string(),
        }
    }
    relative.display().to_string()
}

fn journal_item_details(item: &beamng_mods::JournalInspectionItem) -> Vec<String> {
    let path_status = |label: &str, path: &Path, status: &beamng_mods::PathPresence| {
        if path.as_os_str().is_empty() {
            format!("{label}: (não registrado)")
        } else {
            format!(
                "{label}: {} ({})",
                path.display(),
                match status {
                    beamng_mods::PathPresence::Present => "presente".to_owned(),
                    beamng_mods::PathPresence::Missing => "ausente".to_owned(),
                    beamng_mods::PathPresence::Unavailable(error) => {
                        format!("indisponível: {error}")
                    }
                }
            )
        }
    };
    let mut details = vec![
        path_status("Origem", &item.source, &item.source_status),
        path_status("Destino", &item.destination, &item.destination_status),
    ];
    if let (Some(temporary), Some(status)) = (&item.temporary, &item.temporary_status) {
        details.push(path_status("Temporário", temporary, status));
    } else {
        details.push("Temporário: (não registrado)".to_owned());
    }
    details
}

impl eframe::App for ManagerApp {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        if context.input(|input| input.viewport().close_requested())
            && self
                .close_guard
                .intercept_close_request(self.operation_receiver.is_some())
        {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.receive_scan_events(context);
        self.receive_operation_events(context);
        if self.close_guard.confirmation_pending {
            let mut open = true;
            let mut cancel_and_close = false;
            let mut continue_operation = false;
            let operation_active = self.operation_receiver.is_some();
            egui::Window::new("Fechar durante movimentação")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(context, |ui| {
                    if operation_active {
                        if self.close_guard.close_after_operation {
                            ui.label("Cancelamento solicitado. A janela permanecerá aberta até o worker terminar e atualizar os resultados.");
                            if ui.button("Manter janela aberta").clicked() {
                                continue_operation = true;
                            }
                        } else {
                            ui.label("A movimentação está ativa. Você pode pedir cancelamento seguro entre blocos/arquivos e aguardar o resultado, ou continuar a operação.");
                            ui.horizontal(|ui| {
                                if ui.button("Cancelar e aguardar resultado").clicked() {
                                    cancel_and_close = true;
                                }
                                if ui.button("Continuar operação").clicked() {
                                    continue_operation = true;
                                }
                            });
                        }
                    } else {
                        ui.label(
                            self.operation_summary
                                .as_deref()
                                .unwrap_or("Nenhuma movimentação está ativa."),
                        );
                        ui.label("O worker terminou; os resultados estão disponíveis na prévia.");
                        ui.horizontal(|ui| {
                            if ui.button("Fechar aplicativo").clicked() {
                                cancel_and_close = true;
                            }
                            if ui.button("Continuar usando").clicked() {
                                continue_operation = true;
                            }
                        });
                    }
                });
            if !open || continue_operation {
                self.close_guard.continue_operation();
            } else if cancel_and_close {
                if self.close_guard.confirm_cancel_and_close(operation_active) {
                    if let Some(cancel) = &self.operation_cancel {
                        cancel.store(true, Ordering::Relaxed);
                    }
                } else {
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        egui::TopBottomPanel::top("filters")
            .frame(
                egui::Frame::default()
                    .fill(APP_BACKGROUND)
                    .inner_margin(egui::Margin::symmetric(10.0, 7.0)),
            )
            .show(context, |ui| {
                if self.args.demo {
                    if let Some(path) = &self.active_directory {
                        ui.colored_label(
                            STATE_REVIEW,
                            format!(
                                "DEMO segura: somente arquivos sintéticos em {}",
                                path.parent().unwrap_or(path).display()
                            ),
                        );
                    }
                }
                ui.horizontal(|ui| {
                    ui.label("Buscar")
                        .on_hover_text("Buscar por título, nome do ZIP, autor ou etiqueta.");
                    draw_search_icon(ui);
                    ui.add_sized(
                        [220.0, 28.0],
                        egui::TextEdit::singleline(&mut self.search).hint_text("Buscar mods..."),
                    );
                    ui.label("Categoria");
                    egui::ComboBox::from_id_salt("category-filter")
                        .width(150.0)
                        .selected_text(&self.category_filter)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.category_filter,
                                "Todas".to_owned(),
                                "Todas",
                            );
                            for category in CATEGORIES {
                                ui.selectable_value(
                                    &mut self.category_filter,
                                    category.to_owned(),
                                    category,
                                );
                            }
                        });
                    ui.label("Estado");
                    egui::ComboBox::from_id_salt("state-filter")
                        .width(125.0)
                        .selected_text(&self.state_filter)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.state_filter,
                                "Todos".to_owned(),
                                "Todos",
                            );
                            for state in ["Ativo", "Desativado", "Ignorado", "Duplicados"] {
                                ui.selectable_value(
                                    &mut self.state_filter,
                                    state.to_owned(),
                                    state,
                                );
                            }
                        });
                    ui.menu_button("Filtros", |ui| {
                        ui.label("Subpasta");
                        egui::ComboBox::from_id_salt("subfolder-filter")
                            .selected_text(&self.subfolder_filter)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.subfolder_filter,
                                    "Todas".to_owned(),
                                    "Todas",
                                );
                                let subfolders: BTreeSet<_> =
                                    self.items.iter().map(subfolder_label).collect();
                                for subfolder in subfolders {
                                    ui.selectable_value(
                                        &mut self.subfolder_filter,
                                        subfolder.to_owned(),
                                        subfolder,
                                    );
                                }
                            });
                        ui.separator();
                        ui.label("O que muda");
                        egui::ComboBox::from_id_salt("what-changes-filter")
                            .selected_text(&self.what_changes_filter)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.what_changes_filter,
                                    "Todas".to_owned(),
                                    "Todas",
                                );
                                for tag in WHAT_CHANGES_TAGS {
                                    ui.selectable_value(
                                        &mut self.what_changes_filter,
                                        tag.to_owned(),
                                        tag,
                                    );
                                }
                            });
                        ui.checkbox(&mut self.include_secondary_tags, "Incluir secundárias")
                            .on_hover_text("Também considera as etiquetas secundárias ao filtrar.");
                    });
                    let actions_enabled = self.operation_receiver.is_none();
                    let has_active_duplicates = self.duplicate_paths_cache.iter().any(|path| {
                        self.items.iter().any(|item| {
                            &item.path == path && item.source_state == SourceState::Active
                        })
                    });
                    ui.menu_button("Ferramentas", |ui| {
                        if ui
                            .add_enabled(
                                has_active_duplicates && actions_enabled,
                                egui::Button::new("Revisar cópias extras"),
                            )
                            .clicked()
                        {
                            self.open_duplicate_preview();
                        }
                        if ui
                            .add_enabled(
                                !self.visible_indices_cache.is_empty() && actions_enabled,
                                egui::Button::new("Organizar por categoria"),
                            )
                            .clicked()
                        {
                            self.open_visible_category_preview();
                        }
                        ui.menu_button("Ações em lote", |ui| {
                            if ui
                                .add_enabled(
                                    !self.visible_indices_cache.is_empty() && actions_enabled,
                                    egui::Button::new("Ativar todos visíveis"),
                                )
                                .clicked()
                            {
                                self.open_filter_preview(SourceState::Active);
                            }
                            if ui
                                .add_enabled(
                                    !self.visible_indices_cache.is_empty() && actions_enabled,
                                    egui::Button::new("Desativar todos visíveis"),
                                )
                                .clicked()
                            {
                                self.open_filter_preview(SourceState::Disabled);
                            }
                        });
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if !self.search.trim().is_empty()
                        && ui
                            .button(format!(
                                "Busca: {} ✕",
                                truncate_text(self.search.trim(), 20)
                            ))
                            .clicked()
                    {
                        self.search.clear();
                    }
                    if self.category_filter != "Todas"
                        && ui
                            .button(format!("Categoria: {} ✕", self.category_filter))
                            .clicked()
                    {
                        self.category_filter = "Todas".to_owned();
                    }
                    if self.state_filter != "Todos"
                        && ui
                            .button(format!("Estado: {} ✕", self.state_filter))
                            .clicked()
                    {
                        self.state_filter = "Todos".to_owned();
                    }
                    if self.subfolder_filter != "Todas"
                        && ui
                            .button(format!("Subpasta: {} ✕", self.subfolder_filter))
                            .clicked()
                    {
                        self.subfolder_filter = "Todas".to_owned();
                    }
                    if self.what_changes_filter != "Todas"
                        && ui
                            .button(format!("O que muda: {} ✕", self.what_changes_filter))
                            .clicked()
                    {
                        self.what_changes_filter = "Todas".to_owned();
                    }
                    if self.include_secondary_tags && ui.button("Secundárias ✕").clicked() {
                        self.include_secondary_tags = false;
                    }
                });
            });
        self.refresh_catalog_caches();
        let selected_count = self
            .items
            .iter()
            .filter(|item| item.recognized && self.selected.contains(&item.path))
            .count();
        if selected_count > 0 {
            egui::TopBottomPanel::bottom("selection-actions")
                .frame(
                    egui::Frame::default()
                        .fill(FOOTER_BACKGROUND)
                        .inner_margin(egui::Margin::symmetric(10.0, 7.0)),
                )
                .show(context, |ui| {
                    ui.style_mut().visuals.override_text_color = Some(FOOTER_TEXT);
                    footer_action_row(ui, |ui| {
                        ui.label(format!("{selected_count} selecionados"));
                        let actions_enabled = self.operation_receiver.is_none();
                        if action_button(
                            ui,
                            "Ativar",
                            actions_enabled && !self.selected_items(SourceState::Active).is_empty(),
                            ACTION_BLUE,
                            Color32::WHITE,
                            ACTION_BLUE,
                        )
                        .clicked()
                        {
                            self.open_preview(SourceState::Active);
                        }
                        if action_button(
                            ui,
                            "Desativar",
                            actions_enabled
                                && !self.selected_items(SourceState::Disabled).is_empty(),
                            ACTION_CORAL,
                            Color32::WHITE,
                            ACTION_CORAL,
                        )
                        .clicked()
                        {
                            self.open_preview(SourceState::Disabled);
                        }
                        if action_button(
                            ui,
                            "Mover para a categoria",
                            actions_enabled,
                            ACTION_SECONDARY,
                            FOOTER_TEXT,
                            MUTED_TEXT,
                        )
                        .clicked()
                        {
                            self.open_category_preview();
                        }
                        if action_button(
                            ui,
                            "Limpar seleção",
                            true,
                            ACTION_SECONDARY,
                            FOOTER_TEXT,
                            MUTED_TEXT,
                        )
                        .clicked()
                        {
                            self.selected.clear();
                        }
                    });
                });
        }
        let mut manual_tag_update: Option<(PathBuf, Option<Vec<String>>)> = None;
        if self.details_open {
            egui::SidePanel::right("mod-details")
                .default_width(340.0)
                .min_width(260.0)
                .max_width(500.0)
                .resizable(true)
                .show(context, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(RichText::new("Detalhes do mod").heading())
                                    .selectable(false),
                            );
                            if ui.button("Fechar").clicked() {
                                self.details_open = false;
                            }
                        });
                        ui.separator();
                        let selected_item = self.detail_path.as_ref().and_then(|path| {
                            self.items.iter().find(|item| &item.path == path).cloned()
                        });
                        if let Some(item) = selected_item {
                            self.load_thumbnail(context, &item);
                            if let Some(texture) = self.detail_thumbnail_cache.get(&item.path) {
                                let size = texture.size_vec2();
                                let scale = (ui.available_width() / size.x.max(1.0)).min(1.0);
                                ui.vertical_centered(|ui| {
                                    ui.add(
                                        egui::Image::new(texture).fit_to_exact_size(size * scale),
                                    );
                                });
                            } else if let Some(texture) = self.thumbnail_cache.get(&item.path) {
                                let size = texture.size_vec2();
                                let scale = (320.0 / size.x.max(size.y)).min(1.0);
                                ui.vertical_centered(|ui| {
                                    ui.add(
                                        egui::Image::new(texture).fit_to_exact_size(size * scale),
                                    );
                                });
                            } else {
                                placeholder_preview(ui);
                            }
                            if !self.detail_thumbnail_missing.contains(&item.path) {
                                let button = if self.detail_thumbnail_loading.contains(&item.path) {
                                    ui.add_enabled(
                                        false,
                                        egui::Button::new("Carregando imagem maior..."),
                                    )
                                } else if self.detail_thumbnail_cache.contains_key(&item.path) {
                                    ui.add_enabled(
                                        false,
                                        egui::Button::new("Imagem em resolução maior"),
                                    )
                                } else {
                                    ui.button("Carregar imagem em resolução maior")
                                };
                                if button.clicked() {
                                    self.request_detail_thumbnail(context, &item);
                                }
                            }
                            ui.add(
                                egui::Label::new(RichText::new(&item.title).strong().size(18.0))
                                    .selectable(false),
                            );
                            ui.add(
                                egui::Label::new(format!(
                                    "por {}",
                                    item.author.as_deref().unwrap_or("—")
                                ))
                                .selectable(false),
                            );
                            ui.add(
                                egui::Label::new(format!(
                                    "Versão: {}",
                                    item.version.as_deref().unwrap_or("—")
                                ))
                                .selectable(false),
                            );
                            ui.add(
                                egui::Label::new(format!(
                                    "Tagline: {}",
                                    item.tag_line
                                        .as_deref()
                                        .filter(|tag_line| !tag_line.trim().is_empty())
                                        .unwrap_or("—")
                                ))
                                .selectable(false),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for tag in &item.tags {
                                    egui::Frame::default()
                                        .fill(Color32::from_rgb(56, 66, 75))
                                        .rounding(egui::Rounding::same(6.0))
                                        .inner_margin(egui::Margin::symmetric(7.0, 3.0))
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(tag).color(PRIMARY_TEXT),
                                                )
                                                .selectable(false),
                                            );
                                        });
                                }
                            });
                            ui.separator();
                            ui.add(
                                egui::Label::new(RichText::new("O que muda").strong())
                                    .selectable(false),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for (index, tag) in item.what_changes.iter().enumerate() {
                                    let label = if index == 0 {
                                        RichText::new(tag).strong().color(Color32::WHITE)
                                    } else {
                                        RichText::new(tag).size(11.0).color(MUTED_TEXT)
                                    };
                                    egui::Frame::default()
                                        .fill(Color32::from_rgb(35, 75, 58))
                                        .rounding(egui::Rounding::same(6.0))
                                        .inner_margin(egui::Margin::symmetric(7.0, 3.0))
                                        .show(ui, |ui| {
                                            ui.add(egui::Label::new(label).selectable(false));
                                        });
                                }
                            });
                            let mut edited_tags = item.what_changes.clone();
                            ui.horizontal_wrapped(|ui| {
                                for tag in WHAT_CHANGES_TAGS {
                                    let mut checked = edited_tags.iter().any(|value| value == tag);
                                    let response = ui.add_enabled(
                                        checked || edited_tags.len() < 3,
                                        egui::Checkbox::new(&mut checked, tag),
                                    );
                                    if response.changed() {
                                        if checked {
                                            edited_tags.push(tag.to_owned());
                                        } else {
                                            edited_tags.retain(|value| value != tag);
                                        }
                                    }
                                }
                            });
                            let canonical_tags = canonical_what_changes(&edited_tags);
                            if canonical_tags != item.what_changes {
                                manual_tag_update = Some((item.path.clone(), Some(canonical_tags)));
                            }
                            if ui.button("Restaurar etiquetas automáticas").clicked() {
                                manual_tag_update = Some((item.path.clone(), None));
                            }
                            if !item.dependencies.is_empty() {
                                ui.label(format!(
                                    "Dependências declaradas: {}",
                                    item.dependencies.join(", ")
                                ));
                            }
                            ui.separator();
                            ui.add(egui::Label::new("Descrição").selectable(false));
                            let mut description = if item.description.trim().is_empty() {
                                "—".to_owned()
                            } else {
                                item.description.clone()
                            };
                            egui::ScrollArea::vertical()
                                .id_salt("mod-description")
                                .max_height(150.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut description)
                                            .interactive(false)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(5),
                                    );
                                });
                            ui.separator();
                            egui::Grid::new("mod-properties")
                                .num_columns(2)
                                .striped(true)
                                .show(ui, |ui| {
                                    property_row(ui, "Categoria", &item.category);
                                    property_row(ui, "Estado", item.state.label());
                                    property_row(ui, "Subpasta", subfolder_label(&item));
                                    property_row(ui, "Tamanho", &format_size(item.size_bytes));
                                    property_row(
                                        ui,
                                        "Modificado",
                                        item.modified.as_deref().unwrap_or("—"),
                                    );
                                    property_row(ui, "Entradas ZIP", &item.zip_entries.to_string());
                                    property_row(
                                        ui,
                                        "Resource version",
                                        item.resource_version.as_deref().unwrap_or("—"),
                                    );
                                    property_row(
                                        ui,
                                        "Última atualização",
                                        item.last_update.as_deref().unwrap_or("—"),
                                    );
                                });
                            ui.add(
                                egui::Label::new(item.path.display().to_string())
                                    .selectable(false)
                                    .wrap(),
                            );
                            if ui.button("Copiar caminho").clicked() {
                                context.copy_text(item.path.display().to_string());
                                self.toast = Some("Caminho copiado.".to_owned());
                            }
                        } else {
                            ui.add(
                                egui::Label::new("Selecione um mod para ver os detalhes")
                                    .selectable(false),
                            );
                        }
                    });
                });
        }
        if let Some((path, tags)) = manual_tag_update {
            self.update_manual_tags(&path, tags);
        }
        egui::CentralPanel::default().show(context, |ui| {
            if let Some(error) = &self.scan_error {
                ui.colored_label(STATE_IGNORED, error);
            }
            if self.candidate_scan_pending {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Procurando pastas mods...");
                });
            } else if self.scan_receiver.is_some() && !self.scan_complete {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!(
                        "Carregando ZIPs e miniaturas... {} item(ns)",
                        self.items.len()
                    ));
                });
            } else if self.scan_complete && self.active_directory.is_some() {
                ui.label(format!("Leitura concluída: {} ZIP(s).", self.scan_total));
            }
            if self.active_directory.is_none() {
                self.show_folder_picker(ui);
                return;
            }
            let selected_visible = self
                .visible_indices_cache
                .iter()
                .filter(|index| {
                    let item = &self.items[**index];
                    item.recognized && self.selected.contains(&item.path)
                })
                .count();
            let (active_visible, disabled_visible) = self.visible_state_counts();
            ui.label(format!(
                "{} visíveis · {selected_visible} selecionados · {active_visible} ativos / {disabled_visible} desativados",
                self.visible_indices_cache.len()
            ));
            let duplicates = self.duplicate_paths_cache.clone();
            let visible = self.visible_indices_cache.clone();
            let column_widths = self.column_widths;
            egui::Frame::default()
                .fill(TABLE_HEADER_BACKGROUND)
                .stroke(egui::Stroke::new(1.0_f32, CONTROL_BORDER))
                .inner_margin(egui::Margin::symmetric(0.0, 5.0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.horizontal(|ui| {
                        let selectable_visible: Vec<_> = visible
                            .iter()
                            .filter_map(|index| self.items.get(*index))
                            .filter(|item| item.recognized)
                            .collect();
                        let mut checked = !selectable_visible.is_empty()
                            && selectable_visible
                                .iter()
                                .all(|item| self.selected.contains(&item.path));
                        let header_checkbox = ui.allocate_ui_with_layout(
                            egui::vec2(26.0, 24.0),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| custom_checkbox(ui, &mut checked, !selectable_visible.is_empty()),
                        );
                        if header_checkbox.inner.clicked() {
                            for item in selectable_visible {
                                if checked {
                                    self.selected.insert(item.path.clone());
                                } else {
                                    self.selected.remove(&item.path);
                                }
                            }
                        }
                        header_checkbox
                            .response
                            .on_hover_text("Selecionar ou desmarcar todos os mods visíveis.");
                        ui.add_sized([40.0, 20.0], egui::Label::new(""));
                        self.sort_header(ui, "Mod", SortColumn::Title, 0);
                        self.sort_header(ui, "Autor", SortColumn::Author, 1);
                        self.sort_header(ui, "Versão", SortColumn::Version, 2);
                        self.sort_header(ui, "Categoria · Subpasta", SortColumn::Category, 3);
                        self.sort_header(ui, "O que muda", SortColumn::WhatChanges, 4);
                        self.sort_header(ui, "Estado", SortColumn::State, 5);
                        self.sort_header(ui, "Tamanho", SortColumn::Size, 6);
                    });
                });
            if visible.is_empty() && self.scan_complete {
                ui.centered_and_justified(|ui| {
                    ui.label("Nenhum item corresponde aos filtros atuais.");
                });
                return;
            }
            let mut visible_thumbnail_paths = HashSet::new();
            egui::ScrollArea::vertical().show_rows(ui, 42.0, visible.len(), |ui, row_range| {
                for row_index in row_range {
                    let item_index = visible[row_index];
                    let item = self.items[item_index].clone();
                    visible_thumbnail_paths.insert(item.path.clone());
                    let is_selected = self.selected.contains(&item.path);
                    let duplicate = duplicates.contains(&item.path);
                    let is_detail = self.detail_path.as_ref() == Some(&item.path);
                    let fill = if is_detail {
                        TABLE_ROW_SELECTED
                    } else if row_index % 2 == 0 {
                        TABLE_ROW_ODD
                    } else {
                        TABLE_ROW_EVEN
                    };
                    let available_width = ui.available_width();
                    let (row_rect, row_response) = ui.allocate_exact_size(
                        egui::vec2(available_width, 42.0),
                        egui::Sense::click(),
                    );
                    ui.painter().rect_filled(row_rect, 0.0, fill);
                    if duplicate {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(
                                row_rect.min,
                                egui::pos2(row_rect.min.x + 3.0, row_rect.max.y),
                            ),
                            0.0,
                            DUPLICATE_ACCENT,
                        );
                    }
                    let mut checkbox_rect = egui::Rect::NOTHING;
                    let mut preview_rect = egui::Rect::NOTHING;
                    let mut state_rect = egui::Rect::NOTHING;
                    let mut state_action = None;
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.horizontal(|ui| {
                            ui.set_min_height(42.0);
                            let mut checked = is_selected;
                            let checkbox = ui.allocate_ui_with_layout(
                                egui::vec2(26.0, 38.0),
                                egui::Layout::centered_and_justified(
                                    egui::Direction::LeftToRight,
                                ),
                                |ui| custom_checkbox(ui, &mut checked, item.recognized),
                            );
                            checkbox_rect = checkbox.inner.rect;
                            if checkbox.inner.clicked() {
                                if checked {
                                    self.selected.insert(item.path.clone());
                                } else {
                                    self.selected.remove(&item.path);
                                }
                            }
                            self.load_thumbnail(context, &item);
                            let (image_rect, _) =
                                ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                            preview_rect = image_rect;
                            if let Some(texture) = self.thumbnail_cache.get(&item.path) {
                                ui.put(
                                    image_rect,
                                    egui::Image::new(texture)
                                        .fit_to_exact_size(image_rect.size())
                                        .rounding(egui::Rounding::same(4.0)),
                                );
                            } else {
                                draw_placeholder(ui, image_rect);
                            }
                            ui.allocate_ui_with_layout(
                                egui::vec2(column_widths[0], 38.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.add_sized(
                                        [column_widths[0], 21.0],
                                        egui::Label::new(
                                            RichText::new(truncate_text(&item.title, 30))
                                                .strong()
                                                .size(15.0)
                                                .color(Color32::WHITE),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                    ui.add_sized(
                                        [column_widths[0], 16.0],
                                        egui::Label::new(
                                            RichText::new(truncate_text(&item.name, 34))
                                                .size(10.0)
                                                .color(MUTED_TEXT),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    )
                                    .on_hover_text(format!(
                                        "{}\n{}\n{}",
                                        item.title,
                                        item.name,
                                        item.path.display()
                                    ));
                                },
                            );
                            add_list_cell(
                                ui,
                                column_widths[1],
                                item.author.as_deref().unwrap_or("—"),
                            );
                            add_list_cell(
                                ui,
                                column_widths[2],
                                item.version.as_deref().unwrap_or("—"),
                            );
                            let category_subfolder =
                                format!("{} · {}", item.category, subfolder_label(&item));
                            add_list_cell(ui, column_widths[3], &category_subfolder);
                            add_what_changes_cell(ui, column_widths[4], &item.what_changes);
                            let (state_label, state_color) = match item.state {
                                ModState::Active => ("Ativo", ACTION_GREEN),
                                ModState::Disabled => ("Desativado", ACTION_SLATE),
                                ModState::Ignored => ("Ignorado", STATE_IGNORED),
                            };
                            let state_response = ui.add_sized(
                                [column_widths[5], 30.0],
                                egui::Button::new(
                                    RichText::new(state_label)
                                        .strong()
                                        .size(11.0)
                                        .color(Color32::WHITE),
                                )
                                .fill(state_color)
                                .stroke(egui::Stroke::NONE)
                                .rounding(egui::Rounding::same(6.0))
                                .sense(if item.recognized {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::hover()
                                }),
                            );
                            state_rect = state_response.rect;
                            if state_response.clicked() {
                                state_action = match item.state {
                                    ModState::Active => Some(SourceState::Disabled),
                                    ModState::Disabled => Some(SourceState::Active),
                                    ModState::Ignored => None,
                                };
                            }
                            if duplicate {
                                state_response.on_hover_text(
                                    "Cópia idêntica confirmada. Clique para abrir a prévia; nunca move diretamente.",
                                );
                            } else if item.recognized {
                                state_response.on_hover_text(
                                    "Clique para abrir a prévia da alteração de estado.",
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add_sized(
                                        [column_widths[6], 38.0],
                                        egui::Label::new(format_size(item.size_bytes))
                                            .selectable(false),
                                    );
                                },
                            );
                        });
                    });
                    if let Some(action) = state_action {
                        self.open_item_preview(item.clone(), action);
                    }
                    if row_response.clicked() {
                        if let Some(pointer) = context.pointer_interact_pos() {
                            if !checkbox_rect.contains(pointer)
                                && !preview_rect.contains(pointer)
                                && !state_rect.contains(pointer)
                            {
                                self.detail_path = Some(item.path.clone());
                                self.details_open = true;
                            }
                        }
                    }
                }
            });
            let detail_path = self.detail_path.as_ref();
            self.thumbnail_cache.retain(|path, _| {
                visible_thumbnail_paths.contains(path)
                    || (self.details_open && detail_path == Some(path))
            });
            let detail_is_open = self.details_open;
            let selected_detail = detail_path.cloned();
            self.detail_thumbnail_cache.retain(|path, _| {
                detail_is_open && selected_detail.as_ref() == Some(path)
            });
            egui::CollapsingHeader::new("Resumo por grupo")
                .default_open(false)
                .show(ui, |ui| {
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (group, active, disabled) in self.visible_group_counts() {
                                ui.label(format!("{group}: {active} ativos / {disabled} desativados"));
                            }
                        });
                    });
                });
        });
        if let Some(preview) = &mut self.preview {
            let mut confirm = false;
            let mut close_requested = false;
            let operation_active = self.operation_receiver.is_some();
            let operation_finished = !operation_active && self.operation_result.is_some();
            if !operation_active && context.input(|input| input.key_pressed(egui::Key::Escape)) {
                close_requested = true;
            }
            let screen_rect = context.screen_rect();
            egui::Area::new(egui::Id::new("movement-preview-backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen_rect.min)
                .interactable(true)
                .show(context, |ui| {
                    ui.set_min_size(screen_rect.size());
                    let backdrop_rect =
                        egui::Rect::from_min_size(screen_rect.min, screen_rect.size());
                    ui.painter()
                        .rect_filled(backdrop_rect, 0.0, Color32::from_black_alpha(180));
                    ui.interact(
                        backdrop_rect,
                        egui::Id::new("movement-preview-blocker"),
                        egui::Sense::click(),
                    );
                });
            egui::Window::new(if operation_finished {
                "Movimentação concluída"
            } else {
                "Prévia da movimentação"
            })
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(true)
                .default_width(850.0)
                .show(context, |ui| {
                    ui.set_min_width(760.0);
                    ui.heading(&preview.title);
                    let conflict_count = preview.plans.iter().filter(|plan| plan.conflict).count();
                    let movable_count = preview
                        .plans
                        .iter()
                        .filter(|plan| plan_can_move(plan.conflict, plan.same_path))
                        .count();
                    let total_bytes: u64 = preview
                        .plans
                        .iter()
                        .filter(|plan| plan_can_move(plan.conflict, plan.same_path))
                        .map(|plan| plan.item.size_bytes)
                        .sum();
                    if operation_finished {
                        if let Some(result) = &self.operation_result {
                            ui.horizontal_wrapped(|ui| {
                                status_badge(
                                    ui,
                                    &format!("{} Movidos", result.moved),
                                    PREVIEW_READY,
                                    Color32::from_rgb(35, 75, 58),
                                );
                                status_badge(
                                    ui,
                                    &format!(
                                        "{} Ignorados por conflito",
                                        result.ignored_conflicts
                                    ),
                                    PREVIEW_CONFLICT,
                                    Color32::from_rgb(74, 52, 31),
                                );
                                status_badge(
                                    ui,
                                    &format!("{} Falhas", result.failed),
                                    PREVIEW_FAILURE,
                                    Color32::from_rgb(76, 39, 43),
                                );
                            });
                            if result.cancelled > 0 || result.not_attempted > 0 {
                                ui.small(format!(
                                    "{} cancelados · {} não tentados",
                                    result.cancelled, result.not_attempted
                                ));
                            }
                            if let Some(detail) = &result.detail {
                                ui.colored_label(
                                    if result.failed > 0 {
                                        PREVIEW_FAILURE
                                    } else {
                                        PREVIEW_CONFLICT
                                    },
                                    detail,
                                );
                            }
                        }
                    } else {
                        let ready_label = if self.args.what_if {
                            format!("{movable_count} Simulados")
                        } else {
                            format!("{movable_count} Prontos para mover")
                        };
                        ui.horizontal_wrapped(|ui| {
                            status_badge(
                                ui,
                                &ready_label,
                                PREVIEW_READY,
                                Color32::from_rgb(35, 75, 58),
                            );
                            status_badge(
                                ui,
                                &format!("{conflict_count} Conflitos (ignorados)"),
                                PREVIEW_CONFLICT,
                                Color32::from_rgb(74, 52, 31),
                            );
                            status_badge(
                                ui,
                                &format!("Tamanho: {}", format_size(total_bytes)),
                                PREVIEW_NEUTRAL,
                                Color32::from_rgb(54, 63, 70),
                            );
                        });
                    }
                    let warning = egui::Frame::default()
                        .fill(Color32::from_rgba_unmultiplied(160, 110, 30, 75))
                        .stroke(egui::Stroke::new(1.0_f32, CONTROL_BORDER))
                        .rounding(egui::Rounding::same(7.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.colored_label(DUPLICATE_ACCENT, "⚠");
                                ui.label(
                                    "Feche o BeamNG.drive e faça backup do db.json antes de mover.",
                                );
                            });
                        });
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            warning.response.rect.left_top(),
                            egui::vec2(4.0, warning.response.rect.height()),
                        ),
                        0.0,
                        DUPLICATE_ACCENT,
                    );
                    if operation_active {
                        if let Some(progress) = &self.operation_progress {
                        let phase = match progress.phase {
                            beamng_mods::MovePhase::Validating => "Validando",
                            beamng_mods::MovePhase::Moving => "Movendo",
                            beamng_mods::MovePhase::Completed => "Concluído",
                        };
                        if progress.phase == beamng_mods::MovePhase::Completed {
                            ui.label(format!(
                                "{phase}: {}/{} arquivo(s)",
                                progress.completed_files, progress.total_files
                            ));
                        } else {
                            ui.label(format!(
                                "{phase}: {}/{} arquivo(s) | {} / {}",
                                progress.completed_files,
                                progress.total_files,
                                format_size(progress.current_bytes),
                                format_size(progress.total_bytes)
                            ));
                        }
                        if let Some(path) = &progress.current_source {
                            ui.small(path.display().to_string());
                        }
                        } else {
                            ui.small("Preparando a movimentação…");
                        }
                    }
                    if self.args.what_if {
                        ui.colored_label(
                            STATE_REVIEW,
                            "WhatIf: nenhuma pasta ou arquivo será alterado.",
                        );
                    }
                    if !preview.dependency_warnings.is_empty() {
                        ui.separator();
                        ui.colored_label(
                            STATE_REVIEW,
                            "Esta biblioteca pode ser usada por outros mods ativos:",
                        );
                        for (name, explicit) in &preview.dependency_warnings {
                            ui.label(format!(
                                "{} — {}",
                                name,
                                if *explicit {
                                    "dependência declarada no info.json"
                                } else {
                                    "possível dependência por correspondência de metadados"
                                }
                            ));
                        }
                        ui.checkbox(
                            &mut preview.dependency_confirmed,
                            "Confirmo que revisei os mods dependentes listados.",
                        );
                    }
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        for plan in &preview.plans {
                            let source_full = plan.item.path.display().to_string();
                            let source_relative = self
                                .active_directory
                                .as_deref()
                                .map(|mods| path_relative_to_mods(&plan.item.path, mods))
                                .unwrap_or_else(|| source_full.clone());
                            let destination_full = plan.destination.display().to_string();
                            let destination_relative = self
                                .active_directory
                                .as_deref()
                                .map(|mods| path_relative_to_mods(&plan.destination, mods))
                                .unwrap_or_else(|| destination_full.clone());
                            let (status_label, status_color, status_fill) = preview_plan_badge(
                                plan,
                                operation_finished,
                                self.args.what_if,
                            );
                            let accent = if plan.conflict {
                                PREVIEW_CONFLICT
                            } else if status_label == "Falha" {
                                PREVIEW_FAILURE
                            } else if plan.same_path {
                                PREVIEW_NEUTRAL
                            } else if status_label == "Simulação" {
                                ACTION_BLUE
                            } else {
                                PREVIEW_READY
                            };
                            let card = egui::Frame::default()
                                .fill(TABLE_ROW_ODD)
                                .stroke(egui::Stroke::new(1.0_f32, CONTROL_BORDER))
                                .rounding(egui::Rounding::same(6.0))
                                .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&plan.item.name).strong())
                                            .on_hover_text(&source_full);
                                        status_badge(
                                            ui,
                                            status_label,
                                            status_color,
                                            status_fill,
                                        );
                                    });
                                    let path_line =
                                        format!("{source_relative} → {destination_relative}");
                                    ui.add(egui::Label::new(path_line).truncate())
                                        .on_hover_text(format!(
                                            "{source_full} → {destination_full}"
                                        ));
                                    if plan.conflict {
                                        ui.colored_label(PREVIEW_CONFLICT, &plan.status);
                                    } else if operation_finished
                                        && (plan.status.starts_with("Falha")
                                            || plan.status.starts_with("Cancelado")
                                            || plan.status.starts_with("Nao tentado"))
                                    {
                                        ui.colored_label(PREVIEW_FAILURE, &plan.status);
                                    }
                                });
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    card.response.rect.left_top(),
                                    egui::vec2(4.0, card.response.rect.height()),
                                ),
                                2.0,
                                accent,
                            );
                        }
                    });
                    if operation_active {
                        ui.horizontal(|ui| {
                            ui.label("Operação em andamento. A cópia cancelável para entre blocos de 1 MiB; renomeações atômicas terminam antes do cancelamento do próximo arquivo.");
                            if ui.button("Cancelar após arquivo atual").clicked() {
                                if let Some(cancel) = &self.operation_cancel {
                                    cancel.store(true, Ordering::Relaxed);
                                }
                            }
                        });
                    } else if operation_finished || self.args.what_if {
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.button("Concluir").clicked() {
                                    close_requested = true;
                                }
                            },
                        );
                    } else {
                        ui.separator();
                        ui.horizontal(|ui| {
                            if confirmation_input_visible(
                                preview.confirmation_required,
                                movable_count,
                                self.args.what_if,
                                operation_active,
                                operation_finished,
                            ) {
                                ui.label("Digite SIM para confirmar:");
                                ui.add_sized(
                                    [90.0, 26.0],
                                    egui::TextEdit::singleline(&mut preview.confirmation)
                                        .hint_text("SIM")
                                        .char_limit(3),
                                );
                            }
                            let dependencies_confirmed = preview.dependency_warnings.is_empty()
                                || preview.dependency_confirmed;
                            let confirmation_entered = !preview.confirmation_required
                                || preview.confirmation == "SIM";
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if movable_count > 0
                                        && ui
                                            .add_enabled(
                                                dependencies_confirmed && confirmation_entered,
                                                egui::Button::new(format!(
                                                    "Mover {movable_count} mods"
                                                ))
                                                .fill(ACTION_GREEN),
                                            )
                                            .clicked()
                                    {
                                        confirm = true;
                                    }
                                    if ui.button("Cancelar").clicked() {
                                        close_requested = true;
                                    }
                                },
                            );
                        });
                    }
                });
            if confirm {
                self.execute_preview();
            } else if close_requested && self.operation_receiver.is_none() {
                self.preview = None;
            }
        }
        if let Some(error) = self.journal_report_error.as_ref() {
            egui::TopBottomPanel::bottom("journal-report-error").show(context, |ui| {
                ui.colored_label(STATE_IGNORED, format!("Journal: {error}"));
            });
        }
        if self.journal_report_open {
            egui::Window::new("Operações incompletas para revisar")
                .open(&mut self.journal_report_open)
                .collapsible(false)
                .resizable(true)
                .default_width(620.0)
                .show(context, |ui| {
                    ui.label(
                        "Inspeção somente leitura. Nenhuma recuperação automática será executada.",
                    );
                    ui.label(
                        "O jogo mantém o estado dos mods em db.json. Faça backup dele e feche o BeamNG.drive antes de mover.",
                    );
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for inspection in journal_inspections_needing_attention(
                                &self.journal_inspections,
                            ) {
                                ui.separator();
                                ui.strong(format!(
                                    "Operação {}{}",
                                    inspection.operation_id,
                                    if inspection.incomplete {
                                        " — incompleta"
                                    } else {
                                        " — concluída"
                                    }
                                ));
                                for item in &inspection.items {
                                    for detail in journal_item_details(item) {
                                        ui.small(detail);
                                    }
                                    ui.label(format!("Estado: {}; {}", item.state, item.report));
                                }
                            }
                        });
                });
        }
        if let Some(message) = &self.toast {
            let mut open = true;
            let mut close_requested = false;
            egui::Window::new("Resultado da operação")
                .open(&mut open)
                .collapsible(false)
                .show(context, |ui| {
                    ui.label(message);
                    if ui.button("Fechar").clicked() {
                        close_requested = true;
                    }
                });
            if !open || close_requested {
                self.toast = None;
            }
        }
        if self.args.timing && !self.window_drawn_reported {
            eprintln!(
                "[timing] first_update_frame_ms={}",
                self.timing_started.elapsed().as_millis()
            );
            self.window_drawn_reported = true;
        }
        if self.args.timing
            && !self.first_row_reported
            && !self.items.is_empty()
            && !self.visible_indices_cache.is_empty()
        {
            eprintln!(
                "[timing] first_row_ms={}",
                self.timing_started.elapsed().as_millis()
            );
            self.first_row_reported = true;
        }
    }
}

impl ManagerApp {
    fn show_folder_picker(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.heading("Selecione a pasta ativa de mods");
            if self.candidates.len() > 1 {
                let selected_text = self
                    .candidates
                    .get(self.selected_candidate)
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "Escolha uma pasta".to_owned());
                egui::ComboBox::from_id_salt("mods-folder")
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        for (index, candidate) in self.candidates.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.selected_candidate,
                                index,
                                candidate.display().to_string(),
                            );
                        }
                    });
                if ui.button("Usar pasta selecionada").clicked() {
                    self.active_directory = self.candidates.get(self.selected_candidate).cloned();
                    self.begin_scan();
                }
            }
            if self.candidates.is_empty() {
                ui.label("Nao encontrei automaticamente uma pasta mods.");
            }
            if ui.button("Escolher pasta...").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Selecione a pasta mods")
                    .pick_folder()
                {
                    self.active_directory = Some(path);
                    self.begin_scan();
                }
            }
        });
    }
}

fn action_label(action: SourceState) -> &'static str {
    match action {
        SourceState::Active => "Ativar",
        SourceState::Disabled => "Desativar",
    }
}

fn category_target_directory<'a>(
    source_state: SourceState,
    active: &'a Path,
    disabled: Option<&'a Path>,
) -> Option<&'a Path> {
    match source_state {
        SourceState::Active => Some(active),
        SourceState::Disabled => disabled,
    }
}

fn destination_conflict_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn confirmation_input_visible(
    confirmation_required: bool,
    movable_count: usize,
    what_if: bool,
    operation_active: bool,
    operation_finished: bool,
) -> bool {
    confirmation_required
        && movable_count > 0
        && !what_if
        && !operation_active
        && !operation_finished
}

fn plan_can_move(conflict: bool, same_path: bool) -> bool {
    !conflict && !same_path
}

fn preview_plan_badge(
    plan: &PlannedMove,
    operation_finished: bool,
    what_if: bool,
) -> (&'static str, Color32, Color32) {
    if plan.conflict {
        (
            "Conflito (não será movido)",
            PREVIEW_CONFLICT,
            Color32::from_rgb(74, 52, 31),
        )
    } else if plan.same_path {
        (
            "Já organizado",
            PREVIEW_NEUTRAL,
            Color32::from_rgb(54, 63, 70),
        )
    } else if !operation_finished && what_if {
        (
            "Simulação",
            Color32::from_rgb(147, 197, 253),
            Color32::from_rgb(36, 57, 78),
        )
    } else if !operation_finished {
        (
            "Pronto para mover",
            PREVIEW_READY,
            Color32::from_rgb(35, 75, 58),
        )
    } else if plan.status == "Movido" {
        ("Movido", PREVIEW_READY, Color32::from_rgb(35, 75, 58))
    } else if plan.status.starts_with("Falha") {
        ("Falha", PREVIEW_FAILURE, Color32::from_rgb(76, 39, 43))
    } else if plan.status.starts_with("Cancelado") {
        ("Cancelado", PREVIEW_NEUTRAL, Color32::from_rgb(54, 63, 70))
    } else if plan.status.starts_with("Não tentado") || plan.status.starts_with("Nao tentado") {
        (
            "Não tentado",
            PREVIEW_NEUTRAL,
            Color32::from_rgb(54, 63, 70),
        )
    } else {
        ("Não movido", PREVIEW_NEUTRAL, Color32::from_rgb(54, 63, 70))
    }
}

fn status_badge(ui: &mut egui::Ui, text: &str, foreground: Color32, background: Color32) {
    egui::Frame::default()
        .fill(background)
        .stroke(egui::Stroke::new(1.0_f32, foreground))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(foreground).strong());
        });
}

fn journal_inspections_needing_attention(
    inspections: &[JournalInspection],
) -> impl Iterator<Item = &JournalInspection> {
    inspections
        .iter()
        .filter(|inspection| inspection.incomplete)
}

fn dependency_warnings(
    items: &[ModItem],
    plans: &[PlannedMove],
    action: SourceState,
) -> Vec<(String, bool)> {
    if action != SourceState::Disabled {
        return Vec::new();
    }
    let mut warnings = Vec::new();
    for plan in plans
        .iter()
        .filter(|plan| plan.item.what_changes.iter().any(|tag| tag == "Biblioteca"))
    {
        let aliases: Vec<String> = [
            plan.item.name.as_str(),
            plan.item.title.as_str(),
            plan.item
                .name
                .strip_suffix(".zip")
                .unwrap_or(&plan.item.name),
        ]
        .into_iter()
        .map(normalize_dependency_match)
        .filter(|alias| alias.chars().count() >= 4)
        .collect();
        for item in items.iter().filter(|item| {
            item.state == ModState::Active && item.path != plan.item.path && item.recognized
        }) {
            let explicit = item.dependencies.iter().any(|dependency| {
                let dependency = normalize_dependency_match(dependency);
                aliases.iter().any(|alias| {
                    dependency == *alias
                        || dependency.contains(alias)
                        || alias.contains(&dependency)
                })
            });
            let possible = item.dependencies.is_empty()
                && aliases.iter().any(|alias| {
                    [
                        item.name.as_str(),
                        item.title.as_str(),
                        item.description.as_str(),
                        item.tags.join(" ").as_str(),
                    ]
                    .iter()
                    .any(|text| normalize_dependency_match(text).contains(alias))
                });
            if explicit || possible {
                warnings.push((item.name.clone(), explicit));
            }
        }
    }
    warnings.sort_by_key(|(name, explicit)| (!explicit, name.to_lowercase()));
    warnings.dedup();
    warnings
}

fn normalize_dependency_match(value: &str) -> String {
    fold_search(value)
        .split(|character: char| !character.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beamng_mods::{create_zip, MovePhase, MANAGED_FOLDERS};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn typed_confirmation_threshold_matches_batch_rules() {
        assert!(!typed_confirmation_required(1, false, false));
        assert!(!typed_confirmation_required(9, false, false));
        assert!(typed_confirmation_required(10, false, false));
        assert!(typed_confirmation_required(1, true, false));
        assert!(typed_confirmation_required(1, false, true));
    }

    #[test]
    fn preview_confirmation_only_shows_when_action_is_pending() {
        assert!(confirmation_input_visible(true, 2, false, false, false));
        assert!(!confirmation_input_visible(true, 0, false, false, false));
        assert!(!confirmation_input_visible(true, 2, true, false, false));
        assert!(!confirmation_input_visible(true, 2, false, true, false));
        assert!(!confirmation_input_visible(true, 2, false, false, true));
    }

    #[test]
    fn operation_result_counts_moves_conflicts_failures_and_cancellations() {
        let outcomes = [
            MoveOutcome::Moved,
            MoveOutcome::Moved,
            MoveOutcome::Failed("synthetic failure".to_owned()),
            MoveOutcome::Cancelled,
            MoveOutcome::NotAttempted,
        ];
        let summary = summarize_move_outcomes(2, outcomes.iter());

        assert_eq!(
            summary,
            OperationResultSummary {
                moved: 2,
                ignored_conflicts: 2,
                failed: 1,
                cancelled: 1,
                not_attempted: 1,
                detail: None,
            }
        );
    }

    #[test]
    fn conflicts_skip_only_conflicted_plans() {
        let plans = [(false, false), (true, false), (false, true)];
        let movable = plans
            .iter()
            .filter(|(conflict, same_path)| plan_can_move(*conflict, *same_path))
            .count();

        assert_eq!(movable, 1);
    }

    #[test]
    fn category_organization_preserves_active_and_disabled_roots() {
        let root = temp_dir();
        let active = root.join("mods");
        let disabled = root.join("mods-desativados");
        let active_target =
            category_target_directory(SourceState::Active, &active, Some(&disabled))
                .expect("active target");
        let disabled_target =
            category_target_directory(SourceState::Disabled, &active, Some(&disabled))
                .expect("disabled target");
        let active_destination = destination_path(
            active_target,
            Some("Mecanica-gameplay"),
            "synthetic-mod.zip",
        )
        .expect("active destination");
        let disabled_destination = destination_path(
            disabled_target,
            Some("Mecanica-gameplay"),
            "synthetic-mod.zip",
        )
        .expect("disabled destination");

        assert_eq!(
            active_destination,
            active.join("Mecanica-gameplay").join("synthetic-mod.zip")
        );
        assert_eq!(
            disabled_destination,
            disabled.join("Mecanica-gameplay").join("synthetic-mod.zip")
        );
        assert_ne!(
            destination_conflict_key(&active_destination),
            destination_conflict_key(&disabled_destination)
        );
        assert!(category_target_directory(SourceState::Disabled, &active, None).is_none());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn completed_journals_are_not_shown_as_incomplete() {
        let inspections = vec![
            JournalInspection {
                operation_id: "completed".to_owned(),
                items: Vec::new(),
                incomplete: false,
            },
            JournalInspection {
                operation_id: "needs-review".to_owned(),
                items: Vec::new(),
                incomplete: true,
            },
        ];

        let operation_ids: Vec<_> = journal_inspections_needing_attention(&inspections)
            .map(|inspection| inspection.operation_id.as_str())
            .collect();
        assert_eq!(operation_ids, ["needs-review"]);
    }

    #[test]
    fn preview_paths_are_relative_to_mods_including_disabled_sibling() {
        let root = temp_dir();
        let mods = root.join("mods");
        let active = mods.join("Vehicles").join("car.zip");
        let disabled = root.join("mods-desativados").join("car.zip");

        assert_eq!(
            path_relative_to_mods(&active, &mods),
            format!("Vehicles{}car.zip", std::path::MAIN_SEPARATOR)
        );
        assert_eq!(
            path_relative_to_mods(&disabled, &mods),
            format!(
                "..{}mods-desativados{}car.zip",
                std::path::MAIN_SEPARATOR,
                std::path::MAIN_SEPARATOR
            )
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn footer_actions_remain_bounded_and_scroll_horizontally_at_minimum_width() {
        let context = egui::Context::default();
        let mut action_row_rect = egui::Rect::NOTHING;
        let mut content_width = 0.0;
        let mut central_height = 0.0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1_000.0, 640.0),
            )),
            ..Default::default()
        };
        let _ = context.run(input, |context| {
            egui::TopBottomPanel::bottom("footer-layout-test").show(context, |ui| {
                let (rect, content_size) = footer_action_row(ui, |ui| {
                    for index in 0..10 {
                        ui.add_sized([130.0, 30.0], egui::Button::new(format!("Action {index}")));
                    }
                });
                action_row_rect = rect;
                content_width = content_size.x;
            });
            egui::CentralPanel::default().show(context, |ui| {
                central_height = ui.available_height();
            });
        });

        assert!(action_row_rect.height() <= 50.0);
        assert!(content_width > action_row_rect.width());
        assert!(central_height > 500.0);
    }

    fn temp_dir() -> PathBuf {
        let path = std::env::temp_dir()
            .join("beamng-mods-gui-tests")
            .join(format!(
                "gui-{}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
        std::fs::create_dir_all(&path).expect("temporary directory");
        path
    }

    fn add_recognized_zip(directory: &Path, name: &str) {
        std::fs::create_dir_all(directory).expect("zip directory");
        create_zip(&directory.join(name), &[("vehicles/car/main.dae", b"")])
            .expect("recognized zip");
    }

    #[test]
    fn demo_fixtures_are_isolated_and_include_feature_examples() {
        let root = temp_dir();
        let (mods, disabled) = create_demo_fixtures(&root).expect("demo fixtures");
        assert!(validate_disabled_path(&mods, &disabled).is_ok());
        assert!(root.join("appdata").is_dir());
        let (candidates, errors) = collect_zip_candidates(&mods, &disabled);
        assert!(errors.is_empty());
        assert_eq!(candidates.len(), 6);

        let mut items = Vec::new();
        for candidate in candidates {
            let mut item =
                beamng_mods::inspect_mod_with_source(&candidate.path, candidate.source_state)
                    .expect("inspect demo ZIP");
            item.subfolder = candidate.subfolder;
            items.push(item);
        }
        assert_eq!(duplicate_groups(&items).len(), 1);
        let duplicate_items: Vec<_> = items
            .iter()
            .filter(|item| item.name == "duplicate.zip")
            .collect();
        assert_eq!(duplicate_items.len(), 2);
        assert!(duplicate_items
            .iter()
            .all(|item| item.what_changes.iter().any(|tag| tag == "UI")));
        assert!(items
            .iter()
            .any(|item| item.what_changes.iter().any(|tag| tag == "UI")));
        assert!(items
            .iter()
            .any(|item| item.dependencies.iter().any(|dep| dep == "Demo Library")));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn large_demo_plan_and_scaled_fixtures_have_exact_count_sizes_and_conflict() {
        const LARGE_BYTES: u64 = 120 * 1024 * 1024;
        let plan = large_demo_specs(LARGE_BYTES, 64 * 1024, 16 * 1024);
        assert_eq!(plan.len(), 200);
        assert_eq!(
            plan.iter()
                .filter(|spec| spec.payload_bytes == LARGE_BYTES)
                .count(),
            2
        );
        assert_eq!(
            plan.iter()
                .filter(|spec| spec.name == "demo-conflict.zip")
                .count(),
            2
        );
        assert!(plan
            .iter()
            .filter(|spec| spec.name != "demo-conflict.zip" && spec.payload_bytes != LARGE_BYTES)
            .map(|spec| spec.payload_bytes)
            .collect::<HashSet<_>>()
            .len()
            > 1);

        let root = temp_dir();
        let (mods, disabled) = create_large_demo_fixtures_with_sizes(&root, 4 * 1024, 512, 128)
            .expect("scaled large demo fixtures");
        let (candidates, errors) = collect_zip_candidates(&mods, &disabled);
        assert!(errors.is_empty());
        assert_eq!(candidates.len(), 200);
        assert_eq!(
            std::fs::read_dir(&mods).expect("active entries").count()
                + std::fs::read_dir(&disabled)
                    .expect("disabled entries")
                    .count(),
            200
        );
        for candidate in &candidates {
            assert!(
                beamng_mods::inspect_archive(&candidate.path)
                    .expect("synthetic archive")
                    .0
            );
        }
        let active_conflict =
            std::fs::read(mods.join("demo-conflict.zip")).expect("active conflict source");
        let disabled_conflict =
            std::fs::read(disabled.join("demo-conflict.zip")).expect("pre-seeded conflict");
        assert_eq!(active_conflict, disabled_conflict);
        assert!(
            std::fs::metadata(mods.join("large-demo-196.zip"))
                .expect("first large fixture")
                .len()
                > 4 * 1024
        );
        assert!(
            std::fs::metadata(disabled.join("large-demo-197.zip"))
                .expect("second large fixture")
                .len()
                > 4 * 1024
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn close_guard_defers_window_close_until_worker_result_and_allows_declining() {
        let mut guard = OperationCloseGuard::default();
        assert!(guard.intercept_close_request(true));
        assert!(guard.confirmation_pending);
        assert!(guard.confirm_cancel_and_close(true));
        assert!(guard.close_after_operation);
        guard.finish_operation();
        assert!(!guard.close_after_operation);
        assert!(guard.confirmation_pending);
        guard.continue_operation();
        assert!(!guard.confirmation_pending);
    }

    #[test]
    fn journal_display_reports_all_paths_and_existence_without_mutating_files() {
        let root = temp_dir();
        let journal_directory = root.join("journal");
        let source = root.join("source.zip");
        let destination = root.join("disabled").join("source.zip");
        let temporary = destination
            .parent()
            .expect("destination parent")
            .join(".source.zip.beamng-mods-display-check-1.part");
        std::fs::create_dir_all(temporary.parent().expect("temporary parent"))
            .expect("temporary directory");
        std::fs::write(&source, b"synthetic source").expect("synthetic source");
        std::fs::write(&temporary, b"synthetic temporary").expect("synthetic temporary");
        std::fs::create_dir_all(&journal_directory).expect("journal directory");
        let journal_path = journal_directory.join("operation-display-check.json");
        std::fs::write(
            &journal_path,
            serde_json::json!({
                "version": 1,
                "operation_id": "display-check",
                "items": [{
                    "source": source,
                    "destination": destination,
                    "temporary": temporary,
                    "state": "TemporaryPartial"
                }]
            })
            .to_string(),
        )
        .expect("journal fixture");
        let journal_before = std::fs::read(&journal_path).expect("journal bytes before");
        let source_before = std::fs::read(&source).expect("source bytes before");
        let temporary_before = std::fs::read(&temporary).expect("temporary bytes before");

        let inspection = inspect_journals(&journal_directory).expect("read-only inspection");
        let item = &inspection[0].items[0];
        let details = journal_item_details(item);
        assert!(details
            .iter()
            .any(|line| line.contains(&source.display().to_string())));
        assert!(details
            .iter()
            .any(|line| line.contains(&destination.display().to_string())));
        assert!(details.iter().any(|line| {
            line.contains(&temporary.display().to_string()) && line.contains("presente")
        }));
        assert_eq!(item.destination_status, beamng_mods::PathPresence::Missing);
        assert_eq!(
            item.temporary_status,
            Some(beamng_mods::PathPresence::Present)
        );
        assert_eq!(
            std::fs::read(&journal_path).expect("journal bytes after"),
            journal_before
        );
        assert_eq!(
            std::fs::read(&source).expect("source bytes after"),
            source_before
        );
        assert_eq!(
            std::fs::read(&temporary).expect("temporary bytes after"),
            temporary_before
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn recursive_report_includes_nested_disabled_and_unreadable_archives() {
        let root = temp_dir();
        let active = root.join("mods");
        let disabled = root.join("mods-desativados");
        let duplicate_source = root.join("duplicate-source.zip");
        create_zip(
            &duplicate_source,
            &[(
                "mod_info/test/info.json",
                br#"{"tags":["UI","graphics","map"]}"#,
            )],
        )
        .expect("duplicate source");
        let active_duplicate = active.join("nested").join("duplicate.zip");
        let disabled_duplicate = disabled.join("nested").join("duplicate.zip");
        let tagged_in_graphics = active.join("Graficos").join("wheel, check.zip");
        std::fs::create_dir_all(active_duplicate.parent().expect("active parent"))
            .expect("active directory");
        std::fs::create_dir_all(disabled_duplicate.parent().expect("disabled parent"))
            .expect("disabled directory");
        std::fs::create_dir_all(tagged_in_graphics.parent().expect("graphics parent"))
            .expect("graphics directory");
        std::fs::copy(&duplicate_source, &active_duplicate).expect("active duplicate");
        std::fs::copy(&duplicate_source, &disabled_duplicate).expect("disabled duplicate");
        std::fs::write(active.join("unreadable.zip"), b"not a zip").expect("invalid archive");
        create_zip(
            &tagged_in_graphics,
            &[
                (
                    "mod_info/test/info.json",
                    br#"{"tags":["UI \"HUD\"","vehicle","mechanics"]}"#,
                ),
                ("levels/demo/main.level.json", b"fixture"),
            ],
        )
        .expect("tagged archive in divergent folder");

        let candidates =
            collect_recursive_zip_candidates(&active, &disabled).expect("recursive candidates");
        assert_eq!(candidates.len(), 4);
        let entries = inspect_report_candidates(candidates);
        assert!(entries
            .iter()
            .filter_map(|entry| entry.item.as_ref())
            .filter(|item| item.name == "duplicate.zip")
            .all(|item| item.what_changes == ["Mapa", "UI"]));
        let report = render_tag_report(&entries);
        assert!(report.contains("Ativa/nested"));
        assert!(report.contains("Desativados/nested"));
        assert!(report.contains("tags info.json: UI, graphics, map"));
        assert!(report.contains("ZIP ilegivel:"));
        assert!(report.contains("DUPLICADOS EXATOS"));
        assert!(report.contains("duplicate.zip ("));
        assert!(report.contains("categoria atual"));
        assert!(report.contains("divergência pasta/etiqueta"));

        let duplicate_paths: HashSet<_> = duplicate_groups(
            &entries
                .iter()
                .filter_map(|entry| entry.item.clone())
                .collect::<Vec<_>>(),
        )
        .into_iter()
        .flatten()
        .collect();
        let csv = render_tag_csv(&entries, &duplicate_paths);
        assert!(csv.contains("\"arquivo_zip\",\"pasta_atual\",\"categoria_atual\""));
        assert!(csv.contains("\"wheel, check.zip\""));
        assert!(csv.contains("UI \"\"HUD\"\""));
        assert!(csv.contains("duplicado exato"));
        assert!(csv.contains("ambíguo (3+ etiquetas)"), "{csv}");
        assert!(csv.contains("divergência pasta/etiqueta"));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn warns_about_declared_and_possible_dependencies_before_disabling_library() {
        let root = temp_dir();
        let library_path = root.join("shared-library.zip");
        let declared_path = root.join("declared.zip");
        let possible_path = root.join("possible.zip");
        create_zip(
            &library_path,
            &[(
                "mod_info/library/info.json",
                br#"{"title":"Shared Library","tags":["library"]}"#,
            )],
        )
        .expect("library zip");
        create_zip(
            &declared_path,
            &[(
                "mod_info/declared/info.json",
                br#"{"title":"Declared Mod","dependencies":["shared library"]}"#,
            )],
        )
        .expect("declared zip");
        create_zip(
            &possible_path,
            &[(
                "mod_info/possible/info.json",
                br#"{"title":"Shared Library Extension"}"#,
            )],
        )
        .expect("possible zip");
        let library = beamng_mods::inspect_mod(&library_path).expect("inspect library");
        let declared = beamng_mods::inspect_mod(&declared_path).expect("inspect declared");
        let possible = beamng_mods::inspect_mod(&possible_path).expect("inspect possible");
        assert_eq!(declared.dependencies, ["shared library"]);
        let plan = PlannedMove {
            item: library.clone(),
            destination: root.join("mods-desativados").join("shared-library.zip"),
            status: "Mover".to_owned(),
            conflict: false,
            same_path: false,
        };
        let warnings = dependency_warnings(
            &[library, declared, possible],
            &[plan],
            SourceState::Disabled,
        );
        assert_eq!(
            warnings,
            vec![
                ("declared.zip".to_owned(), true),
                ("possible.zip".to_owned(), false)
            ]
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn tag_cache_is_invalidated_by_size_or_modification_time() {
        let mut item = ModItem {
            path: PathBuf::from("cached.zip"),
            subfolder: None,
            name: "cached.zip".to_owned(),
            title: "cached".to_owned(),
            has_title_metadata: false,
            author: None,
            version: None,
            tag_line: None,
            description: String::new(),
            tags: Vec::new(),
            what_changes: vec!["UI".to_owned()],
            what_changes_evidence: Vec::new(),
            dependencies: Vec::new(),
            resource_version: None,
            last_update: None,
            size_bytes: 20,
            modified: None,
            modified_nanos: 100,
            zip_entries: 0,
            category: "Outros".to_owned(),
            state: ModState::Active,
            source_state: SourceState::Active,
            recognized: true,
            evidence: String::new(),
        };
        let cached = WhatChangesCacheEntry {
            version: WHAT_CHANGES_CACHE_VERSION,
            size_bytes: 20,
            modified_nanos: 100,
            tags: vec!["UI".to_owned()],
        };
        assert!(cached_tags_match(&item, &cached));
        let mut obsolete_cache = cached.clone();
        obsolete_cache.version -= 1;
        assert!(!cached_tags_match(&item, &obsolete_cache));
        item.modified_nanos += 1;
        assert!(!cached_tags_match(&item, &cached));
        item.modified_nanos = cached.modified_nanos;
        item.size_bytes += 1;
        assert!(!cached_tags_match(&item, &cached));
    }

    #[test]
    fn thumbnail_cache_round_trips_and_invalidates_changed_archives() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let cache = root.join("cache");
        std::fs::write(&source, b"archive one").expect("source");
        let metadata = std::fs::metadata(&source).expect("metadata");
        let image =
            egui::ColorImage::from_rgba_unmultiplied([2, 1], &[255, 0, 0, 255, 0, 255, 0, 255]);
        save_cached_thumbnail(&source, &metadata, &image, &cache);

        assert!(cached_thumbnail_is_valid(&source, &metadata, Some(&cache)));
        let cached = load_cached_thumbnail(&source, &metadata, Some(&cache)).expect("cached image");
        assert_eq!(cached.size, [2, 1]);
        assert_eq!(cached.pixels[0].to_array(), [255, 0, 0, 255]);
        assert_eq!(cached.pixels[1].to_array(), [0, 255, 0, 255]);

        std::fs::OpenOptions::new()
            .write(true)
            .open(&source)
            .expect("source handle")
            .set_times(
                std::fs::FileTimes::new()
                    .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1)),
            )
            .expect("update source timestamp");
        let changed_time = std::fs::metadata(&source).expect("changed timestamp");
        assert_eq!(changed_time.len(), metadata.len());
        assert_ne!(modified_nanos(&changed_time), modified_nanos(&metadata));
        assert!(!cached_thumbnail_is_valid(
            &source,
            &changed_time,
            Some(&cache)
        ));
        assert!(load_cached_thumbnail(&source, &changed_time, Some(&cache)).is_none());

        save_cached_thumbnail(&source, &changed_time, &image, &cache);
        std::fs::write(&source, b"archive changed").expect("modify source");
        let changed_metadata = std::fs::metadata(&source).expect("changed metadata");
        assert!(!cached_thumbnail_is_valid(
            &source,
            &changed_metadata,
            Some(&cache)
        ));
        assert!(load_cached_thumbnail(&source, &changed_metadata, Some(&cache)).is_none());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn thumbnail_decode_resizes_to_a_bounded_image() {
        use image::ImageEncoder;

        let pixels = vec![128u8; 640 * 320 * 4];
        let mut encoded = Vec::new();
        image::codecs::png::PngEncoder::new(&mut encoded)
            .write_image(&pixels, 640, 320, image::ExtendedColorType::Rgba8)
            .expect("encode fixture");

        let thumbnail = thumbnail_color_image(&encoded).expect("decode thumbnail");
        assert_eq!(thumbnail.size, [320, 160]);
    }

    #[test]
    fn scans_active_root_and_only_direct_zip_files_in_managed_folders() {
        let root = temp_dir();
        let active = root.join("mods");
        let disabled = root.join("mods-desativados");
        add_recognized_zip(&active, "root.zip");
        add_recognized_zip(&active.join("Configs e carrocerias"), "category.zip");
        add_recognized_zip(
            &active.join("Configs e carrocerias").join("nested"),
            "deep.zip",
        );
        add_recognized_zip(&active.join("repo"), "repo.zip");
        add_recognized_zip(&active.join("unpacked"), "unpacked.zip");
        add_recognized_zip(&active.join("nao-gerenciada"), "unmanaged.zip");

        assert!(MANAGED_FOLDERS.contains(&"Mods de graficos"));
        let (candidates, errors) = collect_zip_candidates(&active, &disabled);
        assert!(errors.is_empty());
        let mut scanned: Vec<_> = candidates
            .into_iter()
            .map(|candidate| {
                (
                    candidate
                        .path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    candidate.source_state,
                    candidate.subfolder,
                )
            })
            .collect();
        scanned.sort_by(|left, right| left.0.cmp(&right.0));
        assert_eq!(
            scanned,
            vec![
                (
                    "category.zip".to_owned(),
                    SourceState::Active,
                    Some("Configs e carrocerias".to_owned())
                ),
                ("root.zip".to_owned(), SourceState::Active, None),
            ]
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn disabled_zip_sources_include_root_and_one_direct_subfolder_only() {
        let root = temp_dir();
        let active = root.join("mods");
        let disabled = root.join("mods-desativados");
        std::fs::create_dir_all(&active).expect("active directory");
        add_recognized_zip(&disabled, "root.zip");
        add_recognized_zip(&disabled.join("Sons"), "nested.zip");
        add_recognized_zip(&disabled.join("Sons").join("deeper"), "deep.zip");

        let (candidates, errors) = collect_zip_candidates(&active, &disabled);
        assert!(errors.is_empty());
        assert_eq!(candidates.len(), 2);
        assert!(candidates.iter().any(|candidate| {
            candidate.path == disabled.join("root.zip")
                && candidate.source_state == SourceState::Disabled
                && candidate.subfolder.is_none()
        }));
        assert!(candidates.iter().any(|candidate| {
            candidate.path == disabled.join("Sons").join("nested.zip")
                && candidate.source_state == SourceState::Disabled
                && candidate.subfolder.as_deref() == Some("Sons")
        }));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn gui_event_loop_receives_frames_while_move_worker_is_blocked() {
        let context = egui::Context::default();
        let (started_sender, started_receiver) = mpsc::channel();
        let (resume_sender, resume_receiver) = mpsc::channel();
        let (event_sender, event_receiver) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            started_sender.send(()).expect("signal worker start");
            resume_receiver.recv().expect("resume blocked worker");
            event_sender
                .send(MoveWorkerEvent::Progress(MoveProgress {
                    phase: MovePhase::Moving,
                    completed_files: 0,
                    total_files: 1,
                    current_source: Some(PathBuf::from("synthetic.zip")),
                    current_bytes: 1,
                    total_bytes: 10,
                }))
                .expect("send progress");
            event_sender
                .send(MoveWorkerEvent::Finished(Ok(MoveBatchResult {
                    items: Vec::new(),
                    cancelled: false,
                })))
                .expect("send result");
        });

        started_receiver
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("worker started");
        for _ in 0..10 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            let _ = context.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.label("worker responsiveness frame");
                });
            });
            assert!(matches!(
                event_receiver.try_recv(),
                Err(mpsc::TryRecvError::Empty)
            ));
        }

        resume_sender.send(()).expect("resume worker");
        assert!(matches!(
            event_receiver
                .recv_timeout(std::time::Duration::from_secs(1))
                .expect("progress event"),
            MoveWorkerEvent::Progress(_)
        ));
        assert!(matches!(
            event_receiver
                .recv_timeout(std::time::Duration::from_secs(1))
                .expect("finished event"),
            MoveWorkerEvent::Finished(Ok(_))
        ));
        worker.join().expect("worker");
    }
}

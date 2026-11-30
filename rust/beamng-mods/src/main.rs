use beamng_mods::{
    candidate_mods_paths, destination_path, execute_moves, find_conflicts, inspect_info_json_keys,
    inspect_mod_with_metrics, inspect_mod_with_source, validate_disabled_path, ModItem, ModState,
    SourceState, CATEGORIES, MANAGED_FOLDERS,
};
use eframe::egui;
use egui::{Color32, RichText, TextureHandle};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::Instant;
use zip::ZipArchive;

const STATE_ACTIVE: Color32 = Color32::from_rgb(30, 123, 52);
const STATE_DISABLED: Color32 = Color32::from_rgb(107, 114, 128);
const STATE_REVIEW: Color32 = Color32::from_rgb(180, 83, 9);
const STATE_IGNORED: Color32 = Color32::from_rgb(185, 28, 28);
const CONFLICT_BACKGROUND: Color32 = Color32::from_rgb(255, 244, 224);

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortColumn {
    Title,
    Author,
    Version,
    Category,
    Subfolder,
    State,
    Size,
}

fn main() -> eframe::Result<()> {
    let timing_started = Instant::now();
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    if args.dump_keys {
        if let Err(error) = dump_info_json_keys(&args) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gerenciador de mods do BeamNG.drive")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([1000.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Gerenciador de mods do BeamNG.drive",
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

#[derive(Default)]
struct Args {
    mods_path: Option<PathBuf>,
    disabled_path: Option<PathBuf>,
    what_if: bool,
    timing: bool,
    dump_keys: bool,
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
            "-h" | "--help" => {
                println!(
                    "Uso: beamng-mods [--mods-path CAMINHO] [--disabled-path CAMINHO] [--what-if] [--timing] [--dump-keys]"
                );
                std::process::exit(0);
            }
            unknown => return Err(format!("Argumento desconhecido: {unknown}")),
        }
    }
    Ok(args)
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
    Items(Vec<ModItem>),
    Done(ScanMetrics),
    Error(String),
}

struct ScanMetrics {
    zip_count: usize,
    worker_count: usize,
    duration_ms: u128,
    bytes_read: u64,
    missing_title: usize,
    missing_author: usize,
    missing_version: usize,
    slowest_zips: Vec<(u128, String)>,
}

#[derive(Clone)]
struct ScanCandidate {
    path: PathBuf,
    source_state: SourceState,
    subfolder: Option<String>,
}

struct ManagerApp {
    args: Args,
    scan_context: egui::Context,
    active_directory: Option<PathBuf>,
    disabled_directory: Option<PathBuf>,
    candidates: Vec<PathBuf>,
    selected_candidate: usize,
    items: Vec<ModItem>,
    selected: HashSet<PathBuf>,
    scan_receiver: Option<Receiver<ScanEvent>>,
    scan_total: usize,
    scan_complete: bool,
    scan_error: Option<String>,
    search: String,
    category_filter: String,
    state_filter: String,
    subfolder_filter: String,
    visible_indices_cache: Vec<usize>,
    cached_search: String,
    cached_category_filter: String,
    cached_state_filter: String,
    cached_subfolder_filter: String,
    visible_cache_dirty: bool,
    sort_column: SortColumn,
    sort_ascending: bool,
    cached_sort_column: SortColumn,
    cached_sort_ascending: bool,
    duplicate_names_cache: HashSet<String>,
    duplicate_cache_dirty: bool,
    thumbnail_cache: HashMap<PathBuf, TextureHandle>,
    thumbnail_missing: HashSet<PathBuf>,
    thumbnails_ready: bool,
    preview: Option<PreviewState>,
    toast: Option<String>,
    details_open: bool,
    detail_path: Option<PathBuf>,
    timing_started: Instant,
    window_drawn_reported: bool,
    first_row_reported: bool,
}

impl ManagerApp {
    fn new(context: &eframe::CreationContext<'_>, args: Args, timing_started: Instant) -> Self {
        context.egui_ctx.set_visuals(egui::Visuals::light());
        let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let candidates = candidate_mods_paths(local_app_data.as_deref());
        let active_directory = if let Some(path) = &args.mods_path {
            Some(path.clone())
        } else if candidates.len() == 1 {
            candidates.first().cloned()
        } else {
            None
        };
        let mut app = Self {
            args,
            scan_context: context.egui_ctx.clone(),
            active_directory,
            disabled_directory: None,
            candidates,
            selected_candidate: 0,
            items: Vec::new(),
            selected: HashSet::new(),
            scan_receiver: None,
            scan_total: 0,
            scan_complete: false,
            scan_error: None,
            search: String::new(),
            category_filter: "Todas".to_owned(),
            state_filter: "Todos".to_owned(),
            subfolder_filter: "Todas".to_owned(),
            visible_indices_cache: Vec::new(),
            cached_search: String::new(),
            cached_category_filter: String::new(),
            cached_state_filter: String::new(),
            cached_subfolder_filter: String::new(),
            visible_cache_dirty: true,
            sort_column: SortColumn::Title,
            sort_ascending: true,
            cached_sort_column: SortColumn::Title,
            cached_sort_ascending: true,
            duplicate_names_cache: HashSet::new(),
            duplicate_cache_dirty: true,
            thumbnail_cache: HashMap::new(),
            thumbnail_missing: HashSet::new(),
            thumbnails_ready: false,
            preview: None,
            toast: None,
            details_open: true,
            detail_path: None,
            timing_started,
            window_drawn_reported: false,
            first_row_reported: false,
        };
        if app.active_directory.is_some() {
            app.begin_scan();
        }
        app
    }

    fn begin_scan(&mut self) {
        let Some(active) = self.active_directory.clone() else {
            return;
        };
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
        self.visible_cache_dirty = true;
        self.duplicate_cache_dirty = true;
        self.thumbnails_ready = false;
        self.scan_total = 0;
        self.scan_complete = false;
        self.scan_error = None;
        let disabled = self.disabled_directory.clone().unwrap_or_default();
        let (sender, receiver) = mpsc::channel();
        self.scan_receiver = Some(receiver);
        let timing_enabled = self.args.timing;
        let repaint_context = self.scan_context.clone();
        thread::spawn(move || {
            let scan_started = Instant::now();
            let (candidates, scan_errors) = collect_zip_candidates(&active, &disabled);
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
                .min(zip_count.max(1));
            let worker_results = thread::scope(|scope| {
                let mut workers = Vec::with_capacity(worker_count);
                for _ in 0..worker_count {
                    let sender = sender.clone();
                    let candidates = Arc::clone(&candidates);
                    let next_candidate = &next_candidate;
                    let first_batch_sent = &first_batch_sent;
                    let repaint_context = repaint_context.clone();
                    workers.push(scope.spawn(move || {
                        let mut bytes_read = 0;
                        let mut missing_title = 0;
                        let mut missing_author = 0;
                        let mut missing_version = 0;
                        let mut slowest_zips = Vec::new();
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
                            let (inspection, zip_bytes_read) = if timing_enabled {
                                inspect_mod_with_metrics(&candidate.path, candidate.source_state)
                            } else {
                                (
                                    inspect_mod_with_source(
                                        &candidate.path,
                                        candidate.source_state,
                                    ),
                                    0,
                                )
                            };
                            bytes_read += zip_bytes_read;
                            if timing_enabled {
                                slowest_zips
                                    .push((zip_started.elapsed().as_millis(), filename.clone()));
                            }
                            let item = match inspection {
                                Ok(mut item) => {
                                    item.subfolder.clone_from(&candidate.subfolder);
                                    item
                                }
                                Err(error) => ModItem {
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
                                    resource_version: None,
                                    last_update: None,
                                    size_bytes: std::fs::metadata(&candidate.path)
                                        .map(|metadata| metadata.len())
                                        .unwrap_or_default(),
                                    modified: None,
                                    zip_entries: 0,
                                    category: "-".to_owned(),
                                    state: ModState::Ignored,
                                    source_state: candidate.source_state,
                                    recognized: false,
                                    evidence: format!(
                                        "ZIP invalido ou bloqueado; nao sera movido. {error}"
                                    ),
                                },
                            };
                            missing_title += usize::from(!item.has_title_metadata);
                            missing_author += usize::from(item.author.is_none());
                            missing_version += usize::from(item.version.is_none());
                            batch.push(item);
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
                                    return (
                                        bytes_read,
                                        missing_title,
                                        missing_author,
                                        missing_version,
                                        slowest_zips,
                                    );
                                }
                                repaint_context.request_repaint();
                                batch = Vec::with_capacity(50);
                                last_sent = Instant::now();
                            }
                        }
                        if !batch.is_empty() && sender.send(ScanEvent::Items(batch)).is_ok() {
                            repaint_context.request_repaint();
                        }
                        (
                            bytes_read,
                            missing_title,
                            missing_author,
                            missing_version,
                            slowest_zips,
                        )
                    }));
                }
                workers
                    .into_iter()
                    .filter_map(|worker| worker.join().ok())
                    .collect::<Vec<_>>()
            });
            let mut bytes_read = 0;
            let mut missing_title = 0;
            let mut missing_author = 0;
            let mut missing_version = 0;
            let mut slowest_zips = Vec::new();
            for (
                worker_bytes_read,
                worker_missing_title,
                worker_missing_author,
                worker_missing_version,
                mut worker_slowest,
            ) in worker_results
            {
                bytes_read += worker_bytes_read;
                missing_title += worker_missing_title;
                missing_author += worker_missing_author;
                missing_version += worker_missing_version;
                slowest_zips.append(&mut worker_slowest);
            }
            slowest_zips.sort_by_key(|entry| std::cmp::Reverse(entry.0));
            slowest_zips.truncate(5);
            let metrics = ScanMetrics {
                zip_count,
                worker_count,
                duration_ms: scan_started.elapsed().as_millis(),
                bytes_read,
                missing_title,
                missing_author,
                missing_version,
                slowest_zips,
            };
            let _ = sender.send(ScanEvent::Done(metrics));
            repaint_context.request_repaint();
        });
    }

    fn receive_scan_events(&mut self, context: &egui::Context) {
        let Some(receiver) = &self.scan_receiver else {
            return;
        };
        let mut finished = false;
        while let Ok(event) = receiver.try_recv() {
            match event {
                ScanEvent::Items(items) => {
                    self.items.extend(items);
                    self.visible_cache_dirty = true;
                    self.duplicate_cache_dirty = true;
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
                            "[timing] full_scan_ms={} zip_count={} workers={} bytes_read={} missing_title={} missing_author={} missing_version={}",
                            metrics.duration_ms,
                            metrics.zip_count,
                            metrics.worker_count,
                            metrics.bytes_read,
                            metrics.missing_title,
                            metrics.missing_author,
                            metrics.missing_version
                        );
                        for (index, (duration_ms, name)) in metrics.slowest_zips.iter().enumerate()
                        {
                            eprintln!(
                                "[timing] slowest_zip_{}_ms={} name={}",
                                index + 1,
                                duration_ms,
                                name
                            );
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
                    finished = true;
                }
                ScanEvent::Error(error) => self.scan_error = Some(error),
            }
        }
        if finished {
            self.scan_receiver = None;
        }
        if !self.scan_complete {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn refresh_catalog_caches(&mut self) {
        let filters_changed = self.cached_search != self.search
            || self.cached_category_filter != self.category_filter
            || self.cached_state_filter != self.state_filter
            || self.cached_subfolder_filter != self.subfolder_filter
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
                        && (self.state_filter == "Todos" || item.state.label() == self.state_filter)
                        && (self.subfolder_filter == "Todas"
                            || subfolder_label(item) == self.subfolder_filter)
                        && (search.is_empty()
                            || [
                                item.title.as_str(),
                                item.name.as_str(),
                                item.author.as_deref().unwrap_or(""),
                            ]
                            .into_iter()
                            .chain(item.tags.iter().map(String::as_str))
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
                    SortColumn::Category => left_item.category.cmp(&right_item.category),
                    SortColumn::Subfolder => {
                        subfolder_label(left_item).cmp(subfolder_label(right_item))
                    }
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
            self.cached_sort_column = self.sort_column;
            self.cached_sort_ascending = self.sort_ascending;
            self.visible_cache_dirty = false;
        }
        if self.duplicate_cache_dirty {
            let mut states: HashMap<String, HashSet<SourceState>> = HashMap::new();
            for item in &self.items {
                if matches!(
                    item.source_state,
                    SourceState::Active | SourceState::Disabled
                ) {
                    states
                        .entry(format!(
                            "{}/{}",
                            item.subfolder.as_deref().unwrap_or("").to_lowercase(),
                            item.name.to_lowercase()
                        ))
                        .or_default()
                        .insert(item.source_state);
                }
            }
            self.duplicate_names_cache = states
                .into_iter()
                .filter(|(_, states)| {
                    states.contains(&SourceState::Active) && states.contains(&SourceState::Disabled)
                })
                .map(|(name, _)| name)
                .collect();
            self.duplicate_cache_dirty = false;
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
        if candidates.is_empty() {
            return;
        }
        let Some(active) = self.active_directory.as_ref() else {
            return;
        };
        let target_directory = match action {
            SourceState::Active => active,
            SourceState::Disabled => self.disabled_directory.as_ref().unwrap_or(active),
        };
        let conflicts = find_conflicts(&candidates, action);
        let mut destinations: HashMap<String, usize> = HashMap::new();
        for item in &candidates {
            *destinations
                .entry(format!(
                    "{}/{}",
                    item.subfolder.as_deref().unwrap_or("").to_lowercase(),
                    item.name.to_lowercase()
                ))
                .or_default() += 1;
        }
        let duplicate_names: HashSet<_> = destinations
            .into_iter()
            .filter(|(_, count)| *count > 1)
            .map(|(name, _)| name)
            .collect();
        let mut plans = Vec::with_capacity(candidates.len());
        for item in candidates {
            let destination =
                match destination_path(target_directory, item.subfolder.as_deref(), &item.name) {
                    Ok(path) => path,
                    Err(error) => {
                        self.toast = Some(format!("Destino invalido: {error}"));
                        return;
                    }
                };
            let same_path = item.path.to_string_lossy().to_lowercase()
                == destination.to_string_lossy().to_lowercase();
            let preexisting = !same_path && destination.exists();
            let destination_key = format!(
                "{}/{}",
                item.subfolder.as_deref().unwrap_or("").to_lowercase(),
                item.name.to_lowercase()
            );
            let selected_conflict =
                duplicate_names.contains(&destination_key) || conflicts.contains(&item.path);
            let conflict = preexisting || selected_conflict;
            let status = if same_path {
                "Ja esta nesse estado".to_owned()
            } else if preexisting {
                "Conflito: sem alteracao".to_owned()
            } else if selected_conflict {
                "Conflito entre selecionados: sem alteracao".to_owned()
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
        self.preview = Some(PreviewState {
            action,
            plans,
            confirmation: String::new(),
        });
    }

    fn execute_preview(&mut self) {
        let Some(preview) = self.preview.take() else {
            return;
        };
        if self.args.what_if {
            self.toast = Some("Modo simulacao: nenhum arquivo ou pasta sera alterado.".to_owned());
            return;
        }
        if preview.plans.iter().any(|plan| plan.conflict) {
            self.toast = Some("Ha conflitos na previa; nenhuma movimentacao foi feita.".to_owned());
            return;
        }
        let moves: Vec<_> = preview
            .plans
            .iter()
            .filter(|plan| !plan.same_path)
            .map(|plan| (plan.item.path.clone(), plan.destination.clone()))
            .collect();
        if moves.is_empty() {
            self.toast = Some("Nenhuma movimentacao possivel; nada foi alterado.".to_owned());
            return;
        }
        match execute_moves(&moves, false, beamng_is_running) {
            Ok(()) => {
                self.toast = Some(format!("Concluido: {} arquivo(s).", moves.len()));
                if let Some(active) = self.active_directory.clone() {
                    self.active_directory = Some(active);
                    self.begin_scan();
                }
            }
            Err(error) => self.toast = Some(error),
        }
    }

    fn load_thumbnail(&mut self, context: &egui::Context, item: &ModItem) {
        if self.thumbnail_cache.contains_key(&item.path)
            || self.thumbnail_missing.contains(&item.path)
            || !item.recognized
        {
            return;
        }
        match thumbnail_rgba(&item.path) {
            Some(image) => {
                self.thumbnail_cache.insert(
                    item.path.clone(),
                    context.load_texture(
                        item.path.to_string_lossy(),
                        image,
                        egui::TextureOptions::LINEAR,
                    ),
                );
            }
            None => {
                self.thumbnail_missing.insert(item.path.clone());
            }
        }
    }

    fn sort_header(&mut self, ui: &mut egui::Ui, label: &str, column: SortColumn, width: f32) {
        let text = if self.sort_column == column {
            format!("{label} {}", if self.sort_ascending { "▲" } else { "▼" })
        } else {
            label.to_owned()
        };
        if ui
            .add_sized(
                [width, 22.0],
                egui::Label::new(text)
                    .sense(egui::Sense::click())
                    .selectable(false),
            )
            .clicked()
        {
            if self.sort_column == column {
                self.sort_ascending = !self.sort_ascending;
            } else {
                self.sort_column = column;
                self.sort_ascending = true;
            }
            self.visible_cache_dirty = true;
        }
    }
}

struct PreviewState {
    action: SourceState,
    plans: Vec<PlannedMove>,
    confirmation: String,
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

fn thumbnail_rgba(path: &Path) -> Option<egui::ColorImage> {
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(BufReader::new(file)).ok()?;
    let mut preferred = None;
    let mut fallback = None;
    for name in archive.file_names() {
        let lower = name.to_lowercase();
        if ![".png", ".jpg", ".jpeg"]
            .iter()
            .any(|extension| lower.ends_with(extension))
        {
            continue;
        }
        let parts: Vec<_> = lower.split('/').collect();
        let is_preferred = parts.len() == 3
            && parts[0] == "mod_info"
            && lower.rsplit('/').next().is_some_and(|name| {
                name.starts_with("icon")
                    && (name.ends_with(".png") || name.ends_with(".jpg") || name.ends_with(".jpeg"))
            });
        if is_preferred {
            preferred = Some(name.to_owned());
            break;
        }
        if fallback.is_none() {
            fallback = Some(name.to_owned());
        }
    }
    let chosen = preferred.or(fallback)?;
    let entry = archive.by_name(&chosen).ok()?;
    if entry.is_dir() || entry.size() == 0 || entry.size() > 4_194_304 {
        return None;
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.take(4_194_305).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 4_194_304 {
        return None;
    }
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
    let thumbnail = image.thumbnail(320, 320).to_rgba8();
    let size = [thumbnail.width() as usize, thumbnail.height() as usize];
    let pixels = thumbnail
        .pixels()
        .map(|pixel| Color32::from_rgba_unmultiplied(pixel[0], pixel[1], pixel[2], pixel[3]))
        .collect();
    Some(egui::ColorImage { size, pixels })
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
    ui.painter()
        .rect_filled(rect, 2.0, Color32::from_rgb(238, 240, 243));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "MOD",
        egui::FontId::proportional(10.0),
        STATE_DISABLED,
    );
}

fn placeholder_preview(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(160.0, 100.0), egui::Sense::hover());
        draw_placeholder(ui, rect);
    });
}

fn add_list_cell(ui: &mut egui::Ui, width: f32, text: &str) {
    ui.add_sized(
        [width, 50.0],
        egui::Label::new(text).truncate().selectable(false),
    );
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

impl eframe::App for ManagerApp {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive_scan_events(context);
        egui::TopBottomPanel::top("filters").show(context, |ui| {
            ui.horizontal(|ui| {
                ui.label("Buscar");
                ui.add_sized([260.0, 26.0], egui::TextEdit::singleline(&mut self.search));
                ui.label("Categoria");
                egui::ComboBox::from_id_salt("category-filter")
                    .selected_text(&self.category_filter)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.category_filter, "Todas".to_owned(), "Todas");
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
                    .selected_text(&self.state_filter)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.state_filter, "Todos".to_owned(), "Todos");
                        for state in ["Ativo", "Desativado", "Ignorado"] {
                            ui.selectable_value(&mut self.state_filter, state.to_owned(), state);
                        }
                    });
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
                if ui
                    .button(if self.details_open {
                        "Ocultar detalhes"
                    } else {
                        "Mostrar detalhes"
                    })
                    .clicked()
                {
                    self.details_open = !self.details_open;
                }
            });
        });
        self.refresh_catalog_caches();
        egui::TopBottomPanel::bottom("footer").show(context, |ui| {
            ui.horizontal(|ui| {
                let selected_count = self
                    .items
                    .iter()
                    .filter(|item| item.recognized && self.selected.contains(&item.path))
                    .count();
                if ui
                    .add_enabled(selected_count > 0, egui::Button::new("Ativar selecionados"))
                    .clicked()
                {
                    self.open_preview(SourceState::Active);
                }
                if ui
                    .add_enabled(
                        selected_count > 0,
                        egui::Button::new("Desativar selecionados"),
                    )
                    .clicked()
                {
                    self.open_preview(SourceState::Disabled);
                }
                if ui.button("Selecionar visíveis").clicked() {
                    for index in self.visible_indices_cache.iter().copied() {
                        if self.items[index].recognized {
                            self.selected.insert(self.items[index].path.clone());
                        }
                    }
                }
                if ui.button("Desmarcar visíveis").clicked() {
                    for index in self.visible_indices_cache.iter().copied() {
                        self.selected.remove(&self.items[index].path);
                    }
                }
                ui.separator();
                if let Some(active) = &self.active_directory {
                    let short_path = truncate_path(active, 48);
                    ui.label(
                        RichText::new(format!("Pasta atual: {short_path}")).color(STATE_DISABLED),
                    )
                    .on_hover_text(active.display().to_string());
                }
                if self.args.what_if {
                    ui.label(
                        RichText::new("Modo simulação (-WhatIf): nenhuma alteração será feita")
                            .color(STATE_REVIEW),
                    );
                }
            });
            let visible = self.visible_indices_cache.len();
            let selected = self.selected.len();
            ui.horizontal(|ui| {
                ui.label(format!("{visible} visível(is) | {selected} selecionado(s)"));
                if self.scan_receiver.is_some() && !self.scan_complete {
                    ui.spinner();
                    ui.label(format!("Lendo ZIPs... {} item(ns)", self.items.len()));
                } else if self.scan_complete && self.active_directory.is_some() {
                    ui.label(format!("Leitura concluida: {} ZIP(s).", self.scan_total));
                }
            });
        });
        if self.details_open {
            egui::SidePanel::right("mod-details")
                .default_width(340.0)
                .min_width(260.0)
                .max_width(500.0)
                .resizable(true)
                .show(context, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new("Detalhes do mod").heading())
                            .selectable(false),
                    );
                    ui.separator();
                    let selected_item = self.detail_path.as_ref().and_then(|path| {
                        self.items.iter().find(|item| &item.path == path).cloned()
                    });
                    if let Some(item) = selected_item {
                        self.load_thumbnail(context, &item);
                        if let Some(texture) = self.thumbnail_cache.get(&item.path) {
                            let size = texture.size_vec2();
                            let scale = (320.0 / size.x.max(size.y)).min(1.0);
                            ui.vertical_centered(|ui| {
                                ui.add(egui::Image::new(texture).fit_to_exact_size(size * scale));
                            });
                        } else {
                            placeholder_preview(ui);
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
                                    .fill(Color32::from_rgb(230, 235, 242))
                                    .rounding(egui::Rounding::same(6.0))
                                    .inner_margin(egui::Margin::symmetric(7.0, 3.0))
                                    .show(ui, |ui| {
                                        ui.add(egui::Label::new(tag).selectable(false));
                                    });
                            }
                        });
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
        }
        egui::CentralPanel::default().show(context, |ui| {
            if let Some(error) = &self.scan_error {
                ui.colored_label(STATE_IGNORED, error);
            }
            if self.active_directory.is_none() {
                self.show_folder_picker(ui);
                return;
            }
            let duplicates = self.duplicate_names_cache.clone();
            let visible = self.visible_indices_cache.clone();
            ui.horizontal(|ui| {
                ui.add_sized([22.0, 20.0], egui::Label::new(""));
                ui.add_sized([40.0, 20.0], egui::Label::new("Prévia"));
                self.sort_header(ui, "Mod", SortColumn::Title, 170.0);
                self.sort_header(ui, "Autor", SortColumn::Author, 88.0);
                self.sort_header(ui, "Versão", SortColumn::Version, 65.0);
                self.sort_header(ui, "Categoria", SortColumn::Category, 100.0);
                self.sort_header(ui, "Subpasta", SortColumn::Subfolder, 110.0);
                self.sort_header(ui, "Estado", SortColumn::State, 112.0);
                self.sort_header(ui, "Tamanho", SortColumn::Size, 70.0);
            });
            ui.separator();
            if visible.is_empty() && self.scan_complete {
                ui.centered_and_justified(|ui| {
                    ui.label("Nenhum item corresponde aos filtros atuais.");
                });
                return;
            }
            egui::ScrollArea::vertical().show_rows(ui, 54.0, visible.len(), |ui, row_range| {
                for row_index in row_range {
                    let item_index = visible[row_index];
                    let item = self.items[item_index].clone();
                    let is_selected = self.selected.contains(&item.path);
                    let duplicate = duplicates.contains(&item.name.to_lowercase());
                    let is_detail = self.detail_path.as_ref() == Some(&item.path);
                    let fill = if duplicate {
                        CONFLICT_BACKGROUND
                    } else if is_detail {
                        Color32::from_rgb(235, 242, 250)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let available_width = ui.available_width();
                    let (row_rect, row_response) = ui.allocate_exact_size(
                        egui::vec2(available_width, 54.0),
                        egui::Sense::click(),
                    );
                    ui.painter().rect_filled(row_rect, 0.0, fill);
                    let mut checkbox_rect = egui::Rect::NOTHING;
                    let mut preview_rect = egui::Rect::NOTHING;
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                        ui.horizontal(|ui| {
                            ui.set_min_height(54.0);
                            let mut checked = is_selected;
                            let checkbox = ui.add_enabled(
                                item.recognized,
                                egui::Checkbox::without_text(&mut checked),
                            );
                            checkbox_rect = checkbox.rect;
                            if checkbox.changed() {
                                if checked {
                                    self.selected.insert(item.path.clone());
                                } else {
                                    self.selected.remove(&item.path);
                                }
                            }
                            if self.scan_complete && self.thumbnails_ready {
                                self.load_thumbnail(context, &item);
                            }
                            let (image_rect, _) = ui
                                .allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
                            preview_rect = image_rect;
                            if let Some(texture) = self.thumbnail_cache.get(&item.path) {
                                ui.painter().image(
                                    texture.id(),
                                    image_rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    Color32::WHITE,
                                );
                            } else {
                                draw_placeholder(ui, image_rect);
                            }
                            ui.allocate_ui_with_layout(
                                egui::vec2(170.0, 50.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.add_sized(
                                        [170.0, 26.0],
                                        egui::Label::new(
                                            RichText::new(truncate_text(&item.title, 30)).strong(),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                    ui.add_sized(
                                        [170.0, 20.0],
                                        egui::Label::new(
                                            RichText::new(truncate_text(&item.name, 34))
                                                .size(11.0)
                                                .color(STATE_DISABLED),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    )
                                    .on_hover_text(item.path.display().to_string());
                                },
                            );
                            add_list_cell(ui, 88.0, item.author.as_deref().unwrap_or("—"));
                            add_list_cell(ui, 65.0, item.version.as_deref().unwrap_or("—"));
                            add_list_cell(ui, 100.0, &item.category);
                            add_list_cell(ui, 110.0, subfolder_label(&item));
                            let state_color = match item.state {
                                ModState::Active => STATE_ACTIVE,
                                ModState::Disabled => STATE_DISABLED,
                                ModState::Ignored => STATE_IGNORED,
                            };
                            let state_response = ui.add_sized(
                                [112.0, 50.0],
                                egui::Label::new(
                                    RichText::new(item.state.label()).color(state_color),
                                )
                                .truncate()
                                .selectable(false),
                            );
                            if duplicate {
                                state_response.on_hover_text("Mesmo nome existe na outra pasta");
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add_sized(
                                        [70.0, 50.0],
                                        egui::Label::new(format_size(item.size_bytes))
                                            .selectable(false),
                                    );
                                },
                            );
                        });
                    });
                    if row_response.clicked() {
                        if let Some(pointer) = context.pointer_interact_pos() {
                            if !checkbox_rect.contains(pointer) && !preview_rect.contains(pointer) {
                                self.detail_path = Some(item.path.clone());
                            }
                        }
                    }
                }
            });
        });
        if let Some(preview) = &mut self.preview {
            let mut open = true;
            let mut confirm = false;
            let mut close_requested = false;
            egui::Window::new(format!("Prévia - {}", action_label(preview.action)))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_width(850.0)
                .show(context, |ui| {
                    ui.colored_label(
                        STATE_REVIEW,
                        "O jogo mantém o estado dos mods em db.json. Faça backup dele e feche o BeamNG.drive antes de mover.",
                    );
                    if self.args.what_if {
                        ui.label(
                            "WhatIf: confira origem, destino e conflitos. Nenhum arquivo sera alterado.",
                        );
                    } else if preview.plans.iter().any(|plan| plan.conflict) {
                        ui.colored_label(
                            STATE_REVIEW,
                            "Ha conflitos na previa; nenhuma movimentacao sera feita.",
                        );
                    } else {
                        ui.label(format!(
                            "Revise a previa. Para mover os {} arquivo(s), digite exatamente SIM.",
                            preview.plans.iter().filter(|plan| !plan.same_path).count()
                        ));
                    }
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        egui::Grid::new("preview-grid")
                            .striped(true)
                            .show(ui, |ui| {
                                for heading in [
                                    "Arquivo",
                                    "Estado atual",
                                    "Origem",
                                    "Destino",
                                    "Resultado",
                                ] {
                                    ui.strong(heading);
                                }
                                ui.end_row();
                                for plan in &preview.plans {
                                    ui.label(&plan.item.name);
                                    ui.label(plan.item.state.label());
                                    ui.label(plan.item.path.display().to_string());
                                    ui.label(plan.destination.display().to_string());
                                    ui.label(&plan.status);
                                    ui.end_row();
                                }
                            });
                    });
                    if self.args.what_if {
                        if ui.button("Fechar").clicked() {
                            close_requested = true;
                        }
                    } else if !preview.plans.iter().any(|plan| plan.conflict) {
                        ui.horizontal(|ui| {
                            ui.label("Confirmação");
                            ui.add_sized(
                                [90.0, 26.0],
                                egui::TextEdit::singleline(&mut preview.confirmation)
                                    .hint_text("SIM")
                                    .char_limit(3),
                            );
                            if ui
                                .add_enabled(
                                    preview.confirmation == "SIM",
                                    egui::Button::new("Confirmar"),
                                )
                                .clicked()
                            {
                                confirm = true;
                            }
                            if ui.button("Cancelar").clicked() {
                                close_requested = true;
                            }
                        });
                    } else if ui.button("Fechar").clicked() {
                        close_requested = true;
                    }
                });
            if confirm {
                self.execute_preview();
            } else if !open || close_requested {
                self.preview = None;
            }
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
                "[timing] first_window_draw_ms={}",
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
        if self.scan_complete && !self.thumbnails_ready {
            self.thumbnails_ready = true;
            context.request_repaint();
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

fn truncate_path(path: &Path, max_chars: usize) -> String {
    let text = path.display().to_string();
    if text.chars().count() <= max_chars {
        return text;
    }
    let tail: String = text
        .chars()
        .rev()
        .take(max_chars.saturating_sub(3))
        .collect();
    format!("...{}", tail.chars().rev().collect::<String>())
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
    use beamng_mods::{create_zip, MANAGED_FOLDERS};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "beamng-mods-gui-test-{}-{}",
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
}

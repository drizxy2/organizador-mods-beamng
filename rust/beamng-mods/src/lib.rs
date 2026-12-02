use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use zip::ZipArchive;

pub const CATEGORIES: [&str; 9] = [
    "Veiculos completos",
    "Configs e carrocerias",
    "Pecas e upgrades",
    "Mapas",
    "Graficos",
    "Sons",
    "UI-HUD",
    "Mecanica-gameplay",
    "Outros",
];
pub const MANAGED_FOLDERS: [&str; 9] = [
    "Configs e carrocerias",
    "Graficos",
    "Mapas",
    "Mecanica-gameplay",
    "Mods de graficos",
    "Pecas e upgrades",
    "Sons",
    "UI-HUD",
    "Veiculos completos",
];
pub const MAX_METADATA_BYTES: u64 = 1_048_576;
const MAX_INFO_JSON_FILES: usize = 5;
const MAX_CLASSIFICATION_PATHS: usize = 256;
pub const WHAT_CHANGES_TAGS: [&str; 8] = [
    "Mapa",
    "Veículo",
    "Gráfico",
    "Mecânica",
    "UI",
    "Som",
    "Biblioteca",
    "Outros",
];
const BASE_VEHICLE_FOLDERS: &[&str] = &[
    "200bx",
    "autobello",
    "barstow",
    "bastion",
    "bluebuck",
    "bolide",
    "burnside",
    "citybus",
    "covet",
    "dseries",
    "etkc",
    "etki",
    "etk800",
    "etk900",
    "fullsize",
    "hseries",
    "hopper",
    "kseries",
    "lansdale",
    "legran",
    "miramar",
    "midsize",
    "mule",
    "moonhawk",
    "pessima",
    "pessima2",
    "pickup",
    "pigeon",
    "roamer",
    "sbr",
    "scintilla",
    "soliad_wendover",
    "sunburst",
    "van",
    "vivace",
    "wendover",
    "wigeon",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModState {
    Active,
    Disabled,
    Ignored,
}

impl ModState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Ativo",
            Self::Disabled => "Desativado",
            Self::Ignored => "Ignorado",
        }
    }

    pub fn from_source(source: SourceState, recognized: bool) -> Self {
        if !recognized {
            return Self::Ignored;
        }
        match source {
            SourceState::Active => Self::Active,
            SourceState::Disabled => Self::Disabled,
        }
    }

    pub fn source(self) -> Option<SourceState> {
        match self {
            Self::Active => Some(SourceState::Active),
            Self::Disabled => Some(SourceState::Disabled),
            Self::Ignored => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SourceState {
    Active,
    Disabled,
}

#[derive(Clone, Debug)]
pub struct ModItem {
    pub path: PathBuf,
    pub subfolder: Option<String>,
    pub name: String,
    pub title: String,
    pub has_title_metadata: bool,
    pub author: Option<String>,
    pub version: Option<String>,
    pub tag_line: Option<String>,
    pub description: String,
    pub tags: Vec<String>,
    pub what_changes: Vec<String>,
    pub what_changes_evidence: Vec<String>,
    pub dependencies: Vec<String>,
    pub resource_version: Option<String>,
    pub last_update: Option<String>,
    pub size_bytes: u64,
    pub modified: Option<String>,
    pub modified_nanos: u128,
    pub zip_entries: usize,
    pub category: String,
    pub state: ModState,
    pub source_state: SourceState,
    pub recognized: bool,
    pub evidence: String,
}

pub type InspectionWithThumbnail = Result<(ModItem, Option<Vec<u8>>), String>;

#[derive(Debug)]
pub struct InfoJsonKeys {
    pub path: String,
    pub keys: Vec<String>,
    pub value_types: Vec<(String, String)>,
    pub nested_version_fields: Vec<(String, String)>,
    pub parsed: bool,
}

#[derive(Debug)]
pub struct ArchiveInfoJsonKeys {
    pub has_mod_info: bool,
    pub has_vehicle_info: bool,
    pub has_title: bool,
    pub has_author: bool,
    pub has_version: bool,
    pub files: Vec<InfoJsonKeys>,
}

#[derive(Debug, Default)]
struct Metadata {
    title: Vec<String>,
    author: Vec<String>,
    version: Vec<String>,
    tag_line: Vec<String>,
    message: Vec<String>,
    description: Vec<String>,
    tags: Vec<String>,
    dependencies: Vec<String>,
    resource_version: Vec<String>,
    last_update: Vec<String>,
    category_title: Vec<String>,
}

#[derive(Debug)]
struct ArchiveData {
    paths: Vec<String>,
    metadata: Metadata,
    vehicle_metadata: Metadata,
    classification_metadata: Metadata,
    has_mod_info: bool,
    has_vehicle_info: bool,
    info_json_keys: Vec<InfoJsonKeys>,
    recognized: bool,
    zip_entries: usize,
    thumbnail_bytes: Option<Vec<u8>>,
}

pub fn state_for(source: SourceState, recognized: bool) -> ModState {
    ModState::from_source(source, recognized)
}

pub fn validate_disabled_path(active: &Path, disabled: &Path) -> Result<PathBuf, String> {
    let active = absolute_normalized(active)?;
    let disabled = absolute_normalized(disabled)?;
    if path_eq_ordinal_ignore_case(&active, &disabled)
        || path_is_within_ordinal_ignore_case(&disabled, &active)
    {
        return Err(
            "A pasta de mods desativados deve ficar fora da pasta ativa e de suas subpastas."
                .to_owned(),
        );
    }
    if disabled.is_file() {
        return Err(format!(
            "O caminho de desativados aponta para um arquivo: {}",
            disabled.display()
        ));
    }
    Ok(disabled)
}

fn absolute_normalized(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| error.to_string())?
            .join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    Ok(normalized)
}

fn path_eq_ordinal_ignore_case(left: &Path, right: &Path) -> bool {
    left.to_string_lossy().to_lowercase() == right.to_string_lossy().to_lowercase()
}

fn path_is_within_ordinal_ignore_case(path: &Path, parent: &Path) -> bool {
    path.components().count() > parent.components().count()
        && path
            .components()
            .zip(parent.components())
            .all(|(left, right)| {
                left.as_os_str().to_string_lossy().to_lowercase()
                    == right.as_os_str().to_string_lossy().to_lowercase()
            })
}

pub fn candidate_mods_paths(local_app_data: Option<&Path>) -> Vec<PathBuf> {
    let Some(root) = local_app_data.map(|path| path.join("BeamNG.drive")) else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    let root_mods = root.join("mods");
    if root_mods.is_dir() {
        candidates.push(root_mods);
    }
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten().filter(|entry| entry.path().is_dir()) {
            let mods = entry.path().join("mods");
            if mods.is_dir() {
                candidates.push(mods);
            }
        }
    }
    candidates.sort_by_key(|path| path.to_string_lossy().to_lowercase());
    candidates.dedup_by(|left, right| path_eq_ordinal_ignore_case(left, right));
    candidates
}

pub fn inspect_archive(path: &Path) -> Result<(bool, String, String), String> {
    inspect_archive_inner(path, None)
}

pub fn inspect_archive_with_metrics(path: &Path) -> (Result<(bool, String, String), String>, u64) {
    let bytes_read = Arc::new(AtomicU64::new(0));
    let result = inspect_archive_inner(path, Some(Arc::clone(&bytes_read)));
    (result, bytes_read.load(Ordering::Relaxed))
}

pub fn inspect_mod(path: &Path) -> Result<ModItem, String> {
    inspect_mod_for_source(path, SourceState::Active, None)
}

pub fn inspect_mod_with_source(path: &Path, source_state: SourceState) -> Result<ModItem, String> {
    inspect_mod_for_source(path, source_state, None)
}

pub fn inspect_mod_with_metrics(
    path: &Path,
    source_state: SourceState,
) -> (Result<ModItem, String>, u64) {
    let bytes_read = Arc::new(AtomicU64::new(0));
    let result = inspect_mod_for_source(path, source_state, Some(Arc::clone(&bytes_read)));
    (result, bytes_read.load(Ordering::Relaxed))
}

pub fn inspect_mod_with_thumbnail(
    path: &Path,
    source_state: SourceState,
) -> InspectionWithThumbnail {
    inspect_mod_for_source_with_thumbnail(path, source_state, None, true)
}

pub fn inspect_mod_with_thumbnail_and_metrics(
    path: &Path,
    source_state: SourceState,
) -> (InspectionWithThumbnail, u64) {
    let bytes_read = Arc::new(AtomicU64::new(0));
    let result = inspect_mod_for_source_with_thumbnail(
        path,
        source_state,
        Some(Arc::clone(&bytes_read)),
        true,
    );
    (result, bytes_read.load(Ordering::Relaxed))
}

pub fn inspect_info_json_keys(path: &Path) -> Result<ArchiveInfoJsonKeys, String> {
    let data = read_archive(path, None, false)?;
    Ok(ArchiveInfoJsonKeys {
        has_mod_info: data.has_mod_info,
        has_vehicle_info: data.has_vehicle_info,
        has_title: !data.metadata.title.is_empty() || !data.vehicle_metadata.title.is_empty(),
        has_author: !data.metadata.author.is_empty() || !data.vehicle_metadata.author.is_empty(),
        has_version: !data.metadata.version.is_empty(),
        files: data.info_json_keys,
    })
}

fn inspect_mod_for_source(
    path: &Path,
    source_state: SourceState,
    bytes_read: Option<Arc<AtomicU64>>,
) -> Result<ModItem, String> {
    inspect_mod_for_source_with_thumbnail(path, source_state, bytes_read, false)
        .map(|(item, _)| item)
}

fn inspect_mod_for_source_with_thumbnail(
    path: &Path,
    source_state: SourceState,
    bytes_read: Option<Arc<AtomicU64>>,
    include_thumbnail: bool,
) -> InspectionWithThumbnail {
    let data = read_archive(path, bytes_read, include_thumbnail)?;
    let base_name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let (category, evidence) = classify(base_name, &data.paths, &data.classification_metadata);
    let title = first_value(&data.metadata.title)
        .or_else(|| first_value(&data.vehicle_metadata.title))
        .unwrap_or_else(|| base_name.to_owned());
    let author =
        first_value(&data.metadata.author).or_else(|| first_value(&data.vehicle_metadata.author));
    let description = first_value(&data.metadata.description)
        .or_else(|| first_value(&data.vehicle_metadata.description))
        .unwrap_or_default();
    let file_metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
    let item = ModItem {
        path: path.to_path_buf(),
        subfolder: None,
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        title,
        has_title_metadata: !data.metadata.title.is_empty()
            || !data.vehicle_metadata.title.is_empty(),
        author,
        version: first_value(&data.metadata.version),
        tag_line: first_value(&data.metadata.tag_line),
        description,
        tags: data.metadata.tags,
        what_changes: classify_what_changes(&data.paths, &data.classification_metadata),
        what_changes_evidence: collect_what_changes_evidence(
            &data.paths,
            &data.classification_metadata,
        ),
        dependencies: if data.metadata.dependencies.is_empty() {
            data.vehicle_metadata.dependencies
        } else {
            data.metadata.dependencies
        },
        resource_version: first_value(&data.metadata.resource_version),
        last_update: first_value(&data.metadata.last_update),
        size_bytes: file_metadata.len(),
        modified: file_metadata.modified().ok().map(format_system_time),
        modified_nanos: file_metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos())
            .unwrap_or_default(),
        zip_entries: data.zip_entries,
        category,
        state: ModState::from_source(source_state, data.recognized),
        source_state,
        recognized: data.recognized,
        evidence,
    };
    Ok((item, data.thumbnail_bytes))
}

fn first_value(values: &[String]) -> Option<String> {
    values.first().cloned()
}

fn format_system_time(time: std::time::SystemTime) -> String {
    let Ok(duration) = time.duration_since(std::time::UNIX_EPOCH) else {
        return "—".to_owned();
    };
    let days = (duration.as_secs() / 86_400) as i64;
    let seconds = duration.as_secs() % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

fn inspect_archive_inner(
    path: &Path,
    bytes_read: Option<Arc<AtomicU64>>,
) -> Result<(bool, String, String), String> {
    let data = read_archive(path, bytes_read, false)?;
    if !data.recognized {
        return Ok((
            false,
            "-".to_owned(),
            "Nao tem metadados ou estrutura reconhecivel do BeamNG; nao sera movido.".to_owned(),
        ));
    }
    let (category, evidence) = classify(
        path.file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or(""),
        &data.paths,
        &data.classification_metadata,
    );
    Ok((true, category, evidence))
}

struct CountingReader<R> {
    inner: R,
    bytes_read: Option<Arc<AtomicU64>>,
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let bytes = self.inner.read(buffer)?;
        if let Some(counter) = &self.bytes_read {
            counter.fetch_add(bytes as u64, Ordering::Relaxed);
        }
        Ok(bytes)
    }
}

impl<R: Seek> Seek for CountingReader<R> {
    fn seek(&mut self, position: std::io::SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(position)
    }
}

fn read_archive(
    path: &Path,
    bytes_read: Option<Arc<AtomicU64>>,
    include_thumbnail: bool,
) -> Result<ArchiveData, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut archive = ZipArchive::new(CountingReader {
        inner: file,
        bytes_read,
    })
    .map_err(|error| error.to_string())?;
    let mut paths = Vec::new();
    let mut metadata_names = Vec::new();
    let mut vehicle_metadata_names = Vec::new();
    let mut seen_metadata_names = HashSet::new();
    let mut seen_vehicle_metadata_names = HashSet::new();
    let mut recognized = false;
    let mut has_mod_info = false;
    let mut has_vehicle_info = false;
    let mut has_vehicle_path = false;
    let mut has_art_path = false;
    let mut vehicle_folders = HashSet::new();
    let mut preferred_thumbnail = None;
    let mut fallback_thumbnail = None;
    for name in archive.file_names() {
        let entry_path = name.replace('\\', "/");
        if entry_path.trim().is_empty() {
            continue;
        }
        let normalized = entry_path.to_lowercase();
        if is_thumbnail_image(&normalized) {
            if is_preferred_thumbnail(&normalized) {
                preferred_thumbnail = Some(name.to_owned());
            } else if fallback_thumbnail.is_none() {
                fallback_thumbnail = Some(name.to_owned());
            }
        }
        if is_info_json(&normalized)
            || [
                "vehicles/",
                "levels/",
                "ui/",
                "art/",
                "lua/",
                "gameplay/",
                "settings/",
            ]
            .iter()
            .any(|prefix| normalized.starts_with(prefix))
        {
            recognized = true;
        }
        if is_info_json_anywhere(&normalized) {
            has_mod_info = true;
            if metadata_names.len() < MAX_INFO_JSON_FILES
                && seen_metadata_names.insert(name.to_owned())
            {
                metadata_names.push(name.to_owned());
            }
        }
        if is_vehicle_info_json(&normalized) {
            has_vehicle_info = true;
            if vehicle_metadata_names.len() < MAX_INFO_JSON_FILES
                && seen_vehicle_metadata_names.insert(name.to_owned())
            {
                vehicle_metadata_names.push(name.to_owned());
            }
        }
        if normalized.starts_with("vehicles/") {
            if !has_vehicle_path && paths.len() < MAX_CLASSIFICATION_PATHS {
                paths.push("vehicles/".to_owned());
                has_vehicle_path = true;
            }
            if let Some(folder) = normalized
                .split('/')
                .nth(1)
                .filter(|folder| !folder.is_empty())
            {
                if vehicle_folders.insert(folder.to_owned())
                    && paths.len() < MAX_CLASSIFICATION_PATHS
                {
                    paths.push(format!("vehicles/{folder}/_"));
                }
            }
        }
        if normalized.starts_with("art/")
            && !normalized.starts_with("art/sound/")
            && !has_art_path
            && paths.len() < MAX_CLASSIFICATION_PATHS
        {
            paths.push("art/__assets__".to_owned());
            has_art_path = true;
        }
        if is_classification_path(&normalized) && paths.len() < MAX_CLASSIFICATION_PATHS {
            paths.push(normalized);
        }
    }

    let mut metadata = Metadata::default();
    let mut vehicle_metadata = Metadata::default();
    let mut classification_metadata = Metadata::default();
    let mut info_json_keys = Vec::new();
    let mut info_json_files_read = 0;
    let mut viable_mod_info = false;
    for name in metadata_names {
        if info_json_files_read >= MAX_INFO_JSON_FILES {
            break;
        }
        let normalized = name.replace('\\', "/").to_lowercase();
        info_json_files_read += 1;
        let value = read_info_json(&mut archive, &name)?;
        info_json_keys.push(InfoJsonKeys {
            path: name.clone(),
            keys: value
                .as_ref()
                .and_then(Value::as_object)
                .map(|object| object.keys().cloned().collect())
                .unwrap_or_default(),
            value_types: value
                .as_ref()
                .and_then(Value::as_object)
                .map(|object| {
                    object
                        .iter()
                        .map(|(key, value)| (key.clone(), json_type_name(value).to_owned()))
                        .collect()
                })
                .unwrap_or_default(),
            nested_version_fields: value
                .as_ref()
                .map(|value| nested_key_paths(value, "version"))
                .unwrap_or_default(),
            parsed: value.is_some(),
        });
        if let Some(value) = value {
            if value.is_object() {
                viable_mod_info = true;
            }
            if is_info_json(&normalized) {
                append_metadata(&value, &mut metadata, true);
                append_classification_metadata(&value, &mut classification_metadata);
            } else if is_vehicle_info_json(&normalized) {
                append_metadata(&value, &mut vehicle_metadata, false);
                append_metadata_tags(&value, &mut classification_metadata);
            } else {
                append_classification_metadata(&value, &mut classification_metadata);
            }
        }
    }
    if !viable_mod_info {
        for name in vehicle_metadata_names {
            if info_json_files_read >= MAX_INFO_JSON_FILES {
                break;
            }
            info_json_files_read += 1;
            let value = read_info_json(&mut archive, &name)?;
            info_json_keys.push(InfoJsonKeys {
                path: name.clone(),
                keys: value
                    .as_ref()
                    .and_then(Value::as_object)
                    .map(|object| object.keys().cloned().collect())
                    .unwrap_or_default(),
                value_types: value
                    .as_ref()
                    .and_then(Value::as_object)
                    .map(|object| {
                        object
                            .iter()
                            .map(|(key, value)| (key.clone(), json_type_name(value).to_owned()))
                            .collect()
                    })
                    .unwrap_or_default(),
                nested_version_fields: value
                    .as_ref()
                    .map(|value| nested_key_paths(value, "version"))
                    .unwrap_or_default(),
                parsed: value.is_some(),
            });
            if let Some(value) = value {
                append_metadata(&value, &mut vehicle_metadata, false);
            }
        }
    }
    let thumbnail_bytes = if include_thumbnail && recognized {
        preferred_thumbnail
            .or(fallback_thumbnail)
            .and_then(|name| read_thumbnail_bytes(&mut archive, &name))
    } else {
        None
    };
    Ok(ArchiveData {
        paths,
        metadata,
        vehicle_metadata,
        classification_metadata,
        has_mod_info,
        has_vehicle_info,
        info_json_keys,
        recognized,
        zip_entries: archive.len(),
        thumbnail_bytes,
    })
}

fn is_thumbnail_image(path: &str) -> bool {
    [".png", ".jpg", ".jpeg"]
        .iter()
        .any(|extension| path.ends_with(extension))
}

fn is_preferred_thumbnail(path: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    parts.len() == 3
        && parts[0] == "mod_info"
        && parts[2].starts_with("icon")
        && is_thumbnail_image(path)
}

fn read_thumbnail_bytes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Option<Vec<u8>> {
    let entry = archive.by_name(name).ok()?;
    if entry.is_dir() || entry.size() == 0 || entry.size() > 4_194_304 {
        return None;
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.take(4_194_305).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= 4_194_304).then_some(bytes)
}

fn read_info_json<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Result<Option<Value>, String> {
    let entry = archive
        .by_name(name)
        .map_err(|error| format!("Falha ao ler entrada ZIP: {error}"))?;
    if entry.size() > MAX_METADATA_BYTES {
        return Ok(None);
    }
    let mut contents = Vec::new();
    entry
        .take(MAX_METADATA_BYTES + 1)
        .read_to_end(&mut contents)
        .map_err(|error| format!("Falha ao ler metadados: {error}"))?;
    if contents.len() as u64 > MAX_METADATA_BYTES {
        return Ok(None);
    }
    Ok(serde_json::from_slice::<Value>(&contents).ok())
}

fn is_classification_path(path: &str) -> bool {
    path.starts_with("ui/")
        || path.starts_with("lua/ge/extensions/")
        || path.starts_with("lua/common/")
        || path.starts_with("levels/")
        || path.starts_with("gameplay/")
        || path.starts_with("lua/vehicle/powertrain/")
        || path.starts_with("lua/vehicle/extensions/")
        || path.starts_with("vehicles/common/")
        || (path.starts_with("vehicles/") && path.ends_with(".jbeam"))
        || (path.starts_with("vehicles/") && path.ends_with(".dae"))
        || is_vehicle_info_json(path)
        || path.ends_with(".pc")
        || path.contains("/art/sound/")
        || path.starts_with("art/sound/")
        || [".wav", ".ogg", ".mp3", ".flac"]
            .iter()
            .any(|suffix| path.ends_with(suffix))
        || path
            .split('/')
            .collect::<Vec<_>>()
            .windows(2)
            .any(|pair| matches!(pair, ["postfx", _] | ["shaders", _] | ["reshade", _]))
}

fn is_info_json(path: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    parts.len() == 3 && parts[0] == "mod_info" && !parts[1].is_empty() && parts[2] == "info.json"
}

fn is_info_json_anywhere(path: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    parts
        .windows(3)
        .any(|window| window[0] == "mod_info" && !window[1].is_empty() && window[2] == "info.json")
}

fn is_vehicle_info_json(path: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    parts.len() == 3 && parts[0] == "vehicles" && !parts[1].is_empty() && parts[2] == "info.json"
}

fn json_value<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value
        .as_object()?
        .iter()
        .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then_some(value))
}

fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "list",
        Value::Object(_) => "object",
    }
}

fn nested_key_paths(value: &Value, target: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    let mut pending = vec![(String::new(), value)];
    while let Some((parent, current)) = pending.pop() {
        match current {
            Value::Object(object) => {
                for (key, value) in object {
                    let path = if parent.is_empty() {
                        key.clone()
                    } else {
                        format!("{parent}.{key}")
                    };
                    if key.eq_ignore_ascii_case(target) {
                        fields.push((path.clone(), json_type_name(value).to_owned()));
                    }
                    pending.push((path, value));
                }
            }
            Value::Array(values) => {
                for (index, value) in values.iter().enumerate() {
                    pending.push((format!("{parent}[{index}]"), value));
                }
            }
            _ => {}
        }
    }
    fields
}

fn append_text(value: &Value, name: &str, output: &mut Vec<String>) {
    if let Some(field) = json_value(value, name) {
        if let Value::Array(values) = field {
            for value in values {
                append_text_value(value, output);
            }
        } else {
            append_text_value(field, output);
        }
    }
}

fn append_text_value(value: &Value, output: &mut Vec<String>) {
    if let Some(text) = value_as_text(value) {
        if !text.trim().is_empty() {
            output.push(text);
        }
    }
}

fn value_as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(boolean) => Some(boolean.to_string()),
        _ => None,
    }
}

fn append_metadata(value: &Value, metadata: &mut Metadata, full: bool) {
    append_text(value, "title", &mut metadata.title);
    append_text(value, "author", &mut metadata.author);
    if metadata.author.is_empty() {
        append_text(value, "username", &mut metadata.author);
    }
    append_text(value, "description", &mut metadata.description);
    append_metadata_tags(value, metadata);
    if !full {
        clean_descriptions(&mut metadata.description);
        return;
    }
    append_text(value, "version", &mut metadata.version);
    if metadata.version.is_empty() {
        append_text(value, "version_string", &mut metadata.version);
    }
    if metadata.version.is_empty() {
        append_text(value, "current_version_id", &mut metadata.version);
    }
    if metadata.version.is_empty() {
        append_text(value, "resource_version_id", &mut metadata.version);
    }
    if metadata.version.is_empty() {
        append_text(value, "automationversion", &mut metadata.version);
    }
    append_text(value, "tag_line", &mut metadata.tag_line);
    append_text(value, "message", &mut metadata.message);
    append_text(value, "resource_version", &mut metadata.resource_version);
    append_text(value, "last_update", &mut metadata.last_update);
    append_text(value, "category_title", &mut metadata.category_title);
    metadata
        .tags
        .iter_mut()
        .for_each(|tag| *tag = tag.trim().to_owned());
    clean_descriptions(&mut metadata.description);
}

fn append_classification_metadata(value: &Value, metadata: &mut Metadata) {
    append_text(value, "title", &mut metadata.title);
    append_text(value, "tag_line", &mut metadata.tag_line);
    append_text(value, "message", &mut metadata.message);
    append_text(value, "category_title", &mut metadata.category_title);
    append_metadata_tags(value, metadata);
}

fn append_metadata_tags(value: &Value, metadata: &mut Metadata) {
    if let Some(tags) = json_value(value, "tags") {
        match tags {
            Value::String(text) => metadata.tags.extend(
                text.split([',', ';'])
                    .map(str::trim)
                    .filter(|tag| !tag.is_empty())
                    .map(str::to_owned),
            ),
            Value::Array(values) => metadata.tags.extend(
                values
                    .iter()
                    .filter_map(value_as_text)
                    .map(|tag| tag.trim().to_owned())
                    .filter(|tag| !tag.is_empty()),
            ),
            _ => {}
        }
    }
    for key in ["dependencies", "depends", "requires", "dependency"] {
        if let Some(value) = json_value(value, key) {
            append_dependency_values(value, &mut metadata.dependencies);
        }
    }
}

fn append_dependency_values(value: &Value, output: &mut Vec<String>) {
    match value {
        Value::String(value) => output.extend(
            value
                .split([',', ';'])
                .map(str::trim)
                .filter(|dependency| !dependency.is_empty())
                .map(str::to_owned),
        ),
        Value::Array(values) => {
            for value in values {
                match value {
                    Value::Object(object) => {
                        for desired_key in ["name", "id", "mod", "dependency"] {
                            if let Some(value) = object.iter().find_map(|(key, value)| {
                                key.eq_ignore_ascii_case(desired_key).then_some(value)
                            }) {
                                if let Some(text) = value_as_text(value) {
                                    if !text.trim().is_empty() {
                                        output.push(text.trim().to_owned());
                                    }
                                }
                            }
                        }
                    }
                    _ => {
                        if let Some(text) = value_as_text(value) {
                            if !text.trim().is_empty() {
                                output.push(text.trim().to_owned());
                            }
                        }
                    }
                }
            }
        }
        Value::Object(object) => {
            for (key, value) in object {
                if key.eq_ignore_ascii_case("name")
                    || key.eq_ignore_ascii_case("id")
                    || key.eq_ignore_ascii_case("mod")
                    || key.eq_ignore_ascii_case("dependency")
                {
                    if let Some(text) = value_as_text(value) {
                        if !text.trim().is_empty() {
                            output.push(text.trim().to_owned());
                        }
                    }
                }
            }
        }
        _ => {}
    }
    output.sort_by_key(|value| value.to_lowercase());
    output.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
}

fn classify_what_changes(paths: &[String], metadata: &Metadata) -> Vec<String> {
    let mut metadata_labels = HashSet::new();
    let mut library_signal = false;
    let mut explicit_library_tag = false;
    for tag in &metadata.tags {
        let value = tag.to_lowercase();
        let tokens = words(&value);
        for (needles, label) in [
            (&["ui", "hud", "interface", "interfaz"][..], "UI"),
            (
                &["graphic", "graphics", "gráfico", "grafico", "visual"][..],
                "Gráfico",
            ),
            (
                &["mechanic", "mechanics", "mecânica", "mecanica", "gameplay"][..],
                "Mecânica",
            ),
            (&["library", "biblioteca", "dependency"][..], "Biblioteca"),
            (
                &["vehicle", "vehicles", "car", "veículo", "veiculo"][..],
                "Veículo",
            ),
            (&["map", "maps", "mapa", "pista"][..], "Mapa"),
            (&["sound", "audio", "som", "sons"][..], "Som"),
        ] {
            if needles
                .iter()
                .any(|needle| tokens.iter().any(|token| token == needle))
            {
                if label == "Biblioteca" {
                    explicit_library_tag = true;
                } else {
                    metadata_labels.insert(label);
                }
            }
        }
    }
    let paths: Vec<_> = paths.iter().map(|path| path.to_lowercase()).collect();
    let vehicle_folders: HashSet<_> = paths
        .iter()
        .filter_map(|path| {
            let mut parts = path.split('/');
            (parts.next() == Some("vehicles"))
                .then(|| parts.next())
                .flatten()
                .filter(|folder| !folder.is_empty())
        })
        .collect();
    let new_vehicle_folders: Vec<_> = vehicle_folders
        .iter()
        .filter(|folder| {
            !is_base_vehicle_folder(folder)
                && paths.iter().any(|path| {
                    path.starts_with(&format!("vehicles/{folder}/"))
                        && (path.ends_with(".jbeam")
                            || path.ends_with(".dae")
                            || path.ends_with("/info.json"))
                })
        })
        .collect();
    let has_new_vehicle = new_vehicle_folders.len() == 1;
    let has_vehicle_assets = paths.iter().any(|path| {
        path.starts_with("vehicles/")
            && [".dae", ".jbeam", ".pc"]
                .iter()
                .any(|suffix| path.ends_with(suffix))
    });
    let has_map =
        metadata_labels.contains("Mapa") || paths.iter().any(|path| path.starts_with("levels/"));
    let has_mechanics = metadata_labels.contains("Mecânica")
        || paths.iter().any(|path| {
            path.starts_with("lua/vehicle/")
                || path.starts_with("gameplay/")
                || (path.starts_with("vehicles/")
                    && path.ends_with(".jbeam")
                    && path.split('/').nth(1).is_some_and(|folder| {
                        (folder == "common" && !explicit_library_tag)
                            || (folder != "common"
                                && (is_base_vehicle_folder(folder) || !has_new_vehicle))
                    }))
                || (path.starts_with("vehicles/common/")
                    && path.ends_with(".dds")
                    && !explicit_library_tag)
        });
    let has_ui = metadata_labels.contains("UI")
        || paths
            .iter()
            .any(|path| path.starts_with("ui/") || path.starts_with("lua/ge/extensions/ui/"));
    let has_standalone_graphics = metadata_labels.contains("Gráfico")
        || paths.iter().any(|path| {
            path.starts_with("postfx/")
                || path.starts_with("shaders/")
                || path.starts_with("reshade/")
                || path.starts_with("art/postfx/")
                || path.starts_with("art/shaders/")
                || path.starts_with("art/reshade/")
                || path.starts_with("lua/ge/extensions/graphics/")
                || (path.starts_with("art/") && !path.starts_with("art/sound/"))
        });
    let has_standalone_sound = metadata_labels.contains("Som")
        || paths.iter().any(|path| {
            path.starts_with("sounds/")
                || path.starts_with("audio/")
                || path.starts_with("art/sound/")
                || [".wav", ".ogg", ".mp3", ".flac"]
                    .iter()
                    .any(|suffix| path.ends_with(suffix))
        });
    library_signal |= paths
        .iter()
        .any(|path| path.starts_with("lua/common/") || path.starts_with("lua/ge/extensions/"));
    let bundled_vehicle_or_map_assets = has_vehicle_assets || has_map;
    let mut labels = HashSet::new();
    if has_map {
        labels.insert("Mapa");
    }
    if has_new_vehicle {
        labels.insert("Veículo");
    }
    if has_mechanics && !has_new_vehicle {
        labels.insert("Mecânica");
    }
    if has_ui {
        labels.insert("UI");
    }
    if has_standalone_graphics && !bundled_vehicle_or_map_assets {
        labels.insert("Gráfico");
    }
    if has_standalone_sound && !bundled_vehicle_or_map_assets {
        labels.insert("Som");
    }
    let has_own_content = !labels.is_empty();
    if (library_signal || explicit_library_tag) && !has_own_content {
        labels.insert("Biblioteca");
    }
    if labels.is_empty() {
        labels.insert("Outros");
    }
    WHAT_CHANGES_TAGS
        .iter()
        .copied()
        .filter(|tag| labels.contains(tag))
        .take(3)
        .map(str::to_owned)
        .collect()
}

fn is_base_vehicle_folder(folder: &str) -> bool {
    folder == "common" || BASE_VEHICLE_FOLDERS.contains(&folder)
}

pub fn matches_what_changes_filter(
    tags: &[String],
    selected: &str,
    include_secondary: bool,
) -> bool {
    selected == "Todas"
        || tags
            .iter()
            .take(if include_secondary { 3 } else { 1 })
            .any(|tag| tag == selected)
}

pub fn canonical_what_changes(tags: &[String]) -> Vec<String> {
    WHAT_CHANGES_TAGS
        .iter()
        .copied()
        .filter(|tag| tags.iter().any(|candidate| candidate == tag))
        .take(3)
        .map(str::to_owned)
        .collect()
}

fn collect_what_changes_evidence(paths: &[String], metadata: &Metadata) -> Vec<String> {
    let mut evidence = Vec::new();
    let tags: Vec<_> = metadata
        .tags
        .iter()
        .filter(|tag| !tag.trim().is_empty())
        .take(8)
        .cloned()
        .collect();
    if !tags.is_empty() {
        evidence.push(format!("tags info.json: {}", tags.join(", ")));
    }
    let paths: Vec<_> = paths
        .iter()
        .filter(|path| path.as_str() != "vehicles/")
        .take(8)
        .cloned()
        .collect();
    if !paths.is_empty() {
        evidence.push(format!("caminhos internos: {}", paths.join(", ")));
    }
    evidence
}

pub fn duplicate_groups(items: &[ModItem]) -> Vec<Vec<PathBuf>> {
    let mut candidates: HashMap<(String, u64), Vec<&ModItem>> = HashMap::new();
    for item in items.iter().filter(|item| item.recognized) {
        candidates
            .entry((item.name.to_lowercase(), item.size_bytes))
            .or_default()
            .push(item);
    }
    candidates
        .into_values()
        .filter(|group| group.len() > 1)
        .flat_map(|group| {
            let mut by_hash: HashMap<u64, Vec<PathBuf>> = HashMap::new();
            for item in group {
                if let Ok(hash) = hash_file(&item.path) {
                    by_hash.entry(hash).or_default().push(item.path.clone());
                }
            }
            by_hash
                .into_values()
                .filter(|paths| paths.len() > 1)
                .filter(|paths| {
                    paths
                        .iter()
                        .skip(1)
                        .all(|path| files_equal(&paths[0], path).unwrap_or(false))
                })
                .map(|mut paths| {
                    paths.sort();
                    paths
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn files_equal(left: &Path, right: &Path) -> Result<bool, String> {
    let mut left = File::open(left).map_err(|error| error.to_string())?;
    let mut right = File::open(right).map_err(|error| error.to_string())?;
    let mut left_buffer = [0; 64 * 1024];
    let mut right_buffer = [0; 64 * 1024];
    loop {
        let left_count = left
            .read(&mut left_buffer)
            .map_err(|error| error.to_string())?;
        let right_count = right
            .read(&mut right_buffer)
            .map_err(|error| error.to_string())?;
        if left_count != right_count || left_buffer[..left_count] != right_buffer[..right_count] {
            return Ok(false);
        }
        if left_count == 0 {
            return Ok(true);
        }
    }
}

fn hash_file(path: &Path) -> Result<u64, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let bytes = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if bytes == 0 {
            break;
        }
        buffer[..bytes].hash(&mut hasher);
    }
    Ok(hasher.finish())
}

fn clean_descriptions(descriptions: &mut [String]) {
    for description in descriptions {
        *description = clean_description(description);
        if description.chars().count() > 4_000 {
            *description = description.chars().take(4_000).collect();
        }
    }
}

fn clean_description(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag = String::new();
            for next in chars.by_ref() {
                if next == '>' {
                    break;
                }
                tag.push(next);
            }
            let tag_name = tag
                .trim()
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(tag_name.as_str(), "br" | "p" | "div" | "li" | "tr") {
                output.push('\n');
            }
        } else if ch == '[' {
            let mut tag = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == ']' {
                    closed = true;
                    break;
                }
                tag.push(next);
            }
            if !closed {
                output.push('[');
                output.push_str(&tag);
                break;
            }
            let tag_name = tag
                .trim()
                .trim_start_matches('/')
                .split(['=', ' '])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(tag_name.as_str(), "br" | "p" | "div" | "list") {
                output.push('\n');
            }
        } else if ch == '&' {
            let mut entity = String::new();
            for next in chars.by_ref() {
                if next == ';' {
                    break;
                }
                if !next.is_ascii_alphanumeric() && next != '#' {
                    output.push('&');
                    output.push_str(&entity);
                    output.push(next);
                    entity.clear();
                    break;
                }
                entity.push(next);
            }
            if !entity.is_empty() {
                output.push_str(match entity.as_str() {
                    "nbsp" => " ",
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "#39" | "apos" => "'",
                    _ => "",
                });
            }
        } else {
            output.push(ch);
        }
    }
    let normalized = output.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    for line in normalized.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() {
            lines.push(line);
        } else if !lines.is_empty() && lines.last().is_some_and(|last: &String| !last.is_empty()) {
            lines.push(String::new());
        }
    }
    let mut cleaned = lines.join("\n");
    while cleaned.ends_with('\n') {
        cleaned.pop();
    }
    cleaned
}

fn classify(base_name: &str, entry_paths: &[String], metadata: &Metadata) -> (String, String) {
    let filename = split_camel_case(base_name).replace(['_', '-', '.'], " ");
    let title = metadata.title.join(" ");
    let short = format!("{filename} {} {}", title, metadata.tag_line.join(" "));
    let all = format!(
        "{short} {} {}",
        metadata.message.join(" "),
        metadata.category_title.join(" ")
    );
    let paths: Vec<String> = entry_paths.iter().map(|path| path.to_lowercase()).collect();
    let vehicle_folders: HashSet<String> = paths
        .iter()
        .filter_map(|path| {
            let parts: Vec<_> = path.split('/').collect();
            if parts.len() >= 3 && parts[0] == "vehicles" {
                Some(parts[1].to_owned())
            } else {
                None
            }
        })
        .collect();
    let has_ui = paths
        .iter()
        .any(|path| path.starts_with("ui/") || path.starts_with("lua/ge/extensions/ui/"));
    let has_levels = paths.iter().any(|path| path.starts_with("levels/"));
    let has_missions = paths
        .iter()
        .any(|path| path.starts_with("gameplay/missions/"));
    let has_mechanics_code = paths.iter().any(|path| {
        path.starts_with("lua/vehicle/powertrain/")
            || path.starts_with("lua/vehicle/extensions/")
            || path.starts_with("lua/ge/extensions/graphics/")
    });
    let has_graphics = paths.iter().any(|path| {
        path.split('/')
            .collect::<Vec<_>>()
            .windows(2)
            .any(|pair| matches!(pair, ["postfx", _] | ["shaders", _] | ["reshade", _]))
    });
    let has_sound_files = paths.iter().any(|path| {
        path.contains("/art/sound/")
            || path.starts_with("art/sound/")
            || [".wav", ".ogg", ".mp3", ".flac"]
                .iter()
                .any(|suffix| path.ends_with(suffix))
    });
    let has_vehicles = paths.iter().any(|path| path.starts_with("vehicles/"));
    let has_only_shared_vehicle_parts = vehicle_folders.iter().all(|folder| folder == "common")
        && vehicle_folders.contains("common")
        && paths.iter().any(|path| {
            path.starts_with("vehicles/common/")
                && (path.ends_with(".jbeam") || path.ends_with(".dae"))
        });
    let has_configs = paths.iter().any(|path| path.ends_with(".pc"));
    let short_lower = short.to_lowercase();
    let all_lower = all.to_lowercase();

    if has_ui
        || has_any(
            &short_lower,
            &[
                "ui",
                "hud",
                "dashboard",
                "gauge",
                "gauges",
                "mfd",
                "user interface",
                "instrument cluster",
                "cheat menu",
                "music player",
                "vehicle customization",
            ],
        )
    {
        return category(
            "UI-HUD",
            "Caminhos ou metadados indicam interface, painel ou HUD.",
        );
    }
    if has_levels
        || (has_any(
            &short_lower,
            &[
                "map",
                "maps",
                "mapa",
                "mapas",
                "track",
                "tracks",
                "circuit",
                "circuits",
                "speedway",
                "raceway",
                "rallycross",
                "terrain",
                "complex",
                "motorsports",
            ],
        ) && !has_missions
            && !has_vehicles)
    {
        return category(
            "Mapas",
            "Encontrados arquivos de nivel ou termos de mapa/pista.",
        );
    }
    if has_missions
        || has_any(
            &all_lower,
            &[
                "gameplay",
                "physics",
                "damage",
                "puncture",
                "punctures",
                "diesel runaway",
                "tire system",
                "tyre system",
                "powertrain builder",
                "engine building",
                "vehicle systems simulation",
                "slot generator",
                "tow jobs",
                "tie down",
                "mission",
                "missions",
                "mission pack",
                "load weight",
                "global values tuning",
                "engine breaker",
                "engine impact fire",
                "indestructible engines",
                "overhaul",
            ],
        )
        || (has_mechanics_code
            && has_any(
                &all_lower,
                &["engine", "tire", "tyre", "vehicle", "powertrain", "slot"],
            ))
    {
        return category(
            "Mecanica-gameplay",
            "Encontrados scripts, missoes ou termos de mecanica/gameplay.",
        );
    }
    if has_graphics
        || has_any(
            &short_lower,
            &[
                "graphic",
                "graphics",
                "visual",
                "visuals",
                "reshade",
                "shader",
                "shaders",
                "postfx",
                "post fx",
                "pp filter",
                "skybox",
                "weather",
                "volumetric smoke",
                "lighting",
            ],
        )
    {
        return category(
            "Graficos",
            "Encontrados caminhos ou metadados de efeitos graficos.",
        );
    }
    if has_any(
        &all_lower,
        &[
            "sound pack",
            "audio pack",
            "sound mod",
            "audio mod",
            "improved sound",
            "improved sounds",
        ],
    ) {
        return category("Sons", "Metadados identificam um pacote de som.");
    }
    if has_vehicles && has_configs {
        return category(
            "Configs e carrocerias",
            "Encontrados arquivos .pc de configuracao de veiculo.",
        );
    }
    if has_only_shared_vehicle_parts {
        return category(
            "Pecas e upgrades",
            "Encontrados arquivos de pecas em vehicles/common sem conteudo de veiculo proprio.",
        );
    }
    if !has_vehicles
        && (has_sound_files
            || has_any(
                &short_lower,
                &["sound", "sounds", "audio", "sound effect", "sound effects"],
            ))
    {
        return category("Sons", "Encontrados arquivos ou metadados de audio.");
    }
    if has_any(
        &all_lower,
        &[
            "part",
            "parts",
            "component",
            "components",
            "engine",
            "engines",
            "powertrain",
            "powertrains",
            "turbo",
            "tire",
            "tires",
            "tyre",
            "tyres",
            "wheel",
            "wheels",
            "suspension",
            "suspensions",
            "brake",
            "brakes",
            "bumper",
            "bumpers",
            "hood",
            "hoods",
            "carbon fiber",
            "body kit",
            "body kits",
            "interior",
            "interiors",
            "exhaust",
            "exhausts",
            "swap",
            "swaps",
            "tuning",
            "upgrade",
            "upgrades",
            "performance",
            "customization parts",
            "headlight",
            "headlights",
        ],
    ) && (has_vehicles
        || has_any(
            &all_lower,
            &[
                "part",
                "parts",
                "component",
                "components",
                "engine",
                "engines",
                "powertrain",
                "turbo",
                "tire",
                "tires",
                "tyre",
                "tyres",
                "wheel",
                "wheels",
            ],
        ))
    {
        return category(
            "Pecas e upgrades",
            "Metadados ou arquivos indicam pecas, motores ou upgrades.",
        );
    }
    if has_vehicles {
        if has_any(
            &all_lower,
            &[
                "config",
                "configs",
                "configuration",
                "configurations",
                "variant",
                "variants",
                "body style",
                "body styles",
                "body variant",
                "body variants",
                "expansion pack",
                "add on",
                "add-on",
                "addon",
                "addons",
                "skin",
                "skins",
                "livery",
                "liveries",
                "collection",
            ],
        ) || has_configs
        {
            return category(
                "Configs e carrocerias",
                "Arquivos de veiculo acompanhados de configuracoes ou variantes.",
            );
        }
        let normalized_name = normalize_ascii(base_name);
        let normalized_title = normalize_ascii(&title);
        let folder_match = vehicle_folders.iter().any(|folder| {
            let folder = normalize_ascii(folder);
            folder.len() >= 4
                && ((normalized_name.len() >= 4
                    && (normalized_name.contains(&folder) || folder.contains(&normalized_name)))
                    || (normalized_title.len() >= 4
                        && (normalized_title.contains(&folder)
                            || folder.contains(&normalized_title))))
        });
        if has_new_vehicle_phrase(&all_lower) || folder_match {
            return category(
                "Veiculos completos",
                "Arquivos de veiculo correspondem ao nome ou a descricao do ZIP.",
            );
        }
        return category(
            "Outros",
            "Ha arquivos de veiculo, mas nao da para distinguir um veiculo completo de um complemento.",
        );
    }
    category(
        "Outros",
        "Metadados e caminhos internos nao deram evidencia suficiente.",
    )
}

fn category(name: &str, evidence: &str) -> (String, String) {
    (name.to_owned(), evidence.to_owned())
}

fn split_camel_case(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::new();
    for (index, current) in chars.iter().enumerate() {
        if index > 0
            && current.is_ascii_uppercase()
            && (chars[index - 1].is_ascii_lowercase() || chars[index - 1].is_ascii_digit())
        {
            output.push(' ');
        }
        output.push(*current);
    }
    output
}

fn normalize_ascii(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn has_any(text: &str, phrases: &[&str]) -> bool {
    let text_words = words(text);
    phrases.iter().any(|phrase| {
        let phrase_words = words(phrase);
        !phrase_words.is_empty()
            && text_words
                .windows(phrase_words.len())
                .any(|window| window == phrase_words.as_slice())
    })
}

fn has_new_vehicle_phrase(text: &str) -> bool {
    if has_any(
        text,
        &[
            "new vehicle",
            "new car",
            "complete vehicle",
            "standalone vehicle",
            "vehicle mod",
            "car mod",
        ],
    ) {
        return true;
    }
    let tokens = words(text);
    tokens.iter().enumerate().any(|(index, token)| {
        if token != "add" && token != "adds" {
            return false;
        }
        let mut next = index + 1;
        if tokens.get(next).is_some_and(|word| word == "a") {
            next += 1;
        }
        if tokens.get(next).is_some_and(|word| word == "new") {
            next += 1;
        }
        tokens
            .get(next)
            .is_some_and(|word| matches!(word.as_str(), "car" | "vehicle" | "truck"))
    })
}

pub fn find_conflicts(items: &[ModItem], target: SourceState) -> HashSet<PathBuf> {
    let mut destinations: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for item in items
        .iter()
        .filter(|item| item.recognized && item.source_state != target)
    {
        let name_key = format!(
            "{}/{}",
            item.subfolder.as_deref().unwrap_or("").to_lowercase(),
            item.name.to_lowercase()
        );
        destinations
            .entry(name_key)
            .or_default()
            .push(item.path.clone());
    }
    destinations
        .into_values()
        .filter(|paths| paths.len() > 1)
        .flatten()
        .collect()
}

pub fn move_without_overwrite(source: &Path, destination: &Path) -> Result<(), String> {
    move_without_overwrite_with_progress(source, destination, |_| {})
}

fn move_without_overwrite_with_progress(
    source: &Path,
    destination: &Path,
    mut report_bytes: impl FnMut(u64),
) -> Result<(), String> {
    let mut never_cancel = || false;
    let mut no_fault = || Ok(());
    move_without_overwrite_with_hooks(
        source,
        destination,
        &mut report_bytes,
        None,
        &mut never_cancel,
        &mut no_fault,
    )
    .map_err(MoveFailure::message)
}

#[derive(Debug)]
enum MoveFailure {
    Cancelled,
    Failed(String),
}

impl MoveFailure {
    fn message(self) -> String {
        match self {
            Self::Cancelled => "Operacao cancelada durante a copia.".to_owned(),
            Self::Failed(message) => message,
        }
    }
}

fn move_without_overwrite_with_hooks(
    source: &Path,
    destination: &Path,
    report_bytes: &mut impl FnMut(u64),
    mut journal: Option<(&mut JournalOperation, &Path)>,
    is_cancelled: &mut impl FnMut() -> bool,
    after_promotion: &mut impl FnMut() -> std::io::Result<()>,
) -> Result<(), MoveFailure> {
    let parent = destination.parent().ok_or_else(|| {
        MoveFailure::Failed("O destino nao possui uma pasta pai valida.".to_owned())
    })?;
    std::fs::create_dir_all(parent).map_err(|error| MoveFailure::Failed(error.to_string()))?;
    match move_same_volume_no_replace(source, destination) {
        Ok(()) => {
            if let Some((operation, journal_directory)) = journal.as_mut() {
                operation
                    .set_item_state(source, destination, "Completed", None)
                    .map_err(MoveFailure::Failed)?;
                persist_journal_operation(journal_directory, operation)
                    .map_err(MoveFailure::Failed)?;
            }
            return Ok(());
        }
        Err(error) if !is_cross_device_error(&error) => {
            return Err(MoveFailure::Failed(move_error(error)))
        }
        Err(_) => {}
    }

    copy_to_staging_with_hooks(
        source,
        destination,
        report_bytes,
        journal,
        is_cancelled,
        after_promotion,
    )
}

#[cfg(test)]
fn copy_to_staging_with_hook(
    source: &Path,
    destination: &Path,
    report_bytes: &mut impl FnMut(u64),
    journal: Option<(&mut JournalOperation, &Path)>,
) -> Result<(), String> {
    let mut never_cancel = || false;
    let mut no_fault = || Ok(());
    copy_to_staging_with_hooks(
        source,
        destination,
        report_bytes,
        journal,
        &mut never_cancel,
        &mut no_fault,
    )
    .map_err(MoveFailure::message)
}

fn copy_to_staging_with_hooks(
    source: &Path,
    destination: &Path,
    report_bytes: &mut impl FnMut(u64),
    mut journal: Option<(&mut JournalOperation, &Path)>,
    is_cancelled: &mut impl FnMut() -> bool,
    after_promotion: &mut impl FnMut() -> std::io::Result<()>,
) -> Result<(), MoveFailure> {
    let parent = destination.parent().ok_or_else(|| {
        MoveFailure::Failed("O destino nao possui uma pasta pai valida.".to_owned())
    })?;
    std::fs::create_dir_all(parent).map_err(|error| MoveFailure::Failed(error.to_string()))?;
    let ownership_id = journal
        .as_ref()
        .map(|(operation, _)| operation.operation_id.clone())
        .unwrap_or_else(|| "unjournaled".to_owned());
    let (temporary_path, output_file) =
        create_staging_file_for_operation(destination, &ownership_id, |path| {
            if let Some((operation, journal_directory)) = journal.as_mut() {
                operation.set_item_state(
                    source,
                    destination,
                    "TemporaryPartial",
                    Some(path.to_path_buf()),
                )?;
                persist_journal_operation(journal_directory, operation)?;
            }
            Ok(())
        })
        .map_err(MoveFailure::Failed)?;
    let mut output = Some(output_file);
    let copied = (|| {
        let mut input = File::open(source)?;
        let source_size = input.metadata()?.len();
        let mut copied = 0_u64;
        let mut buffer = vec![0_u8; 1024 * 1024];
        loop {
            if is_cancelled() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "CANCELLED_DURING_STAGED_COPY",
                ));
            }
            let count = input.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            output
                .as_mut()
                .ok_or_else(|| {
                    std::io::Error::other("O arquivo temporario foi fechado antes da copia.")
                })?
                .write_all(&buffer[..count])?;
            copied += count as u64;
            report_bytes(copied);
        }
        output
            .take()
            .ok_or_else(|| {
                std::io::Error::other("O arquivo temporario foi fechado antes da sincronizacao.")
            })?
            .sync_all()?;
        if copied != source_size
            || std::fs::metadata(&temporary_path)?.len() != source_size
            || !inspect_archive(&temporary_path)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?
                .0
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "A copia temporaria nao corresponde a um ZIP reconhecido do mesmo tamanho.",
            ));
        }
        if let Some((operation, journal_directory)) = journal.as_mut() {
            operation
                .set_item_state(
                    source,
                    destination,
                    "TemporaryComplete",
                    Some(temporary_path.clone()),
                )
                .map_err(std::io::Error::other)?;
            persist_journal_operation(journal_directory, operation)
                .map_err(std::io::Error::other)?;
        }
        promote_staging_file(&temporary_path, destination)?;
        if let Some((operation, journal_directory)) = journal.as_mut() {
            operation
                .set_item_state(source, destination, "PromotedSourceRemains", None)
                .map_err(std::io::Error::other)?;
            persist_journal_operation(journal_directory, operation)
                .map_err(std::io::Error::other)?;
        }
        after_promotion()?;
        #[cfg(not(windows))]
        std::fs::remove_file(&temporary_path)?;
        std::fs::remove_file(source).map_err(|error| {
            std::io::Error::other(format!(
                "O destino foi promovido em {}, mas a origem permaneceu em {}: {error}",
                destination.display(),
                source.display()
            ))
        })?;
        if let Some((operation, journal_directory)) = journal.as_mut() {
            operation
                .set_item_state(source, destination, "Completed", None)
                .map_err(std::io::Error::other)?;
            persist_journal_operation(journal_directory, operation)
                .map_err(std::io::Error::other)?;
        }
        Ok::<(), std::io::Error>(())
    })();

    drop(output);
    if let Err(error) = copied {
        let cancelled = error.kind() == std::io::ErrorKind::Interrupted
            && error.to_string() == "CANCELLED_DURING_STAGED_COPY";
        let cleanup = std::fs::remove_file(&temporary_path);
        let cleanup_error = match cleanup {
            Ok(()) => None,
            Err(cleanup_error) if cleanup_error.kind() == std::io::ErrorKind::NotFound => None,
            Err(cleanup_error) => Some(cleanup_error),
        };
        if cancelled && cleanup_error.is_none() {
            if let Some((operation, journal_directory)) = journal.as_mut() {
                operation
                    .set_item_state(source, destination, "Cancelled", None)
                    .map_err(MoveFailure::Failed)?;
                persist_journal_operation(journal_directory, operation)
                    .map_err(MoveFailure::Failed)?;
            }
            return Err(MoveFailure::Cancelled);
        }
        let message = if let Some(cleanup_error) = cleanup_error {
            format!(
                "{}; temporario criado pelo aplicativo permanece em {}: {}",
                error,
                temporary_path.display(),
                cleanup_error
            )
        } else {
            error.to_string()
        };
        return Err(MoveFailure::Failed(message));
    }
    Ok(())
}

static STAGING_FILE_ID: AtomicU64 = AtomicU64::new(0);

fn create_staging_file_for_operation(
    destination: &Path,
    ownership_id: &str,
    mut before_create: impl FnMut(&Path) -> Result<(), String>,
) -> Result<(PathBuf, File), String> {
    let parent = destination
        .parent()
        .ok_or_else(|| "O destino nao possui uma pasta pai valida.".to_owned())?;
    let name = destination
        .file_name()
        .ok_or_else(|| "O destino nao possui um nome de arquivo valido.".to_owned())?
        .to_string_lossy();
    for _ in 0..100 {
        let id = STAGING_FILE_ID.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(
            ".{name}.beamng-mods-{}-{ownership_id}-{id}.part",
            std::process::id()
        ));
        before_create(&path)?;
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("Nao foi possivel criar um arquivo temporario exclusivo.".to_owned())
}

fn move_error(error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::AlreadyExists {
        "O destino ja existe; para evitar sobrescrita, o arquivo foi ignorado.".to_owned()
    } else {
        error.to_string()
    }
}

fn is_cross_device_error(error: &std::io::Error) -> bool {
    #[cfg(windows)]
    {
        error.raw_os_error() == Some(17)
    }
    #[cfg(unix)]
    {
        error.raw_os_error() == Some(18)
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = error;
        false
    }
}

#[cfg(windows)]
fn move_same_volume_no_replace(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn MoveFileW(existing: *const u16, new: *const u16) -> i32;
    }

    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let result = unsafe { MoveFileW(source.as_ptr(), destination.as_ptr()) };
    if result == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn move_same_volume_no_replace(source: &Path, destination: &Path) -> std::io::Result<()> {
    std::fs::hard_link(source, destination)?;
    std::fs::remove_file(source)
}

#[cfg(windows)]
fn promote_staging_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    move_same_volume_no_replace(temporary, destination)
}

#[cfg(not(windows))]
fn promote_staging_file(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    std::fs::hard_link(temporary, destination)
}

pub fn move_recognized_mod(source: &Path, destination: &Path) -> Result<(), String> {
    if !source
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
    {
        return Err("Somente arquivos .zip reconhecidos podem ser movidos.".to_owned());
    }
    if !inspect_archive(source)?.0 {
        return Err("O ZIP deixou de ser reconhecido; o arquivo nao foi movido.".to_owned());
    }
    move_without_overwrite(source, destination)
}

pub fn ensure_game_not_running(
    is_running: impl FnOnce() -> Result<bool, String>,
) -> Result<(), String> {
    match is_running()? {
        true => Err(
            "BeamNG.drive.x64.exe esta em execucao; feche o jogo antes de mover arquivos."
                .to_owned(),
        ),
        false => Ok(()),
    }
}

pub fn execute_moves(
    moves: &[(PathBuf, PathBuf)],
    what_if: bool,
    is_running: impl FnMut() -> Result<bool, String>,
) -> Result<(), String> {
    let result = execute_moves_with_progress(moves, what_if, is_running, || false, |_| {})?;
    if let Some(error) = result.items.iter().find_map(|item| match &item.outcome {
        MoveOutcome::Failed(error) => Some(error.clone()),
        _ => None,
    }) {
        return Err(error);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MovePhase {
    Validating,
    Moving,
    Completed,
}

#[derive(Clone, Debug)]
pub struct MoveProgress {
    pub phase: MovePhase,
    pub completed_files: usize,
    pub total_files: usize,
    pub current_source: Option<PathBuf>,
    pub current_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MoveOutcome {
    Moved,
    Failed(String),
    Cancelled,
    NotAttempted,
}

#[derive(Clone, Debug)]
pub struct MoveItemResult {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub outcome: MoveOutcome,
}

#[derive(Clone, Debug)]
pub struct MoveBatchResult {
    pub items: Vec<MoveItemResult>,
    pub cancelled: bool,
}

static JOURNAL_OPERATION_ID: AtomicU64 = AtomicU64::new(0);
static JOURNAL_TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct JournalItem {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub temporary: Option<PathBuf>,
    pub state: String,
}

#[derive(Clone, Debug)]
pub struct JournalOperation {
    pub operation_id: String,
    pub items: Vec<JournalItem>,
}

impl JournalOperation {
    fn new(operation_id: String, moves: &[(PathBuf, PathBuf)]) -> Self {
        Self {
            operation_id,
            items: moves
                .iter()
                .map(|(source, destination)| JournalItem {
                    source: source.clone(),
                    destination: destination.clone(),
                    temporary: None,
                    state: "BeforeMovement".to_owned(),
                })
                .collect(),
        }
    }

    fn set_item_state(
        &mut self,
        source: &Path,
        destination: &Path,
        state: &str,
        temporary: Option<PathBuf>,
    ) -> Result<(), String> {
        let item = self
            .items
            .iter_mut()
            .find(|item| item.source == source && item.destination == destination)
            .ok_or_else(|| "Item do journal nao corresponde a operacao.".to_owned())?;
        item.state = state.to_owned();
        item.temporary = temporary;
        Ok(())
    }

    fn set_moving(&mut self, source: &Path, destination: &Path) -> Result<(), String> {
        self.set_item_state(source, destination, "Moving", None)
    }

    fn set_failed(&mut self, source: &Path, destination: &Path, state: &str) -> Result<(), String> {
        self.set_item_state(source, destination, state, None)
    }
}

#[derive(Clone, Debug)]
pub struct JournalInspectionItem {
    pub source: PathBuf,
    pub source_status: PathPresence,
    pub destination: PathBuf,
    pub destination_status: PathPresence,
    pub temporary: Option<PathBuf>,
    pub temporary_status: Option<PathPresence>,
    pub state: String,
    pub report: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PathPresence {
    Present,
    Missing,
    Unavailable(String),
}

#[derive(Clone, Debug)]
pub struct JournalInspection {
    pub operation_id: String,
    pub items: Vec<JournalInspectionItem>,
    pub incomplete: bool,
}

pub fn default_journal_directory() -> Option<PathBuf> {
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        return Some(
            PathBuf::from(local_app_data)
                .join("BeamNG-Mod-Manager")
                .join("journal"),
        );
    }
    if let Some(config_home) = std::env::var_os("XDG_CONFIG_HOME") {
        return Some(
            PathBuf::from(config_home)
                .join("beamng-mod-manager")
                .join("journal"),
        );
    }
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("beamng-mod-manager")
            .join("journal")
    })
}

fn new_operation_id() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let sequence = JOURNAL_OPERATION_ID.fetch_add(1, Ordering::Relaxed);
    format!("{now}-{}-{sequence}", std::process::id())
}

fn journal_operation_json(operation: &JournalOperation) -> Value {
    let items = operation
        .items
        .iter()
        .map(|item| {
            serde_json::json!({
                "source": item.source.to_string_lossy(),
                "destination": item.destination.to_string_lossy(),
                "temporary": item.temporary.as_ref().map(|path| path.to_string_lossy()),
                "state": item.state,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "version": 1,
        "operation_id": operation.operation_id,
        "items": items,
    })
}

fn atomic_replace_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "Kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
        }
        const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
        const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
        let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let destination: Vec<u16> = destination
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        if unsafe {
            MoveFileExW(
                source.as_ptr(),
                destination.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(source, destination)
    }
}

pub fn persist_journal_operation(
    journal_directory: &Path,
    operation: &JournalOperation,
) -> Result<(), String> {
    std::fs::create_dir_all(journal_directory).map_err(|error| {
        format!(
            "Nao foi possivel criar o diretorio do journal em '{}': {error}",
            journal_directory.display()
        )
    })?;
    let final_path = journal_directory.join(format!("operation-{}.json", operation.operation_id));
    let temporary_id = JOURNAL_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let temporary_path = journal_directory.join(format!(
        "operation-{}.json.tmp-{}-{temporary_id}",
        operation.operation_id,
        std::process::id()
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary_path)
        .map_err(|error| format!("Nao foi possivel criar o journal temporario: {error}"))?;
    let bytes = serde_json::to_vec_pretty(&journal_operation_json(operation))
        .map_err(|error| format!("Nao foi possivel serializar o journal: {error}"))?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| format!("Nao foi possivel persistir o journal: {error}"))?;
    drop(file);
    atomic_replace_file(&temporary_path, &final_path).map_err(|error| {
        let _ = std::fs::remove_file(&temporary_path);
        format!("Nao foi possivel finalizar o journal atomicamente: {error}")
    })
}

fn path_from_json(value: &Value, key: &str) -> Option<PathBuf> {
    value.get(key).and_then(Value::as_str).map(PathBuf::from)
}

fn inspect_path_presence(path: &Path) -> PathPresence {
    match path.try_exists() {
        Ok(true) => PathPresence::Present,
        Ok(false) => PathPresence::Missing,
        Err(error) => PathPresence::Unavailable(error.to_string()),
    }
}

fn describe_path_presence(presence: &PathPresence) -> String {
    match presence {
        PathPresence::Present => "presente".to_owned(),
        PathPresence::Missing => "ausente".to_owned(),
        PathPresence::Unavailable(error) => format!("indisponível: {error}"),
    }
}

fn temporary_is_app_owned(operation_id: &str, temporary: &Path) -> bool {
    let Some(name) = temporary.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    name.contains(".beamng-mods-") && name.contains(operation_id) && name.ends_with(".part")
}

pub fn inspect_journals(journal_directory: &Path) -> Result<Vec<JournalInspection>, String> {
    if !journal_directory.exists() {
        return Ok(Vec::new());
    }
    let entries = std::fs::read_dir(journal_directory).map_err(|error| {
        format!(
            "Nao foi possivel inspecionar o journal em '{}': {error}",
            journal_directory.display()
        )
    })?;
    let mut inspections = Vec::new();
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("operation-") && name.ends_with(".json"))
        {
            paths.push(path);
        }
    }
    paths.sort();
    for path in paths {
        let contents = std::fs::read(&path).map_err(|error| {
            format!(
                "Nao foi possivel ler o journal '{}': {error}",
                path.display()
            )
        })?;
        let value: Value = serde_json::from_slice(&contents)
            .map_err(|error| format!("Journal invalido '{}': {error}", path.display()))?;
        let operation_id = value
            .get("operation_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let mut incomplete = false;
        let mut items = Vec::new();
        if let Some(values) = value.get("items").and_then(Value::as_array) {
            for item in values {
                let source = path_from_json(item, "source").unwrap_or_default();
                let destination = path_from_json(item, "destination").unwrap_or_default();
                let temporary = path_from_json(item, "temporary");
                let state = item
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("Desconhecido")
                    .to_owned();
                let source_status = inspect_path_presence(&source);
                let destination_status = inspect_path_presence(&destination);
                let temporary_status = temporary.as_ref().map(|path| inspect_path_presence(path));
                let owned_temporary = temporary
                    .as_ref()
                    .is_some_and(|path| temporary_is_app_owned(&operation_id, path));
                let report = match state.as_str() {
                    "Completed" => {
                        "Operacao registrada como concluida; nenhuma limpeza necessaria.".to_owned()
                    }
                    "PromotedSourceRemains" => {
                        incomplete = true;
                        "Promocao registrada, mas a origem pode permanecer: nenhuma copia sera apagada."
                            .to_owned()
                    }
                    "TemporaryPartial" | "TemporaryComplete" => {
                        incomplete = true;
                        match (owned_temporary, temporary_status.as_ref()) {
                            (true, Some(PathPresence::Present)) => format!(
                                "Temporario proprio identificado; origem={}, destino={}. Nenhuma limpeza foi executada.",
                                describe_path_presence(&source_status),
                                describe_path_presence(&destination_status)
                            ),
                            (true, Some(PathPresence::Missing)) => {
                                "Temporario proprio registrado, mas ausente; origem/destino precisam ser conferidos manualmente.".to_owned()
                            }
                            (true, Some(PathPresence::Unavailable(error))) => format!(
                                "Temporario proprio registrado, mas nao pode ser verificado: {error}. Nenhuma limpeza foi executada."
                            ),
                            _ => "O caminho temporario nao tem identidade propria verificavel; nenhuma limpeza foi executada.".to_owned(),
                        }
                    }
                    "BeforeMovement" | "Moving" => {
                        incomplete = true;
                        "Operacao incompleta; nenhum movimento sera executado automaticamente."
                            .to_owned()
                    }
                    "Failed" => {
                        incomplete = true;
                        "Falha registrada; nenhuma recuperacao automatica sera feita.".to_owned()
                    }
                    "Cancelled" | "BlockedGameRunning" | "NotAttempted" => {
                        incomplete = true;
                        "Operacao interrompida antes da conclusao deste item; nenhuma recuperacao automatica sera executada."
                            .to_owned()
                    }
                    _ => {
                        incomplete = true;
                        "Estado desconhecido; inspecao somente leitura.".to_owned()
                    }
                };
                items.push(JournalInspectionItem {
                    source,
                    source_status,
                    destination,
                    destination_status,
                    temporary,
                    temporary_status,
                    state,
                    report,
                });
            }
        }
        if items.is_empty() {
            incomplete = true;
        }
        if !operation_id.is_empty() {
            inspections.push(JournalInspection {
                operation_id,
                items,
                incomplete,
            });
        }
    }
    Ok(inspections)
}

pub fn execute_moves_with_progress(
    moves: &[(PathBuf, PathBuf)],
    what_if: bool,
    is_running: impl FnMut() -> Result<bool, String>,
    is_cancelled: impl Fn() -> bool,
    report_progress: impl FnMut(MoveProgress),
) -> Result<MoveBatchResult, String> {
    execute_moves_with_progress_and_journal(
        moves,
        what_if,
        is_running,
        is_cancelled,
        report_progress,
        None,
    )
}

pub fn execute_moves_with_progress_and_journal(
    moves: &[(PathBuf, PathBuf)],
    what_if: bool,
    mut is_running: impl FnMut() -> Result<bool, String>,
    mut is_cancelled: impl Fn() -> bool,
    mut report_progress: impl FnMut(MoveProgress),
    journal_directory: Option<&Path>,
) -> Result<MoveBatchResult, String> {
    if what_if {
        return Ok(MoveBatchResult {
            items: Vec::new(),
            cancelled: false,
        });
    }
    ensure_game_not_running(&mut is_running)?;

    let mut destinations = HashSet::new();
    let mut sizes = Vec::with_capacity(moves.len());
    for (index, (source, destination)) in moves.iter().enumerate() {
        report_progress(MoveProgress {
            phase: MovePhase::Validating,
            completed_files: index,
            total_files: moves.len(),
            current_source: Some(source.clone()),
            current_bytes: 0,
            total_bytes: std::fs::metadata(source)
                .map(|metadata| metadata.len())
                .unwrap_or(0),
        });
        if !source
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
        {
            return Err("Somente arquivos .zip reconhecidos podem ser movidos.".to_owned());
        }
        if !inspect_archive(source)?.0 {
            return Err(format!(
                "O ZIP deixou de ser reconhecido; o arquivo nao foi movido: {}",
                source.display()
            ));
        }
        let destination_key = destination.to_string_lossy().to_lowercase();
        if !destinations.insert(destination_key) {
            return Err("Conflito entre selecionados; nenhuma movimentacao foi feita.".to_owned());
        }
        if destination.exists() {
            return Err(format!(
                "O destino ja existe; nenhuma movimentacao foi feita: {}",
                destination.display()
            ));
        }
        sizes.push(
            std::fs::metadata(source)
                .map_err(|error| error.to_string())?
                .len(),
        );
    }

    let mut journal_operation = if let Some(directory) = journal_directory {
        let operation = JournalOperation::new(new_operation_id(), moves);
        persist_journal_operation(directory, &operation)?;
        Some((operation, directory))
    } else {
        None
    };

    let mut results: Vec<_> = moves
        .iter()
        .map(|(source, destination)| MoveItemResult {
            source: source.clone(),
            destination: destination.clone(),
            outcome: MoveOutcome::NotAttempted,
        })
        .collect();
    let mut cancelled = false;
    for (index, (source, destination)) in moves.iter().enumerate() {
        if is_cancelled() {
            cancelled = true;
            for result in &mut results[index..] {
                result.outcome = MoveOutcome::Cancelled;
            }
            if let Some((operation, directory)) = journal_operation.as_mut() {
                for (remaining_source, remaining_destination) in &moves[index..] {
                    operation.set_failed(remaining_source, remaining_destination, "Cancelled")?;
                }
                persist_journal_operation(directory, operation)?;
            }
            break;
        }
        if let Err(error) = ensure_game_not_running(&mut is_running) {
            results[index].outcome = MoveOutcome::Failed(error);
            if let Some((operation, directory)) = journal_operation.as_mut() {
                operation.set_failed(source, destination, "BlockedGameRunning")?;
                for (remaining_source, remaining_destination) in &moves[index + 1..] {
                    operation.set_failed(
                        remaining_source,
                        remaining_destination,
                        "NotAttempted",
                    )?;
                }
                persist_journal_operation(directory, operation)?;
            }
            break;
        }
        let total_bytes = sizes[index];
        report_progress(MoveProgress {
            phase: MovePhase::Moving,
            completed_files: index,
            total_files: moves.len(),
            current_source: Some(source.clone()),
            current_bytes: 0,
            total_bytes,
        });
        if let Some((operation, directory)) = journal_operation.as_mut() {
            operation.set_moving(source, destination)?;
            persist_journal_operation(directory, operation)?;
        }
        let mut report_bytes = |current_bytes| {
            report_progress(MoveProgress {
                phase: MovePhase::Moving,
                completed_files: index,
                total_files: moves.len(),
                current_source: Some(source.clone()),
                current_bytes,
                total_bytes,
            })
        };
        let mut no_fault = || Ok(());
        let move_result = if let Some((operation, directory)) = journal_operation.as_mut() {
            move_without_overwrite_with_hooks(
                source,
                destination,
                &mut report_bytes,
                Some((operation, *directory)),
                &mut is_cancelled,
                &mut no_fault,
            )
        } else {
            move_without_overwrite_with_hooks(
                source,
                destination,
                &mut report_bytes,
                None,
                &mut is_cancelled,
                &mut no_fault,
            )
        };
        match move_result {
            Ok(()) => results[index].outcome = MoveOutcome::Moved,
            Err(MoveFailure::Cancelled) => {
                cancelled = true;
                results[index].outcome = MoveOutcome::Cancelled;
                for result in &mut results[index + 1..] {
                    result.outcome = MoveOutcome::Cancelled;
                }
                if let Some((operation, directory)) = journal_operation.as_mut() {
                    operation.set_failed(source, destination, "Cancelled")?;
                    for (remaining_source, remaining_destination) in &moves[index + 1..] {
                        operation.set_failed(
                            remaining_source,
                            remaining_destination,
                            "Cancelled",
                        )?;
                    }
                    persist_journal_operation(directory, operation)?;
                }
                break;
            }
            Err(MoveFailure::Failed(error)) => {
                results[index].outcome = MoveOutcome::Failed(error);
                if let Some((operation, directory)) = journal_operation.as_mut() {
                    let current_state = operation
                        .items
                        .iter()
                        .find(|item| item.source == *source && item.destination == *destination)
                        .map(|item| item.state.as_str());
                    if current_state != Some("PromotedSourceRemains") {
                        operation.set_failed(source, destination, "Failed")?;
                        persist_journal_operation(directory, operation)?;
                    }
                }
                break;
            }
        }
        report_progress(MoveProgress {
            phase: MovePhase::Moving,
            completed_files: index + 1,
            total_files: moves.len(),
            current_source: Some(source.clone()),
            current_bytes: total_bytes,
            total_bytes,
        });
    }
    report_progress(MoveProgress {
        phase: MovePhase::Completed,
        completed_files: results
            .iter()
            .filter(|result| matches!(result.outcome, MoveOutcome::Moved))
            .count(),
        total_files: moves.len(),
        current_source: None,
        current_bytes: 0,
        total_bytes: 0,
    });
    Ok(MoveBatchResult {
        items: results,
        cancelled,
    })
}

pub fn destination_path(
    root: &Path,
    subfolder: Option<&str>,
    name: &str,
) -> Result<PathBuf, String> {
    let mut destination = root.to_path_buf();
    if let Some(subfolder) = subfolder {
        let mut components = Path::new(subfolder).components();
        if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
            return Err("Nome de subpasta invalido.".to_owned());
        }
        destination.push(subfolder);
    }
    let mut name_components = Path::new(name).components();
    if !matches!(name_components.next(), Some(Component::Normal(_)))
        || name_components.next().is_some()
    {
        return Err("Nome de arquivo invalido.".to_owned());
    }
    destination.push(name);
    Ok(destination)
}

pub fn create_zip(path: &Path, entries: &[(&str, &[u8])]) -> Result<(), String> {
    let file = File::create(path).map_err(|error| error.to_string())?;
    let mut writer = zip::ZipWriter::new(file);
    for (name, contents) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .map_err(|error| error.to_string())?;
        writer
            .write_all(contents)
            .map_err(|error| error.to_string())?;
    }
    writer.finish().map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Instant;

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let path = std::env::temp_dir()
            .join("beamng-mods-rust-tests")
            .join(format!(
                "{}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
        std::fs::create_dir_all(&path).expect("fresh temporary directory");
        path
    }

    fn item(name: &str, path: &str, source: SourceState) -> ModItem {
        ModItem {
            path: PathBuf::from(path),
            subfolder: None,
            name: name.to_owned(),
            title: name.trim_end_matches(".zip").to_owned(),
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
            size_bytes: 0,
            modified: None,
            modified_nanos: 0,
            zip_entries: 0,
            category: "Outros".to_owned(),
            state: ModState::from_source(source, true),
            source_state: source,
            recognized: true,
            evidence: String::new(),
        }
    }

    #[test]
    fn recognizes_beamng_zip_and_rejects_unrelated_or_invalid_zip() {
        let root = temp_dir();
        let recognized = root.join("vehicle.zip");
        create_zip(&recognized, &[("vehicles/car/info.json", b"{}")]).expect("zip");
        assert!(inspect_archive(&recognized).expect("inspect").0);

        let unrelated = root.join("other.zip");
        create_zip(&unrelated, &[("readme.txt", b"not a mod")]).expect("zip");
        assert!(!inspect_archive(&unrelated).expect("inspect").0);

        let invalid = root.join("invalid.zip");
        std::fs::write(&invalid, b"not zip").expect("write");
        assert!(inspect_archive(&invalid).is_err());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn archive_inspection_returns_preferred_thumbnail_without_reopening_zip() {
        let root = temp_dir();
        let archive = root.join("thumbnail.zip");
        create_zip(
            &archive,
            &[
                ("vehicles/car/main.dae", b""),
                ("assets/fallback.png", b"fallback"),
                ("mod_info/car/icon.png", b"preferred"),
            ],
        )
        .expect("zip");

        let (_, thumbnail) =
            inspect_mod_with_thumbnail(&archive, SourceState::Active).expect("inspect");
        assert_eq!(thumbnail.as_deref(), Some(&b"preferred"[..]));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn archive_inspection_preserves_vehicle_config_classification() {
        let root = temp_dir();
        let archive = root.join("vehicle-config.zip");
        create_zip(
            &archive,
            &[
                ("vehicles/roadster/main.dae", b""),
                ("vehicles/roadster/configs/roadster.pc", b"{}"),
                ("mod_info/roadster/info.json", br#"{"title":"Roadster"}"#),
                ("unrelated/readme.txt", b"ignored"),
            ],
        )
        .expect("zip");

        let (recognized, category, _) = inspect_archive(&archive).expect("inspect");
        assert!(recognized);
        assert_eq!(category, "Configs e carrocerias");
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn reads_mod_info_case_insensitively_and_supports_string_or_list_tags() {
        let root = temp_dir();
        let archive = root.join("metadata.zip");
        create_zip(
            &archive,
            &[(
                "mod_info/test/info.json",
                br#"{"TITLE":"A Mod","Author":"Maker","VERSION":"1.2","TAG_LINE":"Short","DESCRIPTION":"First<br>Second","TAGS":["cars","classic"],"RESOURCE_VERSION":42,"LAST_UPDATE":"2024-02-01"}"#,
            )],
        )
        .expect("zip");

        let info = inspect_mod(&archive).expect("inspect");
        assert_eq!(info.title, "A Mod");
        assert_eq!(info.author.as_deref(), Some("Maker"));
        assert_eq!(info.version.as_deref(), Some("1.2"));
        assert_eq!(info.tag_line.as_deref(), Some("Short"));
        assert_eq!(info.description, "First\nSecond");
        assert_eq!(info.tags, ["cars", "classic"]);
        assert_eq!(info.resource_version.as_deref(), Some("42"));
        assert_eq!(info.last_update.as_deref(), Some("2024-02-01"));
        assert_eq!(info.zip_entries, 1);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn classifies_what_changes_from_synthetic_zip_paths_and_info_metadata() {
        let root = temp_dir();
        let paths_archive = root.join("path-tags.zip");
        create_zip(
            &paths_archive,
            &[
                ("ui/modules/example.js", b""),
                ("vehicles/common/shared.jbeam", b""),
                ("vehicles/car/main.dae", b""),
                ("lua/vehicle/extensions/test.lua", b""),
                ("art/sound/engine.ogg", b""),
                ("levels/test/main.level.json", b""),
            ],
        )
        .expect("paths zip");
        let paths_item = inspect_mod(&paths_archive).expect("inspect paths");
        assert_eq!(
            paths_item.what_changes,
            ["Mapa", "Veículo", "UI"].map(str::to_owned)
        );

        let metadata_archive = root.join("metadata-tags.zip");
        create_zip(
            &metadata_archive,
            &[(
                "mod_info/test/info.json",
                br#"{"tags":["UI","graphics"],"dependencies":["SharedLib"]}"#,
            )],
        )
        .expect("metadata zip");
        let metadata_item = inspect_mod(&metadata_archive).expect("inspect metadata");
        assert_eq!(metadata_item.what_changes, ["Gráfico", "UI"]);
        assert_eq!(metadata_item.dependencies, ["SharedLib"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn library_label_requires_library_evidence_without_own_content() {
        let root = temp_dir();
        let dependency_only = root.join("dependency-only.zip");
        create_zip(
            &dependency_only,
            &[(
                "mod_info/test/info.json",
                br#"{"dependencies":["SharedLib"]}"#,
            )],
        )
        .expect("dependency-only zip");
        let dependency_item = inspect_mod(&dependency_only).expect("inspect dependency-only");
        assert_eq!(dependency_item.what_changes, ["Outros"]);

        let global_extension = root.join("global-extension.zip");
        create_zip(
            &global_extension,
            &[("lua/ge/extensions/shared_api.lua", b"shared API")],
        )
        .expect("global extension zip");
        let global_extension_item =
            inspect_mod(&global_extension).expect("inspect global extension");
        assert_eq!(global_extension_item.what_changes, ["Biblioteca"]);

        let ui_extension = root.join("ui-extension.zip");
        create_zip(
            &ui_extension,
            &[
                ("lua/ge/extensions/shared_api.lua", b"shared API"),
                ("ui/modules/example.js", b""),
            ],
        )
        .expect("UI extension zip");
        let ui_extension_item = inspect_mod(&ui_extension).expect("inspect UI extension");
        assert_eq!(ui_extension_item.what_changes, ["UI"]);

        let library_with_vehicle = root.join("library-with-vehicle.zip");
        create_zip(
            &library_with_vehicle,
            &[
                (
                    "mod_info/test/info.json",
                    br#"{"tags":["library"],"dependencies":["SharedLib"]}"#,
                ),
                ("vehicles/car/main.dae", b""),
                ("vehicles/common/shared.jbeam", b""),
            ],
        )
        .expect("library with vehicle zip");
        let vehicle_item = inspect_mod(&library_with_vehicle).expect("inspect vehicle");
        assert_eq!(vehicle_item.what_changes, ["Veículo"]);

        let shared_library = root.join("shared-library.zip");
        create_zip(
            &shared_library,
            &[
                ("mod_info/test/info.json", br#"{"tags":["library"]}"#),
                ("vehicles/common/shared.jbeam", b""),
            ],
        )
        .expect("shared library zip");
        let library_item = inspect_mod(&shared_library).expect("inspect shared library");
        assert_eq!(library_item.what_changes, ["Biblioteca"]);

        let common_vehicle_part = root.join("common-vehicle-part.zip");
        create_zip(
            &common_vehicle_part,
            &[("vehicles/common/wheels/wheel.jbeam", b"part")],
        )
        .expect("common vehicle part zip");
        let common_part_item =
            inspect_mod(&common_vehicle_part).expect("inspect common vehicle part");
        assert_eq!(common_part_item.what_changes, ["Mecânica"]);

        let shared_api = root.join("shared-api.zip");
        create_zip(&shared_api, &[("lua/common/shared_api.lua", b"shared api")])
            .expect("shared API zip");
        let shared_api_item = inspect_mod(&shared_api).expect("inspect shared API");
        assert_eq!(shared_api_item.what_changes, ["Biblioteca"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn shared_vehicle_parts_are_not_classified_as_complete_vehicles() {
        let root = temp_dir();
        let archive = root.join("pickup-wheel-pack.zip");
        create_zip(
            &archive,
            &[(
                "vehicles/common/wheels/pickup-wheel.jbeam",
                b"shared vehicle part",
            )],
        )
        .expect("shared vehicle part zip");

        let item = inspect_mod(&archive).expect("inspect shared vehicle part");
        assert_eq!(item.category, "Pecas e upgrades");
        assert_eq!(item.what_changes, ["Mecânica"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn primary_tags_prioritize_map_and_new_vehicles_and_ignore_bundled_assets() {
        let root = temp_dir();
        let archive = root.join("combined.zip");
        create_zip(
            &archive,
            &[
                (
                    "mod_info/test/info.json",
                    br#"{"tags":["map","vehicle","mechanics","UI","graphics","sound","library"]}"#,
                ),
                ("levels/test/main.level.json", b""),
                ("levels/test/art/materials.json", b""),
                ("levels/test/art/sound/ambient.ogg", b""),
                ("vehicles/custom_car/main.dae", b""),
                ("vehicles/custom_car/main.jbeam", b""),
                ("vehicles/custom_car/art/materials.json", b""),
                ("vehicles/custom_car/sounds/engine.ogg", b""),
                ("ui/modules/example.js", b""),
            ],
        )
        .expect("combined zip");

        let item = inspect_mod(&archive).expect("inspect combined");
        assert_eq!(item.what_changes, ["Mapa", "Veículo", "UI"]);
        assert_eq!(item.what_changes.len(), 3);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn regression_labels_follow_archive_evidence_and_graphics_precede_mechanics() {
        let root = temp_dir();
        let cases = [
            (
                "cleartrailer.zip",
                vec![
                    (
                        "vehicles/cleartrailer/main.dae",
                        b"synthetic vehicle".as_slice(),
                    ),
                    (
                        "vehicles/cleartrailer/main.jbeam",
                        b"synthetic vehicle".as_slice(),
                    ),
                ],
                "Veículo",
            ),
            (
                "volumetric_smoke.zip",
                vec![(
                    "art/postfx/volumetric_smoke.json",
                    b"synthetic graphics".as_slice(),
                )],
                "Gráfico",
            ),
            (
                "roadwave.zip",
                vec![(
                    "ui/modules/apps/roadwave/app.js",
                    b"synthetic UI".as_slice(),
                )],
                "UI",
            ),
            (
                "tow_jobs.zip",
                vec![(
                    "gameplay/missions/tow_jobs/mission.json",
                    b"synthetic gameplay".as_slice(),
                )],
                "Mecânica",
            ),
            (
                "KickerRacingTires.zip",
                vec![(
                    "art/vehicles/kicker_racing_tires/materials.json",
                    b"synthetic graphics".as_slice(),
                )],
                "Gráfico",
            ),
        ];
        for (filename, entries, expected) in cases {
            let archive = root.join(filename);
            let entries: Vec<_> = entries
                .iter()
                .map(|(path, bytes)| (*path, *bytes))
                .collect();
            create_zip(&archive, &entries).expect("synthetic regression ZIP");
            let item = inspect_mod(&archive).expect("inspect regression ZIP");
            assert_eq!(
                item.what_changes.first().map(String::as_str),
                Some(expected),
                "{filename}"
            );
        }

        let combined = root.join("graphics-and-mechanics.zip");
        create_zip(
            &combined,
            &[
                ("postfx/volumetric_smoke.json", b"synthetic graphics"),
                ("gameplay/tow_jobs/mission.json", b"synthetic gameplay"),
            ],
        )
        .expect("combined evidence ZIP");
        let item = inspect_mod(&combined).expect("inspect combined evidence");
        assert_eq!(item.what_changes, ["Gráfico", "Mecânica"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn existing_vehicle_parts_are_mechanics_not_new_vehicles_or_asset_tags() {
        let root = temp_dir();
        let archive = root.join("bastion-parts.zip");
        create_zip(
            &archive,
            &[
                ("vehicles/bastion/parts/engine.jbeam", b""),
                ("vehicles/bastion/art/materials.json", b""),
                ("vehicles/bastion/art/sound/engine.ogg", b""),
            ],
        )
        .expect("parts zip");

        let item = inspect_mod(&archive).expect("inspect parts");
        assert_eq!(item.what_changes, ["Mecânica"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn base_vehicle_mods_are_not_mislabeled_as_new_vehicles() {
        let root = temp_dir();
        let archive = root.join("animated-wipers.zip");
        create_zip(
            &archive,
            &[
                ("vehicles/autobello/wipers.dae", b""),
                ("vehicles/autobello/art/materials.json", b""),
                ("lua/vehicle/extensions/controller/wipers.lua", b""),
                ("art/sound/wiper.wav", b""),
            ],
        )
        .expect("base vehicle mod zip");

        let item = inspect_mod(&archive).expect("inspect base vehicle mod");
        assert_eq!(item.what_changes, ["Mecânica"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn multi_vehicle_parts_pack_is_not_mislabeled_as_a_new_car() {
        let root = temp_dir();
        let archive = root.join("animated-wipers.zip");
        create_zip(
            &archive,
            &[
                ("vehicles/bx/wiper.dae", b""),
                ("vehicles/ccf/wiper.jbeam", b""),
                ("vehicles/legran/wiper.dae", b""),
                ("lua/vehicle/extensions/controller/wipers.lua", b""),
            ],
        )
        .expect("multi-vehicle parts zip");

        let item = inspect_mod(&archive).expect("inspect multi-vehicle parts");
        assert_eq!(item.what_changes, ["Mecânica"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn classifies_vehicle_parts_and_engine_sounds_without_blank_tags() {
        let root = temp_dir();
        let parts = root.join("multi-brand-parts.zip");
        create_zip(
            &parts,
            &[
                ("vehicles/brz/brakes.jbeam", b""),
                ("vehicles/gr86/brakes.jbeam", b""),
            ],
        )
        .expect("multi-brand parts zip");
        let parts_item = inspect_mod(&parts).expect("inspect multi-brand parts");
        assert_eq!(parts_item.what_changes, ["Mecânica"]);

        let engine_sounds = root.join("engine-sounds.zip");
        create_zip(
            &engine_sounds,
            &[
                ("vehicles/enginesounds/2jz/idle.wav", b""),
                ("vehicles/coupe/", b""),
            ],
        )
        .expect("engine sounds zip");
        let engine_sounds_item = inspect_mod(&engine_sounds).expect("inspect engine sounds");
        assert_eq!(engine_sounds_item.what_changes, ["Som"]);

        let shared_tire_texture = root.join("shared-tire-texture.zip");
        create_zip(
            &shared_tire_texture,
            &[("vehicles/common/tires/tire.dds", b"")],
        )
        .expect("shared tire texture zip");
        let shared_tire_item =
            inspect_mod(&shared_tire_texture).expect("inspect shared tire texture");
        assert_eq!(shared_tire_item.what_changes, ["Mecânica"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn primary_tag_filter_excludes_secondary_tags_unless_requested() {
        let tags = ["Mapa", "Veículo", "Mecânica"].map(str::to_owned);
        assert!(matches_what_changes_filter(&tags, "Mapa", false));
        assert!(!matches_what_changes_filter(&tags, "Veículo", false));
        assert!(matches_what_changes_filter(&tags, "Veículo", true));
        assert!(matches_what_changes_filter(&tags, "Todas", false));

        assert_eq!(
            canonical_what_changes(
                &["Som", "UI", "Mapa", "Veículo", "Mecânica"].map(str::to_owned)
            ),
            ["Mapa", "Veículo", "Mecânica"].map(str::to_owned)
        );
    }

    #[test]
    fn duplicate_detection_uses_filename_size_hash_and_byte_confirmation() {
        let root = temp_dir();
        let first = root.join("copy.zip");
        let second = root.join("other-folder").join("copy.zip");
        let same_size_different_bytes = root.join("third-folder").join("copy.zip");
        std::fs::create_dir_all(second.parent().expect("parent")).expect("directory");
        std::fs::create_dir_all(same_size_different_bytes.parent().expect("parent"))
            .expect("directory");
        std::fs::write(&first, b"same archive").expect("first");
        std::fs::write(&second, b"same archive").expect("second");
        std::fs::write(&same_size_different_bytes, b"diff archive").expect("different");
        let mut items = vec![
            item(
                "copy.zip",
                first.to_str().expect("path"),
                SourceState::Active,
            ),
            item(
                "copy.zip",
                second.to_str().expect("path"),
                SourceState::Disabled,
            ),
            item(
                "copy.zip",
                same_size_different_bytes.to_str().expect("path"),
                SourceState::Active,
            ),
        ];
        for item in &mut items {
            item.size_bytes = std::fs::metadata(&item.path).expect("metadata").len();
        }
        assert_eq!(duplicate_groups(&items), vec![vec![first, second]]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn duplicate_entries_each_get_their_own_computed_labels() {
        let root = temp_dir();
        let source = root.join("source.zip");
        create_zip(
            &source,
            &[
                ("mod_info/test/info.json", br#"{"tags":["UI","graphics"]}"#),
                ("ui/modules/example.js", b""),
                ("art/example/materials.json", b""),
            ],
        )
        .expect("source zip");
        let first = root.join("first").join("duplicate.zip");
        let second = root.join("second").join("duplicate.zip");
        std::fs::create_dir_all(first.parent().expect("first parent")).expect("first directory");
        std::fs::create_dir_all(second.parent().expect("second parent")).expect("second directory");
        std::fs::copy(&source, &first).expect("first duplicate");
        std::fs::copy(&source, &second).expect("second duplicate");

        let first_item = inspect_mod(&first).expect("inspect first duplicate");
        let second_item = inspect_mod(&second).expect("inspect second duplicate");
        assert_eq!(
            duplicate_groups(&[first_item.clone(), second_item.clone()]),
            vec![vec![first, second]]
        );
        assert_eq!(first_item.what_changes, ["Gráfico", "UI"]);
        assert_eq!(second_item.what_changes, ["Gráfico", "UI"]);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn reads_metadata_fields_from_case_insensitive_list_values() {
        let root = temp_dir();
        let archive = root.join("metadata-list.zip");
        create_zip(
            &archive,
            &[(
                "mod_info/test/info.json",
                br#"{"TITLE":["List title",12],"AUTHOR":["Maker",7],"VERSION":[3,"4.0"]}"#,
            )],
        )
        .expect("zip");

        let info = inspect_mod(&archive).expect("inspect");
        assert_eq!(info.title, "List title");
        assert_eq!(info.author.as_deref(), Some("Maker"));
        assert_eq!(info.version.as_deref(), Some("3"));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn reports_paths_and_top_level_keys_for_info_json_files_read() {
        let root = temp_dir();
        let archive = root.join("info-keys.zip");
        create_zip(
            &archive,
            &[
                (
                    "mod_info/test/info.json",
                    br#"{"title":"Test","nested":{"version":"1"}}"#,
                ),
                ("vehicles/car/info.json", br#"{"author":"Maker"}"#),
            ],
        )
        .expect("zip");

        let keys = inspect_info_json_keys(&archive).expect("inspect keys");
        assert!(keys.has_mod_info);
        assert!(keys.has_vehicle_info);
        assert!(keys.has_title);
        assert!(!keys.has_author);
        assert!(!keys.has_version);
        assert_eq!(keys.files.len(), 1);
        assert_eq!(keys.files[0].path, "mod_info/test/info.json");
        assert_eq!(keys.files[0].keys, ["nested", "title"]);
        assert_eq!(
            keys.files[0].nested_version_fields,
            [("nested.version".to_owned(), "string".to_owned())]
        );
        assert!(keys.files[0].parsed);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn reads_numeric_version_metadata() {
        let root = temp_dir();
        let archive = root.join("numeric-version.zip");
        create_zip(
            &archive,
            &[("mod_info/test/info.json", br#"{"VERSION":2}"#)],
        )
        .expect("zip");

        let info = inspect_mod(&archive).expect("inspect");
        assert_eq!(info.version.as_deref(), Some("2"));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn reads_observed_version_and_author_key_variations() {
        let root = temp_dir();
        let archive = root.join("observed-keys.zip");
        create_zip(
            &archive,
            &[(
                "mod_info/test/info.json",
                br#"{"USERNAME":"Maker","VERSION_STRING":"1.5","CURRENT_VERSION_ID":42}"#,
            )],
        )
        .expect("zip");

        let info = inspect_mod(&archive).expect("inspect");
        assert_eq!(info.author.as_deref(), Some("Maker"));
        assert_eq!(info.version.as_deref(), Some("1.5"));

        let numeric_version_archive = root.join("numeric-version-ids.zip");
        create_zip(
            &numeric_version_archive,
            &[(
                "mod_info/test/info.json",
                br#"{"RESOURCE_VERSION_ID":7,"AUTOMATIONVERSION":3}"#,
            )],
        )
        .expect("zip");

        let numeric_info = inspect_mod(&numeric_version_archive).expect("inspect");
        assert_eq!(numeric_info.version.as_deref(), Some("7"));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn parses_string_tags_and_cleans_bbcode_html_and_newlines() {
        let root = temp_dir();
        let archive = root.join("string-tags.zip");
        create_zip(
            &archive,
            &[(
                "mod_info/test/info.json",
                br#"{"tags":"racing, classic","description":"[b]Bold[/b]\r\nLine&nbsp;two<p>Last</p>"}"#,
            )],
        )
        .expect("zip");

        let info = inspect_mod(&archive).expect("inspect");
        assert_eq!(info.tags, ["racing", "classic"]);
        assert_eq!(info.description, "Bold\nLine two\nLast");
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn truncates_cleaned_descriptions_at_four_thousand_characters() {
        let root = temp_dir();
        let archive = root.join("long-description.zip");
        let description = "x".repeat(4_100);
        let json = serde_json::json!({"description": description}).to_string();
        create_zip(&archive, &[("mod_info/test/info.json", json.as_bytes())]).expect("zip");

        let info = inspect_mod(&archive).expect("inspect");
        assert_eq!(info.description.chars().count(), 4_000);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn uses_filename_as_title_and_ignores_invalid_or_oversized_info() {
        let root = temp_dir();
        let archive = root.join("fallback-name.zip");
        let oversized = vec![b' '; MAX_METADATA_BYTES as usize + 1];
        create_zip(
            &archive,
            &[
                ("mod_info/bad/info.json", b"{invalid"),
                ("mod_info/large/info.json", &oversized),
                ("vehicles/car/main.dae", b""),
            ],
        )
        .expect("zip");

        let info = inspect_mod(&archive).expect("recognized item remains valid");
        assert!(info.recognized);
        assert_eq!(info.title, "fallback-name");
        assert!(!info.has_title_metadata);
        assert_eq!(info.author, None);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn reads_vehicle_info_as_limited_fallback() {
        let root = temp_dir();
        let archive = root.join("vehicle-fallback.zip");
        create_zip(
            &archive,
            &[
                (
                    "vehicles/roadster/info.json",
                    br#"{"title":"Roadster","author":"Builder","description":"[i]A car[/i]","version":"ignored","dependencies":["sharedlib"]}"#,
                ),
                ("vehicles/roadster/main.dae", b""),
            ],
        )
        .expect("zip");

        let info = inspect_mod(&archive).expect("inspect");
        assert_eq!(info.title, "Roadster");
        assert!(info.has_title_metadata);
        assert_eq!(info.author.as_deref(), Some("Builder"));
        assert_eq!(info.description, "A car");
        assert_eq!(info.version, None);
        assert_eq!(info.dependencies, ["sharedlib"]);
        assert_eq!(info.category, "Outros");
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn limits_all_info_json_reads_and_only_uses_vehicle_metadata_as_fallback() {
        let root = temp_dir();
        let archive = root.join("bounded-vehicle-fallback.zip");
        create_zip(
            &archive,
            &[
                ("mod_info/bad1/info.json", b"{invalid"),
                ("mod_info/bad2/info.json", b"{invalid"),
                ("mod_info/bad3/info.json", b"{invalid"),
                ("mod_info/bad4/info.json", b"{invalid"),
                (
                    "vehicles/first/info.json",
                    br#"{"description":"Fallback description"}"#,
                ),
                (
                    "vehicles/second/info.json",
                    br#"{"title":"Must not be read"}"#,
                ),
                ("vehicles/first/main.dae", b""),
            ],
        )
        .expect("zip");

        let info = inspect_mod(&archive).expect("inspect");
        assert_eq!(info.title, "bounded-vehicle-fallback");
        assert_eq!(info.description, "Fallback description");
        assert_eq!(info.category, "Outros");

        let viable_archive = root.join("viable-mod-info.zip");
        create_zip(
            &viable_archive,
            &[
                ("mod_info/test/info.json", b"{}"),
                ("vehicles/car/info.json", br#"{"title":"Vehicle title"}"#),
                ("vehicles/car/main.dae", b""),
            ],
        )
        .expect("zip");
        let viable_info = inspect_mod(&viable_archive).expect("inspect");
        assert_eq!(viable_info.title, "viable-mod-info");
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn classifies_map_and_vehicle_by_path_and_name() {
        let metadata = Metadata::default();
        let (map, _) = classify(
            "MyMap",
            &["levels/test/main.level.json".to_owned()],
            &metadata,
        );
        assert_eq!(map, "Mapas");
        let (vehicle, _) = classify(
            "Complete Vehicle",
            &["vehicles/roadster/info.json".to_owned()],
            &metadata,
        );
        assert_eq!(vehicle, "Veiculos completos");
    }

    #[test]
    fn calculates_recognized_and_ignored_states() {
        assert_eq!(state_for(SourceState::Active, true), ModState::Active);
        assert_eq!(state_for(SourceState::Disabled, true), ModState::Disabled);
        assert_eq!(state_for(SourceState::Active, false), ModState::Ignored);
    }

    #[test]
    fn detects_duplicate_names_selected_for_same_target() {
        let items = vec![
            item("same.zip", "disabled/same.zip", SourceState::Disabled),
            item("same.zip", "disabled-copy/same.zip", SourceState::Disabled),
            item("other.zip", "disabled/other.zip", SourceState::Disabled),
        ];
        let conflicts = find_conflicts(&items, SourceState::Active);
        assert_eq!(conflicts.len(), 2);
        assert!(!conflicts.contains(Path::new("disabled/other.zip")));
    }

    #[test]
    fn same_filename_in_distinct_subfolders_is_not_a_move_conflict() {
        let mut first = item("same.zip", "disabled/one/same.zip", SourceState::Disabled);
        first.subfolder = Some("one".to_owned());
        let mut second = item("same.zip", "disabled/two/same.zip", SourceState::Disabled);
        second.subfolder = Some("two".to_owned());
        assert!(find_conflicts(&[first, second], SourceState::Active).is_empty());
    }

    #[test]
    fn rejects_disabled_folder_inside_active_tree_case_insensitively() {
        let root = temp_dir();
        let active = root.join("mods");
        std::fs::create_dir_all(&active).expect("active");
        assert!(validate_disabled_path(&active, &active.join("archive")).is_err());
        assert!(validate_disabled_path(&active, &root.join("MODS").join("archive")).is_err());
        assert!(validate_disabled_path(&active, &active).is_err());
        assert!(validate_disabled_path(&active, &root.join("mods-disabled")).is_ok());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn never_overwrites_an_existing_destination() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let destination = root.join("destination.zip");
        std::fs::write(&source, b"source").expect("source");
        std::fs::write(&destination, b"existing").expect("destination");
        assert!(move_without_overwrite(&source, &destination).is_err());
        assert_eq!(std::fs::read(&source).expect("source read"), b"source");
        assert_eq!(
            std::fs::read(&destination).expect("destination read"),
            b"existing"
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn deactivating_and_reactivating_preserves_subfolder() {
        let root = temp_dir();
        let active = root.join("mods");
        let disabled = root.join("mods-desativados");
        let source_folder = active.join("Configs e carrocerias");
        std::fs::create_dir_all(&source_folder).expect("active subfolder");
        let source = source_folder.join("config.zip");
        create_zip(&source, &[("vehicles/car/config.pc", b"config")]).expect("zip");

        let disabled_path =
            destination_path(&disabled, Some("Configs e carrocerias"), "config.zip")
                .expect("disabled destination");
        execute_moves(&[(source.clone(), disabled_path.clone())], false, || {
            Ok(false)
        })
        .expect("deactivate");
        assert!(!source.exists());
        assert!(disabled_path.exists());

        let active_path = destination_path(&active, Some("Configs e carrocerias"), "config.zip")
            .expect("active destination");
        execute_moves(
            &[(disabled_path.clone(), active_path.clone())],
            false,
            || Ok(false),
        )
        .expect("activate");
        assert!(!disabled_path.exists());
        assert!(active_path.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn root_mods_deactivate_to_disabled_root_and_reactivate_to_active_root() {
        let root = temp_dir();
        let active = root.join("mods");
        let disabled = root.join("mods-desativados");
        std::fs::create_dir_all(&active).expect("active");
        let source = active.join("root.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"")]).expect("zip");
        let disabled_path = destination_path(&disabled, None, "root.zip").expect("destination");
        execute_moves(&[(source.clone(), disabled_path.clone())], false, || {
            Ok(false)
        })
        .expect("deactivate");
        let active_path = destination_path(&active, None, "root.zip").expect("destination");
        execute_moves(
            &[(disabled_path.clone(), active_path.clone())],
            false,
            || Ok(false),
        )
        .expect("activate");
        assert!(active_path.exists());
        assert!(!disabled_path.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn what_if_does_not_create_destination_or_move_source() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let destination = root.join("new-folder").join("source.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"")]).expect("zip");
        execute_moves(&[(source.clone(), destination.clone())], true, || {
            panic!("what-if must not check whether the game is running")
        })
        .expect("what-if");
        assert!(source.exists());
        assert!(!destination.parent().expect("parent").exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn destination_conflict_aborts_the_whole_batch_without_overwriting() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let destination = root.join("existing.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"")]).expect("zip");
        std::fs::write(&destination, b"preserve").expect("existing destination");
        assert!(
            execute_moves(&[(source.clone(), destination.clone())], false, || Ok(
                false
            ))
            .is_err()
        );
        assert!(source.exists());
        assert_eq!(
            std::fs::read(destination).expect("read destination"),
            b"preserve"
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn selected_destination_conflict_aborts_without_partial_moves() {
        let root = temp_dir();
        let source_one = root.join("one.zip");
        let source_two = root.join("two.zip");
        let destination = root.join("target.zip");
        create_zip(&source_one, &[("vehicles/car/one.dae", b"")]).expect("first zip");
        create_zip(&source_two, &[("vehicles/car/two.dae", b"")]).expect("second zip");
        assert!(execute_moves(
            &[
                (source_one.clone(), destination.clone()),
                (source_two.clone(), destination.clone()),
            ],
            false,
            || Ok(false)
        )
        .is_err());
        assert!(source_one.exists());
        assert!(source_two.exists());
        assert!(!destination.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn invalid_archive_in_batch_aborts_before_any_file_moves() {
        let root = temp_dir();
        let valid_source = root.join("valid.zip");
        let invalid_source = root.join("invalid.zip");
        let valid_destination = root.join("disabled").join("valid.zip");
        let invalid_destination = root.join("disabled").join("invalid.zip");
        create_zip(&valid_source, &[("vehicles/car/main.dae", b"fixture")]).expect("valid ZIP");
        std::fs::write(&invalid_source, b"not a ZIP").expect("invalid ZIP");
        assert!(execute_moves(
            &[
                (valid_source.clone(), valid_destination.clone()),
                (invalid_source.clone(), invalid_destination.clone()),
            ],
            false,
            || Ok(false),
        )
        .is_err());
        assert!(valid_source.exists());
        assert!(invalid_source.exists());
        assert!(!valid_destination.exists());
        assert!(!invalid_destination.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn executes_confirmed_batch_moves_to_disabled_storage_without_overwrite() {
        let root = temp_dir();
        let active = root.join("mods");
        let disabled = root.join("mods-desativados");
        std::fs::create_dir_all(&active).expect("active folder");
        let first = active.join("one.zip");
        let second = active.join("two.zip");
        create_zip(&first, &[("vehicles/car/one.dae", b"one")]).expect("first zip");
        create_zip(&second, &[("vehicles/car/two.dae", b"two")]).expect("second zip");
        let first_destination = destination_path(&disabled, None, "one.zip").expect("destination");
        let second_destination = destination_path(&disabled, None, "two.zip").expect("destination");
        execute_moves(
            &[
                (first.clone(), first_destination.clone()),
                (second.clone(), second_destination.clone()),
            ],
            false,
            || Ok(false),
        )
        .expect("batch move");
        assert!(!first.exists());
        assert!(!second.exists());
        assert!(first_destination.exists());
        assert!(second_destination.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn staged_copy_promotes_only_a_valid_zip_and_reports_bytes() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let destination = root.join("disabled").join("source.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"fixture")]).expect("zip");
        let source_size = std::fs::metadata(&source).expect("source metadata").len();
        let mut reported = Vec::new();
        copy_to_staging_with_hook(
            &source,
            &destination,
            &mut |bytes| reported.push(bytes),
            None,
        )
        .expect("staged copy");
        assert!(!source.exists());
        assert!(destination.exists());
        assert!(inspect_archive(&destination).expect("destination ZIP").0);
        assert!(!reported.is_empty());
        assert!(reported.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(
            source_size,
            std::fs::metadata(&destination)
                .expect("destination metadata")
                .len()
        );
        assert_eq!(
            std::fs::read_dir(destination.parent().expect("parent"))
                .expect("destination directory")
                .count(),
            1
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn destination_created_after_preflight_is_never_overwritten() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let destination = root.join("disabled").join("source.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"fixture")]).expect("source ZIP");
        let existing_bytes = b"created after preflight";
        let mut inserted_after_preflight = false;
        let result = execute_moves_with_progress(
            &[(source.clone(), destination.clone())],
            false,
            || Ok(false),
            || false,
            |progress| {
                if !inserted_after_preflight
                    && progress.phase == MovePhase::Moving
                    && progress.current_bytes == 0
                {
                    std::fs::create_dir_all(destination.parent().expect("destination parent"))
                        .expect("destination directory");
                    std::fs::write(&destination, existing_bytes).expect("late destination");
                    inserted_after_preflight = true;
                }
            },
        )
        .expect("batch result");
        assert!(inserted_after_preflight);
        assert!(source.exists());
        assert_eq!(
            std::fs::read(&destination).expect("preserved destination"),
            existing_bytes
        );
        assert!(matches!(result.items[0].outcome, MoveOutcome::Failed(_)));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn staged_copy_cancellation_cleans_partial_temp_and_retains_source() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let destination = root.join("disabled").join("source.zip");
        let journal_directory = root.join("journal");
        let mut state = 0x6a09e667f3bcc909_u64;
        let payload: Vec<u8> = (0..3 * 1024 * 1024)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect();
        create_zip(&source, &[("vehicles/car/main.dae", payload.as_slice())])
            .expect("large synthetic ZIP");
        let operation = JournalOperation::new(
            "cancelled-copy".to_owned(),
            &[(source.clone(), destination.clone())],
        );
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        let mut copied_any_bytes = false;
        let mut is_cancelled = || cancelled.load(Ordering::Relaxed);
        let mut report_bytes = |bytes| {
            if bytes > 0 {
                copied_any_bytes = true;
                cancelled.store(true, Ordering::Relaxed);
            }
        };
        let mut no_fault = || Ok(());
        let mut operation = operation;
        let result = copy_to_staging_with_hooks(
            &source,
            &destination,
            &mut report_bytes,
            Some((&mut operation, &journal_directory)),
            &mut is_cancelled,
            &mut no_fault,
        );
        assert!(matches!(result, Err(MoveFailure::Cancelled)));
        assert!(copied_any_bytes);
        assert!(source.exists());
        assert!(!destination.exists());
        assert_eq!(
            std::fs::read_dir(destination.parent().expect("destination parent"))
                .expect("destination directory")
                .count(),
            0
        );
        let inspection = inspect_journals(&journal_directory).expect("journal inspection");
        assert_eq!(inspection[0].items[0].state, "Cancelled");
        assert!(inspection[0].items[0].temporary.is_none());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn failure_after_promotion_preserves_source_and_records_recoverable_state() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let destination = root.join("disabled").join("source.zip");
        let journal_directory = root.join("journal");
        create_zip(
            &source,
            &[("vehicles/car/main.dae", b"complete synthetic archive")],
        )
        .expect("source ZIP");
        let source_bytes = std::fs::read(&source).expect("source bytes");
        let mut operation = JournalOperation::new(
            "promotion-failure".to_owned(),
            &[(source.clone(), destination.clone())],
        );
        let mut no_cancel = || false;
        let mut fail_after_promotion =
            || Err(std::io::Error::other("injected post-promotion fault"));
        let result = copy_to_staging_with_hooks(
            &source,
            &destination,
            &mut |_| {},
            Some((&mut operation, &journal_directory)),
            &mut no_cancel,
            &mut fail_after_promotion,
        );
        assert!(matches!(result, Err(MoveFailure::Failed(_))));
        assert!(source.exists());
        assert!(destination.exists());
        assert_eq!(
            std::fs::read(&destination).expect("complete destination"),
            source_bytes
        );
        assert!(inspect_archive(&destination).expect("destination ZIP").0);
        let inspection = inspect_journals(&journal_directory).expect("journal inspection");
        assert_eq!(inspection[0].items[0].state, "PromotedSourceRemains");
        assert_eq!(inspection[0].items[0].source_status, PathPresence::Present);
        assert_eq!(
            inspection[0].items[0].destination_status,
            PathPresence::Present
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn cancellation_is_cooperative_between_files_and_reports_each_outcome() {
        let root = temp_dir();
        let first = root.join("one.zip");
        let second = root.join("two.zip");
        let first_destination = root.join("disabled").join("one.zip");
        let second_destination = root.join("disabled").join("two.zip");
        create_zip(&first, &[("vehicles/car/one.dae", b"one")]).expect("first ZIP");
        create_zip(&second, &[("vehicles/car/two.dae", b"two")]).expect("second ZIP");
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        let mut progress = Vec::new();
        let result = execute_moves_with_progress(
            &[
                (first.clone(), first_destination.clone()),
                (second.clone(), second_destination.clone()),
            ],
            false,
            || Ok(false),
            || cancelled.load(Ordering::Relaxed),
            |event| {
                if event.phase == MovePhase::Moving && event.completed_files == 1 {
                    cancelled.store(true, Ordering::Relaxed);
                }
                progress.push((event.phase, event.completed_files));
            },
        )
        .expect("cooperative cancellation");
        assert!(result.cancelled);
        assert_eq!(result.items[0].outcome, MoveOutcome::Moved);
        assert_eq!(result.items[1].outcome, MoveOutcome::Cancelled);
        assert!(!first.exists());
        assert!(first_destination.exists());
        assert!(second.exists());
        assert!(!second_destination.exists());
        for phase in [
            MovePhase::Validating,
            MovePhase::Moving,
            MovePhase::Completed,
        ] {
            let counts: Vec<_> = progress
                .iter()
                .filter(|(event_phase, _)| *event_phase == phase)
                .map(|(_, count)| *count)
                .collect();
            assert!(counts.windows(2).all(|pair| pair[0] <= pair[1]));
        }
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn game_starting_mid_batch_stops_before_the_next_move() {
        let root = temp_dir();
        let first = root.join("one.zip");
        let second = root.join("two.zip");
        let third = root.join("three.zip");
        let first_destination = root.join("disabled").join("one.zip");
        let second_destination = root.join("disabled").join("two.zip");
        let third_destination = root.join("disabled").join("three.zip");
        create_zip(&first, &[("vehicles/car/one.dae", b"one")]).expect("first ZIP");
        create_zip(&second, &[("vehicles/car/two.dae", b"two")]).expect("second ZIP");
        create_zip(&third, &[("vehicles/car/three.dae", b"three")]).expect("third ZIP");
        let mut checks = [false, false, true].into_iter();
        let result = execute_moves_with_progress(
            &[
                (first.clone(), first_destination.clone()),
                (second.clone(), second_destination.clone()),
                (third.clone(), third_destination.clone()),
            ],
            false,
            || Ok(checks.next().unwrap_or(true)),
            || false,
            |_| {},
        )
        .expect("partial batch result");
        assert_eq!(result.items[0].outcome, MoveOutcome::Moved);
        assert!(
            matches!(&result.items[1].outcome, MoveOutcome::Failed(message) if message.contains("BeamNG.drive.x64.exe"))
        );
        assert_eq!(result.items[2].outcome, MoveOutcome::NotAttempted);
        assert!(!first.exists());
        assert!(first_destination.exists());
        assert!(second.exists());
        assert!(!second_destination.exists());
        assert!(third.exists());
        assert!(!third_destination.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn simultaneous_no_overwrite_moves_preserve_the_losing_source() {
        let root = temp_dir();
        let first = root.join("one.zip");
        let second = root.join("two.zip");
        let destination = root.join("disabled").join("same.zip");
        create_zip(&first, &[("vehicles/car/one.dae", b"one")]).expect("first ZIP");
        create_zip(&second, &[("vehicles/car/two.dae", b"two")]).expect("second ZIP");
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let run = |source: PathBuf, destination: PathBuf, barrier: Arc<std::sync::Barrier>| {
            std::thread::spawn(move || {
                barrier.wait();
                move_without_overwrite(&source, &destination)
            })
        };
        let first_thread = run(first.clone(), destination.clone(), Arc::clone(&barrier));
        let second_thread = run(second.clone(), destination.clone(), barrier);
        let first_result = first_thread.join().expect("first mover");
        let second_result = second_thread.join().expect("second mover");
        assert_ne!(first_result.is_ok(), second_result.is_ok());
        assert!(destination.exists());
        assert_ne!(first.exists(), second.exists());
        assert!(first.exists() || second.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    #[ignore = "synthetic 176-ZIP throughput benchmark; run explicitly with --ignored"]
    fn synthetic_move_benchmark_176() {
        const FILE_COUNT: usize = 176;
        const PAYLOAD_SIZE: usize = 256 * 1024;
        let root = temp_dir().join("move-benchmark");
        let baseline_source = root.join("baseline-source");
        let baseline_destination = root.join("baseline-destination");
        let candidate_source = root.join("candidate-source");
        let candidate_destination = root.join("candidate-destination");
        for directory in [
            &baseline_source,
            &baseline_destination,
            &candidate_source,
            &candidate_destination,
        ] {
            std::fs::create_dir_all(directory).expect("benchmark directory");
        }

        for index in 0..FILE_COUNT {
            let mut state = (index as u32).wrapping_add(0x9E37_79B9);
            let payload: Vec<u8> = (0..PAYLOAD_SIZE)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    state as u8
                })
                .collect();
            let filename = format!("synthetic-{index:03}.zip");
            let entry = format!("vehicles/bench-{index:03}/main.dae");
            for directory in [&baseline_source, &candidate_source] {
                create_zip(
                    &directory.join(&filename),
                    &[(entry.as_str(), payload.as_slice())],
                )
                .expect("synthetic ZIP");
            }
        }
        let total_size: u64 = (0..FILE_COUNT)
            .map(|index| {
                std::fs::metadata(baseline_source.join(format!("synthetic-{index:03}.zip")))
                    .expect("benchmark metadata")
                    .len()
            })
            .sum();

        let validation_started = Instant::now();
        for directory in [&baseline_source, &candidate_source] {
            for entry in std::fs::read_dir(directory).expect("source entries") {
                assert!(
                    inspect_archive(&entry.expect("source entry").path())
                        .expect("validate synthetic ZIP")
                        .0
                );
            }
        }
        let validation_elapsed = validation_started.elapsed();

        let baseline_started = Instant::now();
        for index in 0..FILE_COUNT {
            legacy_copy_move_for_benchmark(
                &baseline_source.join(format!("synthetic-{index:03}.zip")),
                &baseline_destination.join(format!("synthetic-{index:03}.zip")),
            )
            .expect("baseline copy move");
        }
        let baseline_elapsed = baseline_started.elapsed();

        let candidate_started = Instant::now();
        for index in 0..FILE_COUNT {
            move_without_overwrite(
                &candidate_source.join(format!("synthetic-{index:03}.zip")),
                &candidate_destination.join(format!("synthetic-{index:03}.zip")),
            )
            .expect("candidate no-overwrite move");
        }
        let candidate_elapsed = candidate_started.elapsed();

        for index in 0..FILE_COUNT {
            let filename = format!("synthetic-{index:03}.zip");
            let baseline = baseline_destination.join(&filename);
            let candidate = candidate_destination.join(&filename);
            assert!(inspect_archive(&baseline).expect("baseline ZIP").0);
            assert!(inspect_archive(&candidate).expect("candidate ZIP").0);
            assert_eq!(
                std::fs::metadata(baseline)
                    .expect("baseline metadata")
                    .len(),
                std::fs::metadata(candidate)
                    .expect("candidate metadata")
                    .len()
            );
        }
        println!(
            "synthetic-move-benchmark count={FILE_COUNT} payload_bytes={} zip_bytes={total_size} validation_both_ms={} legacy_copy_ms={} candidate_move_ms={}",
            FILE_COUNT * PAYLOAD_SIZE,
            validation_elapsed.as_millis(),
            baseline_elapsed.as_millis(),
            candidate_elapsed.as_millis()
        );
        std::fs::remove_dir_all(root.parent().expect("benchmark parent")).expect("cleanup");
    }

    fn legacy_copy_move_for_benchmark(source: &Path, destination: &Path) -> Result<(), String> {
        std::fs::create_dir_all(destination.parent().expect("destination parent"))
            .map_err(|error| error.to_string())?;
        let mut input = File::open(source).map_err(|error| error.to_string())?;
        let mut output = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)
            .map_err(|error| error.to_string())?;
        std::io::copy(&mut input, &mut output).map_err(|error| error.to_string())?;
        output.sync_all().map_err(|error| error.to_string())?;
        drop(output);
        std::fs::remove_file(source).map_err(|error| error.to_string())
    }

    #[test]
    fn running_game_blocks_all_moves() {
        let root = temp_dir();
        let source = root.join("source.zip");
        let destination = root.join("new-folder").join("source.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"")]).expect("zip");
        let error = execute_moves(&[(source.clone(), destination.clone())], false, || Ok(true))
            .expect_err("running game blocks movement");
        assert!(error.contains("BeamNG.drive.x64.exe"));
        assert!(source.exists());
        assert!(!destination.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn rejects_paths_that_escape_the_destination_root() {
        let root = Path::new("mods");
        assert!(destination_path(root, Some(".."), "mod.zip").is_err());
        assert!(destination_path(root, None, "../mod.zip").is_err());
    }

    #[test]
    fn journal_records_before_movement_and_inspection_is_read_only() {
        let root = temp_dir();
        let journal = root.join("app-journal");
        let source = root.join("source.zip");
        let destination = root.join("disabled").join("source.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"fixture")]).expect("zip");
        let operation = JournalOperation::new(
            "synthetic-operation".to_owned(),
            &[(source.clone(), destination.clone())],
        );
        persist_journal_operation(&journal, &operation).expect("journal write");
        let first = inspect_journals(&journal).expect("first inspection");
        let second = inspect_journals(&journal).expect("second inspection");
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 1);
        assert!(first[0].incomplete);
        assert_eq!(first[0].items[0].state, "BeforeMovement");
        assert!(source.exists());
        assert!(!destination.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn journal_reconciles_partial_complete_promoted_completed_and_unknown_states() {
        let root = temp_dir();
        let journal = root.join("app-journal");
        let source = root.join("source.zip");
        let destination = root.join("disabled").join("source.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"fixture")]).expect("zip");
        let mut operation = JournalOperation::new(
            "synthetic-crash".to_owned(),
            &[(source.clone(), destination.clone())],
        );
        let owned_temp = destination
            .parent()
            .unwrap()
            .join(".source.zip.beamng-mods-42-synthetic-crash-1.part");
        std::fs::create_dir_all(destination.parent().unwrap()).expect("destination");
        std::fs::write(&owned_temp, b"partial").expect("partial temp");

        operation
            .set_item_state(
                &source,
                &destination,
                "TemporaryPartial",
                Some(owned_temp.clone()),
            )
            .expect("partial state");
        persist_journal_operation(&journal, &operation).expect("partial journal");
        let inspection = inspect_journals(&journal).expect("partial inspect");
        assert!(inspection[0].incomplete);
        assert!(inspection[0].items[0]
            .report
            .contains("Nenhuma limpeza foi executada"));

        operation
            .set_item_state(
                &source,
                &destination,
                "TemporaryComplete",
                Some(owned_temp.clone()),
            )
            .expect("complete state");
        persist_journal_operation(&journal, &operation).expect("complete journal");
        assert!(inspect_journals(&journal).expect("complete inspect")[0].incomplete);

        operation
            .set_item_state(&source, &destination, "PromotedSourceRemains", None)
            .expect("promoted state");
        std::fs::rename(&owned_temp, &destination).expect("synthetic promotion");
        persist_journal_operation(&journal, &operation).expect("promoted journal");
        let inspection = inspect_journals(&journal).expect("promoted inspect");
        assert!(inspection[0].incomplete);
        assert!(source.exists());
        assert!(destination.exists());
        assert!(inspection[0].items[0]
            .report
            .contains("nenhuma copia sera apagada"));

        operation
            .set_item_state(&source, &destination, "Completed", None)
            .expect("completed state");
        persist_journal_operation(&journal, &operation).expect("completed journal");
        std::fs::remove_file(&source).expect("remove synthetic source");
        let inspection = inspect_journals(&journal).expect("completed inspect");
        assert!(!inspection[0].incomplete);
        operation
            .set_item_state(&source, &destination, "UnknownState", None)
            .expect("unknown state");
        persist_journal_operation(&journal, &operation).expect("unknown journal");
        let inspection = inspect_journals(&journal).expect("unknown inspect");
        assert!(inspection[0].incomplete);
        assert!(inspection[0].items[0]
            .report
            .contains("Estado desconhecido"));
        let repeated = inspect_journals(&journal).expect("repeat inspect");
        assert_eq!(inspection[0].operation_id, repeated[0].operation_id);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn unrelated_preexisting_file_is_never_treated_as_owned_temporary() {
        let root = temp_dir();
        let journal = root.join("app-journal");
        let source = root.join("source.zip");
        let destination = root.join("disabled").join("source.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"fixture")]).expect("zip");
        let unrelated = root.join("unrelated.part");
        std::fs::write(&unrelated, b"preexisting").expect("unrelated");
        let mut operation = JournalOperation::new(
            "unrelated-ownership".to_owned(),
            &[(source.clone(), destination.clone())],
        );
        operation
            .set_item_state(
                &source,
                &destination,
                "TemporaryPartial",
                Some(unrelated.clone()),
            )
            .expect("state");
        persist_journal_operation(&journal, &operation).expect("journal");
        let inspection = inspect_journals(&journal).expect("inspect");
        assert!(inspection[0].items[0]
            .report
            .contains("nao tem identidade propria verificavel"));
        assert!(unrelated.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn journal_write_failure_returns_error_before_move() {
        let root = temp_dir();
        let not_directory = root.join("journal-file");
        std::fs::write(&not_directory, b"not a directory").expect("file");
        let source = root.join("source.zip");
        let destination = root.join("destination.zip");
        create_zip(&source, &[("vehicles/car/main.dae", b"fixture")]).expect("zip");
        let operation = JournalOperation::new(
            "write-failure".to_owned(),
            &[(source.clone(), destination.clone())],
        );
        assert!(persist_journal_operation(&not_directory, &operation).is_err());
        assert!(execute_moves_with_progress_and_journal(
            &[(source.clone(), destination.clone())],
            false,
            || Ok(false),
            || false,
            |_| {},
            Some(&not_directory),
        )
        .is_err());
        assert!(source.exists());
        assert!(!destination.exists());
        std::fs::remove_dir_all(root).expect("cleanup");
    }
}

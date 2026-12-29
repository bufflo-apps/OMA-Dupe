use omadupe_core::{
    collect, find_duplicates, move_files, trash_files, KeepRule, OpResult, Progress, ScanMode,
    ScanResult,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    theme: String,
    lang: String,
    include_subfolders: bool,
    mode: String,
    keep_rule: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "caramel".into(),
            lang: "en".into(),
            include_subfolders: true,
            mode: "hash".into(),
            keep_rule: "oldest".into(),
        }
    }
}

#[derive(Default)]
struct AppState {
    cancel: Arc<AtomicBool>,
}

fn data_dir() -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share")
        });
    base.join("omadupe")
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(name: &str) -> T {
    std::fs::read_to_string(data_dir().join(name))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(name: &str, value: &T) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(s) = serde_json::to_string_pretty(value) {
        let tmp = dir.join(format!("{name}.tmp"));
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join(name));
        }
    }
}

#[tauri::command]
fn get_settings() -> Settings {
    read_json("settings.json")
}

#[tauri::command]
fn save_settings(settings: Settings) {
    write_json("settings.json", &settings);
}

fn emit_progress(app: &tauri::AppHandle) -> impl Fn(Progress) + '_ {
    move |p: Progress| {
        let _ = app.emit("progress", p);
    }
}

#[tauri::command]
async fn scan_cmd(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    folders: Vec<String>,
    include_subfolders: bool,
    mode: String,
) -> Result<ScanResult, String> {
    let cancel = state.cancel.clone();
    cancel.store(false, Ordering::Relaxed);
    let scan_mode = if mode == "name" {
        ScanMode::Name
    } else {
        ScanMode::Hash
    };
    tauri::async_runtime::spawn_blocking(move || {
        let progress = emit_progress(&app);
        let (entries, mut errors) = collect(&folders, include_subfolders, &cancel, &progress);
        let mut result = find_duplicates(entries, scan_mode, &cancel, &progress);
        result.errors.append(&mut errors);
        result
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn trash_cmd(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<OpResult, String> {
    let cancel = state.cancel.clone();
    cancel.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = emit_progress(&app);
        trash_files(&paths, &cancel, &progress)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn move_cmd(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    dest_dir: String,
) -> Result<OpResult, String> {
    let cancel = state.cancel.clone();
    cancel.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = emit_progress(&app);
        move_files(&paths, &dest_dir, &cancel, &progress)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_cmd(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
fn keep_rule_cmd(rule: String) -> String {
    // Validates the rule string round-trips through the core enum.
    let parsed = match rule.as_str() {
        "newest" => KeepRule::Newest,
        "shortest_path" => KeepRule::ShortestPath,
        _ => KeepRule::Oldest,
    };
    serde_json::to_string(&parsed).unwrap_or_else(|_| "\"oldest\"".into())
}

#[tauri::command]
fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_default()
}

pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            scan_cmd,
            trash_cmd,
            move_cmd,
            cancel_cmd,
            keep_rule_cmd,
            home_dir
        ])
        .run(tauri::generate_context!())
        .expect("error while running OMA-Dupe");
}

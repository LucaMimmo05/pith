use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use tauri::{Emitter, Manager, WindowEvent};

const DEFAULT_TITLE: &str = "New note";

#[derive(Serialize)]
struct Note {
    id: String,
    content: String,
    modified: u64,
    pinned: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    pinned: Vec<String>,
}

fn notes_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var("PITH_DIR") {
        Ok(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?).join("Notes"),
    };
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn note_path(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.starts_with('.') {
        return Err("invalid note id".into());
    }
    Ok(dir.join(format!("{id}.md")))
}

fn state_path(dir: &Path) -> PathBuf {
    dir.join(".pith.json")
}

fn load_state(dir: &Path) -> State {
    fs::read_to_string(state_path(dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(dir: &Path, state: &State) -> Result<(), String> {
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(state_path(dir), json).map_err(|e| e.to_string())
}

fn mtime(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// File name derived from the first non-empty line of the note.
fn title_from(content: &str) -> String {
    let line = content
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let line = line
        .trim_start_matches('#')
        .trim_start()
        .trim_start_matches("- [ ]")
        .trim_start_matches("- [x]")
        .trim_start_matches("- ")
        .trim();
    let cleaned: String = line
        .chars()
        .filter(|c| !c.is_control() && !"/\\:*?\"<>|".contains(*c))
        .take(60)
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').trim().to_string();
    if cleaned.is_empty() {
        DEFAULT_TITLE.to_string()
    } else {
        cleaned
    }
}

/// "Title 2" -> "Title"; used to avoid renaming a note just for its dedupe suffix.
fn base_of(id: &str) -> &str {
    match id.rsplit_once(' ') {
        Some((head, tail)) if !head.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) => head,
        _ => id,
    }
}

fn unique_id(dir: &Path, title: &str) -> String {
    let mut id = title.to_string();
    let mut n = 2;
    while dir.join(format!("{id}.md")).exists() {
        id = format!("{title} {n}");
        n += 1;
    }
    id
}

#[tauri::command]
fn list_notes() -> Result<Vec<Note>, String> {
    let dir = notes_dir()?;
    let state = load_state(&dir);
    read_notes(&dir, &state)
}

#[tauri::command]
fn list_trash() -> Result<Vec<Note>, String> {
    let trash = notes_dir()?.join(".trash");
    if !trash.exists() {
        return Ok(Vec::new());
    }
    read_notes(&trash, &State::default())
}

/// Moves a note back out of `.trash`. Returns its new id.
#[tauri::command]
fn restore_note(id: String) -> Result<String, String> {
    let dir = notes_dir()?;
    let from = note_path(&dir.join(".trash"), &id)?;
    let new_id = unique_id(&dir, &id);
    fs::rename(&from, note_path(&dir, &new_id)?).map_err(|e| e.to_string())?;
    Ok(new_id)
}

/// Permanently removes a note that is already in `.trash`.
#[tauri::command]
fn purge_note(id: String) -> Result<(), String> {
    let dir = notes_dir()?;
    fs::remove_file(note_path(&dir.join(".trash"), &id)?).map_err(|e| e.to_string())
}

#[tauri::command]
fn note_file_path(id: String) -> Result<String, String> {
    let dir = notes_dir()?;
    Ok(note_path(&dir, &id)?.to_string_lossy().into_owned())
}

fn read_notes(dir: &Path, state: &State) -> Result<Vec<Note>, String> {
    let mut notes = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        if id.starts_with('.') {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        notes.push(Note {
            pinned: state.pinned.contains(&id),
            modified: mtime(&path),
            content,
            id,
        });
    }
    notes.sort_by(|a, b| b.modified.cmp(&a.modified));
    Ok(notes)
}

#[tauri::command]
fn create_note() -> Result<Note, String> {
    let dir = notes_dir()?;
    let id = unique_id(&dir, DEFAULT_TITLE);
    let path = note_path(&dir, &id)?;
    fs::write(&path, "").map_err(|e| e.to_string())?;
    Ok(Note {
        id,
        content: String::new(),
        modified: mtime(&path),
        pinned: false,
    })
}

/// Writes the note and renames its file to follow the title. Returns the (possibly new) id.
#[tauri::command]
fn save_note(id: String, content: String) -> Result<String, String> {
    let dir = notes_dir()?;
    let old = note_path(&dir, &id)?;
    fs::write(&old, &content).map_err(|e| e.to_string())?;

    let title = title_from(&content);
    if base_of(&id) == title {
        return Ok(id);
    }
    let new_id = unique_id(&dir, &title);
    let new = note_path(&dir, &new_id)?;
    fs::rename(&old, &new).map_err(|e| e.to_string())?;

    let mut state = load_state(&dir);
    if let Some(slot) = state.pinned.iter_mut().find(|p| **p == id) {
        *slot = new_id.clone();
        save_state(&dir, &state)?;
    }
    Ok(new_id)
}

/// Moves the note to `.trash` instead of deleting it.
#[tauri::command]
fn delete_note(id: String) -> Result<(), String> {
    let dir = notes_dir()?;
    let path = note_path(&dir, &id)?;
    let trash = dir.join(".trash");
    fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    let mut target = trash.join(format!("{id}.md"));
    let mut n = 2;
    while target.exists() {
        target = trash.join(format!("{id} {n}.md"));
        n += 1;
    }
    fs::rename(&path, &target).map_err(|e| e.to_string())?;

    let mut state = load_state(&dir);
    state.pinned.retain(|p| *p != id);
    save_state(&dir, &state)
}

#[tauri::command]
fn set_pinned(id: String, pinned: bool) -> Result<(), String> {
    let dir = notes_dir()?;
    let mut state = load_state(&dir);
    state.pinned.retain(|p| *p != id);
    if pinned {
        state.pinned.push(id);
    }
    save_state(&dir, &state)
}

/// Removes a note file only if it is still blank (used to avoid piling up empty notes).
#[tauri::command]
fn discard_note(id: String) -> Result<(), String> {
    let dir = notes_dir()?;
    let path = note_path(&dir, &id)?;
    if fs::read_to_string(&path).map_err(|e| e.to_string())?.trim().is_empty() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Opens the notes folder in the file manager.
#[tauri::command]
fn open_notes_dir() -> Result<(), String> {
    let dir = notes_dir()?;
    std::process::Command::new("xdg-open")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn hide_window(window: tauri::Window) {
    let _ = window.hide();
}

#[tauri::command]
fn launched_with_new() -> bool {
    std::env::args().any(|a| a == "--new")
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            show_main(app);
            if args.iter().any(|a| a == "--new") {
                let _ = app.emit("new-note", ());
            }
        }))
        // Closing the window only hides it, so the next shortcut press is instant.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                let _ = window.emit("window-hidden", ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_notes,
            list_trash,
            restore_note,
            purge_note,
            note_file_path,
            create_note,
            save_note,
            delete_note,
            set_pinned,
            discard_note,
            open_notes_dir,
            hide_window,
            launched_with_new,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

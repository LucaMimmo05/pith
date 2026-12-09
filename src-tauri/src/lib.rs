use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, WindowEvent,
};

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
    /// When each note in `.trash` was trashed (seconds since the epoch).
    #[serde(default)]
    trashed: std::collections::HashMap<String, u64>,
}

#[derive(Serialize, Deserialize, Default)]
struct Config {
    notes_dir: Option<String>,
}

/// The user's home folder, from the OS (`HOME` on Linux, the profile folder on Windows).
fn home() -> Result<PathBuf, String> {
    dirs::home_dir().ok_or_else(|| "could not find your home folder".to_string())
}

/// Where Pith keeps its settings: `~/.config/pith` on Linux, `%APPDATA%\pith` on Windows.
fn config_dir() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let base = dirs::config_dir().ok_or_else(|| "could not find the config folder".to_string())?;
    #[cfg(not(windows))]
    let base = home()?.join(".config");
    Ok(base.join("pith"))
}

fn config_path() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("config.json"))
}

/// The Downloads folder (`~/Downloads` on Linux, the Known Folder on Windows).
fn downloads_dir() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        dirs::download_dir().ok_or_else(|| "could not find the Downloads folder".to_string())
    }
    #[cfg(not(windows))]
    {
        Ok(home()?.join("Downloads"))
    }
}

/// Expands a leading `~` (`~`, `~/x` or `~\x`) against `home`.
fn expand_tilde(path: &str, home: &Path) -> PathBuf {
    if path == "~" {
        home.to_path_buf()
    } else if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        PathBuf::from(path)
    }
}

/// Names Windows will not accept for a file, whatever the extension.
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
    "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Turns text into something safe as a file name on Linux and Windows: no separators, reserved
/// characters or control characters, at most 60 characters, no leading or trailing dots or
/// spaces, and no reserved Windows device name. May return an empty string.
fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !"/\\:*?\"<>|".contains(*c))
        .take(60)
        .collect();
    let mut name = cleaned
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_start()
        .to_string();
    let device = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    if RESERVED.contains(&device.as_str()) {
        name.push('_');
    }
    name
}

fn load_config() -> Config {
    config_path()
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// `PITH_DIR` wins, then the folder chosen in the app, then `~/Notes`.
fn notes_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var("PITH_DIR") {
        Ok(d) if !d.is_empty() => PathBuf::from(d),
        _ => match load_config().notes_dir.filter(|d| !d.is_empty()) {
            Some(d) => PathBuf::from(d),
            None => home()?.join("Notes"),
        },
    };
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

#[tauri::command]
fn get_notes_dir() -> Result<String, String> {
    Ok(notes_dir()?.to_string_lossy().into_owned())
}

/// Switches to another notes folder (created if needed) and remembers it.
#[tauri::command]
fn set_notes_dir(path: String) -> Result<String, String> {
    let dir = expand_tilde(path.trim(), &home()?);
    if !dir.is_absolute() {
        return Err("Use a full folder path, or start with ~".into());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cfg = config_path()?;
    if let Some(parent) = cfg.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&Config {
        notes_dir: Some(dir.to_string_lossy().into_owned()),
    })
    .map_err(|e| e.to_string())?;
    fs::write(cfg, json).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

/// Stores a pasted image (base64) in `attachments/` and returns its relative path.
#[tauri::command]
fn save_attachment(data: String, ext: String) -> Result<String, String> {
    let ext = ext.to_lowercase();
    if !["png", "jpg", "jpeg", "gif", "webp"].contains(&ext.as_str()) {
        return Err("unsupported image type".into());
    }
    let bytes = B64.decode(data.as_bytes()).map_err(|e| e.to_string())?;
    let dir = notes_dir()?.join("attachments");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut name = format!("image-{stamp}.{ext}");
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("image-{stamp}-{n}.{ext}");
        n += 1;
    }
    fs::write(dir.join(&name), bytes).map_err(|e| e.to_string())?;
    Ok(format!("attachments/{name}"))
}

/// Reads an attachment back as a data URL, so the editor can show it.
#[tauri::command]
fn read_attachment(path: String) -> Result<String, String> {
    let rel = path.strip_prefix("attachments/").ok_or("not an attachment")?;
    if rel.is_empty() || rel.contains('/') || rel.contains('\\') || rel.contains("..") {
        return Err("invalid attachment path".into());
    }
    let file = notes_dir()?.join("attachments").join(rel);
    let mime = match file.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => return Err("unsupported image type".into()),
    };
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    Ok(format!("data:{mime};base64,{}", B64.encode(bytes)))
}

/// A free file name in the Downloads folder, like `Title.html` or `Title 2.html`.
fn download_path(name: &str, ext: &str) -> Result<PathBuf, String> {
    let dir = downloads_dir()?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = sanitize_name(name);
    let stem = if stem.is_empty() { "note".to_string() } else { stem };
    let mut file = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while file.exists() {
        file = dir.join(format!("{stem} {n}.{ext}"));
        n += 1;
    }
    Ok(file)
}

/// Writes an exported copy of a note to the Downloads folder. Returns the file path.
#[tauri::command]
fn export_note(name: String, ext: String, content: String) -> Result<String, String> {
    if !["html", "md"].contains(&ext.as_str()) {
        return Err("unsupported export type".into());
    }
    let file = download_path(&name, &ext)?;
    fs::write(&file, content).map_err(|e| e.to_string())?;
    Ok(file.to_string_lossy().into_owned())
}

/// Prints the page (through its print stylesheet) to a PDF in Downloads, with no dialog.
#[cfg(target_os = "linux")]
#[tauri::command]
async fn export_pdf(window: tauri::WebviewWindow, name: String) -> Result<String, String> {
    use gtk::prelude::*;
    use webkit2gtk::{PrintOperation, PrintOperationExt};

    let file = download_path(&name, "pdf")?;
    let uri = gtk::gio::File::for_path(&file).uri().to_string();
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    window
        .with_webview(move |webview| {
            let wv = webview.inner();
            let settings = gtk::PrintSettings::new();
            settings.set_printer("Print to File");
            settings.set("output-file-format", Some("pdf"));
            settings.set("output-uri", Some(&uri));
            let setup = gtk::PageSetup::new();
            setup.set_paper_size(&gtk::PaperSize::new(Some("iso_a4")));
            for set in [
                gtk::PageSetup::set_top_margin,
                gtk::PageSetup::set_bottom_margin,
                gtk::PageSetup::set_left_margin,
                gtk::PageSetup::set_right_margin,
            ] {
                set(&setup, 18.0, gtk::Unit::Mm);
            }
            let op = PrintOperation::builder()
                .web_view(&wv)
                .print_settings(&settings)
                .page_setup(&setup)
                .build();
            let done = tx.clone();
            op.connect_finished(move |_| {
                let _ = done.send(Ok(()));
            });
            let failed = tx.clone();
            op.connect_failed(move |_, e| {
                let _ = failed.send(Err(e.to_string()));
            });
            op.print();
        })
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(60)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "printing timed out".to_string())??;
    Ok(file.to_string_lossy().into_owned())
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
async fn export_pdf(_name: String) -> Result<String, String> {
    Err("PDF export is not available on this platform yet. Export as HTML and print it from a browser.".into())
}

/// Which OS this is (`linux`, `windows`, ...) and the home folder, so the interface can
/// shorten paths to `~` and hide what a platform cannot do.
#[derive(Serialize)]
struct AppInfo {
    platform: &'static str,
    version: &'static str,
    home: String,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        platform: std::env::consts::OS,
        version: env!("CARGO_PKG_VERSION"),
        home: home().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

fn note_path(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.starts_with('.') {
        return Err("invalid note id".into());
    }
    Ok(dir.join(format!("{id}.md")))
}

// ---- version history: copies of a note's earlier text in `.history/<note>/<time>.md` ----
const SNAPSHOT_EVERY: u64 = 300; // seconds between automatic copies
const KEEP_VERSIONS: usize = 60;

fn history_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".history").join(id)
}

/// Times of the saved versions of a note, newest first.
fn version_times(dir: &Path, id: &str) -> Vec<u64> {
    let mut out: Vec<u64> = fs::read_dir(history_dir(dir, id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.path().file_stem()?.to_str()?.parse().ok())
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

/// Keeps a copy of `content` unless it is blank, unchanged, or a copy was made a moment ago.
fn snapshot(dir: &Path, id: &str, content: &str, force: bool) {
    if content.trim().is_empty() {
        return;
    }
    let mut times = version_times(dir, id);
    if let Some(&last) = times.first() {
        let same = fs::read_to_string(history_dir(dir, id).join(format!("{last}.md"))).is_ok_and(|t| t == content);
        if same || (!force && now().saturating_sub(last) < SNAPSHOT_EVERY) {
            return;
        }
    }
    let h = history_dir(dir, id);
    if fs::create_dir_all(&h).is_err() {
        return;
    }
    let t = now();
    if fs::write(h.join(format!("{t}.md")), content).is_err() {
        return;
    }
    times.insert(0, t);
    for old in times.into_iter().skip(KEEP_VERSIONS) {
        let _ = fs::remove_file(h.join(format!("{old}.md")));
    }
}

/// A note was renamed or trashed: its history follows it.
fn move_history(dir: &Path, from: &str, to: &str) {
    let (a, b) = (history_dir(dir, from), history_dir(dir, to));
    if from != to && a.exists() && !b.exists() {
        let _ = fs::rename(a, b);
    }
}

#[derive(Serialize)]
struct Version {
    time: u64,
    preview: String,
    words: usize,
}

#[tauri::command]
fn list_versions(id: String) -> Result<Vec<Version>, String> {
    let dir = notes_dir()?;
    note_path(&dir, &id)?;
    Ok(version_times(&dir, &id)
        .into_iter()
        .map(|time| {
            let text = fs::read_to_string(history_dir(&dir, &id).join(format!("{time}.md"))).unwrap_or_default();
            let preview = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(80).collect();
            Version { time, preview, words: text.split_whitespace().count() }
        })
        .collect())
}

#[tauri::command]
fn read_version(id: String, time: u64) -> Result<String, String> {
    let dir = notes_dir()?;
    note_path(&dir, &id)?;
    fs::read_to_string(history_dir(&dir, &id).join(format!("{time}.md"))).map_err(|e| e.to_string())
}

/// Keeps the note as it is now in its history (used just before restoring an older version).
#[tauri::command]
fn snapshot_note(id: String) -> Result<(), String> {
    let dir = notes_dir()?;
    let text = fs::read_to_string(note_path(&dir, &id)?).map_err(|e| e.to_string())?;
    snapshot(&dir, &id, &text, true);
    Ok(())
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
    let cleaned = sanitize_name(line);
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
    move_history(&dir, &id, &new_id);
    let mut state = load_state(&dir);
    if state.trashed.remove(&id).is_some() {
        save_state(&dir, &state)?;
    }
    Ok(new_id)
}

/// Permanently removes a note that is already in `.trash`.
#[tauri::command]
fn purge_note(id: String) -> Result<(), String> {
    let dir = notes_dir()?;
    fs::remove_file(note_path(&dir.join(".trash"), &id)?).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(history_dir(&dir, &id));
    let mut state = load_state(&dir);
    if state.trashed.remove(&id).is_some() {
        save_state(&dir, &state)?;
    }
    Ok(())
}

/// Opens the system folder picker. Returns `None` if it is cancelled.
#[cfg(target_os = "linux")]
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let start = notes_dir().ok();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        use gtk::prelude::*;
        let dialog = gtk::FileChooserDialog::with_buttons(
            Some("Choose notes folder"),
            None::<&gtk::Window>,
            gtk::FileChooserAction::SelectFolder,
            &[("Cancel", gtk::ResponseType::Cancel), ("Select", gtk::ResponseType::Accept)],
        );
        if let Some(dir) = start {
            let _ = dialog.set_current_folder(dir);
        }
        let picked = if dialog.run() == gtk::ResponseType::Accept {
            dialog.filename().map(|p| p.to_string_lossy().into_owned())
        } else {
            None
        };
        dialog.close();
        let _ = tx.send(picked);
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())
}

#[cfg(windows)]
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = app.dialog().file().set_title("Choose notes folder");
    if let Ok(dir) = notes_dir() {
        dialog = dialog.set_directory(dir);
    }
    Ok(dialog
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned()))
}

#[cfg(not(any(target_os = "linux", windows)))]
#[tauri::command]
async fn pick_folder() -> Result<Option<String>, String> {
    Err("Folder picker is not available here".into())
}

/// Scales the whole interface of the calling window (1.0 is normal size).
#[tauri::command]
async fn set_zoom(window: tauri::WebviewWindow, factor: f64) -> Result<(), String> {
    window.set_zoom(factor.clamp(0.5, 3.0)).map_err(|e| e.to_string())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Permanently removes notes that have been in `.trash` for more than `days` days.
/// Notes trashed before this was tracked start counting from now. Returns how many were removed.
#[tauri::command]
fn purge_old_trash(days: u64) -> Result<usize, String> {
    let dir = notes_dir()?;
    let trash = dir.join(".trash");
    if !trash.exists() {
        return Ok(0);
    }
    let mut state = load_state(&dir);
    let t = now();
    let mut present = Vec::new();
    let mut removed = 0;
    for entry in fs::read_dir(&trash).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        let at = *state.trashed.entry(id.clone()).or_insert(t);
        if t.saturating_sub(at) > days * 86_400 && fs::remove_file(&path).is_ok() {
            let _ = fs::remove_dir_all(history_dir(&dir, &id));
            removed += 1;
        } else {
            present.push(id);
        }
    }
    state.trashed.retain(|k, _| present.contains(k));
    save_state(&dir, &state)?;
    Ok(removed)
}

#[cfg(not(windows))]
fn autostart_path() -> Result<PathBuf, String> {
    Ok(home()?.join(".config").join("autostart").join("pith.desktop"))
}

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[tauri::command]
fn get_autostart() -> bool {
    #[cfg(windows)]
    {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(RUN_KEY)
            .and_then(|k| k.get_value::<String, _>("Pith"))
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        autostart_path().map(|p| p.exists()).unwrap_or(false)
    }
}

/// Starts Pith (hidden, ready for the quick-capture shortcut) when you log in.
#[tauri::command]
fn set_autostart(on: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
            .map_err(|e| e.to_string())?;
        if !on {
            // Already absent is fine.
            let _ = key.delete_value("Pith");
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_value("Pith", &format!("\"{}\" --background", exe.to_string_lossy()))
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let path = autostart_path()?;
        if !on {
            let _ = fs::remove_file(&path);
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=Pith\nComment=Quick, clean notes\nExec={} --background\nIcon=pith\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exe.to_string_lossy()
        );
        fs::write(path, entry).map_err(|e| e.to_string())
    }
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
    if let Ok(before) = fs::read_to_string(&old) {
        if before != content {
            snapshot(&dir, &id, &before, false);
        }
    }
    fs::write(&old, &content).map_err(|e| e.to_string())?;

    let title = title_from(&content);
    if base_of(&id) == title {
        return Ok(id);
    }
    let new_id = unique_id(&dir, &title);
    let new = note_path(&dir, &new_id)?;
    fs::rename(&old, &new).map_err(|e| e.to_string())?;
    move_history(&dir, &id, &new_id);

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
    if let Some(stem) = target.file_stem().and_then(|s| s.to_str()) {
        state.trashed.insert(stem.to_string(), now());
        move_history(&dir, &id, stem);
    }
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
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(not(windows))]
    let opener = "xdg-open";
    std::process::Command::new(opener)
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Opens the releases page in the browser. The address is fixed on purpose: the interface
/// cannot make this command open anything else.
#[tauri::command]
fn open_releases() -> Result<(), String> {
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(not(windows))]
    let opener = "xdg-open";
    std::process::Command::new(opener)
        .arg("https://github.com/LucaMimmo05/pith/releases/latest")
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn hide_window(window: tauri::Window) {
    let _ = window.hide();
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

fn show_window(app: &tauri::AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn show_quick(app: &tauri::AppHandle) {
    show_window(app, "quick");
    let _ = app.emit_to("quick", "quick-show", ());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The window's app id has to match the .desktop file, or the dock shows a generic gear icon.
    #[cfg(target_os = "linux")]
    {
        gtk::glib::set_prgname(Some("io.github.lucamimmo05.pith"));
        gtk::glib::set_application_name("Pith");
    }
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    builder
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--new") {
                show_quick(app);
            } else if !args.iter().any(|a| a == "--background") {
                show_window(app, "main");
            }
        }))
        .setup(|app| {
            // The tray icon keeps Pith reachable while its windows are hidden.
            let open = MenuItem::with_id(app, "open", "Open Pith", true, None::<&str>)?;
            let quick = MenuItem::with_id(app, "quick", "Quick note", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quick, &quit])?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("Pith")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_window(app, "main"),
                    "quick" => show_quick(app),
                    // The note window saves what is still pending, then quits.
                    "quit" => {
                        let _ = app.emit_to("main", "tray-quit", ());
                    }
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            if let Err(e) = tray.build(app) {
                eprintln!("tray icon unavailable: {e}");
            }

            let args: Vec<String> = std::env::args().collect();
            if args.iter().any(|a| a == "--new") {
                show_quick(app.handle());
            } else if !args.iter().any(|a| a == "--background") {
                show_window(app.handle(), "main");
            }
            Ok(())
        })
        // Closing the window only hides it, so the next shortcut press is instant.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                let _ = window.emit("window-hidden", ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_notes_dir,
            set_notes_dir,
            save_attachment,
            read_attachment,
            export_note,
            export_pdf,
            app_info,
            open_releases,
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
            purge_old_trash,
            list_versions,
            read_version,
            snapshot_note,
            pick_folder,
            set_zoom,
            get_autostart,
            set_autostart,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_and_follows_a_note() {
        let dir = std::env::temp_dir().join(format!("pith-test-{}", now()));
        fs::create_dir_all(&dir).unwrap();
        snapshot(&dir, "A", "first", false);
        snapshot(&dir, "A", "second", false); // too soon, skipped
        assert_eq!(version_times(&dir, "A").len(), 1);
        snapshot(&dir, "A", "second", true); // forced
        assert_eq!(version_times(&dir, "A").len(), 1 + usize::from(now() > version_times(&dir, "A")[0]));
        snapshot(&dir, "A", "   ", true); // blank is ignored
        move_history(&dir, "A", "B");
        assert!(version_times(&dir, "A").is_empty());
        assert!(!version_times(&dir, "B").is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_are_safe_on_every_os() {
        assert_eq!(sanitize_name("a/b\\c:d*e?f\"g<h>i|j"), "abcdefghij");
        assert_eq!(sanitize_name("  .hidden "), "hidden");
        assert_eq!(sanitize_name("Report..."), "Report");
        assert_eq!(sanitize_name("Title. . "), "Title");
        assert_eq!(sanitize_name("tab\there\n"), "tabhere");
        assert_eq!(sanitize_name("???"), "");
        assert_eq!(sanitize_name(&"x".repeat(200)).chars().count(), 60);
        // Names Windows reserves, in any case, with or without an extension.
        for bad in ["CON", "con", "Nul", "aux", "PRN", "COM1", "com9", "LPT1", "lpt9", "con.txt", "NUL.tar.gz"] {
            assert!(sanitize_name(bad).ends_with('_'), "{bad} should be changed");
        }
        for ok in ["CONSOLE", "COM10", "COM0", "LPT", "console.log", "Notes", "my con"] {
            assert_eq!(sanitize_name(ok), ok, "{ok} should be kept");
        }
    }

    #[test]
    fn titles_become_file_names() {
        assert_eq!(title_from("# Hello: world"), "Hello world");
        assert_eq!(title_from("\n\n- [ ] Buy milk?\nmore"), "Buy milk");
        assert_eq!(title_from("# CON"), "CON_");
        assert_eq!(title_from("# ..."), DEFAULT_TITLE);
        assert_eq!(title_from(""), DEFAULT_TITLE);
        assert_eq!(title_from("Ends with dots..."), "Ends with dots");
    }

    #[test]
    fn tilde_expands_with_either_separator() {
        let home = Path::new("/h/me");
        assert_eq!(expand_tilde("~", home), PathBuf::from("/h/me"));
        assert_eq!(expand_tilde("~/Notes", home), PathBuf::from("/h/me/Notes"));
        assert_eq!(expand_tilde("~\\Notes", home), home.join("Notes"));
        assert_eq!(expand_tilde("/abs/Notes", home), PathBuf::from("/abs/Notes"));
        assert_eq!(expand_tilde("~other/x", home), PathBuf::from("~other/x"));
        assert_eq!(expand_tilde(r"C:\Users\you\Notes", home), PathBuf::from(r"C:\Users\you\Notes"));
    }
}

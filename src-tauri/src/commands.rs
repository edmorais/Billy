//! Tauri commands called by the UI.

use crate::db::browse::{self, Document, FolderNode};
use crate::db::libraries::{Library, Root};
use crate::db::missing::{self, MissingFile};
use crate::db::{self, libraries, marks};
use crate::error::{Error, Result};
use crate::fs_guard;
use crate::reader::{self, OpenInfo, Payload, Source};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri_plugin_dialog::DialogExt;
use crate::scan::{self, ScanReport};
use crate::state::AppState;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};

/// Returns the app version from Cargo.toml.
#[tauri::command]
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// App-wide settings, such as the theme, as one JSON object.
#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Result<serde_json::Value> {
    db::settings::get_all(&state.db())
}

#[tauri::command]
pub fn set_setting(state: State<AppState>, key: String, value: serde_json::Value) -> Result<()> {
    db::settings::set(&state.db(), &key, &value)
}

#[tauri::command]
pub fn list_libraries(state: State<AppState>) -> Result<Vec<Library>> {
    libraries::list_libraries(&state.db())
}

#[tauri::command]
pub fn create_library(state: State<AppState>, name: String) -> Result<Library> {
    libraries::create_library(&state.db(), &name)
}

#[tauri::command]
pub fn rename_library(state: State<AppState>, id: i64, name: String) -> Result<Library> {
    libraries::rename_library(&state.db(), id, &name)
}

#[tauri::command]
pub fn delete_library(app: AppHandle, state: State<AppState>, id: i64) -> Result<()> {
    let db = state.db();
    for root in libraries::list_roots(&db, id)? {
        state.watcher.unwatch(root.id);
    }
    libraries::delete_library(&db, id)?;
    spawn_cleanup(app, false);
    Ok(())
}

/// In the background: forgets files that no library uses any more, and deletes their covers.
/// Run after documents leave the library for good. With `repair` (at startup), also queues
/// documents whose cover file has gone missing to have it made again.
pub fn spawn_cleanup(app: AppHandle, repair: bool) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let result = db::open(&state.db_path).and_then(|mut conn| {
            let forgotten = libraries::forget_unused_files(&conn)?;
            let covers = crate::thumbs::remove_covers(&conn, &state.thumbs_dir, &forgotten)?;
            let repaired =
                if repair { crate::thumbs::repair_missing_covers(&mut conn, &state.thumbs_dir, None)? } else { 0 };
            Ok((forgotten.len(), covers, repaired))
        });
        match result {
            Ok((0, 0, 0)) => {}
            Ok((files, covers, repaired)) => {
                eprintln!("cleanup: forgot {files} unused files, deleted {covers} covers, {repaired} covers to make again");
                if repaired > 0 {
                    state.thumbs.wake();
                }
            }
            Err(err) => eprintln!("cleanup failed: {err}"),
        }
    });
}

/// Makes again the covers of these documents whose cover file has gone missing, for example
/// when the UI could not load them. Returns how many were queued.
#[tauri::command]
pub fn repair_covers(state: State<AppState>, file_ids: Vec<i64>) -> Result<usize> {
    let queued = crate::thumbs::repair_missing_covers(&mut state.db(), &state.thumbs_dir, Some(&file_ids))?;
    if queued > 0 {
        state.thumbs.prioritize(&file_ids);
        state.thumbs.wake();
    }
    Ok(queued)
}

/// Makes the covers of every document in a library again. Returns how many were queued.
#[tauri::command]
pub fn rebuild_covers(state: State<AppState>, library_id: i64) -> Result<usize> {
    let queued = crate::thumbs::rebuild_covers(&state.db(), library_id)?;
    state.thumbs.wake();
    Ok(queued)
}

#[tauri::command]
pub fn save_view_settings(state: State<AppState>, id: i64, settings: serde_json::Value) -> Result<()> {
    libraries::save_view_settings(&state.db(), id, &settings)
}

#[tauri::command]
pub fn folder_tree(state: State<AppState>, library_id: i64) -> Result<Vec<FolderNode>> {
    browse::folder_tree(&state.db(), library_id)
}

#[tauri::command]
pub fn list_documents(
    state: State<AppState>,
    library_id: i64,
    folder_id: Option<i64>,
    recursive: bool,
    favorites_only: bool,
    include_missing: bool,
) -> Result<Vec<Document>> {
    browse::list_documents_with(&state.db(), library_id, folder_id, recursive, favorites_only, include_missing)
}

/// Everything the reader needs before opening a document.
#[tauri::command]
pub fn open_document(state: State<AppState>, file_id: i64) -> Result<OpenInfo> {
    let conn = state.db();
    let info = reader::open_info(&conn, file_id)?;
    if crate::db::settings::history_enabled(&conn)? {
        reader::record_opened(&conn, file_id)?;
    }
    Ok(info)
}

/// The most recently opened documents, newest first: in one library, or in all of them
/// (preferring entries of `prefer_library`, the one that is open).
#[tauri::command]
pub fn list_history(
    state: State<AppState>,
    library_id: Option<i64>,
    limit: i64,
    prefer_library: Option<i64>,
) -> Result<Vec<Document>> {
    browse::list_history(&state.db(), library_id, limit, prefer_library)
}

/// Forgets which documents were opened, and when.
#[tauri::command]
pub fn clear_history(state: State<AppState>) -> Result<()> {
    reader::clear_history(&state.db())
}

/// A slice of a document's bytes, sent as raw binary.
#[tauri::command]
pub fn read_pdf(state: State<AppState>, file_id: i64, source: String, start: u64, length: u64) -> Result<Response> {
    let bytes = reader::read_range(&state.db(), file_id, Source::parse(&source)?, start, length)?;
    Ok(Response::new(bytes))
}

#[tauri::command]
pub fn set_last_page(state: State<AppState>, file_id: i64, page: i64) -> Result<()> {
    reader::set_last_page(&state.db(), file_id, page)
}

fn raw_body<'a>(request: &'a Request<'_>) -> Result<&'a [u8]> {
    match request.body() {
        InvokeBody::Raw(bytes) => Ok(bytes),
        _ => Err(Error::msg("expected the document's bytes")),
    }
}

fn header<'a>(request: &'a Request<'_>, name: &str) -> Result<&'a str> {
    request
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| Error::msg(format!("missing {name}")))
}

fn file_id_header(request: &Request<'_>) -> Result<i64> {
    header(request, "file-id")?.parse().map_err(|_| Error::msg("bad file-id"))
}

/// Reads a saved document from the request: either the whole document, or (header
/// `mode: append`) the bytes PDF.js appended to the version that was open.
fn payload(request: &Request<'_>) -> Result<Payload> {
    let body = raw_body(request)?;
    if header(request, "mode").unwrap_or("full") != "append" {
        return Ok(Payload::Full(body.to_vec()));
    }
    let number = |name: &str| -> Result<u64> {
        header(request, name)?.parse().map_err(|_| Error::msg(format!("bad {name}")))
    };
    let probe_len = number("probe-length")? as usize;
    if probe_len > body.len() {
        return Err(Error::msg("bad probe-length"));
    }
    Ok(Payload::Append {
        source: Source::parse(header(request, "source")?)?,
        base_len: number("base-length")?,
        probe: body[..probe_len].to_vec(),
        tail: body[probe_len..].to_vec(),
    })
}

/// Saves the document as its annotated copy in Billy's data folder.
#[tauri::command]
pub fn save_annotations(state: State<AppState>, request: Request<'_>) -> Result<()> {
    let file_id = file_id_header(&request)?;
    let from_original = header(&request, "source")? == "original";
    reader::save_annotated(&state.db(), &state.dirs(), file_id, &payload(&request)?, from_original)
}

/// Writes the document into the original file. The UI asks the user to confirm first.
#[tauri::command]
pub fn save_to_original(state: State<AppState>, request: Request<'_>) -> Result<()> {
    let file_id = file_id_header(&request)?;
    reader::save_to_original(&state.db(), &state.dirs(), file_id, &payload(&request)?)?;
    state.thumbs.wake();
    Ok(())
}

/// Asks where to save an annotated copy, then writes it there. Returns the chosen path, or
/// nothing if the user cancelled. The path comes from the Windows save dialog, never the UI.
#[tauri::command]
pub async fn export_copy(app: AppHandle, request: Request<'_>) -> Result<Option<String>> {
    let file_id = file_id_header(&request)?;
    let payload = payload(&request)?;
    export_payload(&app, file_id, payload)
}

/// Exports the saved annotated copy of a document, from the library's right-click menu.
#[tauri::command]
pub async fn export_saved_copy(app: AppHandle, file_id: i64) -> Result<Option<String>> {
    let size = reader::open_info(&app.state::<AppState>().db(), file_id)?
        .annotated_size
        .ok_or_else(|| Error::msg("This document has no annotated copy."))?;
    // The whole copy, streamed from disk.
    let payload = Payload::Append { source: Source::Annotated, base_len: size as u64, probe: Vec::new(), tail: Vec::new() };
    export_payload(&app, file_id, payload)
}

fn export_payload(app: &AppHandle, file_id: i64, payload: Payload) -> Result<Option<String>> {
    let original = marks::file_path(&app.state::<AppState>().db(), file_id)?;
    let stem = original.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "document".into());
    let picked = app
        .dialog()
        .file()
        .set_title("Export annotated copy")
        .set_file_name(format!("{stem} (annotated).pdf"))
        .add_filter("PDF document", &["pdf"])
        .blocking_save_file();
    let Some(picked) = picked else { return Ok(None) };
    let path = picked.into_path().map_err(|e| Error::msg(e.to_string()))?;
    reader::export(&app.state::<AppState>().db(), file_id, &payload, &path)?;
    Ok(Some(path.to_string_lossy().to_string()))
}

/// Deletes a document's annotated copy from Billy's data folder.
#[tauri::command]
pub fn discard_annotations(state: State<AppState>, file_id: i64) -> Result<()> {
    reader::discard_annotated(&state.db(), &state.dirs(), file_id)
}

/// Syncs one root folder now, in the background.
#[tauri::command]
pub fn sync_root(app: AppHandle, root_id: i64) {
    spawn_scan(app, root_id);
}

/// Syncs every folder of a library now, in the background.
#[tauri::command]
pub fn sync_library(app: AppHandle, state: State<AppState>, library_id: i64) -> Result<()> {
    let roots = libraries::list_roots(&state.db(), library_id)?;
    for root in roots {
        spawn_scan(app.clone(), root.id);
    }
    Ok(())
}

/// Turns Auto-sync on or off for a root folder. Turning it on also syncs the folder now.
#[tauri::command]
pub fn set_auto_sync(app: AppHandle, state: State<AppState>, root_id: i64, on: bool) -> Result<Root> {
    let root = libraries::set_auto_sync(&state.db(), root_id, on)?;
    if on {
        if let Err(err) = state.watcher.watch(root.id, &PathBuf::from(&root.path)) {
            // The folder may be offline; the startup check will try again next time.
            eprintln!("could not watch {}: {err}", root.path);
        }
        spawn_scan(app, root.id);
    } else {
        state.watcher.unwatch(root.id);
    }
    Ok(root)
}

#[tauri::command]
pub fn list_missing(state: State<AppState>, library_id: i64) -> Result<Vec<MissingFile>> {
    missing::list_missing(&state.db(), library_id)
}

/// Forgets missing files in a library, after the user confirmed it, and deletes their
/// saved annotations from Billy's data folders.
#[tauri::command]
pub fn clean_up_missing(app: AppHandle, state: State<AppState>, library_id: i64, file_ids: Vec<i64>) -> Result<()> {
    let copies = missing::clean_up(&mut state.db(), library_id, &file_ids)?;
    let dirs = state.dirs();
    for copy in copies {
        // Only ever delete inside Billy's own data folders.
        if dirs.owns(&copy) {
            let _ = std::fs::remove_file(copy);
        }
    }
    spawn_cleanup(app, false);
    Ok(())
}

#[tauri::command]
pub fn set_favorite(state: State<AppState>, library_id: i64, file_ids: Vec<i64>, favorite: bool) -> Result<()> {
    marks::set_favorite(&mut state.db(), library_id, &file_ids, favorite)
}

#[tauri::command]
pub fn set_read(state: State<AppState>, library_id: i64, file_ids: Vec<i64>, read: bool) -> Result<()> {
    marks::set_read(&mut state.db(), library_id, &file_ids, read)
}

/// Opens a document in the default PDF app. The UI passes an id, never a path, so it can only
/// open documents that Billy knows.
#[tauri::command]
pub fn open_with_default_app(state: State<AppState>, file_id: i64) -> Result<()> {
    let path = marks::file_path(&state.db(), file_id)?;
    tauri_plugin_opener::open_path(&path, None::<&str>)
        .map_err(|e| Error::msg(format!("Windows could not open {}: {e}", path.display())))
}

/// Opens File Explorer with the document selected.
#[tauri::command]
pub fn show_in_folder(state: State<AppState>, file_id: i64) -> Result<()> {
    let path = marks::file_path(&state.db(), file_id)?;
    tauri_plugin_opener::reveal_item_in_dir(&path)
        .map_err(|e| Error::msg(format!("Could not show {}: {e}", path.display())))
}

/// Opens a library folder in File Explorer.
#[tauri::command]
pub fn open_folder(state: State<AppState>, folder_id: i64) -> Result<()> {
    let path = marks::folder_path(&state.db(), folder_id)?;
    tauri_plugin_opener::open_path(&path, None::<&str>)
        .map_err(|e| Error::msg(format!("Could not open {}: {e}", path.display())))
}

#[tauri::command]
pub fn list_roots(state: State<AppState>, library_id: i64) -> Result<Vec<Root>> {
    libraries::list_roots(&state.db(), library_id)
}

/// Makes these documents' thumbnails next, for example because they are on screen.
#[tauri::command]
pub fn prioritize_thumbs(state: State<AppState>, file_ids: Vec<i64>) {
    state.thumbs.prioritize(&file_ids);
}

/// Number of documents still waiting for a thumbnail.
#[tauri::command]
pub fn thumbs_remaining(state: State<AppState>) -> Result<i64> {
    crate::thumbs::remaining(&state.db())
}

/// Returns the ids of roots that are being scanned right now.
#[tauri::command]
pub fn scanning_roots(state: State<AppState>) -> Vec<i64> {
    state.scanning.lock().unwrap().iter().copied().collect()
}

/// Adds a folder to a library and starts its first scan in the background.
#[tauri::command]
pub fn add_root(app: AppHandle, state: State<AppState>, library_id: i64, path: String) -> Result<Root> {
    let canonical = fs_guard::canonical_dir(&PathBuf::from(&path))
        .map_err(|e| Error::msg(format!("Billy can't open that folder: {e}")))?;
    let root = libraries::insert_root(&state.db(), library_id, &canonical.to_string_lossy())?;
    spawn_scan(app, root.id);
    Ok(root)
}

/// The path of a document Billy may change on the user's request: a known file, on disk, inside
/// one of the libraries' folders.
fn changeable_path(conn: &rusqlite::Connection, file_id: i64) -> Result<PathBuf> {
    let path: String = conn
        .query_row("SELECT path FROM files WHERE id = ?1", [file_id], |r| r.get(0))
        .map_err(|_| Error::msg("Billy no longer knows this document."))?;
    let mut stmt = conn.prepare("SELECT path FROM roots")?;
    let inside = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .filter_map(|r| r.ok())
        .any(|root| libraries::is_inside(&path, &root));
    if !inside {
        return Err(Error::msg("This document is not in any of your libraries' folders."));
    }
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(Error::msg("This file is no longer on disk."));
    }
    Ok(path)
}

/// Renames a document's file, in its folder. Returns its new path.
#[tauri::command]
pub fn rename_document(state: State<AppState>, file_id: i64, new_name: String) -> Result<String> {
    let name = fs_guard::clean_pdf_name(&new_name).map_err(Error::msg)?;
    let conn = state.db();
    let path = changeable_path(&conn, file_id)?;
    let target = path.with_file_name(&name);
    let same_file = target.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase();
    if target.exists() && !same_file {
        return Err(Error::msg(format!("A file named “{name}” is already in this folder.")));
    }
    // Check before renaming: the record must be able to follow the file.
    missing::rename_path(&conn, file_id, &target.to_string_lossy())?;
    match fs_guard::rename_file(&path, &name) {
        Ok(renamed) => Ok(renamed.to_string_lossy().into_owned()),
        Err(err) => {
            let _ = missing::rename_path(&conn, file_id, &path.to_string_lossy());
            Err(Error::msg(format!("Billy could not rename the file: {err}")))
        }
    }
}

/// Moves a document's file to the Recycle Bin, and forgets it in every library.
#[tauri::command]
pub fn delete_document(state: State<AppState>, file_id: i64) -> Result<()> {
    let path = changeable_path(&state.db(), file_id)?;
    fs_guard::move_to_recycle_bin(&path).map_err(|e| Error::msg(format!("Billy could not move the file to the Recycle Bin: {e}")))?;
    let (copies, fingerprint) = missing::forget_file(&mut state.db(), file_id)?;
    let dirs = state.dirs();
    for copy in copies {
        // Only ever delete inside Billy's own data folders.
        if dirs.owns(&copy) {
            let _ = std::fs::remove_file(copy);
        }
    }
    if let Some(fp) = fingerprint {
        let _ = crate::thumbs::remove_covers(&state.db(), &state.thumbs_dir, &[fp]);
    }
    Ok(())
}

/// Subfolders the library leaves out when it scans.
#[tauri::command]
pub fn list_ignored(state: State<AppState>, library_id: i64) -> Result<Vec<String>> {
    libraries::list_ignored(&state.db(), library_id)
}

/// Leaves a subfolder out of a library, and syncs the folders that hold it so its documents
/// leave the library. Their favorites and read status are kept, in case it comes back.
#[tauri::command]
pub fn ignore_folder(app: AppHandle, state: State<AppState>, library_id: i64, path: String) -> Result<Vec<String>> {
    let path = fs_guard::canonical_dir(&PathBuf::from(&path)).map(|p| p.to_string_lossy().into_owned()).unwrap_or(path);
    let holders = libraries::ignore_folder(&state.db(), library_id, &path)?;
    for root_id in holders {
        spawn_scan(app.clone(), root_id);
    }
    libraries::list_ignored(&state.db(), library_id)
}

/// Stops ignoring a subfolder, and syncs the folders that hold it so its documents come back.
#[tauri::command]
pub fn unignore_folder(app: AppHandle, state: State<AppState>, library_id: i64, path: String) -> Result<Vec<String>> {
    let holders = libraries::unignore_folder(&state.db(), library_id, &path)?;
    for root_id in holders {
        spawn_scan(app.clone(), root_id);
    }
    libraries::list_ignored(&state.db(), library_id)
}

/// Removes a folder from a library. With `purge`, also deletes favorites and read status for
/// documents that are no longer in the library.
#[tauri::command]
pub async fn remove_root(app: AppHandle, root_id: i64, purge: bool) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || -> Result<()> {
        let state = app.state::<AppState>();
        state.watcher.unwatch(root_id);
        let removed = libraries::remove_root(&state.db(), root_id)?;
        // Overlapping roots may have shared documents with the removed one, so scan them
        // again before deciding which documents left the library.
        let mut conn = db::open(&state.db_path)?;
        for other in removed.overlapping_roots {
            scan::scan_root(&mut conn, other, &mut |_| {})?;
        }
        if purge {
            libraries::purge_orphan_state(&conn, removed.library_id)?;
        }
        spawn_cleanup(app.clone(), false);
        Ok(())
    })
    .await
    .map_err(|e| Error::msg(e.to_string()))?
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanFinished {
    root_id: i64,
    report: Option<ScanReport>,
    error: Option<String>,
}

/// Scans (syncs) a root on a background thread. Emits `scan-progress` while it runs and
/// `scan-finished` at the end. If the root is already being scanned, it is scanned again
/// when the current scan ends, so changes made meanwhile are not missed.
pub fn spawn_scan(app: AppHandle, root_id: i64) {
    let state = app.state::<AppState>();
    if !state.scanning.lock().unwrap().insert(root_id) {
        state.rescan.lock().unwrap().insert(root_id);
        return;
    }
    let db_path = state.db_path.clone();
    std::thread::spawn(move || {
        let result = db::open(&db_path).and_then(|mut conn| {
            scan::scan_root(&mut conn, root_id, &mut |p| {
                let _ = app.emit("scan-progress", p);
                // Start on thumbnails for the files found so far.
                app.state::<AppState>().thumbs.wake();
            })
        });
        let state = app.state::<AppState>();
        state.scanning.lock().unwrap().remove(&root_id);
        state.thumbs.wake();
        let payload = match result {
            Ok(report) => ScanFinished { root_id, report: Some(report), error: None },
            Err(err) => ScanFinished { root_id, report: None, error: Some(err.to_string()) },
        };
        let _ = app.emit("scan-finished", payload);
        if state.rescan.lock().unwrap().remove(&root_id) {
            spawn_scan(app.clone(), root_id);
        }
    });
}

/// At startup: checks which root folders are available, then syncs and watches the ones with
/// Auto-sync turned on.
pub fn start_auto_sync(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let roots = (|| -> Result<Vec<Root>> {
            let conn = db::open(&state.db_path)?;
            scan::refresh_root_status(&conn)?;
            libraries::auto_sync_roots(&conn)
        })();
        let Ok(roots) = roots else { return };
        for root in roots {
            if state.watcher.watch(root.id, &PathBuf::from(&root.path)).is_err() {
                continue; // Offline; it stays as it was.
            }
            spawn_scan(app.clone(), root.id);
        }
    });
}

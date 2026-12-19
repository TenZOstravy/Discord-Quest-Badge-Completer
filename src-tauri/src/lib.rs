// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use std::env;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{path::BaseDirectory, AppHandle, Emitter, Listener, Manager};

mod rpc;
mod runner;

// Global static instance of the Discord client
static DISCORD_CLIENT: OnceCell<Mutex<Option<rpc::Client>>> = OnceCell::new();

static RUN_ALL_ACTIVE: AtomicBool = AtomicBool::new(false);
static RUN_ALL_CANCELLED: AtomicBool = AtomicBool::new(false);

/// Resets `RUN_ALL_ACTIVE` even if the run-all command exits early (error, panic, abort, ...).
struct RunAllGuard;

impl Drop for RunAllGuard {
    fn drop(&mut self) {
        RUN_ALL_ACTIVE.store(false, Ordering::SeqCst);
    }
}

fn get_discord_client() -> &'static Mutex<Option<rpc::Client>> {
    DISCORD_CLIENT.get_or_init(|| Mutex::new(None))
}

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

fn exe_directory() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

fn is_single_file_name(name: &str) -> bool {
    let mut components = Path::new(name).components();
    let single = matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none();
    single && name != "." && name != ".."
}

fn build_game_folder(app_id: &str, path: &str) -> Result<PathBuf, String> {
    if app_id.is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("Invalid app ID: {}", app_id));
    }

    let normalized_path = Path::new(path);
    // Allow only relative paths without ".." or root/prefix components
    if !normalized_path
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(format!("Invalid game path: {}", path));
    }

    Ok(exe_directory()
        .join("games")
        .join(app_id)
        .join(normalized_path))
}

/// Finds the dummy runner template (`src-win.exe`).
///
/// Tauri resolves resources differently depending on the build layout, Cargo version and
/// whether the app runs from a dev checkout or from an installed build, so check all known
/// locations instead of relying on a single path.
fn resolve_runner_template(handle: &AppHandle) -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(path) = handle
        .path()
        .resolve("data/src-win.exe", BaseDirectory::Resource)
    {
        candidates.push(path);
    }

    let exe_dir = exe_directory();
    candidates.push(exe_dir.join("data").join("src-win.exe"));
    candidates.push(exe_dir.join("resources").join("src-win.exe"));
    // `tauri-build` may place bundled resources under `<profile>/build/data`
    candidates.push(exe_dir.join("build").join("data").join("src-win.exe"));

    // Development checkout: walk up looking for `src-tauri/resources/src-win.exe`
    let mut ancestor = exe_dir.as_path();
    for _ in 0..6 {
        match ancestor.parent() {
            Some(parent) => {
                ancestor = parent;
                candidates.push(ancestor.join("resources").join("src-win.exe"));
                candidates.push(ancestor.join("data").join("src-win.exe"));
            }
            None => break,
        }
    }

    if let Some(found) = candidates.iter().find(|candidate| candidate.exists()) {
        return Ok(found.clone());
    }

    Err(format!(
        "Dummy runner template (src-win.exe) not found. Checked: {}",
        candidates
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// Copies the dummy runner executable (`src-win.exe`) into
/// `<app dir>/games/<app_id>/<path>/<executable_name>` and returns the created executable path.
fn install_fake_game(
    handle: &AppHandle,
    app_id: &str,
    path: &str,
    executable_name: &str,
) -> Result<PathBuf, String> {
    if !is_single_file_name(executable_name) {
        return Err(format!("Invalid executable name: {}", executable_name));
    }

    let game_folder_path = build_game_folder(app_id, path)?;

    let resource_path = resolve_runner_template(handle)?;

    println!("Creating dummy game executable from: {:?}", resource_path);
    std::fs::create_dir_all(&game_folder_path)
        .map_err(|e| format!("Failed to create game folder: {}", e))?;

    let target_executable_path = game_folder_path.join(executable_name);
    std::fs::copy(&resource_path, &target_executable_path)
        .map_err(|e| format!("Failed to copy dummy executable: {}", e))?;

    Ok(target_executable_path)
}

fn spawn_game_process(
    name: &str,
    working_dir: &Path,
    executable_path: &Path,
    extra_args: &[String],
) -> Result<std::process::Child, String> {
    let mut command = std::process::Command::new(executable_path);
    command
        .args(["--title", name])
        .args(extra_args)
        .current_dir(working_dir);
    command
        .spawn()
        .map_err(|e| format!("Failed to start process: {}", e))
}

#[tauri::command(rename_all = "snake_case")]
async fn create_fake_game(
    handle: AppHandle,
    path: String,
    executable_name: String,
    path_len: i64,
    app_id: String,
) -> Result<String, String> {
    let _ = path_len;
    let target_executable_path = install_fake_game(&handle, &app_id, &path, &executable_name)?;
    Ok(format!(
        "Dummy executable copied to: {:?}",
        target_executable_path
    ))
}

#[tauri::command(rename_all = "snake_case")]
async fn run_background_process(
    name: String,
    path: String,
    executable_name: String,
    path_len: i64,
    app_id: String,
) -> Result<String, String> {
    let _ = path_len;
    if !is_single_file_name(&executable_name) {
        return Err(format!("Invalid executable name: {}", executable_name));
    }

    let game_folder_path = build_game_folder(&app_id, &path)?;
    let executable_path = game_folder_path.join(&executable_name);
    spawn_game_process(&name, &game_folder_path, &executable_path, &[])?;
    Ok("Process started successfully".to_string())
}

#[derive(Debug, Clone, Deserialize)]
struct RunAllGameSpec {
    uid: String,
    app_id: String,
    name: String,
    path: String,
    executable_name: String,
}

#[derive(Debug, Clone, Serialize)]
struct RunAllProgress {
    uid: String,
    app_id: String,
    name: String,
    /// 1-based position of the game in the sequence.
    index: usize,
    total: usize,
    completed: usize,
    errors: usize,
    cancelled: bool,
    /// One of: `starting`, `running`, `done`, `error`, `cancelled`, `finished`.
    state: String,
    message: Option<String>,
}

fn emit_run_all_progress(handle: &AppHandle, progress: RunAllProgress) {
    if let Err(e) = handle.emit("run_all_progress", progress) {
        eprintln!("Failed to emit run_all_progress event: {}", e);
    }
}

/// Runs every game in the given order:
/// prepare dummy executable -> start it -> wait `delay_ms` -> close it -> next game.
/// Emits `run_all_progress` events for each step.
#[tauri::command(rename_all = "snake_case")]
async fn run_all_games(
    handle: AppHandle,
    games: Vec<RunAllGameSpec>,
    delay_ms: u64,
) -> Result<(), String> {
    if RUN_ALL_ACTIVE.swap(true, Ordering::SeqCst) {
        return Err("A Run All session is already in progress.".to_string());
    }
    let _guard = RunAllGuard;
    RUN_ALL_CANCELLED.store(false, Ordering::SeqCst);

    let total = games.len();
    let mut completed: usize = 0;
    let mut errors: usize = 0;
    let mut was_cancelled = false;

    for (i, game) in games.iter().enumerate() {
        if RUN_ALL_CANCELLED.load(Ordering::SeqCst) {
            was_cancelled = true;
            break;
        }

        let position = i + 1;

        emit_run_all_progress(
            &handle,
            RunAllProgress {
                uid: game.uid.clone(),
                app_id: game.app_id.clone(),
                name: game.name.clone(),
                index: position,
                total,
                completed,
                errors,
                cancelled: false,
                state: "starting".to_string(),
                message: None,
            },
        );

        let executable_path =
            match install_fake_game(&handle, &game.app_id, &game.path, &game.executable_name) {
                Ok(path) => path,
                Err(e) => {
                    println!("Failed to prepare game '{}': {}", game.name, e);
                    completed += 1;
                    errors += 1;
                    emit_run_all_progress(
                        &handle,
                        RunAllProgress {
                            uid: game.uid.clone(),
                            app_id: game.app_id.clone(),
                            name: game.name.clone(),
                            index: position,
                            total,
                            completed,
                            errors,
                            cancelled: false,
                            state: "error".to_string(),
                            message: Some(e),
                        },
                    );
                    continue;
                }
            };

        let working_dir = executable_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();

        // Progress info for the dummy runner window:
        // `position` games have been opened (including this one), and the estimated remaining
        // time is the wait for this game plus every remaining game.
        let remaining_ms = (total.saturating_sub(i)) as u64 * delay_ms;
        let progress_args = vec![
            "--opened".to_string(),
            position.to_string(),
            "--total".to_string(),
            total.to_string(),
            "--remaining-ms".to_string(),
            remaining_ms.to_string(),
            "--wait-ms".to_string(),
            delay_ms.to_string(),
        ];

        let mut child = match spawn_game_process(&game.name, &working_dir, &executable_path, &progress_args) {
            Ok(child) => child,
            Err(e) => {
                println!("Failed to start game '{}': {}", game.name, e);
                completed += 1;
                errors += 1;
                emit_run_all_progress(
                    &handle,
                    RunAllProgress {
                        uid: game.uid.clone(),
                        app_id: game.app_id.clone(),
                        name: game.name.clone(),
                        index: position,
                        total,
                        completed,
                        errors,
                        cancelled: false,
                        state: "error".to_string(),
                        message: Some(e),
                    },
                );
                continue;
            }
        };

        emit_run_all_progress(
            &handle,
            RunAllProgress {
                uid: game.uid.clone(),
                app_id: game.app_id.clone(),
                name: game.name.clone(),
                index: position,
                total,
                completed,
                errors,
                cancelled: false,
                state: "running".to_string(),
                message: Some(format!("PID {}", child.id())),
            },
        );

        let mut waited: u64 = 0;
        let mut exited_early = false;
        let mut cancelled_during_wait = false;

        while waited < delay_ms {
            if RUN_ALL_CANCELLED.load(Ordering::SeqCst) {
                cancelled_during_wait = true;
                break;
            }

            let step = (delay_ms - waited).min(100);
            tokio::time::sleep(Duration::from_millis(step)).await;
            waited += step;

            if let Ok(Some(_)) = child.try_wait() {
                exited_early = true;
                break;
            }
        }

        // Always make sure the dummy process is closed before starting the next game.
        if !exited_early {
            match child.try_wait() {
                Ok(Some(_)) => {}
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }

        if cancelled_during_wait {
            was_cancelled = true;
            emit_run_all_progress(
                &handle,
                RunAllProgress {
                    uid: game.uid.clone(),
                    app_id: game.app_id.clone(),
                    name: game.name.clone(),
                    index: position,
                    total,
                    completed,
                    errors,
                    cancelled: true,
                    state: "cancelled".to_string(),
                    message: Some("Stopped by user".to_string()),
                },
            );
            break;
        }

        completed += 1;
        emit_run_all_progress(
            &handle,
            RunAllProgress {
                uid: game.uid.clone(),
                app_id: game.app_id.clone(),
                name: game.name.clone(),
                index: position,
                total,
                completed,
                errors,
                cancelled: false,
                state: "done".to_string(),
                message: if exited_early {
                    Some("Process exited early".to_string())
                } else {
                    None
                },
            },
        );
    }

    let message = if was_cancelled {
        format!("Run cancelled after {}/{} games.", completed, total)
    } else if errors > 0 {
        format!("Finished {}/{} games ({} failed).", completed, total, errors)
    } else {
        format!("Finished all {}/{} games.", completed, total)
    };

    println!("Run All finished: {}", message);

    emit_run_all_progress(
        &handle,
        RunAllProgress {
            uid: String::new(),
            app_id: String::new(),
            name: String::new(),
            index: total,
            total,
            completed,
            errors,
            cancelled: was_cancelled,
            state: "finished".to_string(),
            message: Some(message),
        },
    );

    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
fn cancel_run_all() -> bool {
    RUN_ALL_CANCELLED.store(true, Ordering::SeqCst);
    RUN_ALL_ACTIVE.load(Ordering::SeqCst)
}

#[tauri::command(rename_all = "snake_case")]
async fn stop_process(exec_name: String) -> Result<(), String> {
    // Stop the process using taskkill command
    let output = std::process::Command::new("taskkill")
        .arg("/F")
        .arg("/IM")
        .arg(exec_name)
        .output()
        .map_err(|e| format!("Failed to execute taskkill: {}", e))?;

    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Failed to stop process: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// Usage: Calling from JS:
/// ```javascript
/// await invoke('connect_to_discord_rpc_3', json, 'connect' | 'disconnect');
#[tauri::command(rename_all = "snake_case")]
fn connect_to_discord_rpc_3(handle: AppHandle, activity_json: String, action: String) {
    let app = handle.clone();

    let event_connecting = "client_connecting";
    let event_connected = "client_connected";
    let event_disconnect = "event_disconnect";
    let event_connect = "event_connect";

    let activity = runner::parse_activity_json(&activity_json).unwrap();

    let connecting_payload = serde_json::json!({
        "app_id": activity.app_id,
    });

    let client_option = {
        let mut client_guard = get_discord_client().lock().unwrap();
        // Take the client out, leaving None in its place
        client_guard.take()
        // MutexGuard is dropped here at the end of scope
    };

    let task = tauri::async_runtime::spawn(async move {
        handle
            .emit(event_connecting, connecting_payload)
            .unwrap_or_else(|e| eprintln!("Failed to emit event: {}", e));

        let client = runner::set_activity(activity_json)
            .await
            .map_err(|e| {
                println!("Failed to set activity: {}", e);
            })
            .unwrap();

        let connected_payload = serde_json::json!({
            "app_id": activity.app_id,
        });

        {
            let mut client_guard = get_discord_client().lock().unwrap();
            *client_guard = Some(client);
        }

        handle
            .emit(event_connected, connected_payload)
            .unwrap_or_else(|e| {
                eprintln!("Failed to emit event: {}", e);
            });

        handle.listen(event_disconnect, move |_| {
            println!("Disconnecting from Discord RPC inner");
            let disconnect_task = tauri::async_runtime::spawn(async move {
                let client_option = {
                    let mut client_guard = get_discord_client().lock().unwrap();
                    // Take the client out, leaving None in its place
                    client_guard.take()
                    // MutexGuard is dropped here at the end of scope
                };
                if let Some(client) = client_option {
                    client.discord.disconnect().await;
                    println!("Disconnected from Discord RPC inner");
                }
            });
            // disconnect_task.abort();
        });
    });

    app.listen(event_disconnect, move |_| {
        println!("Disconnecting from Discord RPC...");
        task.abort();
    });
}

#[tauri::command(rename_all = "snake_case")]
async fn fetch_gamelist_gh_mirror() -> tauri::ipc::Response {
    let res = tauri_plugin_http::reqwest::get("https://markterence.github.io/discord-quest-completer/detectable.json").await;
    tauri::ipc::Response::new(res.unwrap().text().await.unwrap())
}

#[tauri::command(rename_all = "snake_case")]
async fn fetch_gamelist_from_discord() -> tauri::ipc::Response {
    let res = tauri_plugin_http::reqwest::get("https://discord.com/api/applications/detectable").await;
    tauri::ipc::Response::new(res.unwrap().text().await.unwrap())
}


#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            greet,
            create_fake_game,
            stop_process,
            connect_to_discord_rpc_3,
            run_background_process,
            run_all_games,
            cancel_run_all,
            fetch_gamelist_gh_mirror,
            fetch_gamelist_from_discord
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

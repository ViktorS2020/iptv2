#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;
use tauri::Emitter;

mod backup;
mod manager;
mod server;

use std::sync::RwLock;
use crate::server::SharedState;
use tauri_plugin_store::StoreExt;


#[tauri::command]
async fn load_playlist(app: tauri::AppHandle, url: String) -> Result<Vec<server::Channel>, String> {
    let content = if let Some(path) = url.strip_prefix("file://") {
        std::fs::read_to_string(path).map_err(|e| format!("Помилка читання файлу: {}", e))?
    } else {
        reqwest::get(&url).await.map_err(|e| format!("Помилка мережі: {}", e))?
            .text().await.map_err(|e| format!("Помилка читання: {}", e))?
    };
    let channels = server::parse_m3u(&content);
    let store = app.store("settings.json").map_err(|e| e.to_string())?;
    store.set("channels", serde_json::to_value(&channels).map_err(|e| e.to_string())?);
    store.set("playlist_url", url);
    store.save().map_err(|e| e.to_string())?;
    Ok(channels)
}

#[tauri::command]
fn get_channels(app: tauri::AppHandle) -> Result<Vec<server::Channel>, String> {
    let store = app.store("settings.json").map_err(|e| e.to_string())?;
    Ok(store.get("channels").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
}

#[tauri::command]
async fn load_epg(app: tauri::AppHandle, url: String) -> Result<serde_json::Value, String> {
    let xml = server::load_xmltv_from_source(&url).await?;
    let parsed = server::parse_xmltv(&xml);
    let channels = parsed.len();
    let programmes: usize = parsed.values().map(|v| v.len()).sum();
    let store = app.store("settings.json").map_err(|e| e.to_string())?;
    store.set("epg_source", url);
    store.save().map_err(|e| e.to_string())?;
    Ok(serde_json::json!({ "channels": channels, "programmes": programmes }))
}

#[tauri::command]
fn system_power(action: String, pin: String) -> Result<String, String> {
    if !server::pin_ok(Some(&pin)) { return Err("FORBIDDEN".into()); }
    match action.as_str() {
        "shutdown" => server::run_power_cmd("poweroff"),
        "reboot" => server::run_power_cmd("reboot"),
        _ => return Err("BAD_ACTION".into()),
    }
    Ok("OK".into())
}

#[tauri::command]
fn set_volume(percent: u32) -> Result<(), String> {
    let v = format!("{}%", percent.min(150));
    std::process::Command::new("pactl")
        .args(["set-sink-volume", "@DEFAULT_SINK@", &v])
        .status().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_volume() -> Result<u32, String> {
    let out = std::process::Command::new("pactl")
        .args(["get-sink-volume", "@DEFAULT_SINK@"])
        .output().map_err(|e| e.to_string())?;
    let txt = String::from_utf8_lossy(&out.stdout).to_string();
    txt.split_whitespace()
        .find(|t| t.ends_with('%'))
        .and_then(|t| t.trim_end_matches('%').parse::<u32>().ok())
        .ok_or_else(|| "VOLUME_PARSE_ERR".to_string())
}

#[tauri::command]
fn set_current_channel(url: String, state: tauri::State<SharedState>) {
    let mut current = state.write().unwrap();
    *current = url.clone();
    println!("▶️ Поточний канал оновлено для трансляції: {}", url);
}

#[tauri::command]
fn save_last_channel(_app: tauri::AppHandle, url: String, name: String) -> Result<(), String> {
    let path = crate::backup::state_file();
    let mut state: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    state["last_channel_url"] = serde_json::json!(url);
    state["last_channel_name"] = serde_json::json!(name);
    if let Some(pl) = state.get("playlist_url").cloned() {
        state["playlist_url"] = pl;
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;

    if let Ok(json) = serde_json::to_string_pretty(&state) {
        let _ = crate::backup::make_backup(&json);
    }

    Ok(())
}

#[tauri::command]
fn save_playlist_url(_app: tauri::AppHandle, url: String) -> Result<(), String> {
    let path = crate::backup::state_file();
    let mut state: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    state["playlist_url"] = serde_json::json!(url);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_playlist_url(_app: tauri::AppHandle) -> Result<Option<String>, String> {
    let path = crate::backup::state_file();
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return Ok(None),
    };
    let v: serde_json::Value = serde_json::from_str(&content).map_err(|e| e.to_string())?;
    Ok(v.get("playlist_url").and_then(|x| x.as_str()).map(|s| s.to_string()))
}


#[tauri::command]
async fn get_playlists() -> Result<Vec<String>, String> {
    Ok(manager::load_state().playlists)
}

#[tauri::command]
async fn add_playlist(url: String) -> Result<Vec<String>, String> {
    let mut state = manager::load_state();
    if !state.playlists.contains(&url) {
        state.playlists.push(url);
        manager::save_state(&state).map_err(|e| e.to_string())?;
    }
    Ok(state.playlists)
}

#[tauri::command]
async fn remove_playlist(url: String) -> Result<Vec<String>, String> {
    let mut state = manager::load_state();
    state.playlists.retain(|p| p != &url);
    manager::save_state(&state).map_err(|e| e.to_string())?;
    Ok(state.playlists)
}

#[tauri::command]
async fn refresh_all_channels() -> Result<Vec<manager::Channel>, String> {
    println!("🔄 refresh_all_channels: початок");
    let state = manager::load_state();
    println!("🔄 playlists: {:?}", state.playlists);
    let mut channels = manager::fetch_all_channels(&state.playlists).await;
    println!("🔄 знайдено каналів: {}", channels.len());
    for ch in &mut channels {
        ch.is_favorite = state.favorites.contains(&ch.url);
    }
    let mut new_state = manager::load_state();
    new_state.channels = channels.clone();
    manager::save_state(&new_state).map_err(|e| e.to_string())?;
    println!("🔄 збережено в state.json");
    Ok(channels)
}

#[tauri::command]
async fn check_channels_health() -> Result<Vec<manager::Channel>, String> {
    let state = manager::load_state();
    let mut channels = state.channels.clone();

    for ch in &mut channels {
        ch.is_alive = manager::check_channel(&ch.url).await;
    }

    let mut new_state = manager::load_state();
    new_state.channels = channels.clone();
    manager::save_state(&new_state).map_err(|e| e.to_string())?;
    Ok(channels)
}

#[tauri::command]
async fn toggle_favorite(url: String, state: bool) -> Result<Vec<String>, String> {
    let mut s = manager::load_state();
    if state {
        if !s.favorites.contains(&url) { s.favorites.push(url.clone()); }
    } else {
        s.favorites.retain(|f| f != &url);
    }
    manager::save_state(&s).map_err(|e| e.to_string())?;
    Ok(s.favorites)
}

#[tauri::command]
async fn clean_dead_channels() -> Result<Vec<manager::Channel>, String> {
    let mut state = manager::load_state();
    let favorites = state.favorites.clone();
    state.channels.retain(|ch| ch.is_alive || favorites.contains(&ch.url));
    manager::save_state(&state).map_err(|e| e.to_string())?;
    Ok(state.channels)
}

#[tauri::command]
async fn get_cached_channels() -> Result<Vec<manager::Channel>, String> {
    println!("📦 get_cached_channels: виклик");
    let state = manager::load_state();
    if state.channels.is_empty() {
        println!("📦 get_cached_channels: канали порожні — повертаємо []");
        return Ok(vec![]);
    }
    println!("📦 get_cached_channels: каналів {}", state.channels.len());
    Ok(state.channels)
}


#[tauri::command]
async fn delete_channel(url: String) -> Result<Vec<manager::Channel>, String> {
    let mut state = manager::load_state();
    state.channels.retain(|ch| ch.url != url);
    manager::save_state(&state).map_err(|e| e.to_string())?;
    Ok(state.channels)
}

#[tauri::command]
async fn move_channel(url: String, direction: String) -> Result<Vec<manager::Channel>, String> {
    let mut state = manager::load_state();
    if let Some(idx) = state.channels.iter().position(|ch| ch.url == url) {
        let new_idx = if direction == "up" && idx > 0 {
            idx - 1
        } else if direction == "down" && idx < state.channels.len() - 1 {
            idx + 1
        } else {
            idx
        };
        if new_idx != idx {
            state.channels.swap(idx, new_idx);
            manager::save_state(&state).map_err(|e| e.to_string())?;
        }
    }
    Ok(state.channels)
}

#[tauri::command]
async fn set_epg_url(url: String) -> Result<(), String> {
    let mut state = manager::load_state();
    state.epg_url = if url.is_empty() { None } else { Some(url) };
    manager::save_state(&state).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn get_epg_url() -> Result<Option<String>, String> {
    Ok(manager::load_state().epg_url)
}

#[tauri::command]
async fn save_channels_export(json: String) -> Result<String, String> {
    let dir = crate::backup::data_dir();
    let path = dir.join("channels-export.json");
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command]
async fn open_url(_app: tauri::AppHandle, url: String) -> Result<String, String> {
    Ok(format!("iframe: {}", url))
}

#[tauri::command]
async fn close_browser(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(wv) = app.get_webview("browser") {
        let _ = wv.close();
    }
    Ok(())
}

#[tauri::command]
async fn toggle_fullscreen_browser(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(wv) = app.get_webview("browser") {
        let window = app.get_window("main").ok_or("main window not found")?;
        let size = window.inner_size().map_err(|e| e.to_string())?;
        // Якщо ширина менша за половину вікна — розгортаємо на весь екран
        if wv.size().map_err(|e| e.to_string())?.width < (size.width as f64 * 0.9) as u32 {
            wv.set_position(tauri::LogicalPosition::new(0.0, 0.0))
                .map_err(|e| e.to_string())?;
            wv.set_size(tauri::LogicalSize::new(size.width as f64, size.height as f64))
                .map_err(|e| e.to_string())?;
        } else {
            // Повертаємо праворуч (половина екрана)
            wv.set_position(tauri::LogicalPosition::new(size.width as f64 * 0.5, 0.0))
                .map_err(|e| e.to_string())?;
            wv.set_size(tauri::LogicalSize::new(size.width as f64 * 0.5, size.height as f64))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
async fn toggle_main_fullscreen(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let is_fs = win.is_fullscreen().unwrap_or(false);
        let _ = win.set_fullscreen(!is_fs);
    }
    Ok(())
}

#[tauri::command]
async fn get_browser_history() -> Result<Vec<String>, String> {
    Ok(vec![])
}


#[tauri::command]
async fn channel_next(current_url: String) -> Result<Option<manager::Channel>, String> {
    let state = manager::load_state();
    let channels = state.channels;
    if channels.is_empty() { return Ok(None); }
    let idx = channels.iter().position(|c| c.url == current_url).unwrap_or(0);
    let next = (idx + 1) % channels.len();
    Ok(Some(channels[next].clone()))
}

#[tauri::command]
async fn channel_prev(current_url: String) -> Result<Option<manager::Channel>, String> {
    let state = manager::load_state();
    let channels = state.channels;
    if channels.is_empty() { return Ok(None); }
    let idx = channels.iter().position(|c| c.url == current_url).unwrap_or(0);
    let prev = if idx == 0 { channels.len() - 1 } else { idx - 1 };
    Ok(Some(channels[prev].clone()))
}

#[tauri::command]
fn get_last_channel(_app: tauri::AppHandle) -> Result<Option<(String, String)>, String> {
    let path = crate::backup::state_file();
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(_) => return Ok(None),
    };
    let v: serde_json::Value = serde_json::from_str(&content).map_err(|e| e.to_string())?;
    let url = v.get("last_channel_url").and_then(|x| x.as_str()).map(|s| s.to_string());
    let name = v.get("last_channel_name").and_then(|x| x.as_str()).map(|s| s.to_string());
    Ok(match (url, name) {
        (Some(u), Some(n)) if !u.is_empty() => Some((u, n)),
        (Some(u), None) if !u.is_empty() => Some((u, String::new())),
        _ => None,
    })
}

#[tauri::command]
fn make_backup_command(_app: tauri::AppHandle) -> Result<String, String> {
    let path = crate::backup::state_file();
    let content = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".to_string());
    let backup_path = crate::backup::make_backup(&content).map_err(|e| e.to_string())?;
    Ok(backup_path.display().to_string())
}


fn get_last_channel_sync() -> Option<(String, String)> {
    let path = crate::backup::state_file();
    let content = std::fs::read_to_string(&path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&content).ok()?;
    let url = v.get("last_channel_url").and_then(|x| x.as_str())?.to_string();
    let name = v.get("last_channel_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    Some((url, name))
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");

        let gst_path = "/usr/lib/x86_64-linux-gnu/gstreamer-1.0";
        if std::path::Path::new(gst_path).exists() {
            if std::env::var("GST_PLUGIN_PATH").is_err() {
                std::env::set_var("GST_PLUGIN_PATH", gst_path);
            }
            if std::env::var("GST_PLUGIN_SYSTEM_PATH").is_err() {
                std::env::set_var("GST_PLUGIN_SYSTEM_PATH", gst_path);
            }
        }
    }

    let shared_state = SharedState::new(RwLock::new(String::new()));

    let state_for_server = shared_state.clone();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(server::start_server(state_for_server));
    });

    let port = server::get_server_port();
    {
        let addr = format!("127.0.0.1:{}", port);
        std::thread::spawn(move || {
            for i in 0..100 {
                if std::net::TcpStream::connect(&addr).is_ok() {
                    println!("✅ Сервер готовий на {}", addr);
                    return;
                }
                if i == 99 {
                    eprintln!("⚠️ Сервер не піднявся за 10с");
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
    }


    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::default().build())
        .manage(shared_state)
        .setup(|app| {
            server::set_app_handle(app.handle().clone());
            let lc = crate::get_last_channel_sync();
            if let Some((url, name)) = lc {
                println!("▶️ Буде відновлено канал: {} ({})", name, url);
                let _ = app.emit("player:play", url);
            } else {
                println!("ℹ️ Останній канал не збережено");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_last_channel,
            get_playlist_url,
            get_playlists,
            add_playlist,
            remove_playlist,
            refresh_all_channels,
            check_channels_health,
            toggle_favorite,
            clean_dead_channels,
            get_cached_channels,
            delete_channel,
            move_channel,
            set_epg_url,
            get_epg_url,
            save_channels_export,
            channel_next,
            channel_prev,
            save_last_channel,
            open_url,
            close_browser,
            toggle_fullscreen_browser,
            toggle_main_fullscreen,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

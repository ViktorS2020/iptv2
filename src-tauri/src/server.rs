use tauri::Manager;
use axum::{
    extract::{Path, Query, State},
    http::{Request, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router, body::Body,
};
use local_ip_address::local_ip;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, RwLock};
use tokio::net::UdpSocket;
use tokio::io::AsyncReadExt;
use tower_http::cors::{Any, CorsLayer};
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};
use axum::Extension;
use quick_xml::events::Event;
use quick_xml::Reader;

static LAST_ACTION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static APP_HANDLE: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

pub fn set_app_handle(handle: tauri::AppHandle) {
    let _ = APP_HANDLE.set(handle);
}

pub type SharedState = Arc<RwLock<String>>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub url: String,
    pub group: Option<String>,
    pub logo: Option<String>,
    #[serde(default)]
    pub tvg_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoFile {
    pub name: String,
    pub path: String,
    pub size: u64,
}

fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("IPTV2_DATA") {
        let p = PathBuf::from(p);
        let _ = fs::create_dir_all(&p);
        return p;
    }
    if let Ok(exe_path) = std::env::current_exe() {
        if let Ok(appimage_path) = std::env::var("APPIMAGE") {
            let appimage_path = PathBuf::from(appimage_path);
            if let Some(appdir) = appimage_path.parent() {
                let p = appdir.join("iptv_data");
                let _ = fs::create_dir_all(&p);
                let _ = fs::create_dir_all(p.join("user"));
                let _ = fs::create_dir_all(p.join("user/playlists"));
                let _ = fs::create_dir_all(p.join("user/epg"));
                let _ = fs::create_dir_all(p.join("user/backups"));
                return p;
            }
        }
        if let Some(exe_dir) = exe_path.parent() {
            let p = exe_dir.join("iptv_data");
            if p.exists() {
                let _ = fs::create_dir_all(p.join("user"));
                return p;
            }
        }
    }
    if let Some(d) = dirs::data_dir() {
        let p = d.join("iptv2");
        let _ = fs::create_dir_all(&p);
        return p;
    }
    let p = PathBuf::from("iptv_data");
    let _ = fs::create_dir_all(&p);
    p
}

fn run_cmd(cmd: &str, args: &[&str]) {
    let cmd = cmd.to_string();
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    std::thread::spawn(move || {
        let mut c = Command::new(cmd);
        c.args(args);
        if let Ok(uid) = std::env::var("UID") {
            c.env("PULSE_SERVER", format!("unix:/run/user/{}/pulse/native", uid));
        }
        if let Ok(display) = std::env::var("DISPLAY") {
            c.env("DISPLAY", display);
        } else {
            c.env("DISPLAY", ":0");
        }
        let _ = c.output();
    });
}

fn which_ok(bin: &str) -> bool {
    Command::new("which").arg(bin).output().map(|o| o.status.success()).unwrap_or(false)
}

fn ytdlp_command() -> Command {
    let paths = [
        "/usr/local/bin/yt-dlp".to_string(),
        "/usr/bin/yt-dlp".to_string(),
    ];
    for p in &paths {
        if let Ok(meta) = std::fs::metadata(p) {
            if meta.is_file() {
                if let Ok(mut f) = std::fs::File::open(p) {
                    use std::io::Read;
                    let mut buf = [0u8; 4];
                    if f.read_exact(&mut buf).is_ok() && &buf == b"\x7fELF" {
                        return Command::new(p);
                    }
                }
            }
        }
    }
    let mut c = Command::new("python3");
    c.args(["-m", "yt_dlp"]);
    c
}

pub fn pin_ok(given: Option<&String>) -> bool {
    let saved = fs::read_to_string(data_dir().join("pin.txt")).unwrap_or_default();
    let saved = saved.trim();
    !saved.is_empty() && given.map(|g| g.trim() == saved).unwrap_or(false)
}

fn decode_epg_bytes(b: &[u8]) -> Result<String, String> {
    if b.len() > 2 && b[0] == 0x1f && b[1] == 0x8b {
        use std::io::Read;
        let mut out = String::new();
        flate2::read::GzDecoder::new(b)
            .read_to_string(&mut out)
            .map_err(|e| format!("gunzip EPG: {}", e))?;
        Ok(out)
    } else {
        Ok(String::from_utf8_lossy(b).into_owned())
    }
}

pub fn parse_m3u(content: &str) -> Vec<Channel> {
    let mut channels = Vec::new();
    let mut current_name = String::from("Без назви");
    let mut current_group: Option<String> = None;
    let mut current_logo: Option<String> = None;
    let mut current_tvg: Option<String> = None;
    let mut id_counter = 0;
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() { continue; }
        if line.starts_with("#EXTINF:") {
            if let Some(comma_idx) = line.rfind(',') { current_name = line[comma_idx + 1..].trim().to_string(); }
            if let Some(start) = line.find("tvg-id=\"") {
                let s = start + 8;
                if let Some(end) = line[s..].find('"') { current_tvg = Some(line[s..s + end].to_string()); }
            }
            if let Some(start) = line.find("tvg-logo=\"") {
                let s = start + 10;
                if let Some(end) = line[s..].find('"') { current_logo = Some(line[s..s + end].to_string()); }
            }
            if let Some(start) = line.find("group-title=\"") {
                let s = start + 13;
                if let Some(end) = line[s..].find('"') { current_group = Some(line[s..s + end].to_string()); }
            }
        } else if !line.starts_with('#') && (line.starts_with("http") || line.starts_with("rtmp") || line.starts_with("rtsp") || line.starts_with("udp")) {
            channels.push(Channel { id: id_counter.to_string(), name: current_name.clone(), url: line.to_string(), group: current_group.clone(), logo: current_logo.clone(), tvg_id: current_tvg.clone() });
            id_counter += 1;
            current_name = String::from("Без назви"); current_group = None; current_logo = None; current_tvg = None;
        }
    }
    channels
}

#[derive(Debug, Clone, Serialize)]
pub struct Programme {
    pub channel: String,
    pub title: String,
    pub start: String,
    pub stop: String,
    pub desc: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct EpgData {
    pub source: Option<String>,
    pub programmes_by_channel: HashMap<String, Vec<Programme>>,
}

pub type EpgState = Arc<RwLock<EpgData>>;

fn epg_source_path() -> PathBuf {
    data_dir().join("epg_source.txt")
}

fn epg_cache_path() -> PathBuf {
    data_dir().join("epg_cache.xml")
}

pub fn parse_xmltv(xml: &str) -> HashMap<String, Vec<Programme>> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut map: HashMap<String, Vec<Programme>> = HashMap::new();
    let mut buf = Vec::new();

    let mut in_programme = false;
    let mut cur_channel = String::new();
    let mut cur_start = String::new();
    let mut cur_stop = String::new();
    let mut cur_title: Option<String> = None;
    let mut cur_desc: Option<String> = None;
    let mut active_child: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if !in_programme && tag_name == "programme" {
                    in_programme = true;
                    cur_channel.clear();
                    cur_start.clear();
                    cur_stop.clear();
                    cur_title = None;
                    cur_desc = None;
                    active_child = None;

                    for attr in e.attributes().flatten() {
                        let key = attr.key.as_ref();
                        let val = attr.unescape_value().unwrap_or_default().into_owned();
                        if key == b"channel" {
                            cur_channel = val;
                        } else if key == b"start" {
                            cur_start = val;
                        } else if key == b"stop" {
                            cur_stop = val;
                        }
                    }
                } else if in_programme {
                    active_child = Some(tag_name);
                }
            }
            Ok(Event::Text(e)) => {
                if in_programme {
                    if let Some(ref child) = active_child {
                        let text = e.unescape().unwrap_or_default().trim().to_string();
                        if !text.is_empty() {
                            match child.as_str() {
                                "title" => {
                                    cur_title = Some(match cur_title.take() {
                                        Some(mut prev) => {
                                            prev.push(' ');
                                            prev.push_str(&text);
                                            prev
                                        }
                                        None => text,
                                    });
                                }
                                "desc" => {
                                    cur_desc = Some(match cur_desc.take() {
                                        Some(mut prev) => {
                                            prev.push(' ');
                                            prev.push_str(&text);
                                            prev
                                        }
                                        None => text,
                                    });
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if in_programme && tag_name == "programme" {
                    if !cur_channel.is_empty() {
                        let prog = Programme {
                            channel: cur_channel.clone(),
                            title: cur_title.take().unwrap_or_else(|| "Без назви".to_string()),
                            start: cur_start.clone(),
                            stop: cur_stop.clone(),
                            desc: cur_desc.take(),
                        };
                        let key = cur_channel.trim().to_lowercase();
                        map.entry(key).or_default().push(prog);
                    }
                    in_programme = false;
                    active_child = None;
                } else if in_programme && active_child.as_deref() == Some(tag_name.as_str()) {
                    active_child = None;
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                eprintln!("⚠️ Помилка парсингу XMLTV: {}", err);
                break;
            }
            _ => {}
        }
        buf.clear();
    }

    map
}

pub async fn load_xmltv_from_source(source: &str) -> Result<String, String> {
    let xml = if source.starts_with("http://") || source.starts_with("https://") {
        let resp = reqwest::get(source)
            .await
            .map_err(|e| format!("Помилка завантаження EPG: {}", e))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP статус EPG: {}", resp.status()));
        }
        let b = resp.bytes().await.map_err(|e| format!("Помилка читання тіла EPG: {}", e))?;
        decode_epg_bytes(&b)?
    } else {
        let b = fs::read(source).map_err(|e| format!("Помилка читання файлу EPG: {}", e))?;
        decode_epg_bytes(&b)?
    };
    if !xml.contains("<tv") {
        return Err("Джерело не є XMLTV (немає тегу <tv>)".to_string());
    }

    let _ = fs::create_dir_all(data_dir());
    let _ = fs::write(epg_cache_path(), &xml);
    let _ = fs::write(epg_source_path(), source);
    Ok(xml)
}

async fn init_epg_state(epg_state: &EpgState) {
    let saved_source = fs::read_to_string(epg_source_path())
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Ok(cached_xml) = fs::read_to_string(epg_cache_path()) {
        if !cached_xml.trim().is_empty() {
            let parsed = parse_xmltv(&cached_xml);
            if let Ok(mut guard) = epg_state.write() {
                guard.source = saved_source.clone();
                guard.programmes_by_channel = parsed;
            }
        }
    }

    if let Some(src) = saved_source {
        if let Ok(fresh_xml) = load_xmltv_from_source(&src).await {
            let parsed = parse_xmltv(&fresh_xml);
            if let Ok(mut guard) = epg_state.write() {
                guard.source = Some(src);
                guard.programmes_by_channel = parsed;
            }
        }
    }
}

async fn load_epg_handler(
    Extension(epg_state): Extension<EpgState>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let Some(source) = q
        .get("url")
        .or_else(|| q.get("source"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    else {
        return Err((
            StatusCode::BAD_REQUEST,
            "Параметр 'url' обов'язковий".to_string(),
        ));
    };

    let xml = load_xmltv_from_source(source)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;

    let parsed = parse_xmltv(&xml);
    let channels_count = parsed.len();
    let programmes_count: usize = parsed.values().map(|v| v.len()).sum();

    if let Ok(mut guard) = epg_state.write() {
        guard.source = Some(source.to_string());
        guard.programmes_by_channel = parsed;
    }

    Ok(Json(serde_json::json!({
        "status": "ok",
        "source": source,
        "channels": channels_count,
        "programmes": programmes_count
    })))
}

async fn get_epg_handler(
    Extension(epg_state): Extension<EpgState>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<Vec<Programme>>, (StatusCode, String)> {
    let Some(channel) = q
        .get("channel")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    else {
        return Err((
            StatusCode::BAD_REQUEST,
            "Параметр 'channel' обов'язковий".to_string(),
        ));
    };

    let key = channel.to_lowercase();
    let programmes = {
        let guard = epg_state.read().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Помилка блокування EPG".to_string(),
            )
        })?;
        guard
            .programmes_by_channel
            .get(&key)
            .cloned()
            .unwrap_or_default()
    };

    Ok(Json(programmes))
}

async fn stream_current(State(state): State<SharedState>) -> Response {
    let url = state.read().unwrap().clone();
    if url.is_empty() { return (StatusCode::NOT_FOUND, "Нічого не відтворюється").into_response(); }
    axum::response::Redirect::temporary(&url).into_response()
}

async fn control_handler(State(state): State<SharedState>, Query(params): Query<HashMap<String, String>>) -> String {
    if let Some(action) = params.get("action") {
        match action.as_str() {
            "vol_up" => {
                let ok = std::process::Command::new("wpctl")
                    .args(&["set-volume", "@DEFAULT_AUDIO_SINK@", "5%+"])
                    .status().map(|s| s.success()).unwrap_or(false);
                if !ok {
                    let _ = std::process::Command::new("pactl")
                        .args(&["set-sink-volume", "@DEFAULT_SINK@", "+5%"])
                        .status();
                }
            },
            "vol_down" => {
                let ok = std::process::Command::new("wpctl")
                    .args(&["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"])
                    .status().map(|s| s.success()).unwrap_or(false);
                if !ok {
                    let _ = std::process::Command::new("pactl")
                        .args(&["set-sink-volume", "@DEFAULT_SINK@", "-5%"])
                        .status();
                }
            },
            "mute" => {
                let ok = std::process::Command::new("wpctl")
                    .args(&["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                    .status().map(|s| s.success()).unwrap_or(false);
                if !ok {
                    let _ = std::process::Command::new("pactl")
                        .args(&["set-sink-mute", "@DEFAULT_SINK@", "toggle"])
                        .status();
                }
            },
            "screen_off" => run_cmd("xset", &["dpms", "force", "off"]),
            "screen_on" => run_cmd("xset", &["dpms", "force", "on"]),
            "shutdown" | "reboot" => {
                if !pin_ok(params.get("pin")) { return "FORBIDDEN".to_string(); }
                if action.as_str() == "shutdown" { log_msg("Запит на вимкнення ПК"); run_power_cmd("poweroff"); }
                else { log_msg("Запит на перезавантаження ПК"); run_power_cmd("reboot"); }
            },
            "ping" => return "PONG".to_string(),
            "open_epg" => {
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some("open_epg".to_string());
                }
                log_msg("📺 Запит на відкриття телегіда");
                return "OK".to_string();
            },
            "open_browser" => {
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some("open_browser".to_string());
                }
                return "OK".to_string();
            },
            "open_video" => {
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some("open_video".to_string());
                }
                return "OK".to_string();
            },
            "video_play" => {
                // /control?action=video_play&name=...
                if let Some(name) = params.get("name") {
                    if let Ok(mut lock) = LAST_ACTION.lock() {
                        *lock = Some(format!("video_play:{}", name));
                    }
                    return "OK (video_play)".to_string();
                }
                return "ERR (no name)".to_string();
            },
            "open_settings" => {
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some("open_settings".to_string());
                }
                return "OK".to_string();
            },
            "lang_switch" => { let _ = run_cmd("xdotool", &["key", "ctrl+shift"]); },
            "mouse_move" => {
                let dx = params.get("dx").and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let dy = params.get("dy").and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                log_msg(&format!("🖱️ mouse_move: dx={}, dy={}", dx, dy));
                if dx != 0 || dy != 0 {
                    let _ = run_cmd("xdotool", &["mousemove_relative", "--", &dx.to_string(), &dy.to_string()]);
                }
            },
            "mouse_up" => { let _ = run_cmd("xdotool", &["mousemove_relative", "--", "0", "-20"]); },
            "mouse_down" => { let _ = run_cmd("xdotool", &["mousemove_relative", "--", "0", "20"]); },
            "mouse_left" => { let _ = run_cmd("xdotool", &["mousemove_relative", "--", "-20", "0"]); },
            "mouse_right" => { let _ = run_cmd("xdotool", &["mousemove_relative", "--", "20", "0"]); },
            "mouse_click" => { let _ = run_cmd("xdotool", &["click", "1"]); },
            "mouse_right_click" => { let _ = run_cmd("xdotool", &["click", "3"]); },
            "open_tv" => {
                let port = get_server_port();
                let url = format!("http://127.0.0.1:{}/tv", port);
                run_cmd("xdg-open", &[&url]);
            },
            "up" => { let _ = run_cmd("xdotool", &["key", "Up"]); },
            "down" => { let _ = run_cmd("xdotool", &["key", "Down"]); },
            "left" => { let _ = run_cmd("xdotool", &["key", "Left"]); },
            "right" => { let _ = run_cmd("xdotool", &["key", "Right"]); },
            "ok" => { let _ = run_cmd("xdotool", &["key", "Return"]); },
            "back" => { let _ = run_cmd("xdotool", &["key", "Escape"]); },
            "menu" => {
                if let Some(app) = APP_HANDLE.get() {
                    for name in ["browser", "video", "yt"] {
                        if let Some(wv) = app.get_webview(name) {
                            let _ = wv.close();
                        }
                    }
                }
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some("channels".to_string());
                }
                log_msg("📡 menu: канали");
                return "OK".to_string();
            },
            "home_menu" => {
                if let Some(app) = APP_HANDLE.get() {
                    for name in ["browser", "video", "yt"] {
                        if let Some(wv) = app.get_webview(name) {
                            let _ = wv.close();
                        }
                    }
                }
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some("menu".to_string());
                }
                log_msg("🏠 home_menu");
                return "OK".to_string();
            },
            "close_modules" => {
                if let Some(app) = APP_HANDLE.get() {
                    for name in ["browser", "video", "yt"] {
                        if let Some(wv) = app.get_webview(name) {
                            let _ = wv.close();
                        }
                    }
                }
                return "OK".to_string();
            },
            "play_channel" => {
                let url = params.get("url").cloned().unwrap_or_default();
                if url.is_empty() { return "ERR (no url)".to_string(); }
                *state.write().unwrap() = url.clone();
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some(format!("play_url:{}", url));
                }
                log_msg(&format!("▶️ play_channel: {}", url));
                return "OK".to_string();
            },
            "channel_prev" => {
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some("channel_prev".to_string());
                }
                return "OK".to_string();
            },
            "channel_next" => {
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some("channel_next".to_string());
                }
                return "OK".to_string();
            },
            "pause" => { let _ = run_cmd("xdotool", &["key", "space"]); },
            "stop" => { let _ = run_cmd("xdotool", &["key", "Escape"]); },
            "seek_back" => { let _ = run_cmd("xdotool", &["key", "Left"]); },
            "seek_forward" => { let _ = run_cmd("xdotool", &["key", "Right"]); },
            "mpv_pause" => { let _ = mpv_ipc(serde_json::json!({ "command": ["cycle", "pause"] })); }
            "mpv_stop" => { let _ = mpv_ipc(serde_json::json!({ "command": ["stop"] })); }
            "mpv_quit" => { let _ = mpv_ipc(serde_json::json!({ "command": ["quit"] })); }
            "mpv_seek_fwd" => { let _ = mpv_ipc(serde_json::json!({ "command": ["seek", 10, "relative"] })); }
            "mpv_seek_back" => { let _ = mpv_ipc(serde_json::json!({ "command": ["seek", -10, "relative"] })); }
            other if other.starts_with("lang:") => {
                if let Ok(mut lock) = LAST_ACTION.lock() {
                    *lock = Some(other.to_string());
                }
                return "OK".to_string();
            },
            _ => {}
        }
        return "OK".to_string();
    }
    if let Some(url) = params.get("url") {
        *state.write().unwrap() = url.clone();
        if params.get("player").map(|s| s.as_str()) == Some("mpv") {
            launch_mpv(&url);
        }
        println!("▶️ Відтворення: {}", url);
        return "OK".to_string();
    }
    if params.contains_key("stop") {
        *state.write().unwrap() = String::new();
        return "STOPPED".to_string();
    }
    "UNKNOWN".to_string()
}

async fn current_channel(State(state): State<SharedState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "url": state.read().unwrap().clone() }))
}

async fn list_playlists() -> Json<Vec<String>> {
    let path = data_dir().join("playlists.json");
    let data = fs::read_to_string(path).unwrap_or_else(|_| "[]".into());
    Json(serde_json::from_str(&data).unwrap_or_default())
}

async fn add_playlist(Query(q): Query<HashMap<String, String>>) -> String {
    let url = match q.get("url") { Some(u) => u.clone(), None => return "MISSING_URL".into() };
    let path = data_dir().join("playlists.json");
    let mut list: Vec<String> = fs::read_to_string(&path).map(|s| serde_json::from_str(&s).unwrap_or_default()).unwrap_or_default();
    if !list.contains(&url) { list.push(url); }
    let _ = fs::write(path, serde_json::to_string(&list).unwrap());
    "OK".into()
}

async fn del_playlist(Query(q): Query<HashMap<String, String>>) -> String {
    let url = match q.get("url") { Some(u) => u.clone(), None => return "MISSING_URL".into() };
    let path = data_dir().join("playlists.json");
    let mut list: Vec<String> = fs::read_to_string(&path).map(|s| serde_json::from_str(&s).unwrap_or_default()).unwrap_or_default();
    list.retain(|x| x != &url);
    let _ = fs::write(path, serde_json::to_string(&list).unwrap());
    "OK".into()
}

async fn validate_playlist_handler(Query(q): Query<HashMap<String, String>>) -> Response {
    let pl_path = data_dir().join("playlists.json");
    let playlists: Vec<String> = fs::read_to_string(&pl_path)
        .map(|txt| serde_json::from_str(&txt).unwrap_or_default())
        .unwrap_or_default();

    let src_url = match q.get("src").map(|x| x.trim().to_string()).filter(|x| !x.is_empty()) {
        Some(u) => u,
        None => match playlists.iter().find(|p| p.starts_with("http")) {
            Some(first) => first.clone(),
            None => return (StatusCode::BAD_REQUEST, "NO_PLAYLIST_SRC").into_response(),
        },
    };

    let raw_m3u = match reqwest::get(&src_url).await {
        Ok(r) => match r.text().await {
            Ok(t) => t,
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("READ_ERR: {}", e)).into_response(),
        },
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("FETCH_ERR: {}", e)).into_response(),
    };

    let mut entries: Vec<(String, String)> = Vec::new();
    let mut pending_extinf: Option<String> = None;
    for line in raw_m3u.lines() {
        let t = line.trim();
        if t.is_empty() { continue; }
        if t.starts_with("#EXTINF") {
            pending_extinf = Some(t.to_string());
        } else if t.starts_with("#EXTVLCOPT") {
            if let Some(p) = pending_extinf.as_mut() { p.push('\n'); p.push_str(t); }
        } else if !t.starts_with('#') {
            let extinf = pending_extinf.take().unwrap_or_else(|| format!("#EXTINF:-1,{}", t));
            entries.push((extinf, t.to_string()));
        }
    }

    let total = entries.len();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .danger_accept_invalid_certs(true)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(16));
    let mut handles = Vec::with_capacity(total);

    for (idx, (extinf, stream_url)) in entries.into_iter().enumerate() {
        let c = client.clone();
        let s_lim = sem.clone();
        handles.push(tokio::spawn(async move {
            let _permit = s_lim.acquire().await.ok();
            let ua = extinf.find("http-user-agent=\"").and_then(|i| {
                let s = i + 17;
                extinf[s..].find('"').map(|e| extinf[s..s + e].to_string())
            }).unwrap_or_else(|| "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 IPTV2/0.1".to_string());
            let ok = if stream_url.starts_with("http://") || stream_url.starts_with("https://") {
                match c.get(&stream_url)
                    .header("Range", "bytes=0-1024")
                    .header("User-Agent", ua.as_str())
                    .send().await
                {
                    Ok(resp) => {
                        let status = resp.status();
                        status.is_success()
                            || status.as_u16() == 206
                            || status.is_redirection()
                    }
                    Err(_) => false,
                }
            } else if ["rtmp://", "rtsp://", "udp://", "rtp://"].iter().any(|p| stream_url.starts_with(p)) {
                true
            } else {
                PathBuf::from(&stream_url).exists()
            };
            (idx, extinf, stream_url, ok)
        }));
    }

    let mut checked = Vec::with_capacity(total);
    for h in handles {
        if let Ok(item) = h.await {
            checked.push(item);
        }
    }
    checked.sort_by_key(|x| x.0);

    let mut alive_items = Vec::new();
    let mut m3u_out = String::from("#EXTM3U\n");
    for (_, extinf, stream_url, ok) in checked {
        if ok {
            m3u_out.push_str(&extinf);
            m3u_out.push('\n');
            m3u_out.push_str(&stream_url);
            m3u_out.push('\n');
            alive_items.push(stream_url);
        }
    }

    let fav_path = data_dir().join("favorites.json");
    let mut favorites_kept = 0usize;
    if let Ok(fav_txt) = fs::read_to_string(&fav_path) {
        if let Ok(favs) = serde_json::from_str::<Vec<Channel>>(&fav_txt) {
            for f in favs {
                if !alive_items.contains(&f.url) {
                    m3u_out.push_str(&format!(
                        "#EXTINF:-1 group-title=\"⭐ Обрані\",{}\n{}\n",
                        f.name, f.url
                    ));
                    alive_items.push(f.url.clone());
                    favorites_kept += 1;
                    log_msg(&format!("♻️ favorite збережено попри недоступність: {}", f.name));
                }
            }
        }
    }

    let alive = alive_items.len();
    let removed = total.saturating_sub(alive_items.len().saturating_sub(favorites_kept));

    let verified_path = data_dir().join("verified_channels.m3u");
    let _ = fs::write(&verified_path, m3u_out);

    let saved_url = format!("file://{}", verified_path.to_string_lossy());
    let mut updated_list: Vec<String> = vec![saved_url.clone()];
    for item in playlists {
        if item != saved_url && !updated_list.contains(&item) {
            updated_list.push(item);
        }
    }
    let _ = fs::write(&pl_path, serde_json::to_string(&updated_list).unwrap_or_else(|_| "[]".into()));

    Json(serde_json::json!({
        "total": total,
        "alive": alive,
        "removed": removed,
        "favorites_kept": favorites_kept,
        "saved_url": saved_url,
        "saved_path": verified_path.to_string_lossy(),
    })).into_response()
}

async fn channels_for_playlist(Query(q): Query<HashMap<String, String>>) -> Response {
    let url = match q.get("src") {
        Some(u) => u.clone(),
        None => {
            let state = crate::manager::load_state();
            if state.channels.is_empty() {
                return (StatusCode::OK, "[]").into_response();
            }
            return Json(state.channels).into_response();
        }
    };

    if url.starts_with("file://") {
        let path_str = url.trim_start_matches("file://");
        let path = PathBuf::from(path_str);
        match fs::read_to_string(&path) {
            Ok(text) => return Json(parse_m3u(&text)).into_response(),
            Err(e) => return (StatusCode::NOT_FOUND, format!("FILE_ERR: {} ({})", e, path.display())).into_response(),
        }
    }

    match reqwest::get(&url).await {
        Ok(r) => match r.text().await {
            Ok(text) => Json(parse_m3u(&text)).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("READ_ERR: {}", e)).into_response(),
        },
        Err(e) => (StatusCode::BAD_GATEWAY, format!("FETCH_ERR: {}", e)).into_response(),
    }
}

async fn list_videos() -> Json<Vec<VideoFile>> {
    let mut folders = vec![dirs::video_dir().unwrap_or_else(|| dirs::video_dir().unwrap_or_else(|| dirs::video_dir().unwrap_or_else(|| PathBuf::from("/home/svvald/Відео"))))];
    let extra_path = data_dir().join("extra_folders.json");
    if let Ok(s) = fs::read_to_string(&extra_path) {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(&s) { for p in v { folders.push(PathBuf::from(p)); } }
    }
    let mut out = Vec::new();
    for folder in folders {
        if let Ok(entries) = fs::read_dir(&folder) {
            for e in entries.flatten() {
                let path = e.path();
                if path.is_file() {
                    if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
                        if matches!(ext.to_lowercase().as_str(), "mp4"|"mkv"|"avi"|"mov"|"webm"|"m4v"|"flv"|"wmv"|"ts"|"mpg"|"mpeg") {
                            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                            out.push(VideoFile { name: path.file_name().unwrap().to_string_lossy().to_string(), path: path.to_string_lossy().to_string(), size });
                        }
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Json(out)
}

async fn add_folder(Query(q): Query<HashMap<String, String>>) -> String {
    let p = match q.get("path") { Some(x) => x.clone(), None => return "MISSING".into() };
    let path = data_dir().join("extra_folders.json");
    let mut list: Vec<String> = fs::read_to_string(&path).map(|s| serde_json::from_str(&s).unwrap_or_default()).unwrap_or_default();
    if !list.contains(&p) { list.push(p); }
    let _ = fs::write(path, serde_json::to_string(&list).unwrap());
    "OK".into()
}

async fn serve_video(Path(name): Path<String>, req: Request<Body>) -> impl IntoResponse {
    if name.contains('/') || name.contains("..") { return StatusCode::FORBIDDEN.into_response(); }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(v) = dirs::video_dir() { candidates.push(v.join(&name)); }
    candidates.push(dirs::video_dir().unwrap_or_else(|| dirs::video_dir().unwrap_or_else(|| PathBuf::from("/home/svvald/Відео"))).join(&name));
    let extra_path = data_dir().join("extra_folders.json");
    if let Ok(s) = fs::read_to_string(&extra_path) {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(&s) { for p in v { candidates.push(PathBuf::from(p).join(&name)); } }
    }
    for c in candidates {
        if c.is_file() {
            return match ServeFile::new(c).oneshot(req).await {
                Ok(res) => res.into_response(),
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            };
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

async fn list_favorites() -> Json<Vec<Channel>> {
    let path = data_dir().join("favorites.json");
    let data = fs::read_to_string(path).unwrap_or_else(|_| "[]".into());
    Json(serde_json::from_str(&data).unwrap_or_default())
}

async fn toggle_favorite(Json(ch): Json<Channel>) -> String {
    let path = data_dir().join("favorites.json");
    let mut list: Vec<Channel> = fs::read_to_string(&path).map(|s| serde_json::from_str(&s).unwrap_or_default()).unwrap_or_default();
    if let Some(pos) = list.iter().position(|c| c.url == ch.url) { list.remove(pos); }
    else { list.push(ch); }
    let _ = fs::write(path, serde_json::to_string(&list).unwrap());
    "OK".into()
}

async fn start_ssdp_listener(local_ip: String, shutdown: Arc<tokio::sync::Notify>) {
    use tokio::net::UdpSocket;
    use std::net::SocketAddr;

    let addr: SocketAddr = "0.0.0.0:1900".parse().unwrap();
    log_msg(&format!("📡 SSDP listener: спроба прив'язатися до {}", addr));
    let socket = match UdpSocket::bind(addr).await {
        Ok(s) => {
            log_msg("📡 SSDP listener: успішно прив'язано");
            s
        },
        Err(e) => { log_msg(&format!("❌ SSDP bind error: {}", e)); return; }
    };
    if let Err(e) = socket.join_multicast_v4("239.255.255.250".parse().unwrap(), "0.0.0.0".parse().unwrap()) {
        log_msg(&format!("SSDP join error: {}", e));
    }

    let mut buf = [0u8; 2048];
    loop {
        tokio::select! {
            _ = shutdown.notified() => break,
            res = socket.recv_from(&mut buf) => {
                if let Ok((len, src)) = res {
                    let msg = String::from_utf8_lossy(&buf[..len]).to_uppercase();
                    if msg.contains("M-SEARCH") && (msg.contains("SSDP:ALL") || msg.contains("MEDIASERVER")) {
                        let port = get_server_port();
                        let response = format!(
                            "HTTP/1.1 200 OK\r\n\
                            CACHE-CONTROL: max-age=1800\r\n\
                            EXT:\r\n\
                            LOCATION: http://{}:{}/description.xml\r\n\
                            SERVER: Linux/1.0 UPnP/1.0 IPTV2/1.0\r\n\
                            ST: urn:schemas-upnp-org:device:MediaServer:1\r\n\
                            USN: uuid:iptv2-server::urn:schemas-upnp-org:device:MediaServer:1\r\n\
                            \r\n",
                            local_ip, port
                        );
                        let _ = socket.send_to(response.as_bytes(), src).await;
                    }
                }
            }
        }
    }
}

async fn start_ssdp_beacon(local_ip: String, shutdown: Arc<tokio::sync::Notify>) {
    let socket = match UdpSocket::bind("0.0.0.0:0").await { Ok(s) => s, Err(_) => return };
    let msg = format!("NOTIFY * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: http://{}:{}\r\nNT: urn:schemas-upnp-org:device:MediaServer:1\r\nNTS: ssdp:alive\r\nSERVER: Linux/1.0 UPnP/1.0 IPTV2/1.0\r\nUSN: uuid:iptv2-server\r\n\r\n", local_ip, get_server_port());
    loop {
        tokio::select! {
            _ = tokio::time::sleep(tokio::time::Duration::from_secs(30)) => {
                let _ = socket.send_to(msg.as_bytes(), "239.255.255.250:1900").await;
            }
            _ = shutdown.notified() => {
                log_msg("SSDP beacon: shutdown");
                break;
            }
        }
    }
}

fn dist_dir() -> PathBuf {
    let mut candidates = vec![
        PathBuf::from("dist"),
        PathBuf::from("../dist"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("dist"));
            candidates.push(dir.join("../dist"));
            candidates.push(dir.join("../../dist"));
        }
    }
    for c in &candidates {
        if c.join("index.html").exists() {
            return c.clone();
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist")
}

const MPV_SOCKET: &str = "/tmp/mpvsocket";

fn mpv_ipc(cmd_json: serde_json::Value) -> Result<String, String> {
    let mut stream = UnixStream::connect(MPV_SOCKET).map_err(|e| format!("MPV_CONN: {}", e))?;
    let mut line = serde_json::to_string(&cmd_json).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| format!("MPV_WRITE: {}", e))?;
    Ok("OK".to_string())
}

fn launch_mpv(url: &str) {
    if mpv_ipc(serde_json::json!({ "command": ["loadfile", url, "replace"] })).is_ok() {
        return;
    }
    let _ = std::fs::remove_file(MPV_SOCKET);
    let _ = Command::new("mpv")
        .args([
            "--hwdec=auto",
            "--no-terminal",
            &format!("--input-ipc-server={}", MPV_SOCKET),
            "--demuxer-max-bytes=50MiB",
            "--demuxer-max-back-bytes=10MiB",
            "--cache=yes",
            "--cache-secs=30",
            url,
        ])
        .spawn();
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VodProgress {
    pub id: String,
    pub title: String,
    pub url: String,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub updated_at: u64,
}

fn vod_progress_path() -> PathBuf {
    data_dir().join("vod_progress.json")
}

async fn get_vod_progress() -> Json<Vec<VodProgress>> {
    let path = vod_progress_path();
    let data = fs::read_to_string(path).unwrap_or_else(|_| "[]".into());
    Json(serde_json::from_str(&data).unwrap_or_default())
}

async fn save_vod_progress(Json(item): Json<VodProgress>) -> Json<Vec<VodProgress>> {
    let path = vod_progress_path();
    let mut list: Vec<VodProgress> = fs::read_to_string(&path)
        .map(|s| serde_json::from_str(&s).unwrap_or_default())
        .unwrap_or_default();
    if let Some(pos) = list.iter().position(|x| x.id == item.id || x.url == item.url) {
        list[pos] = item;
    } else {
        list.insert(0, item);
    }
    list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let _ = fs::write(&path, serde_json::to_string_pretty(&list).unwrap_or_else(|_| "[]".into()));
    Json(list)
}

fn normalize_xtream_host(raw: &str) -> String {
    let mut h = raw.trim().trim_end_matches('/').to_string();
    if !h.starts_with("http://") && !h.starts_with("https://") {
        h = format!("http://{}", h);
    }
    h
}

async fn xtream_auth(Query(q): Query<HashMap<String, String>>) -> Response {
    let (Some(host), Some(user), Some(pass)) = (q.get("host"), q.get("user"), q.get("pass")) else {
        return (StatusCode::BAD_REQUEST, "MISSING_XTREAM_PARAMS").into_response();
    };
    let base = normalize_xtream_host(host);
    let url = format!("{}/player_api.php?username={}&password={}", base, urlencoding::encode(user), urlencoding::encode(pass));
    match reqwest::get(&url).await {
        Ok(r) => match r.text().await {
            Ok(txt) => (StatusCode::OK, [("content-type", "application/json")], txt).into_response(),
            Err(e) => (StatusCode::BAD_GATEWAY, format!("XTREAM_READ_ERR: {}", e)).into_response(),
        },
        Err(e) => (StatusCode::BAD_GATEWAY, format!("XTREAM_FETCH_ERR: {}", e)).into_response(),
    }
}

async fn xtream_categories(Query(q): Query<HashMap<String, String>>) -> Response {
    let (Some(host), Some(user), Some(pass)) = (q.get("host"), q.get("user"), q.get("pass")) else {
        return (StatusCode::BAD_REQUEST, "MISSING_XTREAM_PARAMS").into_response();
    };
    let kind = q.get("kind").map(|s| s.as_str()).unwrap_or("live");
    let action = match kind {
        "vod" => "get_vod_categories",
        "series" => "get_series_categories",
        _ => "get_live_categories",
    };
    let base = normalize_xtream_host(host);
    let url = format!(
        "{}/player_api.php?username={}&password={}&action={}",
        base,
        urlencoding::encode(user),
        urlencoding::encode(pass),
        action
    );
    match reqwest::get(&url).await {
        Ok(r) => match r.text().await {
            Ok(txt) => (StatusCode::OK, [("content-type", "application/json")], txt).into_response(),
            Err(e) => (StatusCode::BAD_GATEWAY, format!("XTREAM_CAT_ERR: {}", e)).into_response(),
        },
        Err(e) => (StatusCode::BAD_GATEWAY, format!("XTREAM_FETCH_ERR: {}", e)).into_response(),
    }
}

async fn xtream_items(Query(q): Query<HashMap<String, String>>) -> Response {
    let (Some(host), Some(user), Some(pass)) = (q.get("host"), q.get("user"), q.get("pass")) else {
        return (StatusCode::BAD_REQUEST, "MISSING_XTREAM_PARAMS").into_response();
    };
    let kind = q.get("kind").map(|s| s.as_str()).unwrap_or("live");
    let action = match kind {
        "vod" => "get_vod_streams",
        "series" => "get_series",
        _ => "get_live_streams",
    };
    let base = normalize_xtream_host(host);
    let mut url = format!(
        "{}/player_api.php?username={}&password={}&action={}",
        base,
        urlencoding::encode(user),
        urlencoding::encode(pass),
        action
    );
    if let Some(cat) = q.get("category_id") {
        if !cat.is_empty() && cat != "all" {
            url.push_str(&format!("&category_id={}", urlencoding::encode(cat)));
        }
    }
    let raw_val: serde_json::Value = match reqwest::get(&url).await {
        Ok(r) => match r.json().await {
            Ok(v) => v,
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("XTREAM_JSON_ERR: {}", e)).into_response(),
        },
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("XTREAM_FETCH_ERR: {}", e)).into_response(),
    };
    let arr = raw_val.as_array().cloned().unwrap_or_default();
    let mapped: Vec<serde_json::Value> = arr
        .into_iter()
        .map(|item| {
            let id_val = item.get("stream_id").or_else(|| item.get("series_id")).cloned().unwrap_or(serde_json::json!(""));
            let id_str = if let Some(n) = id_val.as_i64() {
                n.to_string()
            } else {
                id_val.as_str().unwrap_or("").to_string()
            };
            let ext = item.get("container_extension").and_then(|v| v.as_str()).unwrap_or("mp4");
            let stream_url = match kind {
                "vod" => format!("{}/movie/{}/{}/{}.{}", base, user, pass, id_str, ext),
                "series" => format!("{}/series/{}/{}/{}.{}", base, user, pass, id_str, ext),
                _ => format!("{}/live/{}/{}/{}.ts", base, user, pass, id_str),
            };
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("Без назви").to_string();
            let icon = item.get("stream_icon").or_else(|| item.get("cover")).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let cat_id = item.get("category_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            serde_json::json!({
                "id": id_str,
                "name": name,
                "icon": icon,
                "category_id": cat_id,
                "kind": kind,
                "stream_url": stream_url,
            })
        })
        .collect();
    Json(mapped).into_response()
}

fn resolve_local_video_if_needed(raw_url: &str) -> String {
    let trimmed = raw_url.split('#').next().unwrap_or(raw_url).trim();
    if let Some(idx) = trimmed.find("/video/") {
        let name = &trimmed[idx + 7..];
        let decoded = urlencoding::decode(name).map(|c| c.into_owned()).unwrap_or_else(|_| name.to_string());
        if !decoded.contains('/') && !decoded.contains("..") {
            let mut candidates: Vec<PathBuf> = Vec::new();
            if let Some(v) = dirs::video_dir() { candidates.push(v.join(&decoded)); }
            candidates.push(dirs::video_dir().unwrap_or_else(|| dirs::video_dir().unwrap_or_else(|| PathBuf::from("/home/svvald/Відео"))).join(&decoded));
            let extra_path = data_dir().join("extra_folders.json");
            if let Ok(s) = fs::read_to_string(&extra_path) {
                if let Ok(v) = serde_json::from_str::<Vec<String>>(&s) {
                    for p in v { candidates.push(PathBuf::from(p).join(&decoded)); }
                }
            }
            for c in candidates {
                if c.is_file() {
                    return c.to_string_lossy().to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

async fn yt_search(Query(q): Query<HashMap<String, String>>) -> Response {
    log_msg(&format!("🔍 yt_search: запит {:?}", q));
    let query_str = match q.get("q") {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => return (StatusCode::BAD_REQUEST, "MISSING_QUERY").into_response(),
    };
    if let Ok(mut lock) = LAST_ACTION.lock() {
        *lock = Some(format!("yt_search:{}", query_str));
    }
    let client = match reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36")
        .timeout(std::time::Duration::from_secs(6))
        .build()
    {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("CLIENT_ERR: {}", e)).into_response(),
    };

    log_msg("🔍 yt_search: пробую yt-dlp");
    let query_for_ytdlp = format!("ytsearch20:{}", query_str);
    let output = tokio::task::spawn_blocking(move || {
        let mut c = ytdlp_command();
        c.args(["--flat-playlist", "--dump-single-json", "--no-warnings", &query_for_ytdlp]);
        c.output()
    }).await;

    if let Ok(Ok(out)) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&stdout) {
                if let Some(arr) = json.get("entries").and_then(|e| e.as_array()) {
                    let mapped: Vec<serde_json::Value> = arr.iter().take(20).filter_map(|item| {
                        let vid = item.get("id")?.as_str()?.to_string();
                        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("Без назви").to_string();
                        let author = item.get("uploader").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let length_sec = item.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
                        let thumb = item.get("thumbnail").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        Some(serde_json::json!({
                            "id": vid,
                            "title": title,
                            "author": author,
                            "length_sec": length_sec,
                            "thumbnail": thumb,
                            "instance": "yt-dlp",
                        }))
                    }).collect();
                    if !mapped.is_empty() {
                        log_msg(&format!("✅ yt_search: yt-dlp знайшов {} відео", mapped.len()));
                        return Json(mapped).into_response();
                    }
                }
            }
        } else {
            let stderr = String::from_utf8_lossy(&out.stderr);
            log_msg(&format!("❌ yt-dlp search failed: {}", stderr.trim()));
        }
    }

    log_msg("🔍 yt_search: yt-dlp не дав результатів, пробую Invidious");
    for inst in &load_invidious_instances() {
        let url = format!("{}/api/v1/search?q={}&type=video", inst, urlencoding::encode(&query_str));
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(arr) = resp.json::<Vec<serde_json::Value>>().await {
                    let mapped: Vec<serde_json::Value> = arr
                        .into_iter()
                        .take(20)
                        .filter_map(|item| {
                            let vid = item.get("videoId")?.as_str()?.to_string();
                            let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("Без назви").to_string();
                            let author = item.get("author").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let length_sec = item.get("lengthSeconds").and_then(|v| v.as_u64()).unwrap_or(0);
                            let thumb = item
                                .get("videoThumbnails")
                                .and_then(|v| v.as_array())
                                .and_then(|a| a.first())
                                .and_then(|t| t.get("url"))
                                .and_then(|u| u.as_str())
                                .map(|u| {
                                    if u.starts_with("http") { u.to_string() } else { format!("{}{}", inst, u) }
                                })
                                .unwrap_or_default();
                            Some(serde_json::json!({
                                "id": vid,
                                "title": title,
                                "author": author,
                                "length_sec": length_sec,
                                "thumbnail": thumb,
                                "instance": inst,
                            }))
                        })
                        .collect();
                    if !mapped.is_empty() {
                        return Json(mapped).into_response();
                    }
                }
            }
        }
    }

    let search_arg = format!("ytsearch15:{}", query_str);
    let ytdlp_out = tokio::task::spawn_blocking(move || {
        ytdlp_command()
            .args(["--flat-playlist", "--dump-single-json", "--no-warnings", &search_arg])
            .output()
    })
    .await;

    if let Ok(Ok(out)) = ytdlp_out {
        if out.status.success() {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                if let Some(entries) = v.get("entries").and_then(|e| e.as_array()) {
                    let mapped: Vec<serde_json::Value> = entries
                        .iter()
                        .take(20)
                        .filter_map(|item| {
                            let vid = item.get("id")?.as_str()?.to_string();
                            let title = item.get("title").and_then(|x| x.as_str()).unwrap_or("Без назви").to_string();
                            let author = item
                                .get("uploader")
                                .or_else(|| item.get("channel"))
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                            let length_sec = item.get("duration").and_then(|x| x.as_f64()).map(|d| d as u64).unwrap_or(0);
                            let thumbnail = item.get("thumbnails")
                                .and_then(|t| t.as_array())
                                .and_then(|a| a.last())
                                .and_then(|t| t.get("url"))
                                .and_then(|u| u.as_str())
                                .unwrap_or("")
                                .to_string();
                            Some(serde_json::json!({
                                "id": vid,
                                "title": title,
                                "author": author,
                                "length_sec": length_sec,
                                "thumbnail": thumbnail,
                                "instance": "yt-dlp",
                            }))
                        })
                        .collect();
                    if !mapped.is_empty() {
                        return Json(mapped).into_response();
                    }
                }
            }
        }
    }

    (StatusCode::BAD_GATEWAY, "NO_INVIDIOUS_INSTANCE").into_response()
}

async fn yt_resolve(Query(q): Query<HashMap<String, String>>) -> Response {
    let vid = match q.get("id") {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => return (StatusCode::BAD_REQUEST, "MISSING_ID").into_response(),
    };
    let client = match reqwest::Client::builder().timeout(std::time::Duration::from_secs(7)).build() {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("CLIENT_ERR: {}", e)).into_response(),
    };

    for inst in &load_invidious_instances() {
        let api_url = format!("{}/api/v1/videos/{}", inst, urlencoding::encode(&vid));
        if let Ok(resp) = client.get(&api_url).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    let mut chosen_url: Option<String> = None;
                    if let Some(streams) = val.get("formatStreams").and_then(|v| v.as_array()) {
                        for s in streams {
                            if let Some(u) = s.get("url").and_then(|x| x.as_str()) {
                                if !u.is_empty() {
                                    chosen_url = Some(u.to_string());
                                    break;
                                }
                            }
                        }
                    }
                    let stream_url = chosen_url.unwrap_or_else(|| format!("{}/latest_version?id={}&local=true", inst, urlencoding::encode(&vid)));
                    let title = val.get("title").and_then(|v| v.as_str()).unwrap_or("YouTube").to_string();
                    return Json(serde_json::json!({
                        "id": vid,
                        "title": title,
                        "url": stream_url,
                        "instance": inst,
                    })).into_response();
                }
            }
        }
    }

    log_msg(&format!("🔄 yt_resolve: Invidious не працює, пробую yt-dlp для {}", vid));
    let vid_clone = vid.clone();
    let ytdlp_out = tokio::task::spawn_blocking(move || {
        let mut c = ytdlp_command();
        c.args(["-g", "-f", "best[protocol^=m3u8]/best", "--no-warnings", "--no-playlist"]);
        let home = std::env::var("HOME").unwrap_or_default();
        let deno_path = format!("{}/.deno/bin", home);
        if std::path::Path::new(&format!("{}/deno", deno_path)).exists() || which_ok("deno") {
            c.env("PATH", format!("{}:{}", deno_path, std::env::var("PATH").unwrap_or_default()));
            c.args(["--js-runtimes", "deno", "--remote-components", "ejs:github"]);
        }
        c.arg(format!("https://www.youtube.com/watch?v={}", vid_clone));
        c.output()
    })
    .await;

    if let Ok(Ok(out)) = ytdlp_out {
        if out.status.success() {
            let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !url.is_empty() {
                log_msg(&format!("✅ yt-dlp resolve: {} → {}", vid, &url[..url.len().min(80)]));
                return Json(serde_json::json!({
                    "id": vid,
                    "title": "YouTube Video",
                    "url": url,
                    "instance": "yt-dlp",
                })).into_response();
            }
        } else {
            log_msg(&format!("❌ yt-dlp failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    }

    (StatusCode::BAD_GATEWAY, "YT_RESOLVE_FAILED").into_response()
}

async fn live_network_stream(State(state): State<SharedState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let initial_url = state.read().unwrap().clone();
    if initial_url.is_empty() {
        return (StatusCode::NOT_FOUND, "Немає активної трансляції для мережі").into_response();
    }
    let profile = q.get("profile").map(|s| s.as_str()).unwrap_or("compatible").to_string();
    log_msg(&format!("Старт мережевого потоку /live (профіль={})", profile));

    let stream = async_stream::stream! {
        let mut buf = vec![0u8; 32768];
        loop {
            let cur_url = state.read().unwrap().clone();
            if cur_url.is_empty() {
                break;
            }
            let input_target = resolve_local_video_if_needed(&cur_url);
            let mut args: Vec<String> = Vec::new();
            if !input_target.starts_with("http://") && !input_target.starts_with("https://") {
                args.push("-re".to_string());
            }
            args.push("-protocol_whitelist".to_string());
            args.push("file,http,https,tcp,tls,crypto,udp,rtp,rtmp,rtsp".to_string());
            if input_target.starts_with("http") {
                args.extend(["-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_delay_max", "5"].map(String::from));
            }
            args.push("-i".to_string());
            args.push(input_target);

            if profile == "direct" {
                args.extend([
                    "-c".to_string(),
                    "copy".to_string(),
                    "-f".to_string(),
                    "mpegts".to_string(),
                    "pipe:1".to_string(),
                ]);
            } else {
                args.extend([
                    "-c:v".to_string(),
                    "libx264".to_string(),
                    "-preset".to_string(),
                    "ultrafast".to_string(),
                    "-tune".to_string(),
                    "zerolatency".to_string(),
                    "-g".to_string(),
                    "50".to_string(),
                    "-c:a".to_string(),
                    "aac".to_string(),
                    "-b:a".to_string(),
                    "128k".to_string(),
                    "-f".to_string(),
                    "mpegts".to_string(),
                    "pipe:1".to_string(),
                ]);
            }

            let spawn_res = tokio::process::Command::new("ffmpeg")
                .args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn();

            match spawn_res {
                Ok(mut child) => {
                    if let Some(stdout) = child.stdout.take() {
                        let mut reader = tokio::io::BufReader::new(stdout);
                        let mut _guard = child;
                        loop {
                            match reader.read(&mut buf).await {
                                Ok(0) => break,
                                Ok(n) => {
                                    yield Ok::<_, std::io::Error>(axum::body::Bytes::copy_from_slice(&buf[..n]));
                                }
                                Err(_) => break,
                            }
                        }
                    }
                }
                Err(e) => {
                    log_msg(&format!("Помилка запуску ffmpeg у /live: {}", e));
                }
            }

            if state.read().unwrap().clone().is_empty() {
                break;
            }
            log_msg("Обрив потоку ffmpeg — автоперезапуск через 1с...");
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    };

    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "video/mp2t")
        .header("cache-control", "no-cache")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn csrf_guard(req: Request<Body>, next: axum::middleware::Next) -> Response {
    const GUARDED: [&str; 14] = [
        "/control", "/playlists/add", "/playlists/del", "/folders/add",
        "/favorites/toggle", "/api/port", "/api/yt/instances", "/api/epg/load",
        "/api/channel/select", "/api/volume", "/api/fullscreen",
        "/api/youtube/play", "/api/system/power", "/api/playlists/validate",
    ];
    let path = req.uri().path();
    if GUARDED.iter().any(|g| path.starts_with(g)) {
        let origin = req.headers().get("origin").and_then(|v| v.to_str().ok()).unwrap_or("");
        let referer = req.headers().get("referer").and_then(|v| v.to_str().ok()).unwrap_or("");
        let allowed = |s: &str| {
            s.is_empty()
                || s.starts_with("http://localhost")
                || s.starts_with("http://127.0.0.1")
                || s.starts_with("http://0.0.0.0")
                || s.starts_with("tauri://localhost")
                || s.starts_with("http://192.168.")
                || s.starts_with("http://10.")
                || s.starts_with("http://192.168.88.88")
        };
        if !allowed(origin) && !allowed(referer) {
            log_msg(&format!("🛑 CSRF заблоковано: {} (origin={}, referer={})", path, origin, referer));
            return (StatusCode::FORBIDDEN, "CROSS_SITE_BLOCKED").into_response();
        }
    }
    next.run(req).await
}

fn xmltv_ts(s: &str) -> Option<i64> {
    let s = s.trim();
    let n = |a: usize, b: usize| -> Option<i64> { s.get(a..b)?.parse::<i64>().ok() };
    let (mut y, m, d) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
    let (hh, mm, ss) = (n(8, 10)?, n(10, 12)?, n(12, 14)?);
    let mut off = 0i64;
    let rest = s.get(14..).unwrap_or("").trim();
    if rest.len() >= 5 {
        let sign = if rest.starts_with('-') { -1 } else { 1 };
        let h = rest.get(1..3)?.parse::<i64>().ok()?;
        let mi = rest.get(3..5)?.parse::<i64>().ok()?;
        off = sign * (h * 3600 + mi * 60);
    }
    if m <= 2 { y -= 1; }
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hh * 3600 + mm * 60 + ss - off)
}

async fn get_epg_now(
    Extension(epg_state): Extension<EpgState>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let Some(channel) = q.get("channel").map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) else {
        return Err((StatusCode::BAD_REQUEST, "Параметр 'channel' обов'язковий".to_string()));
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let guard = epg_state.read().map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "EPG lock".to_string()))?;
    let mut current = serde_json::Value::Null;
    let mut next: Option<(i64, &Programme)> = None;
    if let Some(list) = guard.programmes_by_channel.get(&channel) {
        for pr in list {
            let (Some(st), Some(en)) = (xmltv_ts(&pr.start), xmltv_ts(&pr.stop)) else { continue };
            if st <= now && now < en {
                current = serde_json::to_value(pr).unwrap_or_default();
            } else if st > now && next.map(|(t, _)| st < t).unwrap_or(true) {
                next = Some((st, pr));
            }
        }
    }
    let next_v = next.map(|(_, p)| serde_json::to_value(p).unwrap_or_default()).unwrap_or(serde_json::Value::Null);
    Ok(Json(serde_json::json!({ "current": current, "next": next_v })))
}

#[derive(Debug, Deserialize)]
struct ChannelSel { url: String, name: Option<String> }

async fn channel_select(State(state): State<SharedState>, Json(sel): Json<ChannelSel>) -> String {
    if sel.url.trim().is_empty() { return "MISSING_URL".into(); }
    *state.write().unwrap() = sel.url.clone();
    let rec = serde_json::json!({ "url": sel.url, "name": sel.name.unwrap_or_default() });
    let _ = fs::write(data_dir().join("last_channel.json"), rec.to_string());
    "OK".into()
}

async fn last_channel_get() -> Json<serde_json::Value> {
    let txt = fs::read_to_string(data_dir().join("last_channel.json")).unwrap_or_default();
    Json(serde_json::from_str(&txt).unwrap_or(serde_json::Value::Null))
}

async fn volume_handler(Path(dir): Path<String>) -> (StatusCode, String) {
    match dir.as_str() {
        "up" => run_cmd("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "+5%"]),
        "down" => run_cmd("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "-5%"]),
        "mute" => run_cmd("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"]),
        _ => return (StatusCode::BAD_REQUEST, "BAD_DIR".into()),
    }
    (StatusCode::OK, "OK".into())
}

async fn fullscreen_toggle() -> String {
    // Безпечна версія: не використовуємо xdotool F11 (може закрити вікно)
    "OK (no xdotool F11)".into()
}

async fn yt_play(State(state): State<SharedState>, Query(q): Query<HashMap<String, String>>) -> Response {
    if let Some(id) = q.get("id") {
        if let Ok(mut lock) = LAST_ACTION.lock() {
            *lock = Some(format!("yt_play:{}", id));
        }
    }
    let resp = yt_resolve(Query(q)).await;
    if !resp.status().is_success() { return resp; }
    let bytes = match axum::body::to_bytes(resp.into_body(), 1 << 20).await {
        Ok(b) => b,
        Err(_) => return StatusCode::BAD_GATEWAY.into_response(),
    };
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
    if let Some(u) = v.get("url").and_then(|x| x.as_str()) { *state.write().unwrap() = u.to_string(); }
    (StatusCode::OK, [("content-type", "application/json")], bytes).into_response()
}

async fn power_handler(Query(q): Query<HashMap<String, String>>) -> (StatusCode, String) {
    if !pin_ok(q.get("pin")) { return (StatusCode::FORBIDDEN, "FORBIDDEN".into()); }
    match q.get("action").map(|s| s.as_str()) {
        Some("shutdown") => { log_msg("API: вимкнення ПК"); run_power_cmd("poweroff"); (StatusCode::OK, "OK".into()) }
        Some("reboot") => { log_msg("API: перезавантаження ПК"); run_power_cmd("reboot"); (StatusCode::OK, "OK".into()) }
        _ => (StatusCode::BAD_REQUEST, "BAD_ACTION".into()),
    }
}

async fn proxy_video(
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let Some(url) = params.get("url") else {
        return (StatusCode::BAD_REQUEST, "MISSING_URL").into_response();
    };
    log_msg(&format!("🌐 proxy_video: запит {}", url));

    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
    {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("CLIENT_ERR: {}", e)).into_response(),
    };

    let resp = match client
        .get(url)
        .header("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("UPSTREAM_ERR: {}", e)).into_response(),
    };

    if !resp.status().is_success() {
        return (StatusCode::BAD_GATEWAY, format!("UPSTREAM_STATUS: {}", resp.status())).into_response();
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("BODY_ERR: {}", e)).into_response(),
    };

    if content_type.contains("mpegurl") || content_type.contains("m3u8") {
        let text = String::from_utf8_lossy(&bytes);
        let base = url.rsplit_once('/').map(|(b, _)| b).unwrap_or("");
        let mut out = String::with_capacity(text.len() * 2);

        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                if trimmed.contains("URI=\"") {
                    out.push_str(&rewrite_uri_attrs(trimmed));
                } else {
                    out.push_str(line);
                }
                out.push('\n');
                continue;
            }

            let abs = if trimmed.starts_with("http") {
                trimmed.to_string()
            } else if trimmed.starts_with('/') {
                if let Some(scheme_end) = url.find("://") {
                    let after_scheme = &url[scheme_end + 3..];
                    let host_end = after_scheme.find('/').map(|i| i + scheme_end + 3).unwrap_or(url.len());
                    format!("{}{}", &url[..host_end], trimmed)
                } else {
                    trimmed.to_string()
                }
            } else {
                format!("{}/{}", base, trimmed)
            };

            out.push_str(&format!(
                "http://127.0.0.1:{}/proxy_video?url={}\n",
                get_server_port(),
                urlencoding::encode(&abs)
            ));
        }

        return (
            StatusCode::OK,
            [
                ("content-type", "application/vnd.apple.mpegurl"),
                ("access-control-allow-origin", "*"),
                ("cache-control", "no-store"),
            ],
            out,
        )
            .into_response();
    }

    (
        StatusCode::OK,
        [
            ("content-type", content_type.as_str()),
            ("access-control-allow-origin", "*"),
            ("access-control-allow-methods", "GET, OPTIONS"),
            ("access-control-allow-headers", "*"),
            ("cache-control", "public, max-age=60"),
        ],
        bytes,
    )
        .into_response()
}

fn rewrite_uri_attrs(line: &str) -> String {
    let mut result = String::with_capacity(line.len() * 2);
    let mut rest = line;
    while let Some(pos) = rest.find("URI=\"") {
        result.push_str(&rest[..pos + 5]);
        rest = &rest[pos + 5..];
        if let Some(end) = rest.find('"') {
            let original = &rest[..end];
            let abs = if original.starts_with("http") {
                original.to_string()
            } else {
                original.to_string()
            };
            result.push_str(&format!(
                "http://127.0.0.1:{}/proxy_video?url={}",
                get_server_port(),
                urlencoding::encode(&abs)
            ));
            result.push('"');
            rest = &rest[end + 1..];
        } else {
            result.push_str(rest);
            return result;
        }
    }
    result.push_str(rest);
    result
}

async fn backup_handler() -> Response {
    use std::io::Write;
    let dir = data_dir();
    let ts = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let filename = format!("backup_{}.zip", ts);
    let path = dir.join("backups").join(&filename);
    let _ = fs::create_dir_all(path.parent().unwrap());

    let file = match fs::File::create(&path) {
        Ok(f) => f,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("CREATE_ERR: {}", e)).into_response(),
    };
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let files = ["playlists.json", "favorites.json", "extra_folders.json", "invidious_instances.json", "pin.txt", "port.txt", "epg_cache.xml"];
    for f in &files {
        let p = dir.join(f);
        if p.exists() {
            if let Ok(data) = fs::read(&p) {
                let _ = zip.start_file(*f, options);
                let _ = zip.write_all(&data);
            }
        }
    }
    let _ = zip.finish();

    (StatusCode::OK, [("content-type", "application/json")], format!(r#"{{"ok":true,"file":"{}"}}"#, filename)).into_response()
}

async fn restore_handler(mut multipart: axum::extract::Multipart) -> Response {
    use std::io::Read;
    let dir = data_dir();
    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        if field.name() == Some("file") {
            let data = match field.bytes().await {
                Ok(b) => b,
                Err(e) => return (StatusCode::BAD_REQUEST, format!("READ_ERR: {}", e)).into_response(),
            };
            let cursor = std::io::Cursor::new(data);
            let mut archive = match zip::ZipArchive::new(cursor) {
                Ok(a) => a,
                Err(e) => return (StatusCode::BAD_REQUEST, format!("ZIP_ERR: {}", e)).into_response(),
            };
            for i in 0..archive.len() {
                if let Ok(mut file) = archive.by_index(i) {
                    let outpath = dir.join(file.name());
                    if let Ok(mut outfile) = fs::File::create(&outpath) {
                        let mut buf = Vec::new();
                        let _ = file.read_to_end(&mut buf);
                        let _ = outfile.write_all(&buf);
                    }
                }
            }
            return (StatusCode::OK, "RESTORED").into_response();
        }
    }
    (StatusCode::BAD_REQUEST, "NO_FILE").into_response()
}

async fn serve_tv_index() -> impl IntoResponse {
    let html = {
        #[cfg(debug_assertions)]
        {
            match std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../dist/index.html")) {
                Ok(s) => s,
                Err(_) => r#"<!DOCTYPE html><html><body><div id="app"></div>
                <p>dev-mode: dist/ не знайдено, використовуйте Vite на :1420</p></body></html>"#.to_string(),
            }
        }
        #[cfg(not(debug_assertions))]
        {
            include_str!("../../dist/index.html").to_string()
        }
    };
    ([(axum::http::header::CONTENT_TYPE, "text/html")], html).into_response()
}

async fn serve_tv_assets(axum::extract::Path(path): axum::extract::Path<String>) -> impl IntoResponse {
    let paths = [
        format!("dist/{}", path),
        format!("../dist/{}", path),
    ];
    for p in &paths {
        if let Ok(content) = std::fs::read(p) {
            let ct = if p.ends_with(".js") { "application/javascript" }
                     else if p.ends_with(".css") { "text/css" }
                     else { "application/octet-stream" };
            return ([(axum::http::header::CONTENT_TYPE, ct)], content).into_response();
        }
    }
    (axum::http::StatusCode::NOT_FOUND, "Asset not found").into_response()
}

async fn dlna_description() -> Response {
    let port = get_server_port();
    let ip = local_ip_address::local_ip().map(|ip| ip.to_string()).unwrap_or_else(|_| "127.0.0.1".to_string());
    let _base = format!("http://{}:{}", ip, port);
    let xml = format!(r#"<?xml version="1.0"?>
<root xmlns="urn:schemas-upnp-org:device-1-0">
  <specVersion><major>1</major><minor>0</minor></specVersion>
  <device>
    <deviceType>urn:schemas-upnp-org:device:MediaServer:1</deviceType>
    <friendlyName>IPTV2 Server</friendlyName>
    <manufacturer>IPTV2</manufacturer>
    <modelName>IPTV2</modelName>
    <UDN>uuid:iptv2-server</UDN>
    <serviceList>
      <service>
        <serviceType>urn:schemas-upnp-org:service:ContentDirectory:1</serviceType>
        <serviceId>urn:upnp-org:serviceId:ContentDirectory</serviceId>
        <controlURL>/dlna/control</controlURL>
        <eventSubURL>/dlna/event</eventSubURL>
        <SCPDURL>/dlna/scpd.xml</SCPDURL>
      </service>
    </serviceList>
  </device>
</root>"#);
    ([(axum::http::header::CONTENT_TYPE, "text/xml")], xml).into_response()
}

const DEFAULT_PORT: u16 = 19876;
const REMOTE_PORT: u16 = 19872;

fn port_config_path() -> PathBuf {
    data_dir().join("port.txt")
}

pub fn get_server_port() -> u16 {
    if let Ok(env_p) = std::env::var("IPTV2_PORT") {
        if let Ok(p) = env_p.trim().parse::<u16>() {
            if p > 0 { return p; }
        }
    }
    if let Ok(txt) = fs::read_to_string(port_config_path()) {
        if let Ok(p) = txt.trim().parse::<u16>() {
            if p > 0 { return p; }
        }
    }
    DEFAULT_PORT
}

fn ensure_firewall_rules(port: u16) {
    let has_ufw = Command::new("which").arg("ufw").output()
        .map(|o| o.status.success()).unwrap_or(false);
    if has_ufw {
        if let Ok(out) = Command::new("ufw").arg("status").output() {
            let active = String::from_utf8_lossy(&out.stdout).contains("Status: active");
            if active {
                log_msg(&format!(
                    "ℹ️ ufw активний. Якщо пульт не підключається — виконайте вручну:\n\
                     sudo ufw allow in {p}/tcp && sudo ufw allow out {p}/tcp\n\
                     sudo ufw allow in 1900/udp && sudo ufw allow out 1900/udp",
                    p = port
                ));
            }
        }
    }
}

async fn get_port_handler() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "port": get_server_port(), "default_port": DEFAULT_PORT }))
}

async fn server_info_handler() -> Json<serde_json::Value> {
    let ip = local_ip().map(|i| i.to_string()).unwrap_or_else(|_| "127.0.0.1".to_string());
    Json(serde_json::json!({
        "ip": ip,
        "port": get_server_port(),
        "remote_url": format!("http://{}:{}", ip, get_server_port()),
    }))
}

async fn set_port_handler(Query(q): Query<HashMap<String, String>>) -> Json<serde_json::Value> {
    if let Some(p_str) = q.get("port") {
        if let Ok(p) = p_str.trim().parse::<u16>() {
            if p > 0 {
                let _ = fs::write(port_config_path(), p.to_string());
                ensure_firewall_rules(p);
                return Json(serde_json::json!({ "ok": true, "port": p, "restart_required": true }));
            }
        }
    }
    Json(serde_json::json!({ "ok": false, "error": "INVALID_PORT" }))
}

const LOG_MAX_BYTES: u64 = 2 * 1024 * 1024;

fn log_dir() -> PathBuf {
    if let Some(d) = dirs::data_local_dir() {
        let p = d.join("iptv2");
        let _ = fs::create_dir_all(&p);
        return p;
    }
    data_dir()
}

pub fn log_msg(line: &str) {
    let dir = log_dir();
    let log_path = dir.join("server.log");
    let bak_path = dir.join("server.log.1");
    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() >= LOG_MAX_BYTES {
            let _ = fs::remove_file(&bak_path);
            let _ = fs::rename(&log_path, &bak_path);
        }
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let entry = format!("[{}] {}\n", ts, line);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = f.write_all(entry.as_bytes());
    }
    println!("{}", line);
}

pub fn run_power_cmd(subcmd: &str) {
    let sub = subcmd.to_string();
    std::thread::spawn(move || {
        let _ = Command::new("timeout")
            .args(["-k", "3", "8", "systemctl", sub.as_str()])
            .output();
    });
}

const DEFAULT_INVIDIOUS: &[&str] = &[
    "https://invidious.nerdvpn.de",
    "https://yewtu.be",
    "https://invidious.fdn.fr",
    "https://iv.ggtyler.dev",
    "https://inv.tux.pizza",
    "https://inv.nadeko.net",
    "https://yt.artemislena.eu",
];

fn invidious_list_path() -> PathBuf {
    data_dir().join("invidious_instances.json")
}

fn load_invidious_instances() -> Vec<String> {
    let p = invidious_list_path();
    if let Ok(txt) = fs::read_to_string(&p) {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(&txt) {
            let clean: Vec<String> = v
                .into_iter()
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                .collect();
            if !clean.is_empty() {
                return clean;
            }
        }
    }
    let defaults: Vec<String> = DEFAULT_INVIDIOUS.iter().map(|s| s.to_string()).collect();
    let _ = fs::write(&p, serde_json::to_string_pretty(&defaults).unwrap_or_default());
    defaults
}

async fn yt_instances_get() -> Json<serde_json::Value> {
    let list = load_invidious_instances();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .ok();
    let mut checked = Vec::new();
    for inst in &list {
        let mut ok = false;
        if let Some(ref c) = client {
            let probe = format!("{}/api/v1/stats", inst);
            if let Ok(r) = c.get(&probe).send().await {
                ok = r.status().is_success();
            }
        }
        checked.push(serde_json::json!({ "url": inst, "online": ok }));
    }
    Json(serde_json::json!({ "instances": list, "checked": checked }))
}

async fn yt_instances_post(Query(q): Query<HashMap<String, String>>) -> Json<serde_json::Value> {
    let raw = q.get("url").cloned().unwrap_or_default();
    let clean = raw.trim().trim_end_matches('/').to_string();
    if !clean.starts_with("http://") && !clean.starts_with("https://") {
        return Json(serde_json::json!({ "ok": false, "error": "INVALID_URL" }));
    }
    let mut list = load_invidious_instances();
    if !list.contains(&clean) {
        list.insert(0, clean.clone());
        let _ = fs::write(invidious_list_path(), serde_json::to_string_pretty(&list).unwrap_or_default());
        log_msg(&format!("Додано Invidious-інстанс: {}", clean));
    }
    Json(serde_json::json!({ "ok": true, "instances": list }))
}

pub async fn start_server(state: SharedState) {
    let epg_state = EpgState::default();
    init_epg_state(&epg_state).await;
    let ip = local_ip().unwrap_or_else(|_| "127.0.0.1".parse().unwrap()).to_string();
    let ssdp_shutdown = Arc::new(tokio::sync::Notify::new());
    let ssdp_shutdown_beacon = ssdp_shutdown.clone();
    let ssdp_shutdown_listener = ssdp_shutdown.clone();
    tokio::spawn(start_ssdp_beacon(ip.clone(), ssdp_shutdown_beacon));
    tokio::spawn(start_ssdp_listener(ip.clone(), ssdp_shutdown_listener));

    let cors = CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any);

    let static_dir = dist_dir();
    let index_file = static_dir.join("index.html");
    let static_service = ServeDir::new(static_dir).not_found_service(ServeFile::new(index_file));

    let app = Router::new()
        .route("/stream", get(stream_current))
        .route("/live", get(live_network_stream))
        .route("/control", get(control_handler))
        .route("/current", get(current_channel))
        .route("/playlists", get(list_playlists))
        .route("/api/playlists", get(list_playlists))
        .route("/playlists/add", get(add_playlist))
        .route("/playlists/del", get(del_playlist))
        .route("/api/playlists/validate", get(validate_playlist_handler))
        .route("/channels", get(channels_for_playlist))
        .route("/api/open_url", get(open_url_handler))
        .route("/api/close_browser", get(close_browser_handler))
        .route("/api/close_modules", get(close_modules_handler))
        .route("/api/fullscreen_browser", get(fullscreen_browser_handler))
        .route("/api/last_action", get(last_action_handler))
        .route("/api/channels", get(channels_for_playlist))
        .route("/videos", get(list_videos))
        .route("/api/videos", get(list_videos))
        .route("/folders/add", get(add_folder))
        .route("/video/:name", get(serve_video))
        .route("/favorites", get(list_favorites))
        .route("/favorites/toggle", axum::routing::post(toggle_favorite))
        .route("/api/epg", get(get_epg_handler))
        .route("/api/epg/load", get(load_epg_handler))
        .route("/api/xtream/auth", get(xtream_auth))
        .route("/api/xtream/categories", get(xtream_categories))
        .route("/api/xtream/items", get(xtream_items))
        .route("/api/vod/progress", get(get_vod_progress).post(save_vod_progress))
        .route("/api/yt/search", get(yt_search))
        .route("/api/yt/play", get(yt_play))
        .route("/api/yt/open", get(yt_open_handler))
        .route("/api/yt/resolve", get(yt_resolve))
        .route("/api/yt/instances", get(yt_instances_get).post(yt_instances_post))
        .route("/api/port", get(get_port_handler).post(set_port_handler))
        .route("/api/server-info", get(server_info_handler))
        .route("/api/epg/now", get(get_epg_now))
        .route("/api/channel/select", axum::routing::post(channel_select))
        .route("/api/last-channel", get(last_channel_get))
        .route("/api/volume/{dir}", axum::routing::get(volume_handler).post(volume_handler))
        .route("/api/favorites/toggle", axum::routing::post(toggle_favorite))
        .route("/api/favorites", get(list_favorites))
        .route("/api/fullscreen/toggle", axum::routing::post(fullscreen_toggle))
        .route("/api/youtube/search", get(yt_search).post(yt_search))
        .route("/api/youtube/play", axum::routing::post(yt_play))
        .route("/api/system/power", axum::routing::post(power_handler))
        .route("/tv", get(serve_tv_index))
        .route("/tv/*path", get(serve_tv_assets))
        .route("/api/backup", get(backup_handler))
        .route("/description.xml", get(dlna_description))
        .route("/api/restore", axum::routing::post(restore_handler))
        .route("/proxy_video", get(proxy_video))
        .layer(axum::middleware::from_fn(csrf_guard))
        .layer(tower_http::cors::CorsLayer::permissive())
        .layer(tower_http::cors::CorsLayer::permissive())
        .layer(Extension(epg_state))
        .layer(cors)
        .fallback_service(static_service)
        .with_state(state);

    let port = get_server_port();
    ensure_firewall_rules(port);
    log_msg(&format!("🌐 IPTV2 сервер готовий: http://{}:{}", ip, port));
    let addr = format!("0.0.0.0:{}", port);
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => { log_msg(&format!("❌ Не вдалося зайняти {}: {}", addr, e)); return; }
    };
    let remote_addr = format!("0.0.0.0:{}", REMOTE_PORT);
    log_msg(&format!("📱 Спроба запустити веб-пульт на {}", remote_addr));
    let remote_addr_clone = remote_addr.clone();
    tokio::spawn(async move {
        match tokio::net::TcpListener::bind(&remote_addr_clone).await {
            Ok(remote_listener) => {
                let remote_app = axum::Router::new()
                    .route("/", get(|| async {
                        axum::response::Html(include_str!("../../android-remote/www/index.html"))
                    }))
                    .route("/app.js", get(|| async {
                        ([(axum::http::header::CONTENT_TYPE, "application/javascript")],
                         include_str!("../../android-remote/www/app.js"))
                    }))
                    .route("/style.css", get(|| async {
                        ([(axum::http::header::CONTENT_TYPE, "text/css")],
                         include_str!("../../android-remote/www/style.css"))
                    }));
                log_msg(&format!("📱 Веб-пульт: http://{}:{}/", "0.0.0.0", REMOTE_PORT));
                let _ = axum::serve(remote_listener, remote_app).await;
            },
            Err(e) => { log_msg(&format!("❌ Не вдалося запустити веб-пульт на {}: {}", remote_addr_clone, e)); }
        }
    });

    if let Err(e) = axum::serve(listener, app).await {
        log_msg(&format!("❌ Сервер зупинено: {}", e));
    }
}

#[derive(serde::Deserialize)]
struct YtSearchQuery { q: String }

#[derive(serde::Deserialize)]
struct YtPlayReq { id: String }

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct YtVideo {
    id: String,
    title: String,
    thumbnail: String,
}

const INVIDIOUS_INSTANCES: &[&str] = &[
    "https://inv.tux.pizza",
    "https://invidious.nerdvpn.de",
    "https://inv.nadeko.net",
    "https://yewtu.be",
];

async fn invidious_search(q: &str) -> Vec<YtVideo> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .ok();
    let client = match client { Some(c) => c, None => return vec![] };

    for base in INVIDIOUS_INSTANCES {
        let url = format!("{}/api/v1/search?q={}&type=video", base, urlencoding::encode(q));
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(vids) = resp.json::<Vec<serde_json::Value>>().await {
                    let out: Vec<YtVideo> = vids.into_iter().filter_map(|v| {
                        let id = v.get("videoId")?.as_str()?.to_string();
                        let title = v.get("title").and_then(|t| t.as_str()).unwrap_or("").to_string();
                        let thumb = v.get("videoThumbnails")
                            .and_then(|t| t.get(0))
                            .and_then(|t| t.get("url"))
                            .and_then(|t| t.as_str())
                            .unwrap_or("").to_string();
                        Some(YtVideo { id, title, thumbnail: thumb })
                    }).take(20).collect();
                    if !out.is_empty() { return out; }
                }
            }
        }
    }
    vec![]
}

async fn yt_search_handler(
    axum::extract::Query(q): axum::extract::Query<YtSearchQuery>,
) -> axum::Json<Vec<YtVideo>> {
    let results = invidious_search(&q.q).await;
    axum::Json(results)
}

async fn yt_play_handler(
    axum::Json(req): axum::Json<YtPlayReq>,
) -> &'static str {
    let _ = req.id;
    "ok"
}

async fn yt_open_handler() -> &'static str {
    if let Ok(mut lock) = LAST_ACTION.lock() {
        *lock = Some("open_yt".to_string());
    }
    log_msg("🔍 yt_open: запит від пульта");
    "ok"
}

async fn open_url_handler(Query(params): Query<HashMap<String, String>>) -> String {
    if let Some(url) = params.get("url") {
        if let Ok(mut lock) = LAST_ACTION.lock() {
            *lock = Some(format!("open_url:{}", url));
        }
        log_msg(&format!("🌐 open_url: {}", url));
        // iframe у Svelte — окремий webview не створюємо
        "OK".to_string()
    } else {
        "ERROR: no url".to_string()
    }
}

async fn close_modules_handler() -> String {
    if let Some(app) = APP_HANDLE.get() {
        for name in ["browser", "video", "yt"] {
            if let Some(wv) = app.get_webview(name) {
                let _ = wv.close();
            }
        }
    }
    "OK".to_string()
}

async fn close_browser_handler() -> String {
    if let Some(app) = APP_HANDLE.get() {
        if let Some(win) = app.get_webview("browser") {
            let _ = win.close();
        }
    }
    if let Ok(mut lock) = LAST_ACTION.lock() {
        *lock = Some("close_browser".to_string());
    }
    "OK".to_string()
}

async fn fullscreen_browser_handler() -> String {
    log_msg("🌐 fullscreen_browser: виклик");
    let app = match APP_HANDLE.get() {
        Some(a) => a,
        None => { log_msg("❌ fullscreen_browser: немає APP_HANDLE"); return "ERR (no app handle)".to_string(); }
    };
    let wv = match app.get_webview("browser") {
        Some(w) => w,
        None => {
            // Fallback: браузер — iframe у головному вікні
            if let Some(win) = app.get_webview_window("main") {
                let is_fs = win.is_fullscreen().unwrap_or(false);
                let _ = win.set_fullscreen(!is_fs);
                log_msg(&format!("✅ fullscreen_browser: main window -> {}", !is_fs));
                return "OK (main window fullscreen)".to_string();
            }
            log_msg("❌ fullscreen_browser: немає WebView browser і немає main");
            return "ERR (no webview)".to_string();
        }
    };
    let window = match app.get_window("main") {
        Some(w) => w,
        None => { log_msg("❌ fullscreen_browser: немає main window"); return "ERR (no window)".to_string(); }
    };
    let size = match window.inner_size() {
        Ok(s) => s,
        Err(e) => { log_msg(&format!("❌ fullscreen_browser: inner_size: {e}")); return format!("ERR (inner_size: {e})"); }
    };
    let _ = wv.set_position(tauri::LogicalPosition::new(0.0, 0.0));
    let _ = wv.set_size(tauri::LogicalSize::new(size.width as f64, size.height as f64));
    log_msg("✅ fullscreen_browser: OK");
    "OK (WebView fullscreen)".to_string()
}

async fn last_action_handler() -> String {
    if let Ok(mut lock) = LAST_ACTION.lock() {
        if let Some(action) = lock.take() {
            return action;
        }
    }
    String::new()
}

pub async fn open_browser_webview(app: tauri::AppHandle, url: String) -> Result<(), String> {
    let window = app.get_window("main").ok_or("main window not found")?;

    for name in ["browser", "video", "yt"] {
        if let Some(wv) = app.get_webview(name) {
            let _ = wv.close();
        }
    }

    let parsed = url.parse().map_err(|e| format!("invalid url: {e}"))?;

    let builder = tauri::webview::WebviewBuilder::new("browser", tauri::WebviewUrl::External(parsed))
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);

    let size = window.inner_size().map_err(|e| e.to_string())?;
    let pos = tauri::LogicalPosition::new(0.0, 0.0);
    let sz = tauri::LogicalSize::new(size.width as f64, size.height as f64);

    window.add_child(builder, pos, sz).map_err(|e| e.to_string())?;
    Ok(())
}
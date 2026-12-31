use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Channel {
    pub name: String,
    pub url: String,
    pub tvg_id: Option<String>,
    pub logo: Option<String>,
    pub group: Option<String>,
    pub is_favorite: bool,
    pub is_alive: bool,
}

#[derive(Serialize, Deserialize, Default)]
pub struct ManagerState {
    pub playlists: Vec<String>,
    pub favorites: Vec<String>,
    pub channels: Vec<Channel>,
    pub last_channel_url: Option<String>,
    pub last_channel_name: Option<String>,
    pub epg_url: Option<String>,
}

pub fn state_path() -> PathBuf {
    crate::backup::data_dir().join("state.json")
}


pub fn default_playlists() -> Vec<String> {
    vec![
        "https://iptv-org.github.io/iptv/countries/ua.m3u".to_string(),
    ]
}

pub fn load_state() -> ManagerState {
    let mut state: ManagerState = std::fs::read_to_string(state_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    // Якщо playlists порожній — використати плейлист за замовчуванням
    if state.playlists.is_empty() {
        state.playlists = default_playlists();
    }
    state
}

pub fn save_state(state: &ManagerState) -> std::io::Result<()> {
    let path = state_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(state)?)
}

pub async fn fetch_all_channels(playlists: &[String]) -> Vec<Channel> {
    let mut all = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap_or_default();

    for pl_url in playlists {
        let text = if let Some(path) = pl_url.strip_prefix("file://") {
            std::fs::read_to_string(path).ok()
        } else {
            match client.get(pl_url).send().await {
                Ok(r) => r.text().await.ok(),
                Err(_) => None,
            }
        };

        if let Some(text) = text {
            // Пропускаємо EPG (XMLTV) та HTML-сторінки
            if text.trim_start().starts_with("<?xml") || text.trim_start().starts_with("<tv") {
                println!("⚠️ Пропускаємо EPG-файл: {}", pl_url);
                continue;
            }
            if text.trim_start().starts_with("<!DOCTYPE") || text.trim_start().starts_with("<html") {
                println!("⚠️ Пропускаємо HTML-файл: {}", pl_url);
                continue;
            }
            let mut current_name = String::from("Unknown");
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() { continue; }
                if line.starts_with("#EXTINF") {
                    current_name = line.split(',').last().unwrap_or("Unknown").trim().to_string();
                } else if !line.starts_with('#') {
                    if seen.insert(line.to_string()) {
                        all.push(Channel {
                            name: current_name.clone(),
                            url: line.to_string(),
                            tvg_id: None, logo: None, group: None,
                            is_favorite: false, is_alive: true,
                        });
                    }
                }
            }
        }
    }
    all
}

pub async fn check_channel(url: &str) -> bool {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap_or_default();
    match client.head(url).send().await {
        Ok(r) => r.status().is_success(),
        Err(_) => client.get(url).send().await.map(|r| r.status().is_success()).unwrap_or(false),
    }
}

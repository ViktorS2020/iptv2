# Changelog

All notable changes to IPTV2 are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [v02.2026] - 2026-12-30

### Added
- IPTV (M3U/M3U8) playlists with channel switching, search, favorites
- EPG (XMLTV) TV guide with current/next programme
- YouTube search via Invidious / yt-dlp, playback in the built-in player
- Local video playback from `Відео` folder (built-in HTTP server)
- Built-in `iframe` browser (sweet.tv, Google, etc.) fullscreen
- Web remote (`http://<IP>:19872`) + Android remote (APK)
- Voice search (Android Google Speech / Web Speech API)
- Shutdown / reboot PC from remote (PIN-protected)
- UI languages: Ukrainian / English (live switch, no reload)
- Auto-restore last watched channel on startup
- Multi-device support (multiple remotes to one server)
- TV-first UI: fullscreen player, hidden sidebar, click-on-video menu, auto-hide sidebar
- Keyboard shortcuts on TV: `M` (sidebar), `Esc` (close/back)

### Fixed
- Reactive `t()` in `App.svelte` — language changes applied immediately
- `playChannel` / `toggleFavorite` scope — no more `ReferenceError`
- AppImage: `WEBKIT_DISABLE_DMABUF_RENDERER=1` + `WEBKIT_DISABLE_COMPOSITING_MODE=1`
- Browser: iframe in fullscreen overlay (not squeezed into sidebar)
- No crash when fullscreen from cross-origin iframe (`allowfullscreen` removed)
- Removed native `<video controls>`; click-on-video toggles sidebar
- Android remote: fixed JS syntax error at `app.js:554` (nested DOMContentLoaded)

### Security
- `IPTV2-data/` (playlists, PIN, EPG cache) excluded from repo and release
- MIT license

[v02.2026]: https://github.com/ViktorS2020/iptv2/releases/tag/v02.2026

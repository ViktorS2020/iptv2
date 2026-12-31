# 📺 IPTV2 v02.2026

**by Valder & AI**

IPTV-плеєр для телевізора / моноблока з веб-пультом і Android-пультом.

![Rust](https://img.shields.io/badge/Rust-1.75%2B-orange?logo=rust)
![Tauri](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri)
![Svelte](https://img.shields.io/badge/Svelte-4-FF3E00?logo=svelte)
![Platform](https://img.shields.io/badge/platform-Linux%20x86__64-lightgrey)
![License](https://img.shields.io/badge/license-MIT-green)
![Release](https://img.shields.io/github/v/release/ViktorS2020/iptv2?sort=semver)

---

## 📸 Screenshots

![TV — Channels](docs/screenshots/tv-channels.png)
![TV — Video](docs/screenshots/tv-video.png)
![TV — YouTube](docs/screenshots/tv-youtube.png)

---

## 🇺🇦 Українська

### 📖 Історія створення

Ідея виникла з простого бажання: вдома стояв старенький моноблок (монітор і системний блок «два в одному»), який уже не використовувався за призначенням. Вирішили дати йому друге життя — зробити з нього телевізор. Для цього встановили Linux, і вибір впав на **Pop!_OS 22.04** — стабільний, зручний і з хорошою підтримкою мультимедіа.

Але коли почали шукати готову програму, виявилося, що жодна не задовольняє всіх потреб: одні не вміють IPTV, інші — YouTube, треті — незручні для керування з дивана. Тоді й виникла думка: **а що, як зробити свій плеєр?** Поспілкувавшись із ШІ, вирішили спробувати свої сили в розробці. Зупинилися на зв'язці **Rust + Tauri** — швидко, легко, нативно для Linux.

Так народився **IPTV2**. Програма при автозапуску автоматично відкриває останній переглянутий канал (або перший зі збереженого списку), дозволяє підключати кілька пристроїв до одного серверу для перегляду ТБ, і має **два пульти керування** — веб-інтерфейс і Android-додаток. Тепер це не просто телевізор, а справжній медіацентр для всієї родини.

### ✨ Можливості

| Модуль | Опис |
|---|---|
| 📡 **IPTV (M3U/HLS)** | Плейлисти M3U/M3U8, перемикання каналів, пошук, «улюблені», автовідновлення останнього каналу |
| 📺 **EPG (XMLTV)** | Телегід, поточна/наступна передача, повний список програм |
| ▶️ **YouTube** | Пошук через Invidious / yt-dlp, відтворення у вбудованому плеєрі, голосовий пошук |
| 🎬 **Локальні відео** | Відтворення файлів з папки `Відео` через вбудований HTTP-сервер |
| 🌐 **Браузер** | Вбудований `iframe`-браузер (sweet.tv, Google тощо) на весь екран |
| 📱 **Пульт** | Вебпульт `http://<IP>:19872` + Android-застосунок `IPTV2 Remote` (APK) |
| 🎤 **Голосовий пошук** | Android (Google Speech) / Web Speech API |
| ⏻ **Живлення** | Вимкнення / перезавантаження ПК з пульта (за PIN) |
| 🌐 **Мови** | Українська / English (перемикається на льоту) |
| 📺 **TV-first UI** | Повноекранний плеєр, прихований сайдбар, клік по відео відкриває меню, авто-ховання сайдбара |
| 👥 **Мультипристрої** | Кілька пристроїв можуть підключатися до одного серверу (вебпульт + APK одночасно) |

### 🖥️ Що встановити на Linux (Pop!_OS 22.04 / Ubuntu 22.04)

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  libsoup-3.0-dev patchelf libfuse2 \
  ffmpeg mpv yt-dlp xdotool \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
  gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly \
  gstreamer1.0-libav \
  vainfo intel-media-va-driver-non-free
```

**Що для чого:**
- `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libssl-dev`, `librsvg2-dev`, `libayatana-appindicator3-dev`, `libxdo-dev` — залежності Tauri v2 / WebKitGTK.
- `libfuse2`, `patchelf` — запуск AppImage.
- `ffmpeg` — проксіювання відео (YouTube, HLS).
- `mpv` — альтернативний плеєр (за потреби).
- `yt-dlp` — пошук / резолв YouTube.
- `xdotool` — емуляція мишки / клавіатури з пульта.
- GStreamer плагіни — декодування відео.
- `vainfo`, `intel-media-va-driver-non-free` — VA-API для Intel HD (iHD).

### 🚀 Встановлення та запуск

**Готовий AppImage:**

```bash
chmod +x IPTV2-x86_64.AppImage
./IPTV2-x86_64.AppImage
```

Поруч створюється портативна папка `IPTV2-data/` — там зберігаються плейлисти, останній канал, PIN, EPG-кеш. Копіюй її разом з AppImage при переносі на інший ПК.

**Збірка з джерел:**

```bash
git clone <repo-url>
cd iptv2
npm install
npx tauri build          # або ./build-appimage.sh (AppImage)
```

### 📱 Android-пульт (APK)

1. Збери APK:
   ```bash
   cd android-remote
   npm install
   npx cap sync android
   cd android && ./gradlew assembleDebug
   ```
   APK: `android-remote/android/app/build/outputs/apk/debug/app-debug.apk`.
2. Встанови на смартфон (дозволь «невідомі джерела»).
3. У застосунку: ⚙️ → «Сервер IPTV2 v02.2026» → `http://<IP-ПК>:19876` → Зберегти.
4. Вебпульт (без APK): `http://<IP-ПК>:19872`.

### 🔌 Порти

| Порт | Призначення |
|---|---|
| `19876` | Основний HTTP-сервер (API, потоки, `/tv`, `/video/…`, `/control`) |
| `19872` | Вебпульт (`http://<IP>:19872`) |

### 🎮 Керування з ТБ

- `M` — відкрити / закрити сайдбар.
- `Esc` — закрити сайдбар / назад до меню.
- Клік мишкою по відео — відкрити / закрити сайдбар.
- Рух мишки — показати кнопки `≡` / `⬅️ Back` на 3 с.

---

## 🇬🇧 English

### 📖 Origin Story

The idea came from a simple wish: an old monoblock (an all-in-one monitor + system unit) was sitting at home, no longer used for its original purpose. We decided to give it a second life — turn it into a TV. So we installed Linux, and the choice fell on **Pop!_OS 22.04** — stable, convenient, and with good multimedia support.

But when we started looking for a ready-made program, none of them fit all our needs: some lacked IPTV, others lacked YouTube, and most were awkward to control from the couch. That's when the thought arose: **what if we build our own player?** After talking with AI, we decided to try our hand at development. We settled on the **Rust + Tauri** stack — fast, lightweight, and native for Linux.

Thus **IPTV2** was born. On startup, the program automatically opens the last watched channel (or the first one from the saved list), allows multiple devices to connect to a single server for TV viewing, and offers **two remote controls** — a web interface and an Android app. It's no longer just a TV, but a real media center for the whole family.

### ✨ Features

| Module | Description |
|---|---|
| 📡 **IPTV (M3U/HLS)** | M3U/M3U8 playlists, channel switching, search, favorites, auto-restore last channel |
| 📺 **EPG (XMLTV)** | TV guide, current/next programme, full schedule |
| ▶️ **YouTube** | Search via Invidious / yt-dlp, playback in the built-in player, voice search |
| 🎬 **Local videos** | Play files from the `Відео` folder via the built-in HTTP server |
| 🌐 **Browser** | Built-in `iframe` browser (sweet.tv, Google, etc.) fullscreen |
| 📱 **Remote** | Web remote `http://<IP>:19872` + Android app `IPTV2 Remote` (APK) |
| 🎤 **Voice search** | Android (Google Speech) / Web Speech API |
| ⏻ **Power** | Shutdown / reboot PC from the remote (PIN-protected) |
| 🌐 **UI languages** | Ukrainian / English (live switch) |
| 📺 **TV-first UI** | Fullscreen player, hidden sidebar, click on video opens menu, auto-hide sidebar |
| 👥 **Multi-device** | Multiple devices can connect to one server (web remote + APK at the same time) |

### 🖥️ Linux dependencies (Pop!_OS 22.04 / Ubuntu 22.04)

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  libsoup-3.0-dev patchelf libfuse2 \
  ffmpeg mpv yt-dlp xdotool \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
  gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly \
  gstreamer1.0-libav \
  vainfo intel-media-va-driver-non-free
```

**What is for what:**
- `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libssl-dev`, `librsvg2-dev`, `libayatana-appindicator3-dev`, `libxdo-dev` — Tauri v2 / WebKitGTK deps.
- `libfuse2`, `patchelf` — AppImage runtime.
- `ffmpeg` — video proxying (YouTube, HLS).
- `mpv` — optional alternative player.
- `yt-dlp` — YouTube search / resolve.
- `xdotool` — mouse / keyboard emulation from the remote.
- GStreamer plugins — video decoding.
- `vainfo`, `intel-media-va-driver-non-free` — VA-API for Intel HD (iHD).

### 🚀 Install & run

**Ready-made AppImage:**

```bash
chmod +x IPTV2-x86_64.AppImage
./IPTV2-x86_64.AppImage
```

A portable `IPTV2-data/` folder is created next to the AppImage (playlists, last channel, PIN, EPG cache). Copy it together with the AppImage when moving to another PC.

**Build from source:**

```bash
git clone <repo-url>
cd iptv2
npm install
npx tauri build          # or ./build-appimage.sh (AppImage)
```

### 📱 Android remote (APK)

1. Build APK:
   ```bash
   cd android-remote
   npm install
   npx cap sync android
   cd android && ./gradlew assembleDebug
   ```
   APK: `android-remote/android/app/build/outputs/apk/debug/app-debug.apk`.
2. Install on the phone (allow unknown sources).
3. In the app: ⚙️ → "IPTV2 server v02.2026" → `http://<PC-IP>:19876` → Save.
4. Web remote (no APK): `http://<PC-IP>:19872`.

### 🔌 Ports

| Port | Purpose |
|---|---|
| `19876` | Main HTTP server (API, streams, `/tv`, `/video/…`, `/control`) |
| `19872` | Web remote (`http://<IP>:19872`) |

### 🎮 TV controls

- `M` — toggle sidebar.
- `Esc` — close sidebar / back to menu.
- Mouse click on video — toggle sidebar.
- Mouse move — show `≡` / `⬅️ Back` buttons for 3 s.

---

## 🛠️ Tech Stack

- **Backend:** Rust + Tauri v2
- **Frontend (TV):** Svelte + Vite
- **Remote (web):** vanilla JS + HTML + CSS
- **Remote (Android):** Capacitor 6 + `@capacitor-community/speech-recognition`
- **HTTP server:** Axum (port 19876)
- **Video:** HTML5 `<video>` + `hls.js`, GStreamer (WebKitGTK)
- **Voice search:** Web Speech API / Google Speech (APK)

## 📁 Project Structure

```text
iptv2/
├── src/                      # Svelte frontend (TV)
│   ├── App.svelte            # Головний компонент
│   └── main.js
├── src-tauri/                # Rust backend
│   ├── src/
│   │   ├── main.rs           # Tauri commands
│   │   ├── server.rs         # Axum HTTP server (19876 + 19872)
│   │   ├── manager.rs        # Канали / плейлисти
│   │   └── backup.rs         # Бекапи
│   ├── Cargo.toml
│   └── tauri.conf.json
├── android-remote/           # Android пульт (Capacitor)
│   ├── www/                  # Вебпульт (HTML/JS/CSS)
│   └── android/              # Android project
├── build-appimage.sh         # Скрипт збірки AppImage
└── README.md
```

## 🤝 Contributing

Pull requests welcome. Для великих змін — спочатку відкрий issue, щоб обговорити.

## 📄 License

MIT — див. файл [LICENSE](LICENSE).

---

**Made with ❤️ and 🤖 by Valder & AI**

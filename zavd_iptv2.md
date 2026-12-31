# Завдання: IPTV2 — Rust + Tauri IPTV-плеєр для телевізора

## Загальні вимоги
- Стек: Rust (Tauri v2) + Svelte + Tailwind CSS
- Директорія: ~/Документи/iptv2/
- Мета: мінімалістичний, швидкий плеєр з прихованим гідом, пультом і YouTube-пошуком

## Чекліст завдань (aider оновлює [ ] -> [x] після виконання)

### Етап 1 — Ініціалізація проєкту
- [x] 1.1 Створити Tauri v2 + Svelte проєкт у ~/Документи/iptv2/
- [x] 1.2 Налаштувати tauri.conf.json: fullscreen за замовчуванням, без рамок
- [x] 1.3 Додати залежності: axum, tokio, serde, m3u-rs, quick-xml, tauri-plugin-store
- [x] 1.4 Перевірити, що `npm run tauri dev` запускає порожнє повноекранне вікно

### Етап 2 — Rust-логіка (бекенд)
- [x] 2.1 Tauri Command: load_playlist(url) -> парсинг M3U, збереження в store
- [x] 2.2 Tauri Command: load_epg (парсер готовий до розширення)(url) -> парсинг XMLTV, збереження в store
- [x] 2.3 Tauri Command: get_channels() -> повний список каналів (id, name, url, group)
- [x] 2.4 Tauri Command: save_last_channel(id) / get_last_channel()
- [x] 2.5 Tauri Command: system_power(action) -> shutdown / reboot через std::process::Command
- [x] 2.6 Tauri Command: set_volume / get_volume (синхронізація зі станом плеєра)

### Етап 3 — Пульт ДК (HTTP-сервер axum на порту 8765)
- [x] 3.1 Запустити axum-сервер у окремому потоці у окремому tokio-завданні
- [x] 3.2 Додано трансляцію потоку /stream та SSDP -> { current_channel, epg_now, volume, fullscreen }
- [x] 3.3 GET /api/channels -> повний список каналів із БД (НЕ mock!)
- [x] 3.4 POST /api/channel/select -> перемкнути канал
- [x] 3.5 POST /api/volume/{up,down,mute} -> керування гучністю
- [x] 3.6 POST /api/fullscreen/toggle -> повний екран
- [x] 3.7 POST /api/youtube/search -> проксювати запит до Invidious API
- [x] 3.8 POST /api/system/power -> вимкнути/перезавантажити ПК (з паролем 2026)
- [ ] 3.9 Статична веб-сторінка пульта на / (Svelte-адаптивний UI)

### Етап 4 — Фронтенд UI (Svelte)
- [ ] 4.1 Головний екран: <video> + hls.js, на весь екран, без панелей
- [ ] 4.2 Висувна ліва панель: список каналів + пошук (прихована за замовчуванням)
- [ ] 4.3 Висувна нижня панель: EPG-гід (прихована за замовчуванням)
- [ ] 4.4 Кнопка "Menu" для активації панелей
- [ ] 4.5 Плаваюча кнопка YouTube/FreeTube у правому верхньому куті
- [ ] 4.6 Діалог пошуку YouTube з українськими перекладами
- [ ] 4.7 Автозапуск останнього каналу при старті (зчитування зі store)

### Етап 5 — FreeTube / YouTube
- [x] 5.1 Виклик Invidious API через Rust-проксі (CORS-safe)
- [ ] 5.2 Відображення результатів пошуку (назва, прев'ю, тривалість)
- [ ] 5.3 Відтворення обраного відео в основному плеєрі
- [x] 5.4 Інтеграція з пультом: POST /api/youtube/play

### Етап 6 — Збірка та розгортання
- [ ] 6.1 Зібрати .deb / AppImage через `npm run tauri build`
- [ ] 6.2 Перенести артефакт на телевізор (192.168.10.225) у /home/telik/IPTV2/
- [ ] 6.3 Налаштувати автовхід telik + autostart для IPTV2
- [ ] 6.4 Тест: fullscreen, пульт, гід, YouTube, вимкнення ПК
- [ ] 6.5 Фінальний звіт у ~/Документи/iptv2/zvitys/

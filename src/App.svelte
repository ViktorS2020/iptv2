<script>
  import { onMount, onDestroy, tick } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { invoke } from '@tauri-apps/api/core';
  import Hls from 'hls.js';

  const BACKEND = 'http://127.0.0.1:19876';

  let currentUrl = '';
  let currentName = '';
  let playlists = [];
  let channels = [];
  let editMode = false;
  let browserUrl = '';
  let currentBrowserUrl = '';
  let browserHistory = [];
  let showFullEpg = false;
  let videos = [];

  // === I18N (УКР / EN) ===
  let lang = localStorage.getItem('iptv2_lang') || 'uk';
  const I18N = {
    uk: {
      channels: 'Канали', video: 'Відео', youtube: 'YouTube', browser: '🌐', settings: '⚙️',
      homeMenu: '📺 IPTV2 v02.2026 (by Valder&AI)',
      channelsBtn: '📡 Канали', videoBtn: '🎬 Локальні відео', ytBtn: '▶️ YouTube',
      browserBtn: '🌐 Браузер', settingsBtn: '⚙️ Налаштування',
      search: 'Пошук...', backToMenu: '← Назад до меню',
      nowPlaying: 'Зараз грає:', back: '← Назад',
      server: '🔌 Сервер', port: 'Порт HTTP-сервера:', save: 'Зберегти (потрібен рестарт)',
      remote: '📱 Пульт (Android)', webRemote: '🌐 Веб-пульт (браузер)',
      playlists: '📡 Плейлисти', addPlaylist: 'Додати', remove: 'Видалити',
      ytSearch: 'Пошук у YouTube...', ytFind: 'Знайти',
      browserUrl: 'https://...', browserOpen: 'Відкрити', browserFs: '⛶ F11', browserClose: '✖️ Закрити',
      videoList: '🎬 Відео з папки',
      langLabel: 'Мова / Language',
      ipLabel: 'IP:', portLabel: 'Порт сервера:', linkLabel: 'Посилання:',
      noPlaylists: 'Немає плейлистів', dead: 'мертві',
      exportBtn: '💾 Експорт', checkBtn: '🩺 Перевірити', cleanBtn: '🧹 Очистити',
      all: 'всі', updateBtn: 'Оновити', checkInstances: 'Перевірити інстанси',
      historyLabel: 'Історія:', backTitle: 'Назад (Esc)', menuTitle: 'Меню (M)',
      exported: 'Експорт', loadedPrefix: 'Завантажено:',
      programmes: 'програм', channelsCount: 'каналів',
    },
    en: {
      channels: 'Channels', video: 'Video', youtube: 'YouTube', browser: '🌐', settings: '⚙️',
      homeMenu: '📺 IPTV2 v02.2026 (by Valder&AI)',
      channelsBtn: '📡 Channels', videoBtn: '🎬 Local videos', ytBtn: '▶️ YouTube',
      browserBtn: '🌐 Browser', settingsBtn: '⚙️ Settings',
      search: 'Search...', backToMenu: '← Back to menu',
      nowPlaying: 'Now playing:', back: '← Back',
      server: '🔌 Server', port: 'HTTP server port:', save: 'Save (restart needed)',
      remote: '📱 Remote (Android)', webRemote: '🌐 Web remote (browser)',
      playlists: '📡 Playlists', addPlaylist: 'Add', remove: 'Remove',
      ytSearch: 'Search YouTube...', ytFind: 'Search',
      browserUrl: 'https://...', browserOpen: 'Open', browserFs: '⛶ F11', browserClose: '✖️ Close',
      videoList: '🎬 Videos from folder',
      langLabel: 'Language / Мова',
      ipLabel: 'IP:', portLabel: 'Server port:', linkLabel: 'Link:',
      noPlaylists: 'No playlists', dead: 'dead',
      exportBtn: '💾 Export', checkBtn: '🩺 Check', cleanBtn: '🧹 Clean',
      all: 'all', updateBtn: 'Refresh', checkInstances: 'Check instances',
      historyLabel: 'History:', backTitle: 'Back (Esc)', menuTitle: 'Menu (M)',
      exported: 'Exported', loadedPrefix: 'Loaded:',
      programmes: 'programmes', channelsCount: 'channels',
    }
  };
  $: t = (key) => (I18N[lang] && I18N[lang][key]) || key;

  let tab = 'live';
  let search = '';
  let hls = null;
  let videoEl;
  let sidebarOpen = true;
  let error = '';
  let newPlaylistUrl = '';
  let playlistMsg = '';
  let playlistAdding = false;

  let validatingPlaylist = false;
  let uiVisible = true;
  let sidebarIdleTimer = null;
  let fullscreenHandler = null;
  let uiTimeout = null;

  // EPG (оголошуємо до onMount)
  let currentChannelObj = null;
  let epgUrl = localStorage.getItem('epg_url') || '';
  let epgStatus = '';
  let epgProgrammes = [];
  let epgLoading = false;
  let lastEpgKey = '';

  // Налаштування
  let serverIp = '';
  let settingsPort = 19876;
  let settingsMsg = '';
  let instancesList = [];

  // YouTube
  let pcYtQuery = '';
  let pcYtResults = [];
  let pcYtLoading = false;

  // Для onDestroy
  let unlistenPlay = null;
  let unlistenNext = null;
  let unlistenPrev = null;
  let pollTimer = null;
  let keyHandler = null;

  function showUI() {
    uiVisible = true;
    clearTimeout(uiTimeout);
    if (currentUrl) {
      uiTimeout = setTimeout(() => { uiVisible = false; }, 3000);
    }
  }

  $: if (sidebarOpen && (currentUrl || (tab === 'browser' && currentBrowserUrl))) {
    if (!sidebarIdleTimer) resetSidebarIdle();
  }

  function resetSidebarIdle() {
    if (sidebarIdleTimer) clearTimeout(sidebarIdleTimer);
    if (!sidebarOpen) return;
    const playing = !!currentUrl || (tab === 'browser' && !!currentBrowserUrl);
    if (!playing) return;
    sidebarIdleTimer = setTimeout(() => {
      if (sidebarOpen) sidebarOpen = false;
      sidebarIdleTimer = null;
    }, 4000);
  }

  function handleMouseMove() {
    if (currentUrl) showUI();
    resetSidebarIdle();
  }

  // === КРИТИЧНЕ: завантаження каналів з fallback ===
  async function loadChannelsFromBackend() {
    try {
      let cached = await invoke('get_cached_channels').catch(() => []);
      console.log('📦 get_cached_channels →', cached?.length ?? 0);
      if (!Array.isArray(cached) || cached.length === 0) {
        console.log('🔄 Кеш порожній, оновлюємо...');
        cached = await invoke('refresh_all_channels').catch(() => []);
        console.log('🔄 refresh_all_channels →', cached?.length ?? 0);
      }
      channels = Array.isArray(cached) ? cached : [];
      console.log('✅ Каналів у фронтенді:', channels.length);
    } catch (e) {
      console.warn('⚠️ loadChannelsFromBackend:', e);
      channels = [];
    }
  }

  async function validateCurrentPlaylist() {
    if (validatingPlaylist) return;
    validatingPlaylist = true;
    playlistMsg = 'Перевірка каналів...';
    error = '';
    try {
      const targetSrc = playlists[0] || newPlaylistUrl.trim();
      const q = targetSrc ? `?src=${encodeURIComponent(targetSrc)}` : '';
      const res = await fetch(`${BACKEND}/api/playlists/validate${q}`);
      if (!res.ok) {
        playlistMsg = `Помилка перевірки (${res.status}): ${await res.text()}`;
        return;
      }
      const stats = await res.json();
      playlistMsg = `Залишено ${stats.alive ?? 0} із ${stats.total ?? 0} (видалено ${stats.removed ?? 0})`;
      await loadAll();
    } catch (e) {
      playlistMsg = `Помилка перевірки: ${e}`;
    } finally {
      validatingPlaylist = false;
    }
  }

  async function addPlaylistUrl(urlToAdd) {
    const clean = (urlToAdd ?? newPlaylistUrl ?? '').trim();
    if (!clean || playlistAdding) return;
    playlistAdding = true;
    playlistMsg = '';
    error = '';
    try {
      await invoke('add_playlist', { url: clean });
      channels = await invoke('refresh_all_channels');
      await loadPlaylists();
      playlistMsg = `Додано. Каналів: ${channels.length}`;
      newPlaylistUrl = '';
      localStorage.setItem('iptv2_playlist_url', clean);
    } catch (e) {
      playlistMsg = `Помилка додавання: ${e}`;
    } finally {
      playlistAdding = false;
    }
  }

  async function loadPlaylists() {
    try {
      const res = await fetch(`${BACKEND}/api/playlists`);
      if (res.ok) {
        const data = await res.json();
        playlists = Array.isArray(data) ? data : [];
      }
    } catch (e) {
      console.warn('loadPlaylists', e);
    }
  }

  $: filtered = tab === 'live'
    ? channels.filter(c => c.name.toLowerCase().includes(search.toLowerCase()))
    : videos.filter(v => v.name.toLowerCase().includes(search.toLowerCase()));

  async function deletePlaylist(url) {
    if (!confirm(`${t("remove")} плейлист?\n${url}`)) return;
    try {
      await fetch(`${BACKEND}/playlists/del?url=${encodeURIComponent(url)}`);
      playlistMsg = 'Видалено';
      await loadAll();
    } catch (e) {
      playlistMsg = `Помилка: ${e}`;
    }
  }

  async function deleteAllPlaylists() {
    if (!confirm(`${t("remove")} ВСІ плейлисти? Це незворотньо.`)) return;
    for (const url of playlists) {
      try {
        await fetch(`${BACKEND}/playlists/del?url=${encodeURIComponent(url)}`);
      } catch (e) {
        // ignore
      }
    }
    playlistMsg = 'Всі плейлисти видалено';
    await loadAll();
  }

  async function loadAll() {
    await loadChannelsFromBackend();
    await loadPlaylists();
    try {
      const res = await fetch(`${BACKEND}/api/videos`);
      videos = res.ok ? await res.json() : [];
    } catch (e) {
      videos = [];
    }
  }

  async function checkHealth() {
    playlistMsg = 'Перевірка каналів (це може зайняти час)...';
    try {
      channels = await invoke('check_channels_health');
      playlistMsg = 'Перевірка завершена';
    } catch (e) {
      playlistMsg = 'Помилка перевірки: ' + e;
    }
  }

  async function cleanDead() {
    try {
      channels = await invoke('clean_dead_channels');
      playlistMsg = 'Мертві канали видалено';
    } catch (e) {
      playlistMsg = 'Помилка: ' + e;
    }
  }

  async function deleteChannel(ch) {
    if (!confirm(`${t("remove")} канал "${ch.name}"?`)) return;
    channels = await invoke('delete_channel', { url: ch.url });
    playlistMsg = `Видалено: ${ch.name}`;
  }

  async function moveChannel(ch, dir) {
    channels = await invoke('move_channel', { url: ch.url, direction: dir });
  }

  async function exportChannels() {
    try {
      const json = JSON.stringify(channels, null, 2);
      const path = await invoke('save_channels_export', { json });
      playlistMsg = `${t('exported')}: ${path}`;
    } catch (e) {
      playlistMsg = `Помилка: ${e}`;
    }
  }

  async function openInBrowser() {
    if (!browserUrl.trim()) return;
    const url = browserUrl.trim();
    try {
      // Викликаємо /api/open_url — сервер створює справжній Tauri WebView
      await fetch(`${BACKEND}/api/open_url?url=${encodeURIComponent(url)}`);
      currentBrowserUrl = url;
      browserHistory = [url, ...browserHistory].slice(0, 10);
      playlistMsg = `🌐 Відкрито: ${url}`;
    } catch (e) {
      playlistMsg = `Помилка: ${e}`;
    }
  }

  async function closeBrowser() {
    currentBrowserUrl = '';
    tab = 'live';
    sidebarOpen = false;

    try {
      currentBrowserUrl = '';
      playlistMsg = 'Браузер закрито';
    } catch (e) {
      playlistMsg = `Помилка: ${e}`;
    }
  }

  async function toggleFullscreenBrowser() {
    try {
      // Fullscreen на ГОЛОВНОМУ вікні (де iframe), не на "browser"
      await invoke('toggle_main_fullscreen');
      sidebarOpen = false;
      if (sidebarIdleTimer) { clearTimeout(sidebarIdleTimer); sidebarIdleTimer = null; }
      playlistMsg = '⛶ Fullscreen';
    } catch (e) {
      playlistMsg = `Помилка: ${e}`;
    }
  }

  async function channelNext() {
    try {
      const next = await invoke('channel_next', { currentUrl });
      if (next) await play(next.url, next.name);
    } catch (e) {
      console.warn('channelNext', e);
    }
  }

  async function channelPrev() {
    try {
      const prev = await invoke('channel_prev', { currentUrl });
      if (prev) await play(prev.url, prev.name);
    } catch (e) {
      console.warn('channelPrev', e);
    }
  }

  async function toggleFav(ch) {
    const newState = !ch.is_favorite;
    try {
      await invoke('toggle_favorite', { url: ch.url, state: newState });
      channels = channels.map(c => c.url === ch.url ? { ...c, is_favorite: newState } : c);
      playlistMsg = newState
        ? `❤️ Додано в фаворити: ${ch.name}`
        : `🤍 Прибрано з фаворів: ${ch.name}`;
    } catch (e) {
      playlistMsg = `Помилка: ${e}`;
    }
  }

  function stopPlayback() {
    if (hls) {
      try { hls.destroy(); } catch (e) { console.warn('hls.destroy', e); }
      hls = null;
    }
    if (videoEl) {
      try {
        videoEl.pause();
        videoEl.removeAttribute('src');
        videoEl.load();
      } catch (e) { console.warn('video reset', e); }
    }
  }

  // === КРИТИЧНЕ: play з fallback на проксі ===
  async function play(url, name, isRetry = false) {
    if (!url) return;
    console.log('[play] викликано, tab =', tab, 'sidebarOpen =', sidebarOpen, 'url =', url);
    error = '';
    stopPlayback();
    currentUrl = url;
    currentName = name || '';
    await tick();
    if (!videoEl) return;

    fetch(`${BACKEND}/control?url=${encodeURIComponent(url)}`).catch(() => {});

    if (url.includes('.m3u8') && Hls.isSupported()) {
      hls = new Hls({
        enableWorker: true,
        lowLatencyMode: false,
        backBufferLength: 30,
        maxBufferLength: 60,
        maxMaxBufferLength: 120,
        xhrSetup: (xhr) => {
          xhr.withCredentials = false;
        }
      });
      hls.on(Hls.Events.ERROR, (_e, data) => {
        if (data.fatal) {
          console.warn('HLS fatal:', data.details, data.type);
          if (data.details === 'manifestLoadError' && !isRetry && !url.startsWith(BACKEND)) {
            console.log('🔁 Fallback на проксі:', url);
            const proxied = `${BACKEND}/proxy_video?url=${encodeURIComponent(url)}`;
            play(proxied, name, true);
            return;
          }
          error = 'Помилка HLS: ' + data.details;
          stopPlayback();
        }
      });
      hls.loadSource(url);
      hls.attachMedia(videoEl);
    } else {
      videoEl.src = url;
      videoEl.load();
      videoEl.play().catch(() => {});
    }

    // sidebarOpen не закриваємо автоматично — тільки вручну (Esc / кнопка)
  }

  function toggleSidebar() { sidebarOpen = !sidebarOpen; resetSidebarIdle(); }

  function backToMenu() {
    stopPlayback();
    currentUrl = '';
    currentName = '';
    fetch(`${BACKEND}/control?stop=1`).catch(() => {});
    if (tab !== 'live') {
      tab = 'live';
    }
    sidebarOpen = true;
  }

  function backToPanel() {
    stopPlayback();
    currentUrl = '';
    currentName = '';
    fetch(`${BACKEND}/control?stop=1`).catch(() => {});
    sidebarOpen = true;
  }

  async function loadServerIp() {
    try {
      const r = await fetch(`${BACKEND}/api/server-info`);
      if (r.ok) {
        const d = await r.json();
        serverIp = d.ip || '';
      }
    } catch (e) { console.warn('loadServerIp', e); }
  }

  async function loadPort() {
    try {
      const r = await fetch(`${BACKEND}/api/port`);
      if (r.ok) {
        const d = await r.json();
        if (d.port) settingsPort = d.port;
      }
    } catch (e) { console.warn('loadPort', e); }
  }

  async function savePort() {
    settingsMsg = '';
    try {
      const r = await fetch(`${BACKEND}/api/port?port=${settingsPort}`, { method: 'POST' });
      const d = await r.json();
      settingsMsg = d.ok
        ? `Порт збережено: ${d.port}. Перезапустіть застосунок.`
        : `Помилка: ${d.error || 'невідома'}`;
    } catch (e) {
      settingsMsg = `Помилка: ${e}`;
    }
  }

  async function checkInstances() {
    settingsMsg = 'Перевірка Invidious...';
    try {
      const r = await fetch(`${BACKEND}/api/yt/instances`);
      if (!r.ok) {
        settingsMsg = 'Помилка запиту';
        return;
      }
      const d = await r.json();
      instancesList = d.checked || [];
      settingsMsg = `Перевірено: ${instancesList.length}`;
    } catch (e) {
      settingsMsg = `Помилка: ${e}`;
    }
  }

  async function addInvidious(url) {
    if (!url || !url.trim()) return;
    try {
      await fetch(`${BACKEND}/api/yt/instances?url=${encodeURIComponent(url.trim())}`, { method: 'POST' });
      await checkInstances();
    } catch (e) {
      settingsMsg = `Помилка: ${e}`;
    }
  }

  // --- EPG ---
  function parseXmltvDate(raw) {
    if (!raw || typeof raw !== 'string') return null;
    const m = raw.trim().match(/^(\d{4})(\d{2})(\d{2})(\d{2})(\d{2})(\d{2})\s*([+-]\d{2}:?\d{2}|Z)?$/);
    if (!m) {
      const d = new Date(raw);
      return Number.isNaN(d.getTime()) ? null : d;
    }
    const [, Y, Mo, D, H, Mi, S, tz] = m;
    let iso = `${Y}-${Mo}-${D}T${H}:${Mi}:${S}`;
    if (!tz || tz === 'Z') {
      iso += 'Z';
    } else if (/^[+-]\d{4}$/.test(tz)) {
      iso += `${tz.slice(0, 3)}:${tz.slice(3)}`;
    } else {
      iso += tz;
    }
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? null : d;
  }

  function formatProgTime(raw) {
    const d = parseXmltvDate(raw);
    if (!d) return raw || '';
    return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }

  function resolveEpgKey() {
    if (currentChannelObj) {
      return (
        currentChannelObj.tvg_id ||
        currentChannelObj['tvg-id'] ||
        currentChannelObj.name ||
        currentChannelObj.id ||
        ''
      );
    }
    return currentName || '';
  }

  async function fetchEpgForChannel(key) {
    if (!key) {
      epgProgrammes = [];
      return;
    }
    try {
      const res = await fetch(`${BACKEND}/api/epg?channel=${encodeURIComponent(key)}`);
      if (!res.ok) {
        epgProgrammes = [];
        return;
      }
      const list = await res.json();
      epgProgrammes = Array.isArray(list) ? list : [];
    } catch (_) {
      epgProgrammes = [];
    }
  }

  async function loadEpgSource() {
    const url = (epgUrl || '').trim();
    if (!url) {
      epgStatus = 'Вкажіть URL або шлях до XMLTV';
      return;
    }
    epgLoading = true;
    epgStatus = 'Завантаження EPG...';
    try {
      const res = await fetch(`${BACKEND}/api/epg/load?url=${encodeURIComponent(url)}`);
      if (!res.ok) {
        epgStatus = `Помилка (${res.status}): ${await res.text()}`;
        return;
      }
      const data = await res.json();
      localStorage.setItem('epg_url', url);
      epgStatus = `${t('loadedPrefix')} ${data.programmes ?? 0} ${t('programmes')} (${data.channels ?? 0} ${t('channelsCount')})`;
      lastEpgKey = '';
      await fetchEpgForChannel(resolveEpgKey());
    } catch (e) {
      epgStatus = `Помилка запиту EPG: ${e}`;
    } finally {
      epgLoading = false;
    }
  }

  $: {
    const k = resolveEpgKey();
    if (k !== lastEpgKey) {
      lastEpgKey = k;
      fetchEpgForChannel(k);
    }
  }

  $: decoratedProgrammes = (() => {
    const now = Date.now();
    return epgProgrammes.map((p) => {
      const s = parseXmltvDate(p.start);
      const e = parseXmltvDate(p.stop);
      const startMs = s ? s.getTime() : null;
      const stopMs = e ? e.getTime() : null;
      const isCurrent =
        startMs !== null && stopMs !== null ? now >= startMs && now < stopMs : false;
      const isUpcoming = startMs !== null ? startMs >= now : false;
      return { ...p, isCurrent, isUpcoming };
    });
  })();

  $: currentProgramme = (() => {
    if (!currentChannelObj) return null;
    const tvgId = currentChannelObj.tvg_id || currentChannelObj['tvg-id'] || '';
    const name = (currentChannelObj.name || '').toLowerCase();
    let prog = decoratedProgrammes.find(p => p.isCurrent && p.channel === tvgId);
    if (prog) return prog;
    const firstWord = name.split(/[\s(\[]/)[0];
    if (firstWord.length >= 3) {
      prog = decoratedProgrammes.find(
        p => p.isCurrent && (p.channel || '').toLowerCase().includes(firstWord)
      );
      if (prog) return prog;
    }
    return null;
  })();

  $: upcomingProgrammes = decoratedProgrammes.filter(p => p.isCurrent || p.isUpcoming).slice(0, 8);

  // --- YouTube ---
  async function searchPcYouTube() {
    if (!pcYtQuery.trim() || pcYtLoading) return;
    pcYtLoading = true;
    pcYtResults = [];
    error = '';
    try {
      const res = await fetch(`${BACKEND}/api/yt/search?q=${encodeURIComponent(pcYtQuery.trim())}`);
      if (res.ok) {
        pcYtResults = await res.json();
      } else {
        error = 'Помилка пошуку YouTube';
      }
    } catch (e) {
      error = `Помилка з'єднання з YouTube/Invidious: ${e}`;
    } finally {
      pcYtLoading = false;
    }
  }

  async function playPcYouTube(item) {
    if (!item || !item.id) return;
    error = '';
    try {
      const res = await fetch(`${BACKEND}/api/yt/resolve?id=${encodeURIComponent(item.id)}`);
      if (!res.ok) {
        error = 'Не вдалося отримати потік YouTube';
        return;
      }
      const data = await res.json();
      if (!data.url) {
        error = 'Потік відео не знайдено';
        return;
      }
      currentChannelObj = null;
      const proxied = `${BACKEND}/proxy_video?url=${encodeURIComponent(data.url)}`;
      play(proxied, data.title || item.title);
    } catch (e) {
      error = `Помилка запуску відео: ${e}`;
    }
  }

  function handleKeydown(e) {
    if (e.key === 'm' || e.key === 'M') {
      e.preventDefault();
      sidebarOpen = !sidebarOpen;
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      if (sidebarOpen) sidebarOpen = false;
      else backToMenu();
      return;
    }
    if (e.key === 'PageUp') {
      e.preventDefault();
      if (channels.length > 0) {
        const idx = channels.findIndex(c => c.url === currentUrl);
        const nextIdx = idx > 0 ? idx - 1 : channels.length - 1;
        handleSelectItem(channels[nextIdx]);
      }
    } else if (e.key === 'PageDown') {
      e.preventDefault();
      if (channels.length > 0) {
        const idx = channels.findIndex(c => c.url === currentUrl);
        const nextIdx = idx < channels.length - 1 ? idx + 1 : 0;
        handleSelectItem(channels[nextIdx]);
      }
    }
  }

  function handleSelectItem(item) {
    currentChannelObj = tab === 'live' ? item : null;
    const targetUrl = tab === 'live' ? item.url : `${BACKEND}/video/${encodeURIComponent(item.name)}`;
    if (tab === 'live') {
      invoke('save_last_channel', { url: targetUrl, name: item.name }).catch(() => {});
    }
    play(targetUrl, item.name);
  }

  onMount(async () => {
    unlistenPlay = await listen('player:play', async (event) => {
      const url = event.payload;
      if (url && url.trim() && tab === 'live') {
        for (let i = 0; i < 30; i++) {
          if (channels.length > 0) break;
          await new Promise(r => setTimeout(r, 100));
        }
        await play(url, '');
      }
    });

    pollTimer = setInterval(async () => {
      try {
        const action = await (await fetch(`${BACKEND}/api/last_action`)).text();
        if (action) console.log('[poll] action =', action, '| tab =', tab, '| sidebarOpen =', sidebarOpen);
        if (action === 'channel_next') await channelNext();
        else if (action === 'channel_prev') await channelPrev();
        else if (action === 'back') backToMenu();
        else if (action === 'open_epg') {
          tab = 'settings';
          showFullEpg = true;
          sidebarOpen = true;
        } else if (action === 'open_tv') {
          sidebarOpen = true;
        } else if (action === 'open_yt') {
          stopPlayback();
          currentUrl = '';
          currentName = '';
          await fetch(`${BACKEND}/api/close_modules`);
          tab = 'yt';
          sidebarOpen = true;
          console.log('[open_yt] tab = yt, sidebarOpen = true');
        } else if (action === 'open_browser') {
          console.log('[open_browser] Svelte отримав open_browser');
          stopPlayback();
          currentUrl = '';
          currentName = '';
          await fetch(`${BACKEND}/api/close_modules`);
          tab = 'browser';
          sidebarOpen = true;
          const url = browserUrl || 'https://www.google.com';
          await fetch(`${BACKEND}/api/open_url?url=${encodeURIComponent(url)}`);
        } else if (action.startsWith('lang:')) {
          const newLang = action.slice('lang:'.length);
          if (newLang === 'uk' || newLang === 'en') {
            lang = newLang;
            localStorage.setItem('iptv2_lang', lang);
            console.log('[lang] змінено на', lang);
          }
        } else if (action === 'open_video') {
          stopPlayback();
          currentUrl = '';
          currentName = '';
          await fetch(`${BACKEND}/api/close_modules`);
          tab = 'video';
          sidebarOpen = true;
        } else if (action.startsWith('video_play:')) {
          const name = action.slice('video_play:'.length);
          const url = `${BACKEND}/video/${encodeURIComponent(name)}`;
          await play(url, name);
          console.log('[open_video] tab = video, sidebarOpen = true');
        } else if (action.startsWith('open_url:')) {
          const url = action.slice('open_url:'.length);
          if (url) {
            browserUrl = url;
            currentBrowserUrl = url;
            browserHistory = [url, ...browserHistory].slice(0, 10);
            tab = 'browser';
            sidebarOpen = true;
          }
        } else if (action === 'close_browser') {
          currentBrowserUrl = '';
          tab = 'live';
          sidebarOpen = false;
                } else if (action.startsWith('play_url:')) {
          const url = action.slice('play_url:'.length);
          if (url) await play(url, '');
        } else if (action === 'open_settings') {
          await fetch(`${BACKEND}/api/close_modules`);
          tab = 'settings';
          sidebarOpen = true;
        } else if (action === 'channels') {
          tab = 'live';
          sidebarOpen = true;
          showFullEpg = false;
        } else if (action === 'menu') {
          // Закрити поточний модуль і повернутися до головного меню
          stopPlayback();
          currentUrl = '';
          currentName = '';
          tab = 'live';
          sidebarOpen = false;
          showFullEpg = false;
          console.log('[menu] tab = live, sidebarOpen = false, currentUrl = ""');
        } else if (action.startsWith('yt_search:')) {
          const query = action.slice('yt_search:'.length);
          pcYtQuery = query;
          tab = 'yt';
          sidebarOpen = true;
          await searchPcYouTube();
        } else if (action.startsWith('yt_play:')) {
          const id = action.slice('yt_play:'.length);
          const item = pcYtResults.find(v => v.id === id) || { id, title: 'YouTube' };
          await playPcYouTube(item);
        }
      } catch (e) {
        // ignore
      }
    }, 500);

    unlistenNext = await listen('control:channel_next', () => channelNext());
    unlistenPrev = await listen('control:channel_prev', () => channelPrev());

    await new Promise(r => setTimeout(r, 500));

    await loadChannelsFromBackend();
    await loadPlaylists();
    try {
      const res = await fetch(`${BACKEND}/api/videos`);
      videos = res.ok ? await res.json() : [];
    } catch (e) {
      videos = [];
    }

    try {
      const last = await invoke('get_last_channel');
      let started = false;
      if (last && last[0]) {
        const lastUrl = last[0];
        const inList = channels.some(c => c.url === lastUrl);
        if (inList) {
          await play(lastUrl, last[1]);
          started = true;
          console.log('▶️ Відновлено останній канал:', last[1], lastUrl);
        } else {
          console.log('ℹ️ Останній канал не в списку — запускаємо перший');
        }
      }
      if (!started && channels.length > 0) {
        const first = channels[0];
        await play(first.url, first.name);
        console.log('▶️ Запущено перший канал:', first.name, first.url);
      }
    } catch (e) {
      console.warn('⚠️ Не вдалося відновити канал:', e);
      if (channels.length > 0) {
        await play(channels[0].url, channels[0].name);
      }
    }

    await loadPort();
    await loadServerIp();

    if (epgUrl) {
      setTimeout(() => loadEpgSource(), 2000);
    }

    keyHandler = (e) => {
      if (e.key === 'm' || e.key === 'M') sidebarOpen = !sidebarOpen;
      if (e.key === 'Escape') {
        if (sidebarOpen) sidebarOpen = false;
        else backToMenu();
      }
    };
    window.addEventListener('keydown', keyHandler);

    fullscreenHandler = () => {
      if (document.fullscreenElement) {
        sidebarOpen = false;
        uiVisible = false;
      }
    };
    document.addEventListener('fullscreenchange', fullscreenHandler);
  });

  onDestroy(() => {
    stopPlayback();
    if (unlistenPlay) unlistenPlay();
    if (unlistenNext) unlistenNext();
    if (unlistenPrev) unlistenPrev();
    if (pollTimer) clearInterval(pollTimer);
    if (keyHandler) window.removeEventListener('keydown', keyHandler);
    if (fullscreenHandler) document.removeEventListener('fullscreenchange', fullscreenHandler);
    if (sidebarIdleTimer) { clearTimeout(sidebarIdleTimer); sidebarIdleTimer = null; }
  });
</script>

<svelte:window on:keydown={handleKeydown} />

<main on:mousemove={handleMouseMove} role="presentation">
  <video bind:this={videoEl} autoplay playsinline on:click={() => toggleSidebar()}
         style="position:absolute;inset:0;width:100vw;height:100vh;background:#000;object-fit:contain;z-index:1;display:{tab === 'browser' ? 'none' : 'block'};">
    <track kind="captions" />
  </video>

  {#if !currentUrl && !sidebarOpen}
    <div class="home-menu">
      <h1>📺 IPTV2 v02.2026 (by Valder&AI)</h1>
      <button on:click={() => { tab = 'live'; sidebarOpen = true; }}>{t("channelsBtn")}</button>
      <button on:click={() => { tab = 'video'; sidebarOpen = true; }}>{t("videoBtn")}</button>
      <button on:click={() => { tab = 'yt'; sidebarOpen = true; }}>{t("ytBtn")}</button>
      <button on:click={() => { tab = 'browser'; sidebarOpen = true; }}>{t("browserBtn")}</button>
      <button on:click={() => { tab = 'settings'; sidebarOpen = true; }}>{t("settingsBtn")}</button>
    </div>
  {/if}

  {#if error}<div class="error">{error}</div>{/if}

  {#if uiVisible}
    <button class="menu-btn" on:click={toggleSidebar} title={t("menuTitle")}>
      {sidebarOpen ? '✕' : '≡'}
    </button>
  {/if}

  {#if currentUrl}
    {#if uiVisible}
      <button class="back-btn" on:click={backToMenu} title={t("backTitle")}>{t("back")}</button>
      {#if currentName}<div class="now-playing">{currentName}</div>{/if}
    {/if}
  {/if}

  <aside class="sidebar" class:open={sidebarOpen}>
    <h1>📺 IPTV2 v02.2026 (by Valder&AI)</h1>
    <div class="tabs">
      <button class:active={tab === 'live'} on:click={() => tab = 'live'}>{t("channels")}</button>
      <button class:active={tab === 'video'} on:click={() => tab = 'video'}>{t("video")}</button>
      <button class:active={tab === 'yt'} on:click={() => tab = 'yt'}>{t("youtube")}</button>
      <button class:active={tab === 'browser'} on:click={() => tab = 'browser'}>🌐</button>
      <button class:active={tab === 'settings'} on:click={() => tab = 'settings'}>⚙️</button>
    </div>

    {#if tab === 'settings'}
      <div class="settings">
                <h3>🌐 {t("langLabel") || "Мова / Language"}</h3>
        <select bind:value={lang} on:change={() => { localStorage.setItem('iptv2_lang', lang); console.log('[lang]', lang); }} style="width:100%; padding:8px; margin-bottom:8px;">
          <option value="uk">🇺🇦 Українська</option>
          <option value="en">🇬🇧 English</option>
        </select>

        <h3>{t("server")}</h3>
        <label for="port-input">{t("port")}</label>
        <input id="port-input" type="number" bind:value={settingsPort} min="1024" max="65535" />
        <button class="epg-btn" on:click={savePort}>{t("save")}</button>

        <h3>{t("remote")}</h3>
        <div style="background:#151515;padding:8px;border-radius:6px;font-size:12px;">
          <div>{t("ipLabel")} <strong>{serverIp || '—'}</strong></div>
          <div>{t("portLabel")} <strong>{settingsPort}</strong></div>
          <div>{t("linkLabel")} <strong>http://{serverIp || 'IP'}:{settingsPort}</strong></div>
        </div>

        <h3>{t("webRemote")}</h3>
        <div style="background:#151515;padding:8px;border-radius:6px;font-size:12px;">
          <div style="font-size:14px;font-weight:bold;color:#fff;">
            http://{serverIp || 'IP'}:{settingsPort}/
          </div>
        </div>

        <h3>{t("playlists")}</h3>
        <div class="playlist-list">
          {#each playlists as pl}
            <div class="playlist-item">
              <span class="playlist-url">{pl}</span>
              <button class="epg-btn" on:click={() => deletePlaylist(pl)}>❌</button>
            </div>
          {:else}
            <div class="epg-status">{t("noPlaylists")}</div>
          {/each}
        </div>
        <input bind:value={newPlaylistUrl} placeholder="URL M3U..." />
        <div style="display:flex;gap:6px;margin-top:6px;flex-wrap:wrap;">
          <button on:click={() => addPlaylistUrl()} class="btn-primary" disabled={playlistAdding}>
            {playlistAdding ? '...' : t("addPlaylist")}
          </button>
          <button on:click={exportChannels} class="btn-secondary" title={t("exportBtn")}>{t("exportBtn")}</button>
          <button on:click={checkHealth} class="btn-secondary" title={t("checkBtn")}>{t("checkBtn")}</button>
          <button on:click={cleanDead} class="btn-danger" title="{t("remove")} {t("dead")}">{t("cleanBtn")}</button>
          <button class="epg-btn" on:click={validateCurrentPlaylist} disabled={validatingPlaylist}>
            {validatingPlaylist ? '...' : '🔍 Плейлист'}
          </button>
        </div>
        <button class="epg-btn" on:click={deleteAllPlaylists} style="margin-top:6px;">🗑 {t("remove")} {t("all")}</button>
        {#if playlistMsg}<div class="epg-status">{playlistMsg}</div>{/if}

        <h3>🗓 EPG (XMLTV)</h3>
        <input bind:value={epgUrl} placeholder="URL або шлях до XML..." />
        <button class="epg-btn" on:click={loadEpgSource} disabled={epgLoading}>
          {epgLoading ? '...' : t('updateBtn')}
        </button>
        {#if epgStatus}<div class="epg-status">{epgStatus}</div>{/if}

        <h3>{t("ytBtn")} (Invidious)</h3>
        <button class="epg-btn" on:click={checkInstances}>{t("checkInstances")}</button>
        {#if instancesList.length > 0}
          <div class="instances">
            {#each instancesList as inst}
              <div style="font-size:12px;color:{inst.online ? '#00e676' : '#d32f2f'}">
                {inst.online ? '✅' : '❌'} {inst.url}
              </div>
            {/each}
          </div>
        {/if}

        <h3>💾 Резервне копіювання</h3>
        <div style="display:flex;gap:6px;flex-wrap:wrap;">
          <button class="epg-btn" on:click={async () => {
            try {
              const r = await fetch(`${BACKEND}/api/backup`);
              const d = await r.json();
              settingsMsg = d.ok ? `Бекап створено: ${d.file}` : `Помилка: ${d.error || 'невідома'}`;
            } catch (e) { settingsMsg = `Помилка: ${e}`; }
          }}>Створити бекап</button>

          <label class="epg-btn" style="cursor:pointer;">
            Відновити з файлу
            <input type="file" accept=".zip" style="display:none;" on:change={async (e) => {
              const file = e.target.files[0];
              if (!file) return;
              const fd = new FormData();
              fd.append('file', file);
              try {
                const r = await fetch(`${BACKEND}/api/restore`, { method: 'POST', body: fd });
                settingsMsg = r.ok ? 'Відновлено. Перезапустіть сервер.' : `Помилка: ${await r.text()}`;
              } catch (e) { settingsMsg = `Помилка: ${e}`; }
            }} />
          </label>
        </div>

        {#if settingsMsg}
          <div class="epg-status">{settingsMsg}</div>
        {/if}

        <button class="epg-btn" on:click={backToPanel} style="margin-top:16px;">{t("backToMenu")}</button>
      </div>
    {/if}

    {#if tab === 'browser'}
      <div style="display:flex;flex-direction:column;gap:8px;margin-top:8px;">
        <input bind:value={browserUrl} placeholder="{t("browserUrl")}" on:keydown={(e) => e.key === 'Enter' && openInBrowser()} />
        <div style="display:flex;gap:6px;flex-wrap:wrap;">
          <button class="epg-btn" on:click={openInBrowser}>🌐 {t("browserOpen")}</button>
          <button class="epg-btn" on:click={closeBrowser}>❌ {t("browserClose")}</button>
          <button class="epg-btn" on:click={toggleFullscreenBrowser}>⛶ {t("browserFs")}</button>
        </div>
        {#if browserHistory.length > 0}
          <div style="font-size:12px;color:#aaa;margin-top:8px;">{t("historyLabel")}</div>
          <div class="list">
            {#each browserHistory as h}
              <button class="item" on:click={() => { browserUrl = h; openInBrowser(); }}>{h}</button>
            {/each}
          </div>
        {/if}
        <button class="epg-btn" on:click={backToPanel} style="margin-top:16px;">{t("backToMenu")}</button>
      </div>
    {/if}

    {#if tab === 'yt'}
      <div style="display:flex;gap:8px;margin-bottom:10px;">
        <input
          bind:value={pcYtQuery}
          placeholder="{t("ytSearch")}"
          style="flex:1;margin-bottom:0;"
          on:keydown={(e) => e.key === 'Enter' && searchPcYouTube()}
        />
        <button class="epg-btn" on:click={searchPcYouTube} disabled={pcYtLoading}>
          {pcYtLoading ? '...' : t("ytFind")}
        </button>
      </div>
      <div class="list">
        {#each pcYtResults as item}
          <button class="yt-item" on:click={() => playPcYouTube(item)}>
            {#if item.thumbnail}
              <img src={item.thumbnail} alt="" class="yt-thumb" loading="lazy" />
            {:else}
              <div class="yt-thumb yt-thumb-placeholder">▶</div>
            {/if}
            <div class="yt-info">
              <div class="yt-title">{item.title}</div>
              {#if item.author}
                <div class="yt-author">{item.author}</div>
              {/if}
              <div class="yt-meta">
                {#if item.length_sec}
                  {Math.floor(item.length_sec / 60)}:{String(item.length_sec % 60).padStart(2, '0')}
                {/if}
                {#if item.instance}
                  <span class="yt-instance">{item.instance}</span>
                {/if}
              </div>
            </div>
            <div class="yt-play">▶️</div>
          </button>
        {:else}
          <p class="hint">{pcYtLoading ? 'Пошук відео...' : 'Введіть запит для перегляду YouTube на ПК'}</p>
        {/each}
      </div>
      <button class="epg-btn" on:click={backToPanel} style="margin-top:16px;">{t("backToMenu")}</button>
    {/if}

    {#if tab === 'live' || tab === 'video'}
      {#if tab === 'live'}
        <div class="epg-form" style="margin-bottom:8px;">
          <input
            bind:value={newPlaylistUrl}
            placeholder="URL плейлиста (.m3u / .m3u8)..."
            on:keydown={(e) => e.key === 'Enter' && addPlaylistUrl()}
          />
          <button class="epg-btn" on:click={() => addPlaylistUrl()} disabled={playlistAdding}>
            {playlistAdding ? '...' : t("addPlaylist")}
          </button>
        </div>
        <div style="display:flex;gap:6px;margin-bottom:10px;align-items:center;flex-wrap:wrap;">
          <button
            class="epg-btn"
            on:click={() => addPlaylistUrl('https://iptv-org.github.io/epg/guides/ua.xml')}
            disabled={playlistAdding}
          >
            + ukr.m3u
          </button>
          {#if playlistMsg}
            <span class="epg-status" style="margin-top:0;">{playlistMsg}</span>
          {/if}
        </div>
      {/if}
      <div style="display:flex; justify-content:space-between; align-items:center; margin-bottom:8px;">
        <input bind:value={search} placeholder="{t("search")}" style="flex:1;" />
        {#if tab === 'live'}
          <button
            on:click={() => editMode = !editMode}
            class="edit-toggle"
            class:active={editMode}
            style="margin-left:8px; padding:6px 10px; border-radius:6px; cursor:pointer; background:{editMode ? '#00e676' : '#333'}; color:{editMode ? '#000' : '#fff'}; border:1px solid #444;"
          >
            {editMode ? '✅ Готово' : '✏️'}
          </button>
        {/if}
      </div>
      {#if tab === 'live' && playlists.length === 0}
        <p class="hint">Потрібно додати плейлист (поки що порожньо).</p>
      {/if}
      {#if tab === 'live' && channels.length === 0 && playlists.length > 0}
        <p class="hint">⏳ Завантаження каналів...</p>
      {/if}
      <div class="list">
        {#each filtered as item (item.url || item.name)}
          <div class="channel-row">
            {#if editMode && tab === 'live'}
              <div class="edit-controls">
                <button on:click={() => moveChannel(item, 'up')} title="Вгору">⬆️</button>
                <button on:click={() => moveChannel(item, 'down')} title="Вниз">⬇️</button>
                <button on:click={() => deleteChannel(item)} title="{t("remove")}">🗑️</button>
                <button on:click={() => toggleFav(item)} title="Фаворит">❤️</button>
              </div>
            {/if}
            <button class="item" on:click={() => handleSelectItem(item)}>
              <span style="margin-right:4px">{item.is_alive !== false ? '🟢' : '🔴'}</span>
              {#if !editMode}
                <button
                  type="button"
                  style="margin-right:4px;cursor:pointer;background:none;border:none;color:inherit;font-size:inherit;padding:0;"
                  on:click|stopPropagation={() => toggleFav(item)}
                  title="Фаворит"
                >
                  {item.is_favorite ? '❤️' : '🤍'}
                </button>
              {/if}
              {item.name}
            </button>
          </div>
        {/each}
      </div>
      <button class="epg-btn" on:click={backToPanel} style="margin-top:16px;">{t("backToMenu")}</button>
    {/if}
  </aside>
  {#if tab === 'browser' && currentBrowserUrl}
    <div class="browser-overlay">
      <iframe
        src={currentBrowserUrl}
        title="IPTV2 v02.2026 — Browser"
        sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-presentation allow-popups-to-escape-sandbox"
      ></iframe>
    </div>
  {/if}
</main>

<style>
  :global(body) {
    margin: 0;
    background: #000;
    color: #fff;
    font-family: sans-serif;
    overflow: hidden;
  }
  main {
    width: 100vw;
    height: 100vh;
    position: relative;
  }
  .menu-btn {
    position: absolute;
    top: 16px;
    right: 16px;
    z-index: 20;
    width: 56px;
    height: 56px;
    border-radius: 50%;
    background: rgba(0, 230, 118, 0.9);
    color: #000;
    border: none;
    font-size: 26px;
    cursor: pointer;
    font-weight: bold;
    transition: transform 0.2s;
  }
  .menu-btn:hover {
    transform: scale(1.1);
  }
  .back-btn {
    position: absolute;
    top: 16px;
    left: 16px;
    z-index: 20;
    padding: 12px 20px;
    border-radius: 8px;
    background: rgba(0, 0, 0, 0.7);
    color: #fff;
    border: 1px solid #444;
    font-size: 18px;
    cursor: pointer;
  }
  .back-btn:hover {
    background: rgba(0, 230, 118, 0.9);
    color: #000;
  }
  .now-playing {
    position: absolute;
    top: 80px;
    left: 16px;
    z-index: 19;
    background: rgba(0, 0, 0, 0.7);
    padding: 8px 16px;
    border-radius: 8px;
    font-size: 16px;
  }
  .error {
    position: absolute;
    bottom: 20px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 21;
    background: #d32f2f;
    color: #fff;
    padding: 12px 24px;
    border-radius: 8px;
  }
  .sidebar {
    position: absolute;
    top: 0;
    left: 0;
    bottom: 0;
    width: 380px;
    max-width: 80vw;
    background: rgba(10, 10, 10, 0.95);
    z-index: 15;
    padding: 20px;
    box-sizing: border-box;
    overflow-y: auto;
    transform: translateX(-100%);
    transition: transform 0.3s ease;
  }
  .sidebar.open {
    transform: translateX(0);
  }
  h1 {
    color: #00e676;
    margin: 0 0 16px;
    font-size: 24px;
  }
  .tabs {
    display: flex;
    gap: 8px;
    margin: 16px 0;
  }
  .tabs button {
    flex: 1;
    background: #222;
    color: #fff;
    border: none;
    padding: 12px;
    border-radius: 8px;
    cursor: pointer;
    font-size: 16px;
  }
  .tabs .active {
    background: #00e676;
    color: #000;
    font-weight: bold;
  }
  input {
    width: 100%;
    padding: 12px;
    border-radius: 8px;
    border: 1px solid #444;
    background: #111;
    color: #fff;
    font-size: 16px;
    box-sizing: border-box;
  }
  .hint {
    color: #888;
    font-size: 14px;
    margin-top: 12px;
  }
  .list {
    display: grid;
    grid-template-columns: 1fr;
    gap: 6px;
    margin-top: 12px;
  }
  .item {
    background: #1a1a1a;
    color: #fff;
    border: 1px solid #333;
    padding: 14px;
    border-radius: 8px;
    text-align: left;
    cursor: pointer;
    font-size: 15px;
  }
  .item:hover {
    background: #00e676;
    color: #000;
  }

  .epg-box {
    margin-top: 16px;
    padding-top: 14px;
    border-top: 1px solid #2b2b2b;
  }
  .epg-title-row {
    margin-bottom: 8px;
    font-size: 15px;
    color: #00e676;
  }
  .epg-form {
    display: flex;
    gap: 6px;
  }
  .epg-form input {
    padding: 8px 10px;
    font-size: 13px;
  }
  .epg-btn {
    background: #222;
    color: #fff;
    border: 1px solid #444;
    padding: 8px 12px;
    border-radius: 8px;
    cursor: pointer;
    font-size: 13px;
    white-space: nowrap;
  }
  .epg-btn:hover {
    background: #00e676;
    color: #000;
  }
  .epg-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .epg-status,
  .epg-empty {
    font-size: 12px;
    color: #aaa;
    margin-top: 6px;
  }
  .epg-now {
    margin-top: 10px;
    padding: 8px 10px;
    border-radius: 8px;
    background: rgba(0, 230, 118, 0.12);
    border-left: 3px solid #00e676;
  }
  .epg-tag {
    background: #00e676;
    color: #000;
    font-size: 10px;
    font-weight: bold;
    padding: 2px 5px;
    border-radius: 4px;
    margin-right: 6px;
  }
  .epg-now-name {
    margin-top: 4px;
    font-weight: bold;
    font-size: 14px;
  }
  .epg-desc {
    margin-top: 4px;
    font-size: 12px;
    color: #ccc;
  }
  .epg-list {
    margin-top: 8px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .epg-row {
    display: flex;
    gap: 8px;
    font-size: 13px;
    padding: 4px 6px;
    border-radius: 6px;
    background: #151515;
  }
  .epg-active {
    background: rgba(0, 230, 118, 0.18);
    font-weight: bold;
  }
  .epg-time {
    color: #00e676;
    font-variant-numeric: tabular-nums;
    min-width: 46px;
  }
  .epg-prog-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .home-menu {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 16px;
    z-index: 10;
    background: radial-gradient(circle at center, #0b0e14 0%, #000 100%);
  }
  .home-menu h1 {
    color: #00e676;
    font-size: 42px;
    margin: 0 0 24px;
  }
  .home-menu button {
    width: 320px;
    padding: 18px;
    font-size: 20px;
    border-radius: 12px;
    background: #1a1a1a;
    color: #fff;
    border: 1px solid #333;
    cursor: pointer;
    transition: background 0.15s, transform 0.1s;
  }
  .home-menu button:hover {
    background: #00e676;
    color: #000;
    transform: scale(1.02);
  }

  .settings {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .settings h3 {
    color: #00e676;
    font-size: 15px;
    margin: 12px 0 4px;
  }
  .settings label {
    font-size: 13px;
    color: #aaa;
  }
  .instances {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
    background: #151515;
    border-radius: 6px;
    max-height: 150px;
    overflow-y: auto;
  }

  .playlist-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: 8px;
    max-height: 150px;
    overflow-y: auto;
  }
  .playlist-item {
    display: flex;
    gap: 4px;
    align-items: center;
    background: #151515;
    padding: 4px 8px;
    border-radius: 6px;
  }
  .playlist-url {
    flex: 1;
    font-size: 11px;
    color: #aaa;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .yt-item {
    display: flex;
    gap: 8px;
    align-items: center;
    background: #1a1a1a;
    border: 1px solid #333;
    padding: 8px;
    border-radius: 8px;
    cursor: pointer;
    text-align: left;
    width: 100%;
    color: #fff;
    transition: background 0.15s;
  }
  .yt-item:hover {
    background: #00e676;
    color: #000;
  }
  .yt-thumb {
    width: 80px;
    height: 45px;
    border-radius: 4px;
    object-fit: cover;
    flex-shrink: 0;
    background: #000;
  }
  .yt-thumb-placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 24px;
    color: #00e676;
  }
  .yt-info {
    flex: 1;
    min-width: 0;
  }
  .yt-title {
    font-size: 13px;
    font-weight: bold;
    overflow: hidden;
    text-overflow: ellipsis;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    line-height: 1.3;
  }
  .yt-author {
    font-size: 11px;
    opacity: 0.7;
    margin-top: 2px;
  }
  .yt-meta {
    font-size: 11px;
    opacity: 0.6;
    margin-top: 2px;
    display: flex;
    gap: 8px;
  }
  .yt-instance {
    font-size: 10px;
    opacity: 0.5;
  }
  .yt-play {
    font-size: 20px;
    flex-shrink: 0;
  }

  .channel-row {
    display: flex;
    flex-direction: column;
    margin-bottom: 6px;
  }
  .edit-controls {
    display: flex;
    gap: 4px;
    margin-bottom: 2px;
  }
  .edit-controls button {
    flex: 1;
    padding: 4px;
    font-size: 14px;
    background: #333;
    border: 1px solid #444;
    border-radius: 4px;
    cursor: pointer;
  }
  .edit-controls button:hover {
    background: #00e676;
    color: #000;
  }

  .epg-full {
    max-height: 400px;
    overflow-y: auto;
    background: #111;
    border: 1px solid #333;
    border-radius: 8px;
    padding: 8px;
    margin-top: 8px;
  }
  .epg-item {
    display: flex;
    gap: 8px;
    padding: 4px 0;
    border-bottom: 1px solid #222;
    font-size: 13px;
  }
  .epg-item.current {
    color: #00e676;
    font-weight: bold;
  }
  .epg-title {
    flex: 1;
  }

  .btn-primary {
    background: #00e676;
    color: #000;
    border: none;
    padding: 8px 12px;
    border-radius: 8px;
    cursor: pointer;
    font-size: 13px;
    font-weight: bold;
  }
  .btn-primary:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .btn-secondary {
    background: #333;
    color: #fff;
    border: 1px solid #444;
    padding: 8px 12px;
    border-radius: 8px;
    cursor: pointer;
    font-size: 13px;
  }
  .btn-secondary:hover {
    background: #00e676;
    color: #000;
  }
  .btn-danger {
    background: #d32f2f;
    color: #fff;
    border: none;
    padding: 8px 12px;
    border-radius: 8px;
    cursor: pointer;
    font-size: 13px;
  }
  .btn-danger:hover {
    background: #f44336;
  }

  .browser-overlay {
    position: fixed;
    inset: 0;
    z-index: 500;
    background: #fff;
  }
  .browser-overlay iframe {
    width: 100%;
    height: 100%;
    border: none;
    display: block;
  }
  aside.sidebar { z-index: 1000; }
</style>
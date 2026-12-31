
// === Голосовий пошук: гібрид (APK + Web fallback) ===
let SpeechRecognition = null;
let speechMode = 'none'; // 'apk' | 'web' | 'none'

async function initSpeechRecognition() {
  // 1. APK (Capacitor)
  if (window.Capacitor && window.Capacitor.isNativePlatform && window.Capacitor.isNativePlatform()) {
    try {
      const mod = await import('@capacitor-community/speech-recognition');
      SpeechRecognition = mod.SpeechRecognition;
      speechMode = 'apk';
      console.log('✅ SpeechRecognition ініціалізовано (APK / Google)');
      return;
    } catch (e) {
      console.warn('⚠️ APK SpeechRecognition не завантажено:', e);
    }
  }
  // 2. Web fallback (Chrome/Edge/Safari)
  const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
  if (SR) {
    SpeechRecognition = {
      available: async () => ({ available: true }),
      checkPermissions: async () => ({ speechRecognition: 'granted' }),
      requestPermissions: async () => ({ speechRecognition: 'granted' }),
      start: async (opts) => {
        return new Promise((resolve, reject) => {
          const rec = new SR();
          rec.lang = opts.language || 'uk-UA';
          rec.maxAlternatives = opts.maxResults || 1;
          rec.interimResults = false;
          rec.continuous = false;
          rec.onresult = (event) => {
            const matches = Array.from(event.results[0]).map(r => r.transcript);
            resolve({ matches });
          };
          rec.onerror = (e) => reject(new Error(e.error || 'speech_error'));
          rec.onend = () => {};
          rec.start();
        });
      },
    };
    speechMode = 'web';
    console.log('✅ SpeechRecognition ініціалізовано (Web fallback / WebKit)');
    return;
  }
  // 3. Нічого немає
  speechMode = 'none';
  console.log('ℹ️ Голосовий пошук недоступний (ні APK, ні WebKit)');
}
document.addEventListener('DOMContentLoaded', initSpeechRecognition);

const DEFAULT_SERVER = `http://${location.hostname}:19876`;
let serverUrl = localStorage.getItem('iptv2_server') || DEFAULT_SERVER;

// === APK guard: якщо localhost — попередити одразу ===
if (location.hostname === 'localhost' || location.hostname === '127.0.0.1') {
  setTimeout(() => {
    if (serverUrl.includes('localhost') || serverUrl.includes('127.0.0.1')) {
      showStatus('⚠️ Вкажіть IP ПК у Налаштуваннях (не localhost)', true);
    }
  }, 1000);
}
let pin = localStorage.getItem('iptv2_pin') || '';

// === I18N (УКР / EN) ===
let lang = localStorage.getItem('iptv2_lang') || 'uk';
const I18N = {
  uk: {
    title: 'IPTV2 v02.2026 (by Valder&AI)',
    back: '⬅️ Назад', menu: '📡 Канали', homeMenu: '🏠 Меню',
    playPause: '⏯️', seekBack: '⏪', seekFwd: '⏩', stop: '⏹️',
    channelPrev: '📺 − Канал', channelNext: '📺 + Канал',
    volDown: '🔉 −', volUp: '🔊 +', mute: '🔇',
    youtube: '▶️ YouTube', browser: '🌐 Браузер', video: '🎬 Відео', settings: '⚙️ Налаштування',
    ytSearch: 'Знайти', ytPlaceholder: 'Пошук YouTube...',
    browserOpen: 'Відкрити', browserFs: '⛶ На весь екран', browserClose: '✖️ Закрити',
    browserUrl: 'https://...',
    videoList: '🎬 Відео з папки',
    channels: '📡 Канали', search: 'Пошук...',
    serverLabel: 'Сервер IPTV2 v02.2026:', save: 'Зберегти',
    playlists: 'Плейлисти', add: 'Додати',
    openTv: '📺 Відкрити на ТБ', openTvBtn: 'Відкрити плеєр на екрані ТБ',
    service: 'Сервіс', shutdown: '⏻ Вимкнути', reboot: '🔄 Перезавантажити',
    backToRemote: '⬅️ Назад до пульта', backToPanel: '⬅️ Назад до пульта',
    logs: '📋 Логи пульта:', voiceLang: 'Мова голосового пошуку',
    langLabel: 'Мова інтерфейсу:',
    touchpadHint: 'Торкніться та ведіть пальцем',
    mouseMore: '🖱️ Мишка / додатково',
    langSwitch: '🌐 Мова',
    browserOnTv: '🌐 Браузер на ТБ',
    connecting: 'Підключення...',
    epg: '📺 Телегід',
    m3uPlaceholder: 'URL M3U...',
    online: 'Онлайн',
    offline: 'Немає з\'єднання',
    saved: 'Збережено',
  },
  en: {
    title: 'IPTV2 v02.2026 (by Valder&AI)',
    back: '⬅️ Back', menu: '📡 Channels', homeMenu: '🏠 Menu',
    playPause: '⏯️', seekBack: '⏪', seekFwd: '⏩', stop: '⏹️',
    channelPrev: '📺 − Channel', channelNext: '📺 + Channel',
    volDown: '🔉 −', volUp: '🔊 +', mute: '🔇',
    youtube: '▶️ YouTube', browser: '🌐 Browser', video: '🎬 Video', settings: '⚙️ Settings',
    ytSearch: 'Search', ytPlaceholder: 'Search YouTube...',
    browserOpen: 'Open', browserFs: '⛶ Fullscreen', browserClose: '✖️ Close',
    browserUrl: 'https://...',
    videoList: '🎬 Videos from folder',
    channels: '📡 Channels', search: 'Search...',
    serverLabel: 'IPTV2 server v02.2026:', save: 'Save',
    playlists: 'Playlists', add: 'Add',
    openTv: '📺 Open on TV', openTvBtn: 'Open player on TV screen',
    service: 'Service', shutdown: '⏻ Shutdown', reboot: '🔄 Reboot',
    backToRemote: '⬅️ Back to remote', backToPanel: '⬅️ Back to remote',
    logs: '📋 Remote logs:', voiceLang: 'Voice search language',
    langLabel: 'Interface language:',
    touchpadHint: 'Touch and drag',
    mouseMore: '🖱️ Mouse / more',
    langSwitch: '🌐 Language',
    browserOnTv: '🌐 Browser on TV',
    connecting: 'Connecting...',
    epg: '📺 EPG',
    m3uPlaceholder: 'M3U URL...',
    online: 'Online',
    offline: 'No connection',
    saved: 'Saved',
  }
};
function t(key) { return (I18N[lang] && I18N[lang][key]) || key; }
window.t = t;
window.getLang = () => lang;

// === Перемикач мови ===
document.addEventListener('DOMContentLoaded', () => {
  const sel = document.getElementById('lang-select');
  if (sel) {
    sel.value = lang;
    sel.onchange = async () => {
      lang = sel.value;
      localStorage.setItem('iptv2_lang', lang);
      applyLang();
      // Повідомити ТБ про зміну мови
      try {
        await fetch(`${serverUrl}/control?action=lang:${lang}`);
      } catch (e) { /* ignore */ }
      // Перезавантажити пульт, щоб застосувати мову до всього
      setTimeout(() => location.reload(), 300);
    };
  }
  applyLang();
});

function applyLang() {
  // Оновити всі тексти з data-i18n
  document.querySelectorAll('[data-i18n]').forEach(el => {
    const key = el.dataset.i18n;
    if (I18N[lang] && I18N[lang][key]) el.textContent = I18N[lang][key];
  });
  // Оновити placeholder'и
  document.querySelectorAll('[data-i18n-ph]').forEach(el => {
    const key = el.dataset.i18nPh;
    if (I18N[lang] && I18N[lang][key]) el.placeholder = I18N[lang][key];
  });
}


const $ = (id) => document.getElementById(id);

// --- Утиліти ---
function showStatus(msg, isError = false) {
  $('status').textContent = msg;
  $('status').classList.toggle('error', isError);
}

function logToPanel(msg) {
  const panel = $('log-content');
  if (panel) {
    const time = new Date().toLocaleTimeString();
    panel.textContent += `[${time}] ${msg}\n`;
    panel.scrollTop = panel.scrollHeight;
  }
}

async function apiFetch(path, options = {}) {
  if (!serverUrl || serverUrl.includes('localhost') || serverUrl.includes('127.0.0.1')) {
    const msg = '⚠️ Вкажіть IP ПК у Налаштуваннях (не localhost)';
    showStatus(msg, true);
    throw new Error(msg);
  }
  try {
    const r = await fetch(`${serverUrl}${path}`, {
      ...options,
      signal: AbortSignal.timeout(5000),
    });
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return await r.text();
  } catch (e) {
    showStatus(`Помилка: ${e.message}`, true);
    throw e;
  }
}

// --- Ініціалізація ---
document.addEventListener('DOMContentLoaded', () => {
  // --- Тачпад ---
  const touchpad = $('touchpad');
  if (touchpad) {
    let lastX = 0, lastY = 0, isDragging = false;
    touchpad.addEventListener('touchstart', (e) => {
      e.preventDefault();
      const touch = e.touches[0];
      lastX = touch.clientX;
      lastY = touch.clientY;
      isDragging = true;
    });
    touchpad.addEventListener('touchmove', (e) => {
      e.preventDefault();
      if (!isDragging) return;
      const touch = e.touches[0];
      const dx = Math.round(touch.clientX - lastX);
      const dy = Math.round(touch.clientY - lastY);
      if (dx !== 0 || dy !== 0) {
        // Зменшуємо чутливість (множимо на 0.5)
        const sens = 0.5;
        const ndx = Math.round(dx * sens);
        const ndy = Math.round(dy * sens);
        if (ndx !== 0 || ndy !== 0) {
          logToPanel(`🖱️ mouse_move dx=${ndx} dy=${ndy}`);
          fetch(`${serverUrl}/control?action=mouse_move&dx=${ndx}&dy=${ndy}`)
            .then(r => r.text())
            .then(t => logToPanel(`← ${t}`))
            .catch(e => logToPanel(`❌ ${e}`));
        }
        lastX = touch.clientX;
        lastY = touch.clientY;
      }
    });
    touchpad.addEventListener('touchend', () => { isDragging = false; });
  }

  $('btn-mouse-left-click').onclick = () => { logToPanel('Mouse Left Click'); sendAction('mouse_click'); };
  $('btn-mouse-right-click').onclick = () => { logToPanel('Mouse Right Click'); sendAction('mouse_right_click'); };

  $('server-url').value = serverUrl;
  $('btn-save-server').onclick = () => {
    serverUrl = $('server-url').value.trim().replace(/\/$/, '');
    localStorage.setItem('iptv2_server', serverUrl);
    showStatus('✅ ' + t('saved') + ': ' + serverUrl);
  };

  // Перемикання панелей
  $('settings-btn').onclick = () => {
    $('remote-panel').classList.add('hidden');
    $('settings-panel').classList.remove('hidden');
  };

  $('btn-back-to-remote').onclick = () => {
    $('settings-panel').classList.add('hidden');
    $('channels-panel').classList.add('hidden');
    $('remote-panel').classList.remove('hidden');
  };

  $('btn-back-from-settings').onclick = () => {
    $('settings-panel').classList.add('hidden');
    $('channels-panel').classList.add('hidden');
    $('remote-panel').classList.remove('hidden');
  };

  // Кнопки пульта
  const sendAction = async (action) => {
  logToPanel(`→ ${action}`);
  if (!serverUrl || serverUrl.includes('localhost') || serverUrl.includes('127.0.0.1')) {
    logToPanel('❌ serverUrl = localhost — вкажіть IP ПК у Налаштуваннях');
    showStatus('⚠️ Вкажіть IP ПК у Налаштуваннях', true);
    return;
  }
  try {
    const r = await fetch(`${serverUrl}/control?action=${action}`);
    const t = await r.text();
    logToPanel(`← ${t}`);
  } catch (e) {
    logToPanel(`❌ ${e}`);
    showStatus(`Помилка: ${e.message}`, true);
  }
};

  $('btn-back').onclick = () => sendAction('back');
  $('btn-home-menu').onclick = async () => {
    logToPanel('→ home_menu (ТБ)');
    try {
      const r = await fetch(`${serverUrl}/control?action=home_menu`);
      logToPanel(`← ${await r.text()}`);
    } catch (e) {
      logToPanel(`❌ menu: ${e.message}`);
    }
  };
      $('btn-play-pause').onclick = () => sendAction('pause');
  $('btn-stop').onclick = () => sendAction('stop');
  $('btn-seek-back').onclick = () => sendAction('seek_back');
  $('btn-seek-fwd').onclick = () => sendAction('seek_forward');
  $('btn-channel-prev').onclick = () => sendAction('channel_prev');
  $('btn-channel-next').onclick = () => sendAction('channel_next');

  // Нові кнопки
  $('btn-pc-vol-up').onclick = () => { logToPanel('PC Volume +'); sendAction('vol_up'); };

  // === Модулі (додано в робочий блок 103) ===
  const ytBtn2 = document.getElementById('btn-yt-mode');
  if (ytBtn2) {
    ytBtn2.onclick = async () => {
      const panel = document.getElementById('yt-panel');
      if (panel) panel.classList.toggle('hidden');
      logToPanel('→ open_yt');
      try {
        const r = await fetch(`${serverUrl}/api/yt/open`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) { logToPanel(`❌ open_yt: ${e.message}`); }
    };
  }
  const brBtn2 = document.getElementById('btn-browser-mode');
  if (brBtn2) {
    brBtn2.onclick = async () => {
      logToPanel('→ open_browser');
      try {
        const r = await fetch(`${serverUrl}/control?action=open_browser`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) { logToPanel(`❌ open_browser: ${e.message}`); }
    };
  }
  const vdBtn2 = document.getElementById('btn-video-mode');
  if (vdBtn2) {
    vdBtn2.onclick = async () => {
      logToPanel('→ open_video');
      try {
        const r = await fetch(`${serverUrl}/control?action=open_video`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) { logToPanel(`❌ open_video: ${e.message}`); }
    };
  }
  const stBtn2 = document.getElementById('btn-settings-mode');
  if (stBtn2) {
    stBtn2.onclick = async () => {
      logToPanel('→ open_settings');
      try {
        const r = await fetch(`${serverUrl}/control?action=open_settings`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) { logToPanel(`❌ open_settings: ${e.message}`); }
    };
  }

  $('btn-pc-vol-down').onclick = () => { logToPanel('PC Volume -'); sendAction('vol_down'); };
  $('btn-pc-mute').onclick = () => { logToPanel('PC Mute'); sendAction('mute'); };
  $('btn-lang').onclick = () => { logToPanel('Language Switch'); sendAction('lang_switch'); };
  $('btn-mouse-up').onclick = () => { logToPanel('Mouse Up'); sendAction('mouse_up'); };
  $('btn-mouse-down').onclick = () => { logToPanel('Mouse Down'); sendAction('mouse_down'); };
  $('btn-mouse-left').onclick = () => { logToPanel('Mouse Left'); sendAction('mouse_left'); };
  $('btn-mouse-right').onclick = () => { logToPanel('Mouse Right'); sendAction('mouse_right'); };
  $('btn-mouse-click').onclick = () => { logToPanel('Mouse Click'); sendAction('mouse_click'); };

  // Канали — кнопка "Меню" відкриває панель каналів на пульті
  $('btn-menu').onclick = async () => {
    await sendAction('menu');
    $('remote-panel').classList.add('hidden');
    $('channels-panel').classList.remove('hidden');
    loadChannels();
  };

  $('channel-search').oninput = () => loadChannels();

  // YouTube
$('btn-yt-search').onclick = async () => {
  const q = $('yt-search-input').value.trim();
  if (!q) return;
  showStatus('Шукаю на ПК...');
  try {
    const res = await apiFetch(`/api/yt/search?q=${encodeURIComponent(q)}`);
    const data = JSON.parse(res);
    renderYtResults(data);
  } catch (e) {
    showStatus('Помилка пошуку', true);
  }
};

function ytThumb(v) {
  // універсальний витяг мініатюри
  let t = v.thumbnail || v.thumbnail_url || v.thumb || '';
  if (!t && Array.isArray(v.thumbnails) && v.thumbnails.length) {
    t = v.thumbnails[0].url || '';
  }
  if (t && t.startsWith('/')) t = 'https://i.ytimg.com' + t;
  if (!t && v.id) t = `https://img.youtube.com/vi/${v.id}/mqdefault.jpg`;
  return t;
}

function renderYtResults(data) {
  const list = $('yt-results');
  if (!Array.isArray(data) || data.length === 0) {
    list.innerHTML = '<div style="color:#888;padding:8px;">Нічого не знайдено</div>';
    return;
  }
  list.innerHTML = data.map(v => `
    <button class="yt-item" data-id="${v.id}" style="display:flex;align-items:center;text-align:left;">
      <img src="${ytThumb(v)}" onerror="this.src='https://img.youtube.com/vi/${v.id}/mqdefault.jpg'" style="width:72px;height:54px;object-fit:cover;border-radius:4px;margin-right:8px;flex-shrink:0;">
      <span style="flex:1;">${v.title || v.id}</span>
    </button>
  `).join('');
  list.querySelectorAll('.yt-item').forEach(btn => {
    btn.onclick = async () => {
      try {
        await fetch(`${serverUrl}/api/yt/play?id=${encodeURIComponent(btn.dataset.id)}`);
        showStatus('▶️ Відтворення на ТБ');
      } catch (e) {
        showStatus('Помилка відтворення', true);
      }
    };
  });
}

// Кнопка "YouTube" у пульті — одразу відкрити модуль на ПК
// (виконується одразу — ми вже всередині DOMContentLoaded)
{
  console.log('[MODULES] ініціалізація модулів');
  const ytBtn = document.getElementById('btn-yt-mode');
  console.log('[MODULES] ytBtn =', ytBtn);
  console.log('[MODULES] browserBtn =', document.getElementById('btn-browser-mode'));
  console.log('[MODULES] videoBtn =', document.getElementById('btn-video-mode'));
  console.log('[MODULES] settingsBtn =', document.getElementById('btn-settings-mode'));
  if (ytBtn) {
    ytBtn.onclick = async () => {
      const panel = document.getElementById('yt-panel');
      if (panel) panel.classList.toggle('hidden');
      logToPanel('→ open_yt');
      try {
        const r = await fetch(`${serverUrl}/api/yt/open`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) {
        logToPanel(`❌ open_yt: ${e.message}`);
      }
    };
  }
  const browserBtn = document.getElementById('btn-browser-mode');
  if (browserBtn) {
    browserBtn.onclick = async () => {
      const panel = document.getElementById('browser-panel-pult');
      if (panel) panel.classList.toggle('hidden');
      logToPanel('→ open_browser');
      try {
        await fetch(`${serverUrl}/control?action=close_modules`).catch(()=>{});
        const r = await fetch(`${serverUrl}/control?action=open_browser`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) {
        logToPanel(`❌ open_browser: ${e.message}`);
      }
    };
  }
  const videoBtn = document.getElementById('btn-video-mode');
  if (videoBtn) {
    videoBtn.onclick = async () => {
      // Сховати yt-panel, показати video-panel-pult
      const ytPanel = document.getElementById('yt-panel');
      if (ytPanel) ytPanel.classList.add('hidden');
      const videoPanel = document.getElementById('video-panel-pult');
      if (videoPanel) videoPanel.classList.toggle('hidden');
      // Завантажити список відео
      try {
        const r = await fetch(`${serverUrl}/api/videos`);
        const data = await r.json();
        const videos = Array.isArray(data) ? data : (data.files || data.videos || []);
        const list = document.getElementById('video-list-pult');
        if (list) {
          if (!videos.length) {
            list.innerHTML = '<div style="color:#888;padding:8px;">Немає відео</div>';
          } else {
            list.innerHTML = videos.map(v => {
              const name = (typeof v === 'string') ? v : (v.name || v.file || v.path || '');
              return `
            <button class="ctrl-btn" style="width:100%; text-align:left; margin-bottom:4px;" onclick="window.playVideoPult('${encodeURIComponent(name)}')">
              ▶️ ${name}
            </button>`;
            }).join('');
          }
        }
        logToPanel(`🎬 Відео: ${videos.length} файлів`);
      } catch (e) {
        logToPanel(`❌ videos: ${e.message}`);
      }
      logToPanel('→ open_video');
      try {
        const r = await fetch(`${serverUrl}/control?action=open_video`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) {
        logToPanel(`❌ open_video: ${e.message}`);
      }
    };
  }
  window.playVideoPult = async (name) => {
    try {
      const r = await fetch(`${serverUrl}/control?action=video_play&name=${name}`);
      logToPanel(`▶️ ${await r.text()}`);
    } catch (e) { logToPanel(`❌ ${e.message}`); }
  };
  const settingsBtn = document.getElementById('btn-settings-mode');
  if (settingsBtn) {
    settingsBtn.onclick = async () => {
      logToPanel('→ open_settings');
      try {
        const r = await fetch(`${serverUrl}/control?action=open_settings`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) {
        logToPanel(`❌ open_settings: ${e.message}`);
      }
    };
  }

  // === Панель браузера на пульті ===
  const brOpenPult = document.getElementById('btn-browser-open-pult');
  if (brOpenPult) {
    brOpenPult.onclick = async () => {
      const url = (document.getElementById('browser-url-pult')?.value || 'https://www.google.com').trim();
      logToPanel(`→ open_url: ${url}`);
      try {
        const r = await fetch(`${serverUrl}/api/open_url?url=${encodeURIComponent(url)}`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) {
        logToPanel(`❌ open_url: ${e.message}`);
      }
    };
  }
  const brFsPult = document.getElementById('btn-browser-fullscreen-pult');
  if (brFsPult) {
    brFsPult.onclick = async () => {
      logToPanel('→ fullscreen_browser');
      try {
        const r = await fetch(`${serverUrl}/api/fullscreen_browser`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) {
        logToPanel(`❌ fullscreen_browser: ${e.message}`);
      }
    };
  }
  const brClosePult = document.getElementById('btn-browser-close-pult');
  if (brClosePult) {
    brClosePult.onclick = async () => {
      logToPanel('→ close_browser');
      try {
        const r = await fetch(`${serverUrl}/api/close_browser`);
        logToPanel(`← ${await r.text()}`);
      } catch (e) {
        logToPanel(`❌ close_browser: ${e.message}`);
      }
    };
  }
}

  // Сервіс
  $('btn-service').onclick = () => {
    if (!pin) {
      const p = prompt('Введіть PIN:');
      if (!p) return;
      pin = p;
      localStorage.setItem('iptv2_pin', pin);
    }
    $('service-panel').classList.remove('hidden');
  };

  $('btn-shutdown').onclick = async () => {
    if (!confirm('Вимкнути ПК?')) return;
    await apiFetch(`/api/system/power?action=shutdown&pin=${encodeURIComponent(pin)}`, { method: 'POST' });
  };

  $('btn-reboot').onclick = async () => {
    if (!confirm('Перезавантажити ПК?')) return;
    await apiFetch(`/api/system/power?action=reboot&pin=${encodeURIComponent(pin)}`, { method: 'POST' });
  };

  // Відкрити на ТБ
  $('btn-open-tv').onclick = async () => {
    // Відкриваємо /tv на ПК (через сервер)
    await fetch(`${serverUrl}/control?action=open_tv`).catch(() => {});
    showStatus('Плеєр відкрито на ТБ');
  };
  
  // Оновлюємо URL для відображення
  $('tv-url').textContent = `${serverUrl}/tv`;

  
let allChannels = [];

async function loadChannels() {
  try {
    const r = await fetch(`${serverUrl}/api/channels`);
    if (!r.ok) {
      console.warn('loadChannels: HTTP', r.status);
      return;
    }
    const text = await r.text();
    let channels;
    try {
      channels = JSON.parse(text);
    } catch (e) {
      console.warn('loadChannels: invalid JSON', text);
      return;
    }
    allChannels = channels;
    const q = (document.getElementById('channel-search')?.value || '').trim().toLowerCase();
    const list = document.getElementById('channel-list');
    if (list) {
      list.innerHTML = channels
        .map((ch, idx) => ({ch, idx}))
        .filter(({ch}) => !q || (ch.name || '').toLowerCase().includes(q))
        .map(({ch, idx}) => `
        <div style="display:flex; gap:4px; margin-bottom:4px;">
          <button onclick="window.playChannel(${idx})" style="flex:1;">${ch.name}</button>
          <button class="fav-btn" onclick="window.toggleFavorite(${idx})" style="background:#d32f2f; border:none; color:#fff; padding:4px 10px; border-radius:4px; width:auto;">❤️</button>
        </div>
      `).join('');
    }
  } catch (e) {
    console.error('loadChannels', e);
  }
}

async function playChannel(idx) {
  const ch = allChannels[idx];
  if (!ch) return;
  logToPanel(`→ play_channel: ${ch.name || ch.url}`);
  try {
    const r = await fetch(`${serverUrl}/control?action=play_channel&url=${encodeURIComponent(ch.url)}&name=${encodeURIComponent(ch.name || '')}`);
    logToPanel(`← ${await r.text()}`);
  } catch (e) {
    logToPanel(`❌ play_channel: ${e.message}`);
  }
}

async function toggleFavorite(idx) {
  const ch = allChannels[idx];
  if (!ch) return;
  try {
    const r = await fetch(`${serverUrl}/api/favorites/toggle`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(ch),
    });
    if (r.ok) {
      logToPanel(`❤️ Фаворити: ${ch.name || ch.url}`);
    } else {
      logToPanel(`❌ toggleFavorite: HTTP ${r.status}`);
    }
  } catch (e) {
    logToPanel(`❌ toggleFavorite: ${e}`);
  }
}

  // експорт для inline onclick у списку каналів
  window.playChannel = playChannel;
  window.toggleFavorite = toggleFavorite;

  setInterval(async () => {
    try {
      await apiFetch('/current');
      showStatus('✅ ' + t('online') + ': ' + serverUrl);
    } catch (_) {
      showStatus('❌ ' + t('offline'), true);
    }
  }, 10000);
});

// === Голосовий пошук (крок 3) ===

document.addEventListener('DOMContentLoaded', () => {
  const voiceBtn = document.getElementById('btn-voice-search');
  if (voiceBtn) {
    voiceBtn.onclick = async () => {
      try {
        // Перевірка доступності
        const available = await SpeechRecognition.available();
        if (!available.available) {
          if (typeof showStatus === 'function') showStatus('Голосовий пошук недоступний', true);
          return;
        }

        // Запит дозволу на мікрофон
        const perm = await SpeechRecognition.checkPermissions();
        if (perm.speechRecognition !== 'granted') {
          const req = await SpeechRecognition.requestPermissions();
          if (req.speechRecognition !== 'granted') {
            if (typeof showStatus === 'function') showStatus('Потрібен дозвіл на мікрофон', true);
            return;
          }
        }

        // Мова з select (uk-UA / en-US)
        const langEl = document.getElementById('voice-lang');
        const lang = langEl ? langEl.value : 'uk-UA';
        if (typeof showStatus === 'function') showStatus(`🎤 Слухаю (${lang})...`);
        const result = await SpeechRecognition.start({
          language: lang,
          maxResults: 1,
          prompt: 'Скажіть назву відео',
          partialResults: false,
          popup: true,
        });

        // Обробка результату
        if (result && result.matches && result.matches.length > 0) {
          const text = result.matches[0];
          console.log('🎤 Розпізнано:', text);
          const input = document.getElementById('yt-search-input');
          if (input) input.value = text;
          if (typeof showStatus === 'function') showStatus(`Знайдено: "${text}"`);
          // Автоматично запускаємо пошук
          const searchBtn = document.getElementById('btn-yt-search');
          if (searchBtn) searchBtn.click();
        } else {
          if (typeof showStatus === 'function') showStatus('Нічого не розпізнано', true);
        }
      } catch (e) {
        console.error('Voice search error:', e);
        if (typeof showStatus === 'function') showStatus('Помилка голосового пошуку', true);
      }
    };
    console.log('✅ Голосовий пошук підключено');
  }
});

// === Браузер-модуль ===
document.addEventListener('DOMContentLoaded', () => {
  const btnBrowser = document.getElementById('btn-browser');
  const browserPanel = document.getElementById('browser-panel');
  const browserUrl = document.getElementById('browser-url');
  const btnOpen = document.getElementById('btn-browser-open');
  const btnFullscreen = document.getElementById('btn-browser-fullscreen');
  const btnClose = document.getElementById('btn-browser-close');

  if (btnBrowser && browserPanel) {
    btnBrowser.onclick = () => {
      browserPanel.classList.toggle('hidden');
    };
  }
  if (btnOpen && browserUrl) {
    btnOpen.onclick = async () => {
      const url = browserUrl.value.trim();
      if (!url) return;
      try {
        await fetch(`${serverUrl}/api/open_url?url=${encodeURIComponent(url)}`);
        logToPanel(`🌐 Відкрито: ${url}`);
      } catch (e) {
        logToPanel(`❌ Помилка: ${e}`);
      }
    };
  }
  if (btnFullscreen) {
    btnFullscreen.onclick = async () => {
      try {
        await fetch(`${serverUrl}/api/fullscreen_browser`);
        logToPanel('⛶ F11');
      } catch (e) { logToPanel(`❌ ${e}`); }
    };
  }
  if (btnClose) {
    btnClose.onclick = async () => {
      try {
        await fetch(`${serverUrl}/api/close_browser`);
        logToPanel('✖️ Браузер закрито');
      } catch (e) { logToPanel(`❌ ${e}`); }
    };
  }
});

// === Телегід ===
document.addEventListener('DOMContentLoaded', () => {
  const btnEpg = document.getElementById('btn-epg');
  if (btnEpg) {
    btnEpg.onclick = async () => {
      try {
        await fetch(`${serverUrl}/control?action=open_epg`);
        logToPanel('📺 Телегід відкрито на ТБ');
      } catch (e) { logToPanel(`❌ ${e}`); }
    };
  }
});

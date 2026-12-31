import App from './App.svelte';

const app = new App({
  target: document.body,
});

export default app;

// === Крок 3: слухаємо подію відкриття каналу ===
import { listen } from '@tauri-apps/api/event';

listen('player:play', (event) => {
  const url = event.payload;
  console.log('▶️ player:play', url);
  // Тут — ваш існуючий код відтворення (наприклад, виклик hls.js)
  if (window.__iptv_play) {
    window.__iptv_play(url);
  } else {
    // fallback — прямий <video>
    const v = document.querySelector('video');
    if (v && url.includes('.m3u8')) {
      // якщо є hls.js
      if (window.Hls && window.Hls.isSupported()) {
        const hls = new window.Hls();
        hls.loadSource(url);
        hls.attachMedia(v);
      } else {
        v.src = url;
      }
      v.play().catch(()=>{});
    } else if (v) {
      v.src = url;
      v.play().catch(()=>{});
    }
  }
});

// === Збереження останнього каналу ===
// Викликайте цю функцію при кожному перемиканні каналу:
//   window.__saveCurrentChannel('http://...', 'Назва каналу')
import { invoke } from '@tauri-apps/api/core';

window.__saveCurrentChannel = async (url, name) => {
  try {
    await invoke('save_last_channel', { url, name: name || '' });
    console.log('💾 Збережено канал:', name, url);
  } catch (e) {
    console.warn('⚠️ Не вдалося зберегти канал:', e);
  }
};

// === Відновлення останнього каналу при старті ===

async function restoreLastChannel() {
  try {
    const last = await invoke('get_last_channel');
    if (last && last[0]) {
      const [url, name] = last;
      console.log('▶️ Відновлення каналу:', name, url);
      setTimeout(() => {
        if (window.__iptv_play) {
          window.__iptv_play(url);
        } else {
          window.dispatchEvent(new CustomEvent('iptv:play', { detail: { url, name } }));
        }
      }, 800);
    } else {
      console.log('ℹ️ Останній канал не збережено');
    }
  } catch (e) {
    console.warn('⚠️ get_last_channel:', e);
  }
}

listen('player:play', (event) => {
  const url = event.payload;
  console.log('▶️ player:play (emit):', url);
  if (window.__iptv_play) window.__iptv_play(url);
});

if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', restoreLastChannel);
} else {
  restoreLastChannel();
}

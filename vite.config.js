import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const API = 'http://127.0.0.1:19876';
export default defineConfig({
  plugins: [svelte()],
  base: './',
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    proxy: {
      '/api': { target: API },
      '/control': { target: API },
      '/video': { target: API },
      '/current': { target: API },
    },
  },
  envPrefix: ['VITE_', 'TAURI_'],
});

import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// Tauri expects a fixed dev port and must not have its own logs cleared.
// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
  },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    target: 'es2022',
    // Two pages: the settings window and the resident Indicatore (#25).
    rolldownOptions: {
      input: {
        main: 'index.html',
        indicator: 'indicator.html',
      },
    },
  },
  test: {
    passWithNoTests: true,
  },
})

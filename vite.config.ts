import { resolve } from 'node:path'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'

export default defineConfig({
  plugins: [vue(), tailwindcss()],
  resolve: {
    alias: {
      '@': resolve(__dirname, 'src'),
    },
  },
  clearScreen: false,
  server: {
    host: '127.0.0.1',
    port: 14200,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  build: {
    rollupOptions: {
      input: {
        handle: resolve(__dirname, 'handle.html'),
        drawer: resolve(__dirname, 'drawer.html'),
        settings: resolve(__dirname, 'settings.html'),
        launcher: resolve(__dirname, 'launcher.html'),
        uninstall: resolve(__dirname, 'uninstall.html'),
        notify: resolve(__dirname, 'notify.html'),
        preview: resolve(__dirname, 'preview.html'),
      },
    },
  },
})

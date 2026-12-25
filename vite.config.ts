import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
const host = process.env.TAURI_DEV_HOST
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || '127.0.0.1',
    watch: { ignored: ['**/src-tauri/**'] },
  },
  build: { target: ['es2020', 'chrome89', 'safari14'] },
})

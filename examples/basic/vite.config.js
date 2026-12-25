import { defineConfig } from 'vite'

export default defineConfig({
  server: { port: 1420, strictPort: true },
  // Two pages: the launcher and the workspace.
  build: { target: 'esnext', rollupOptions: { input: ['index.html', 'workspace.html'] } },
})

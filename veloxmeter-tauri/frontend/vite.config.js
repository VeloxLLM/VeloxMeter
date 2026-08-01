import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The Tauri desktop window loads the local HTTP API server (axum) on a random
// port, so the WebUI must call the *current origin* — no hardcoded API host.
const API_BASE = ""; // same-origin; axum serves both API and static files.

export default defineConfig({
  plugins: [react()],
  server: {
    host: "127.0.0.1",
    port: 1420, // matches tauri.conf.json devUrl
    strictPort: true,
  },
  define: {
    __API_BASE__: JSON.stringify(API_BASE),
  },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
  },
});

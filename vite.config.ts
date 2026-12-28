import fs from "node:fs";
import path from "node:path";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

// Root index.html is the public website (matching OLS and OpenCargoManager).
// The desktop Tauri/React app uses app.html as its source entry and emits dist/index.html.
function appHtmlEntry(): Plugin {
  let outDir = "dist";
  return {
    name: "app-html-entry",
    configResolved(config) {
      outDir = path.resolve(config.root, config.build.outDir);
    },
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        if (req.url === "/" || req.url === "/index.html") req.url = "/app.html";
        next();
      });
    },
    closeBundle() {
      const from = path.join(outDir, "app.html");
      const to = path.join(outDir, "index.html");
      if (fs.existsSync(from)) fs.renameSync(from, to);
    },
  };
}

export default defineConfig({
  plugins: [react(), appHtmlEntry()],
  clearScreen: false,
  server: {
    port: 1430,
    strictPort: true,
    // IPv4 on purpose: "localhost" can bind to [::1] only on Windows, and the
    // Tauri webview then cannot reach the dev server.
    host: "127.0.0.1",
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022",
    chunkSizeWarningLimit: 900,
    rollupOptions: { input: "app.html" },
  },
});

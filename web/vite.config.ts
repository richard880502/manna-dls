import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";
import { serviceWorker } from "./src/pwa/vitePlugin.ts";

export default defineConfig({
  plugins: [
    react(),
    serviceWorker(),
    {
      name: "research-dashboard-path",
      configureServer(server) {
        server.middlewares.use((req, _res, next) => {
          const request = req as { url?: string };
          if (request.url && /^\/dashboard\/?(?:\?|$)/.test(request.url)) {
            request.url = request.url.replace(/^\/dashboard\/?/, "/dashboard.html");
          }
          next();
        });
      },
    },
  ],
  server: {
    proxy: {
      "/api": "http://127.0.0.1:8080",
    },
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    rolldownOptions: { input: { main: "index.html", dashboard: "dashboard.html" } },
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    css: false,
    restoreMocks: true,
  },
});

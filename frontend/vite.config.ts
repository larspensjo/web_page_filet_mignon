import { fileURLToPath, URL } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const fromFrontend = (path: string) =>
	fileURLToPath(new URL(path, import.meta.url));

export default defineConfig(({ mode }) => ({
	plugins: [react()],
	resolve: {
		alias: {
			"@fixtures": fromFrontend("../crates/harvester_ui_bridge/fixtures"),
			...(mode === "render" && {
				"@tauri-apps/api/core": fromFrontend("./src/render/fakeTauri.ts"),
				"@tauri-apps/api/event": fromFrontend("./src/render/fakeTauri.ts"),
			}),
		},
	},
	...(mode === "render" && {
		build: {
			outDir: fromFrontend("../.local/render/site"),
			emptyOutDir: true,
			rollupOptions: { input: fromFrontend("./render.html") },
		},
	}),
	test: { environment: "jsdom", setupFiles: ["./src/test/setup.ts"] },
}));

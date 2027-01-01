import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  clearScreen: false,
  // Windows will not move a folder while something inside it is watched, and the coding agent moves its work.
  server: { port: 5183, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/.roughlythis/**"] } },
});

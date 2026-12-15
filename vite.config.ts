import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  // El bundle del instalable/portable no incrusta variables del `.env`.
  // `import.meta.env.DEV` sigue existiendo: no depende de este prefijo.
  envPrefix: "TRVIDEOS_PUBLIC_",
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: false,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});

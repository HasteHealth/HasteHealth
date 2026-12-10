import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

/**
 * CodeMirror compares its extensions, facets and state fields by identity, so the
 * app, the component library and the language packages must share one copy of each
 * package. The workspace resolves one version (see the overrides in
 * pnpm-workspace.yaml); this makes the bundle resolve each to one module as well.
 */
const CODEMIRROR = [
  "codemirror",
  "@codemirror/autocomplete",
  "@codemirror/commands",
  "@codemirror/lang-javascript",
  "@codemirror/lang-json",
  "@codemirror/lang-markdown",
  "@codemirror/language",
  "@codemirror/lint",
  "@codemirror/merge",
  "@codemirror/search",
  "@codemirror/state",
  "@codemirror/theme-one-dark",
  "@codemirror/view",
  "@lezer/common",
  "@lezer/highlight",
  "@lezer/lr",
  "@haste-health/lang-fp",
  "@haste-health/lang-x-fhir-query",
];

export default defineConfig({
  plugins: [react()],
  resolve: {
    dedupe: CODEMIRROR,
  },
  server: {
    allowedHosts: [".localhost"],
    port: 3001, // Replace with your desired port number
    strictPort: true, // Optional: forces Vite to exit if the port is already in use
  },
});

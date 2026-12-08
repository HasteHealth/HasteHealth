import commonjs from "@rollup/plugin-commonjs";
import json from "@rollup/plugin-json";
import resolve from "@rollup/plugin-node-resolve";
import typescript from "@rollup/plugin-typescript";
import dts from "rollup-plugin-dts";
import peerDepsExternal from "rollup-plugin-peer-deps-external";
import { terser } from "rollup-plugin-terser";

const packageJson = require("./package.json");

/**
 * Left to the app, never bundled: React, and CodeMirror with the language packages
 * built on it. CodeMirror compares its extensions, facets and state fields by
 * identity, so a copy bundled here beside the app's own breaks every editor that
 * mixes the two (highlighting that reads no syntax tree, extensions that go
 * unrecognised).
 */
const external = (id) =>
  id === "react" ||
  id === "react-dom" ||
  id.startsWith("react/") ||
  id.startsWith("react-dom/") ||
  id === "codemirror" ||
  id.startsWith("@codemirror/") ||
  id.startsWith("@lezer/") ||
  id.startsWith("@haste-health/lang-");

export default [
  {
    input: "src/index.ts",
    output: [
      {
        file: packageJson.main,
        format: "cjs",
        sourcemap: true,
      },
      {
        file: packageJson.module,
        format: "esm",
        sourcemap: true,
      },
    ],
    plugins: [
      // postcss({ config: { path: "./postcss.config.js" } }),
      peerDepsExternal(),
      resolve(),
      commonjs(),
      typescript({
        tsconfig: "./tsconfig.json",
        exclude: ["**/__tests__", "**/*.test.ts"],
        // Types are bundled into dist/types.d.ts by rollup-plugin-dts below.
        outDir: "dist",
        declaration: false,
      }),
      terser(),
      json(),
    ],
    external,
  },
  {
    input: "src/index.ts",
    output: [{ file: "dist/types.d.ts", format: "es" }],
    plugins: [dts.default()],
  },
];

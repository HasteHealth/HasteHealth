import { EditorView } from "@codemirror/view";

/**
 * The values a member takes, under what it is: in a hover tooltip and in the info
 * beside a completion.
 */
export const valuesTheme = EditorView.baseTheme({
  ".cm-fhirpath-values": {
    display: "block",
    marginTop: "0.25rem",
    whiteSpace: "normal",
    overflowWrap: "anywhere",
    fontFamily:
      "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
    opacity: "0.8",
  },
});

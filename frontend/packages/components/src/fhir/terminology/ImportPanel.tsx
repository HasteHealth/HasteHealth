/** Concepts pasted from a spreadsheet or a file, read and shown before they are added. */
import React, { useMemo, useState } from "react";

import { type ImportedRow, parseRows } from "./import";
import { AddButton, Checkbox, Note, TextArea } from "./ui";

/** How many rows are shown before the rest are only counted. */
const PREVIEW = 5;

export function ImportPanel({
  title,
  columns,
  known,
  same = (code) => code,
  under,
  onImport,
  onClose,
}: Readonly<{
  title: string;
  /** The columns read, in the order they are expected: `code, display`. */
  columns: string;
  /** The codes there already are, as `same` gives them: a row with one of them updates it. */
  known?: ReadonlySet<string>;
  /** What makes two codes the same code: their case, where it is ignored. */
  same?: (code: string) => string;
  /** What the rows can go under, as the choice is worded. */
  under?: string;
  onImport: (rows: ImportedRow[], under: boolean) => void;
  onClose: () => void;
}>) {
  const [text, setText] = useState("");
  const [nested, setNested] = useState(false);
  const imported = useMemo(() => parseRows(text), [text]);
  const { rows, skipped, rewritten } = imported;
  const updates = rows.filter((row) => known?.has(same(row.code))).length;

  return (
    <div className="flex flex-col gap-2 rounded-md border border-line bg-surface-muted p-3">
      <div className="flex flex-col gap-0.5">
        <h3 className="text-sm font-semibold text-ink">{title}</h3>
        <span className="text-xs text-ink-muted">
          Paste from a spreadsheet, or as CSV: one row a line, with the columns{" "}
          <span className="font-mono">{columns}</span> in that order or named in
          a first line.
        </span>
      </div>
      <TextArea
        mono
        autoFocus
        aria-label="Rows to import"
        rows={6}
        value={text}
        placeholder={"code\tdisplay\nA\tFirst\nB\tSecond"}
        onChange={(event) => setText(event.target.value)}
      />
      {rows.length > 0 && (
        <Note>
          {rows.length} {rows.length === 1 ? "row" : "rows"}
          {updates > 0 && `, ${updates} of them for codes already here`}
          {skipped > 0 && `; ${skipped} without a code left out`}. As read:
          <span className="mt-1 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3">
            {rows.slice(0, PREVIEW).map((row, index) => (
              // A code may be pasted twice.
              // eslint-disable-next-line react/no-array-index-key
              <React.Fragment key={index}>
                <span className="font-mono">{row.code}</span>
                <span className="truncate">{row.display}</span>
              </React.Fragment>
            ))}
          </span>
          {rows.length > PREVIEW && `and ${rows.length - PREVIEW} more`}
        </Note>
      )}
      {rewritten > 0 && (
        <Note tone="warning">
          {rewritten} {rewritten === 1 ? "code looks" : "codes look"} like a
          number a spreadsheet has rewritten (1.23E+15). Format the column as
          text in the spreadsheet and copy it again.
        </Note>
      )}
      <div className="flex flex-wrap items-center justify-between gap-2">
        {under ? (
          <Checkbox label={under} checked={nested} onChange={setNested} />
        ) : (
          <span />
        )}
        <div className="flex items-center gap-2">
          <AddButton onClick={onClose}>Cancel</AddButton>
          <button
            type="button"
            disabled={rows.length === 0}
            onClick={() => onImport(rows, nested)}
            className="rounded-md bg-primary px-3 py-1 text-xs font-medium text-on-primary hover:bg-primary-hover focus:outline-hidden focus-visible:ring-2 focus-visible:ring-primary disabled:cursor-not-allowed disabled:opacity-50"
          >
            Import {rows.length > 0 ? rows.length : ""}
          </button>
        </div>
      </div>
    </div>
  );
}

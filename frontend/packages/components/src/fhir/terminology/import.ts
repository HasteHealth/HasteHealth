/** Codes pasted from a spreadsheet or a file, read into rows. */

export interface ImportedRow {
  code: string;
  display?: string;
  definition?: string;
  /** The code of the concept this one goes under. */
  parent?: string;
}

export interface Imported {
  rows: ImportedRow[];
  /** Lines that held no code. */
  skipped: number;
  /** The first line named its columns. */
  header: boolean;
  /** Codes that look like numbers a spreadsheet has rewritten: `1.23E+15`. */
  rewritten: number;
}

type Column = keyof ImportedRow;

const HEADERS: Record<string, Column> = {
  code: "code",
  "concept code": "code",
  display: "display",
  "display name": "display",
  name: "display",
  label: "display",
  term: "display",
  title: "display",
  definition: "definition",
  description: "definition",
  parent: "parent",
  "parent code": "parent",
};

const POSITIONS: Column[] = ["code", "display", "definition", "parent"];

/** What separates the cells of a line, a spreadsheet's tabs first. */
const SEPARATORS = new Set(["\t", ",", ";"]);

/** A number as a spreadsheet shows one too long for it. */
const REWRITTEN = /^\d(\.\d+)?E\+\d+$/i;

/**
 * Where the quoted cell that opens before `from` ends: at its closing quote (a
 * doubled quote is one of the cell's), or with the text when it has none.
 */
function closingQuote(text: string, from: number): number {
  for (let index = from; index < text.length; index++) {
    if (text[index] !== '"') continue;
    if (text[index + 1] !== '"') return index;
    index++;
  }
  return text.length - 1;
}

/**
 * The text as lines. A quoted cell may hold line breaks, so a line ends where a
 * break is outside quotes; a quote opens a cell only where a cell starts.
 */
function records(text: string): string[] {
  const lines: string[] = [];
  let line = "";
  // Nothing but spaces since the line or the cell began.
  let atStart = true;
  let index = 0;
  while (index < text.length) {
    const character = text[index];
    if (character === "\n" || character === "\r") {
      if (character === "\r" && text[index + 1] === "\n") index++;
      lines.push(line);
      line = "";
      atStart = true;
    } else if (character === '"' && atStart) {
      // The cell whole, with its quotes and the line breaks in it.
      const end = closingQuote(text, index + 1);
      line += text.slice(index, end + 1);
      index = end;
      atStart = false;
    } else {
      line += character;
      atStart = SEPARATORS.has(character) || (atStart && character === " ");
    }
    index++;
  }
  lines.push(line);
  return lines.filter((one) => one.trim() !== "");
}

/** The cells of a line of CSV: quoted cells may hold the separator and `""`. */
function cells(line: string, separator: string): string[] {
  const found: string[] = [];
  let cell = "";
  let quoted = false;
  for (let index = 0; index < line.length; index++) {
    const character = line[index];
    if (quoted) {
      if (character !== '"') cell += character;
      else if (line[index + 1] === '"') {
        cell += '"';
        index++;
      } else quoted = false;
    } else if (character === '"' && cell.trim() === "") {
      // The spaces before a quoted cell are not part of it.
      cell = "";
      quoted = true;
    } else if (character === separator) {
      found.push(cell);
      cell = "";
    } else cell += character;
  }
  found.push(cell);
  return found.map((value) => value.trim());
}

/** Where `separator` first is in `line` outside quotes, or -1. */
function firstOutsideQuotes(line: string, separator: string): number {
  let quoted = false;
  for (let index = 0; index < line.length; index++) {
    if (line[index] === '"') quoted = !quoted;
    else if (!quoted && line[index] === separator) return index;
  }
  return -1;
}

/**
 * How the lines are divided. A separator divides them only if every line
 * without it is one word: a comma in what one line calls its code does not
 * make commas the separator of lines that have none. Of those that do, tabs
 * come first, then whichever is first in a line.
 */
function separatorOf(lines: readonly string[]): string | undefined {
  const first = new Map<string, number>();
  for (const separator of SEPARATORS) {
    let earliest: number | undefined;
    const divides = lines.every((line) => {
      const at = firstOutsideQuotes(line, separator);
      if (at === -1) return !/\s/.test(line.trim());
      earliest ??= at;
      return true;
    });
    if (divides && earliest !== undefined) first.set(separator, earliest);
  }
  if (first.has("\t")) return "\t";
  return [...first.entries()].sort((a, b) => a[1] - b[1])[0]?.[0];
}

/** A line with no separator: a code, and after a space what it is called. */
function spaced(line: string): string[] {
  const space = line.search(/\s/);
  return space === -1
    ? [line]
    : [line.slice(0, space), line.slice(space).trim()];
}

/** The column a first line's cell names: `Display Name`, `parent_code`. */
function named(cell: string): Column | undefined {
  return HEADERS[
    cell
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, " ")
      .trim()
  ];
}

/**
 * Reads pasted text as rows of concepts. Columns are separated by tabs, commas
 * or semicolons, in the order code, display, definition, parent, unless a first
 * line names them (`code`, `display`, `definition`, `parent`).
 */
export function parseRows(text: string): Imported {
  const lines = records(text);
  const separator = separatorOf(lines);
  const table = lines.map((line) =>
    separator === undefined ? spaced(line.trim()) : cells(line, separator),
  );

  const names = (table[0] ?? []).map(named);
  const known = names.filter((name) => name !== undefined);
  // A first line names the columns when one is the code and none is named
  // twice: a concept whose code and display are both "code" is a concept.
  const header = known.includes("code") && new Set(known).size === known.length;
  const columns = header ? names : POSITIONS;

  const rows: ImportedRow[] = [];
  let skipped = 0;
  for (const line of header ? table.slice(1) : table) {
    const row: Partial<ImportedRow> = {};
    line.forEach((cell, index) => {
      const column = columns[index];
      if (column && cell !== "") row[column] = cell;
    });
    if (row.code) rows.push(row as ImportedRow);
    else skipped++;
  }
  return {
    rows,
    skipped,
    header,
    rewritten: rows.filter((row) => REWRITTEN.test(row.code)).length,
  };
}

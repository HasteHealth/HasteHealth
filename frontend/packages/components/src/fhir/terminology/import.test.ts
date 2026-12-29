import assert from "node:assert/strict";
import { test } from "node:test";

import { parseRows } from "./import.ts";

test("rows pasted from a spreadsheet are divided by tabs, in the order code, display, definition, parent", () => {
  const { rows, skipped, header } = parseRows(
    "A\tFirst\tThe first one\nB\tSecond\t\tA\n",
  );
  assert.deepEqual(rows, [
    { code: "A", display: "First", definition: "The first one" },
    { code: "B", display: "Second", parent: "A" },
  ]);
  assert.equal(skipped, 0);
  assert.equal(header, false);
});

test("a first line that names its columns says where each is", () => {
  const { rows, header } = parseRows(
    "Parent,Name,Code,Description\n,Root,R,The top\nR,Leaf,L,\n",
  );
  assert.equal(header, true);
  assert.deepEqual(rows, [
    { code: "R", display: "Root", definition: "The top" },
    { code: "L", display: "Leaf", parent: "R" },
  ]);
});

test("a quoted cell holds the separator and a doubled quote", () => {
  const { rows } = parseRows('X1,"Fracture, closed","Said ""closed"""\n');
  assert.deepEqual(rows, [
    { code: "X1", display: "Fracture, closed", definition: 'Said "closed"' },
  ]);
});

test("semicolons divide the rows of a file that has no tabs or commas", () => {
  assert.deepEqual(parseRows("a;Alpha\r\nb;Beta").rows, [
    { code: "a", display: "Alpha" },
    { code: "b", display: "Beta" },
  ]);
});

test("a line with no separator is a code, then what it is called", () => {
  assert.deepEqual(parseRows("  active   In use now \nretired\n").rows, [
    { code: "active", display: "In use now" },
    { code: "retired" },
  ]);
});

test("a row with no code is left out and counted", () => {
  const { rows, skipped } = parseRows("A\tFirst\n\tNo code\n\nB\tSecond");
  assert.deepEqual(
    rows.map((row) => row.code),
    ["A", "B"],
  );
  assert.equal(skipped, 1);
});

test("columns the header does not name are ignored", () => {
  const { rows } = parseRows("code\tsource\tdisplay\nA\tlegacy\tAlpha");
  assert.deepEqual(rows, [{ code: "A", display: "Alpha" }]);
});

test("nothing pasted is no rows", () => {
  assert.deepEqual(parseRows("  \n\n"), {
    rows: [],
    skipped: 0,
    header: false,
    rewritten: 0,
  });
});

test("a quoted cell holds line breaks, and may follow spaces", () => {
  const { rows } = parseRows('A, "First\nof two lines",x\nB,"Second"\n');
  assert.deepEqual(rows, [
    { code: "A", display: "First\nof two lines", definition: "x" },
    { code: "B", display: "Second" },
  ]);
});

test("a separator divides the lines only if every line without it is one word", () => {
  // A comma in what one line calls its code is not a column of the others.
  assert.deepEqual(parseRows("A Alpha, the first\nB Beta").rows, [
    { code: "A", display: "Alpha, the first" },
    { code: "B", display: "Beta" },
  ]);
  // Lines with only a code are still lines of the table.
  assert.deepEqual(parseRows("A,Alpha\nB").rows, [
    { code: "A", display: "Alpha" },
    { code: "B" },
  ]);
  // Of two that divide every line, the one that comes first in a line.
  assert.deepEqual(parseRows("a;Alpha, the first\nb;Beta, the second").rows, [
    { code: "a", display: "Alpha, the first" },
    { code: "b", display: "Beta, the second" },
  ]);
  // A spreadsheet's cells hold commas.
  assert.deepEqual(parseRows("a\tAlpha, the first\nb\tBeta").rows, [
    { code: "a", display: "Alpha, the first" },
    { code: "b", display: "Beta" },
  ]);
});

test("column names are read whatever their case and punctuation", () => {
  const { rows, header } = parseRows(
    "Concept Code,Display Name,Parent_Code\nL,Leaf,R\n",
  );
  assert.equal(header, true);
  assert.deepEqual(rows, [{ code: "L", display: "Leaf", parent: "R" }]);
});

test("a first row that only looks like column names is a concept", () => {
  // A concept whose code and display are both the word.
  const { rows, header } = parseRows("code\tCode\nname\tName");
  assert.equal(header, false);
  assert.deepEqual(
    rows.map((row) => row.code),
    ["code", "name"],
  );
});

test("codes a spreadsheet rewrote as numbers are counted", () => {
  const { rewritten } = parseRows(
    "1.23457E+15\tA long one\n4E+16\tB\nE10\tFine",
  );
  assert.equal(rewritten, 2);
});

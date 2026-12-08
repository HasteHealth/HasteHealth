# @haste-health/lang-fp

FHIRPath language support for [CodeMirror 6](https://codemirror.net/): a [Lezer](https://lezer.codemirror.net/) grammar for the whole of FHIRPath (operator precedence, literals, quantities, dates, `%variables`, comments) with highlighting, indentation and folding, and completion, checks and hover tooltips driven by a **scope**: the type an expression is evaluated against, the `%variables` it may read and where FHIR types come from. The scope can change at runtime without recreating the editor, so one editor serves a plain FHIRPath field as well as an AccessPolicyV3 rule whose variables depend on the policy around it.

[`@haste-health/lang-x-fhir-query`](https://www.npmjs.com/package/@haste-health/lang-x-fhir-query) builds on it for x-fhir-query, and [`@haste-health/components`](https://www.npmjs.com/package/@haste-health/components) wraps both in React (`FHIRPathEditor`, `XFHIRQueryEditor`).

## Install

```bash
npm install @haste-health/lang-fp codemirror
```

It depends on `@codemirror/state`, `view`, `language`, `autocomplete` and `lint`. CodeMirror compares its extensions by identity, so an app must have one copy of each: let your package manager dedupe them (with pnpm, pin them with `overrides`).

## Usage

```ts
import { EditorView, basicSetup } from "codemirror";
import { fhirpath, fhirType } from "@haste-health/lang-fp";

new EditorView({
  doc: "Patient.name.where(use = 'official').given.first()",
  extensions: [basicSetup, fhirpath({ scope: { focus: fhirType("Patient"), types } })],
  parent: document.body,
});
```

`types` is a `FHIRTypeProvider`: `elements(type)` lists the elements of a FHIR type (or of a backbone element by its path, `Patient.contact`), and `resourceTypes()` and `dataTypes()` list the names `ofType()`, `is` and `as` accept. Without one, elements are neither offered nor checked.

### Variables and structures

```ts
import { fhirType, objectType, systemType } from "@haste-health/lang-fp";

const scope = {
  variables: {
    principal: {
      type: objectType({ user: { type: systemType("String") } }, "Principal"),
      documentation: "The caller.",
    },
    careTeams: { type: fhirType("CareTeam"), many: true },
    request: {
      type: objectType({ type: { type: systemType("String"), values: ["read", "search"] } }),
    },
    target: { unavailable: "A rule target cannot use the request-scope attribute 'target'." },
  },
};
```

- A member's `values` are shown beside it, offered after `=`, `!=` and `in` and inside a string compared with it (`%request.type = '|'`), and a string that is none of them is flagged. A structure's members and a member's values are listed in the order the scope gives them.
- A member marked `unavailable` exists but cannot be read there: it is not offered, and reading it is an error with that message.
- Once any scope declares variables, a `%name` that is none of them (nor `%sct`, `%loinc`, `%ucum`, `%vs-*`, `%ext-*`) is an error, as it is on the server.

### Changing the scope at runtime

The scope lives in the `fhirpathScope` facet. Several values combine (a later `focus`, `types` or `functions` wins; `variables` merge), so put the part that changes in a `Compartment`:

```ts
import { Compartment } from "@codemirror/state";
import { fhirpath, fhirpathScope } from "@haste-health/lang-fp";

const scope = new Compartment();
const view = new EditorView({
  extensions: [basicSetup, fhirpath(), scope.of(fhirpathScope.of(first))],
});
view.dispatch({ effects: scope.reconfigure(fhirpathScope.of(second)) });
```

Completion and checks follow at once.

## What it provides

- **Completion**: elements of the type before a `.` (followed through `where()`, `select()`, `ofType()`, `resolve()` to the reference's targets, `iif()` and the operators), the focus's elements, functions with their signatures, `%variables`, `$this` and `$index` inside arguments, type names after `is`/`as` and in `ofType()`, word operators after a complete expression, and the known values of what a string is compared with. The list is grouped, what the expression can read before what it can call: values, properties, variables, functions (`COMPLETION_SECTIONS`). Where an expression starts a variable is found by its name alone, so `req` offers `%request`.
- **Checks**: syntax errors; unknown `%variables`, functions and special variables; the wrong number of arguments; elements a known type does not have (a warning for FHIR types, an error for structures described in the scope); members marked `unavailable`; a string compared with a member that never has that value (a warning). The functions are those the Haste Health server evaluates (`FHIRPATH_FUNCTIONS`); a scope can replace the list.
- **Hover**: a function's signature and description, an element's or variable's type and description with the values it takes or the members it has, and what `$this` is at that point.

Each is on by default; `fhirpath({ completion: false, lint: false, hover: false })` turns them off. `fhirpathSupport(config)` gives them without the language, for a language that embeds FHIRPath. `typeOf`, `focusAt` and `membersOf` expose the inference they share.

Evaluate expressions with [`@haste-health/fhirpath`](https://www.npmjs.com/package/@haste-health/fhirpath).

## Links

- [API reference](https://typescript.haste.health/modules/_haste-health_lang-fp.html)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/frontend/packages/lang-fp-codemirror)
- [FHIRPath specification](https://hl7.org/fhirpath/)

Part of [Haste Health](https://haste.health). This package is published under the MIT license, as its `package.json` states.

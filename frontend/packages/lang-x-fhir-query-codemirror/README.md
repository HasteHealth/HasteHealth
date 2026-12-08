# @haste-health/lang-x-fhir-query

[x-fhir-query](https://hl7.org/fhir/R4/fhir-xquery.html) language support for [CodeMirror 6](https://codemirror.net/), built on [`@haste-health/lang-fp`](https://www.npmjs.com/package/@haste-health/lang-fp): a FHIR search whose values hold `{{ FHIRPath }}` expressions. The text between `{{` and the first `}}` is parsed as FHIRPath, so it is highlighted, completed, checked and explained on hover from the same scope as a FHIRPath editor, while the search around it is checked as the Haste Health server reads it.

## Install

```bash
npm install @haste-health/lang-x-fhir-query @haste-health/lang-fp codemirror
```

## Usage

```ts
import { EditorView, basicSetup } from "codemirror";
import { objectType } from "@haste-health/lang-fp";
import { xFhirQuery } from "@haste-health/lang-x-fhir-query";

new EditorView({
  doc: "patient={{%principal.patient}}&status=active",
  extensions: [
    basicSetup,
    xFhirQuery({
      shape: "Parameters",
      fhirpath: { scope: { variables: { principal: { type: objectType({ patient: {} }) } } } },
    }),
  ],
  parent: document.body,
});
```

### Shapes

| `shape`      | Written as                                              |
| ------------ | ------------------------------------------------------- |
| `Query`      | `Patient?name={{%name}}`, or a path, `Patient/{{%id}}`   |
| `Parameters` | `patient={{%principal.patient}}&status=active`, with or without a leading `?` |
| `Read`       | `Practitioner/{{%principal.user}}`, or an id alone       |

### Completing the search

The FHIRPath in `{{ }}` completes from the scope. To complete the search around it (resource types, parameters, modifiers, values), pass a completion source for plain search text as `search`. It runs outside the templates only, on the text with each `{{ }}` masked to as many `x`s (`maskTemplates`), so a source that knows nothing of templates reads it with the right offsets.

### Checks

Besides the FHIRPath inside, it reports what the server refuses: a `{{` not closed or a `}}` not opened, an empty expression, a pair that is not `name=value` or is left empty by a stray `&`, and for a read, text other than `Type/id` or an id, or a type before the `/` that the scope's type provider does not know.

## Links

- [API reference](https://typescript.haste.health/modules/_haste-health_lang-x-fhir-query.html)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/frontend/packages/lang-x-fhir-query-codemirror)
- [x-fhir-query](https://hl7.org/fhir/R4/fhir-xquery.html)

Part of [Haste Health](https://haste.health). This package is published under the MIT license, as its `package.json` states.

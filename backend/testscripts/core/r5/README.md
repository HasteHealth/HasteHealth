# Core R5 TestScripts

One TestScript per FHIR R5 resource type (158), one per Haste Health type an R5 project serves (8),
and `Resource.testscript.json` for the search parameters every resource has: 167 here, 32 more
under `known-failures/`, and one in `../r5-postgres-only`. They are R5 TestScripts and run against
an R5 project, on both search backends; the R4 ones are in `../base`.

Each type's script creates, reads, patches, updates and deletes one resource, then has one test
for each search parameter R5 defines for the type, except the composite ones, which Haste Health
does not support yet. The test stores resources that hold a value at the parameter's element and
others that do not, and searches for them: the plain search and, by the parameter's type, its
modifiers and prefixes (`:missing`, `:not`, `:exact`, `:contains`, `system|code`, `gt`/`lt`, ...).
Every fixture carries the script's own tag, every search is narrowed by it, and the teardown
deletes by it.

| | |
|---|---|
| (type, search parameter) pairs tested | 1,909 |
| of them, known to fail | 81 |
| of them, tested on the Postgres search backend only | 1 (`_list`) |
| pairs with no test | 94, 84 of them composite |

Postgres and Elasticsearch pass and fail the same tests.

Run them as CI does (`.github/workflows/test_e2e_r5.yml`, once for each search backend): a server
with `r5` in `[fhir] versions`, an R5 project, a CLI profile created with `--fhir-version r5`, then
from `backend/`

```
haste-health testscript run -i testscripts/core/r5 -w 0 --index-wait-ms 30000 -o r5.json \
  --allow-failure core-r5-activitydefinition-known-failures ...
haste-health testscript run -i testscripts/core/r5-postgres-only -w 0 --index-wait-ms 30000 -o r5-postgres-only.json
```

The first takes one `--allow-failure` for each TestScript id in `known-failures.txt` (the workflow
reads them from the file). The second is for a server whose search backend is Postgres.

Haste Health's IdentityProvider, Membership, Project and User have no script here: they live in a
tenant's `system` project, which is R4.

## Known failures

A search parameter the server gets wrong is still tested. Its test is in
`known-failures/<Type>.testscript.json` and not in the type's own script, so the type's own script
passes and the failure stays visible: `known-failures.txt` lists those scripts by cause, CI passes
each as `--allow-failure`, and their TestReports stay `fail`, marked as expected. When a cause is
fixed its tests belong back in the types' own scripts; the run warns when a listed script passes.

| Cause | Parameters | What the server answers |
|---|---|---|
| A reference parameter over a `canonical` element, searched by the canonical URL (`Measure?depends-on=http://...`, `_profile=http://...`) | 73 | 400 `Invalid parameter value`. `:missing` works and is tested in the type's own script. |
| Special parameters: Location `near` and `contains`, Composition `section-text`, `_content`, `_filter` | 5 | 501 `Unsupported parameter` |
| `_has` (reverse chaining) | 1 | 400 `Invalid query parameter` |
| `_text` | 1 | 200 with no match: the narrative is not indexed |
| `_in` | 1 | 200 with no match: membership of a Group is not resolved |

## One search backend only

`_list` is searched by the Postgres backend only: Elasticsearch answers 501 `Unsupported parameter`.
Its test is in `../r5-postgres-only/Resource.testscript.json`, which carries the
`testscript-search-backend` extension and which CI runs on the Postgres backend alone, as it does
`testscripts/postgres-only` for R4.

## Parameters with no test

Composite parameters (84 pairs, `Observation?code-value-quantity=...` for one) are not supported
yet: a search by one is answered 501 `Unsupported parameter`. They have no test, here or under
`known-failures/`, until they are supported.

Eight are R5 definitions no value can be found by, as HL7 publishes them:

| Parameter | Why |
|---|---|
| ImagingStudy `reason`, Medication `form`, MedicationKnowledge `packaging-cost` and `packaging-cost-concept` | The definition has no expression. |
| CareTeam `date`, EvidenceVariable `topic` | The definition lists the type as a base and its expression has no branch for it. |
| Observation `value-canonical` and `component-value-canonical` | The expression reads `value.ofType(canonical)`, and `canonical` is not a type `Observation.value[x]` can be. |

Two are every resource's and not a search for a stored value: `_query` names a query the server
defines, and it defines none; `_haste-health-author` is set by the server to whoever wrote the
resource.

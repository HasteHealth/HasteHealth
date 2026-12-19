# Cross-release TestScripts

A project is of one FHIR release, and refuses what only another release has. `r4/` runs against
an R4 project and sends it what only R5 has; `r5/` runs against an R5 project and sends it what
only R4 has.

| Script | What it confirms | `r4/` | `r5/` |
|---|---|---|---|
| `ResourceTypes` | The resource types only the other release has are not in the capability statement, and a request for one is answered 400 naming the type. | 32 types | 20 types |
| `<Type>`, one per resource type both releases have whose elements differ | Every element only the other release's definition of the type has is refused. | 948 elements, 105 types | 438 elements, 82 types |
| `DataTypes` | The same for the data types both releases have (an `Extension` holding a value of a type the release lacks, `Attachment.height`, ...), each through one resource element of that type. | 21 elements | 6 elements |

An element is a JSON key: a choice (`value[x]`) counts once for each type only the other release
allows (`valueInteger64`, `medicationCodeableConcept`). Where the other release adds an element
with children, the element is tested and its children are not: they cannot be sent without it.

A TestScript is read as the release of the project it runs against, so it cannot hold the other
release's resource as a fixture. Each element test therefore creates a resource the project
accepts and sends the other release's element as a JSON Patch on it. It asserts that the patch is
answered 400, that the OperationOutcome names the element (so the refusal is about it and not
something else in the request), and, at the end of the script, that the resource is still the
version that was created.

Run them as CI does (`.github/workflows/test_e2e_r5.yml`), from `backend/`, with a CLI profile of
the project's release active:

```
bash ../.github/scripts/run_testscripts.sh testscripts/cross-release/r4 cross-release-r4.json
bash ../.github/scripts/run_testscripts.sh testscripts/cross-release/r5 cross-release-r5.json
```

## Known failures

What a project accepts today and should refuse is tested under `known-failures/` and listed, by
cause, in that directory's `known-failures.txt`, which CI passes as `--allow-failure`: the
TestReport stays `fail`, marked as expected.

- `r5/`: an R5 project accepts an extension whose value is a `Contributor` (`valueContributor`). R5
  still defines the data type and, unlike R4, does not list it among the types an open value can be.

## Not covered

- An element both releases have under one name with another type or cardinality (`Encounter.class`
  is a Coding in R4 and a list of CodeableConcepts in R5; `Attachment.size` is a number in R4 and a
  string in R5). Whether the JSON differs depends on the two types.
- A code only one release's value set has (`Encounter.status` `arrived`).
- Elements of the data types no resource holds at its top level (`ElementDefinition`, `SampledData`):
  14 of R5's and 6 of R4's.
- A whole resource of the other release sent as the body of a create: a TestScript cannot hold one.

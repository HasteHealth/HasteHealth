# haste-deidentify

The policy compiler and transform engine behind Haste Health's de-identification. A `DeidentificationPolicy` says what becomes of the elements of a resource; this crate checks one, compiles it and applies it to resources in place.

A policy is compiled once, against the `Schema` of every resource and datatype (read from their StructureDefinitions). Compiling resolves each rule to the elements it covers: a path rule to the element it names, a type rule to every element of that type. Applying the policy is then one walk over the resource that reads, at each element, the action compiled for it. No FHIRPath is evaluated per element; the predicates of a `generalize` with cases are the one exception, evaluated for the values that rule matches.

## Rules

A rule targets one of:

| Target | Matches |
| --- | --- |
| `path` | The element at that path. The path starts at a resource or datatype: `Patient.birthDate`, `Address.postalCode` (in every address), `Patient.contact.name.family`. A choice element is named with one of its types (`Observation.valueQuantity`) or for all of them (`Observation.value[x]`). A path from a base type holds for the types built on it: `Resource.id`, `DomainResource.text`. A path is exact: of an element that holds itself it names one depth (`QuestionnaireResponse.item.answer` is not `QuestionnaireResponse.item.item.answer`), where a type rule reaches every depth. |
| `extension` | The extension with that url, wherever it is. |
| `type` | Every element of that datatype, by its exact name: `HumanName`, `dateTime`. |

Where several rules match an element the order is path, extension, type. Among path rules, one that reaches the element from the resource (`Patient.name.family`) wins over one from the datatype (`HumanName.family`), and a type's own over one from a type it is built on (`Patient.id` over `Resource.id`). An element no rule matches is entered when it has children, and otherwise gets the policy's `default`. With `default` `redact` a policy fails closed: an element, an extension or free text that no rule speaks of is removed.

A primitive is one element to a path: `Patient.birthDate` is the value with its id and its extensions, and no path reaches into it. Its extensions are matched as extensions are anywhere, by url or as the type `Extension`. The url of an extension is what tells extensions apart, and a rule that targets it is refused. What becomes of a primitive's extensions follows the primitive:

- where the value stays (kept, reduced), each extension is decided on its own. The id stays with a primitive a rule keeps, and otherwise gets the policy's default;
- where a rule removes or replaces the primitive (`redact`, `substitute`, a reduction that does not apply), its extensions go with it;
- where the value goes by default, an extension a rule keeps stays, on a primitive then left without a value. That is also what keeps a primitive that had no value to begin with, only a `data-absent-reason`. A `code` bound to a required value set is the exception: with a value it goes whole.

In a list of primitives each value carries its own extensions, so removing one keeps the rest in step.

The actions applied here:

- `keep`: the element stays. On an element with children it holds for what is under it, save for the elements a rule of their own matches. It does not hold for extensions: one no rule names gets the policy's default wherever it is. Only the extensions nested in a kept extension are kept with it.
- `redact`: the element is removed. A required element is left holding the `data-absent-reason` extension with code `masked` instead, as is one value of a required list that would be left empty. What such an element cannot itself be without is left the same way, so what remains still reads as a resource. A choice is masked under the name of the type it held (`_occurrenceDateTime`). An element whose content is all removed is removed with it.
- `substitute`: the element is replaced by `param.value`: a literal for a primitive, a JSON fragment for a complex datatype.
- `generalize`: the value is reduced as `param.to` says. On a choice the reduction has to apply to one of its types; a value of another type is removed. `year` and `yearMonth` cut a `date` or `dateTime`; `zip3` keeps the first three digits of a US ZIP code, `000` for the prefixes of areas of 20,000 people or fewer; `ageBand:n` gives the lower bound of the band of `n` years an age is in, and 90 for every age from 90 up; `truncate:n` keeps the first `n` characters. `param.case` lists conditions, each a FHIRPath predicate over the value (`when`) and what it is reduced to when the predicate holds (`to`, which may also be `redact` or `keep`); the first that holds decides and `param.to` applies to the rest. `param.ageOver` limits `year` and `yearMonth` to the dates that put their subject over that age.

A value an action cannot be applied to is removed, not passed on: a reduction to a value of another type, a case that cannot be decided, a substitute for a `code` bound to a required value set. `cryptoHash`, `pseudonymize`, `encrypt`, `dateShift` and `perturb` take a project key; their parameters are checked, and until an engine holds a key the elements they target are removed.

## Install

```bash
cargo add haste-deidentify
```

## Usage

```rust
use haste_deidentify::{CompiledPolicy, Schema, Trace};

// Once per FHIR release: the element tree of the StructureDefinitions the server
// knows for it, read through views. A substitute is read as that release's type.
let schema = Schema::new(
    release,
    haste_artifacts::resources(release)
        .iter()
        .filter_map(Resource::as_structure_definition),
);

// Per policy. An error names the rule that is wrong, and why: an unknown path or
// datatype, a duplicate target, a parameter that does not fit the action or the
// type of the target. A policy that is `basedOn` another is merged over it first,
// with `haste_deidentify::merge(&parent, &child)`.
let compiled = CompiledPolicy::compile(&schema, &policy)?;

// Per resource, in place. `today` is the day ages are counted to.
compiled.apply(&mut resource, today)?;

// Or with every decision recorded: the element, the action and what chose it
// (a path, extension or type rule, a keep above it, or the default).
let mut trace = Trace::default();
compiled.observe(&mut resource, today, &mut trace)?;
```

`observe` takes any `Observer`; `Trace` is the one that keeps every decision, in the order the elements are met. On the benchmark in this crate (`cargo bench -p haste-deidentify`), which applies Safe Harbor rules to a Synthea patient record, an Observation takes about 1 µs and compiling the policy under 1 ms.

## Links

- [API reference](https://rust.haste.health/haste_deidentify/)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/backend/crates/deidentify)
- [Rust SDK overview](https://haste.health/docs/api/sdks/rust)
- Related crates: [haste-fhir-model](https://crates.io/crates/haste-fhir-model), [haste-reflect](https://crates.io/crates/haste-reflect), [haste-fhirpath](https://crates.io/crates/haste-fhirpath)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).

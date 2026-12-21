# haste-fhir-terminology

FHIR terminology services in Rust: `$expand` and `$validate-code` over `ValueSet` and `CodeSystem` resources, using the typed inputs and outputs of [`haste-fhir-generated-ops`](https://crates.io/crates/haste-fhir-generated-ops). The resources are fetched through a `CanonicalResolver` (from [`haste-fhir-client`](https://crates.io/crates/haste-fhir-client)), so the same code expands a value set stored in a Haste Health project, embedded in a binary or loaded from disk.

The Haste Health server answers its terminology endpoints with `FHIRCanonicalTerminology`, and [`haste-codegen`](https://crates.io/crates/haste-codegen) uses it to expand the value sets behind the generated `BoundCode` types.

## Install

```bash
cargo add haste-fhir-terminology
```

## Usage

```rust
use haste_fhir_generated_ops::r4::{ValueSetExpand, ValueSetValidateCode};
use haste_fhir_terminology::{FHIRTerminology, client::FHIRCanonicalTerminology};

let terminology = FHIRCanonicalTerminology::new();

// `resolver` implements haste_fhir_client::canonical_resolver::CanonicalResolver and
// returns ValueSet and CodeSystem resources by canonical URL. `parameters` is the
// Parameters resource a client sent to [base]/ValueSet/$validate-code.
let input = ValueSetValidateCode::Input::try_from(parameters.parameter.unwrap_or_default())?;
let output = terminology.validate(resolver.clone(), input).await?;
assert_eq!(output.result.value, Some(true));

// $expand returns the ValueSet with an `expansion` added.
let input = ValueSetExpand::Input::try_from(expand_parameters.parameter.unwrap_or_default())?;
let expanded = terminology.expand(resolver, input).await?.return_;
```

`expand` resolves the value set by `url` (or takes it inline as `valueSet`), then walks `compose.include`: inline concepts are copied, included value sets are expanded recursively, and a bare `system` pulls every concept of the resolved `CodeSystem` (content `complete`, `fragment` or `supplement`; `not-present` is an error). `validate` expands the same way and looks for the `code`.

An expansion is bounded by `client::ExpansionLimits`: by default 100,000 concepts, 32 MiB of JSON for them, 1,000 included value sets, 1,000 included code systems and 32 levels of value sets including one another. One that would pass a limit fails with a `too-costly` error, and a value set that includes itself, directly or through others, with an `invalid` one. `FHIRCanonicalTerminology::with_limits` takes other limits:

```rust
use haste_fhir_terminology::client::{ExpansionLimits, FHIRCanonicalTerminology};

let terminology = FHIRCanonicalTerminology::with_limits(ExpansionLimits {
    max_expansion_concepts: 10_000,
    ..ExpansionLimits::default()
});
```

What is not covered yet, so you can plan around it: `expand` ignores `filter`, `offset`, `count` and the other expansion options; `validate` only accepts the `code` input (not `coding` or `codeableConcept`) and matches on the code alone, without the system; and `lookup` is declared on the trait but `FHIRCanonicalTerminology` does not implement it.

## API

- `FHIRTerminology`: `expand`, `validate` and `lookup`, each taking a `CanonicalResolver` and the matching generated `Input`, and returning the generated `Output`.
- `client::FHIRCanonicalTerminology`: the implementation described above.
- `client::ExpansionLimits`: the bounds on one expansion, passed to `FHIRCanonicalTerminology::with_limits`.
- `TerminologyError`: `ExpansionError`, `ValidationError`, `LookupError`, convertible into `OperationOutcomeError`.

## Conformance suite

The crate is tested with the [HL7 terminology ecosystem tests](https://github.com/HL7/fhir-tx-ecosystem-ig/tree/main/tests) (CC0), the suite terminology servers are certified with. The files of the modes that run are checked in under [`backend/testdata/tx-ecosystem`](https://github.com/HasteHealth/HasteHealth/tree/main/backend/testdata/tx-ecosystem), byte for byte as upstream has them at the commit its `SOURCE.md` names, and `tests/tx_ecosystem.rs` runs them as they are, in process, against the engine and without a server. From `backend/`:

```bash
cargo test -p haste-fhir-terminology --test tx_ecosystem
```

Each test ends as `exact`, `outcome` (the right answer in another shape: the `result` of a validation, the codes of an expansion, an error of the expected class), `fail`, or `unsupported` (an operation the engine does not have). `exact` means the response equals the expected one under the rules of the upstream tester, ported from `TxTester.java`, `TxTestResponses.java`, `TxTesterScrubbers.java`, `TxTesterSorters.java` and `CompareUtilities.java` of [org.hl7.fhir.core](https://github.com/hapifhir/org.hl7.fhir.core) at commit `144bf9c059c7b74344fb715d4155357cf0f8fc58`: a test the HL7 tester would pass. [`tests/tx_ecosystem/DIFFERENCES.md`](https://github.com/HasteHealth/HasteHealth/blob/main/backend/crates/fhir-terminology/tests/tx_ecosystem/DIFFERENCES.md) lists where the runner is knowingly not that tester.

`tests/tx_ecosystem/baseline.txt` records the status of every test that runs, and a run must reproduce it. A test that got worse fails the run, and so does one that got better, until the baseline is rewritten:

```bash
TX_ECOSYSTEM_UPDATE=1 cargo test -p haste-fhir-terminology --test tx_ecosystem
```

The run prints a table of the statuses per suite. `TX_ECOSYSTEM_VERBOSE=1` adds why each test is not `exact`, and `TX_ECOSYSTEM_FILTER=<text>` runs only the tests whose `suite/test` contains the text, without checking the baseline. `TX_ECOSYSTEM_DIR` names another copy of the suite, an upstream checkout for one.

The checked-in files are never edited: `MANIFEST.sha256` holds the SHA-256 of each, and the `corpus` test fails when one differs, is missing or is not listed. `bash scripts/tx_ecosystem_import.sh` imports them again, for a newer commit (pinned in the script) or for more modes (`MODES` in the runner). The suites of mode `general` run today. The suite is written in FHIR R5 and nothing converts it, so a test that needs a resource the R4 model refuses fails.

## Links

- [API reference](https://rust.haste.health/haste_fhir_terminology/)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/backend/crates/fhir-terminology)
- [Rust SDK overview](https://haste.health/docs/api/sdks/rust) and the [terminology REST API](https://haste.health/docs/api/rest_api/terminology/intro)
- Related: [haste-fhir-generated-ops](https://crates.io/crates/haste-fhir-generated-ops), [haste-fhir-client](https://crates.io/crates/haste-fhir-client)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).

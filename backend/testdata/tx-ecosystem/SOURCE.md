# HL7 terminology ecosystem tests

The test cases of the HL7 FHIR terminology ecosystem, the suite terminology
servers are certified with, as `haste-fhir-terminology` runs them
(`backend/crates/fhir-terminology/tests/tx_ecosystem.rs`).

- Repository: <https://github.com/HL7/fhir-tx-ecosystem-ig>
- Commit: `ec0753001bf752cdcf4cbfe5a52f1beb8eb4b5c7`
- Licence: CC0, upstream's `LICENSE.txt` beside this file
- Modes imported: `general`, and the suites and tests without a mode
- Files: 2434, 3854570 bytes

The files are unmodified and executed as they are. Each is byte for byte the
file of that commit, at the path it has upstream, and the runner reads them
where they lie: nothing is converted, reformatted or generated from them.
`MANIFEST.sha256` lists the SHA-256 of each, and the `corpus` test of the runner
fails when a file differs from it, is missing or is not listed. Git is told not
to normalise them (`.gitattributes`). Do not edit them. To move to another
commit or other modes, change the commit in the script or `MODES` in the runner
and import again, from `backend/`:

```bash
bash scripts/tx_ecosystem_import.sh
```

## What is imported

`tests/test-cases.json` whole, `tests/readme.md`, `LICENSE.txt`,
`tests/parameters-default.json`, and every file a suite or test of an imported
mode names: its setup resources, profiles, requests and responses, with each
`request:*` and `response:*` variant.

Not imported: the files only other modes name (`snomed`, `loinc`, `tx.fhir.org`,
`icd-11` and the rest), `tx-source/`, and the `messages-*.json` files. Those hold
the wording of other servers, which the runner does not read, and
`messages-tx.fhir.org.json` and the other modes carry SNOMED CT and LOINC
content, which is under those terminologies' own terms.

## Where the runner is not the HL7 tester

The tests are the upstream files, run as they are. `exact` is the upstream
tester's pass: the response equals the expected one under the rules of
`TxTester.java`, `TxTestResponses.java`, `TxTesterScrubbers.java` and
`TxTesterSorters.java`
(`org.hl7.fhir.validation/src/main/java/org/hl7/fhir/validation/special/`) and
of `CompareUtilities.java`
(`org.hl7.fhir.services/src/main/java/org/hl7/fhir/services/testing/`) in
<https://github.com/hapifhir/org.hl7.fhir.core> at commit
`144bf9c059c7b74344fb715d4155357cf0f8fc58`, ported to Rust. The runner is
knowingly not that tester in these places:

1. **No HTTP.** The tester sends each request to a server. The runner calls
   the engine in process and compares the status the server would answer
   with. A test's headers (`Accept-Language`, `header`) are handed to the
   engine, which reads none yet.
2. **Setup resources.** The tester adds a suite's setup resources to every
   request as `tx-resource` parameters, or loads them once into a cache when
   the server offers `$cache-control`. Here they are handed to the engine
   beside the request, and canonicals resolve among them and the request's own
   `tx-resource` parameters.
3. **No conversion between FHIR versions.** The tests are written in R5.
   Against an R4 server the tester converts the request and the setup
   resources to R4 and the response back to R5, through its own model. Nothing
   is converted here: the engine's R4 model reads the files, a test that needs
   one it refuses fails, and the R4 response is compared with the expected
   file as it is. The tester's `version` variable is `4.0.1`, as it is for an
   R4 server.
4. **Features.** The tester runs a suite or test that names a `feature` when
   the server's `CapabilityStatement` declares it. The engine declares none,
   so those do not run (the `closure` suite).
5. **Statuses.** The tester knows pass and fail. `exact` is its pass;
   `outcome`, `fail` and `unsupported` are its fail, told apart so progress
   shows. For an operation the engine lacks no request is made.
6. **No externals file.** The tester can be given the wording one server uses
   for each `$external:…$` string (`-externals`, upstream's
   `messages-*.json`). Without it the tester checks the string's fragments
   only, and so does the runner.
7. **Numbers.** The tester compares two JSON numbers by their text. Here a
   number is compared as `serde_json` prints it, so `1.10` equals `1.1`.
8. **An unknown control word.** A `$word$` the comparison does not define
   stops the tester with an `Error`. Here it is a difference in that test.
9. **`$semver$`** is checked against the grammar of semver.org
   (`major.minor.patch`, optional `-prerelease` and `+build`), not by the
   tester's `SemverParser`. No imported test uses it.
10. **Designations.** The tester orders two designations by language when
    both have one and by value otherwise, which is not a total order. A list
    that mixes the two may come out of its sort and the runner's in different
    orders.
11. **Running and reporting.** The tester runs the suites one after another,
    reports every difference of a response and writes the responses to an
    output folder. The runner runs suites in parallel and reports the first
    difference (`TX_ECOSYSTEM_VERBOSE=1`). No result depends on either.

What the tester does not read in `test-cases.json` is not read here either:
`description`, `explanation`, `notes`, `full-set`, `runner`, `response2` and
`sequential`.

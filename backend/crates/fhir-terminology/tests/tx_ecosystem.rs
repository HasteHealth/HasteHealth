//! Runs the HL7 terminology ecosystem tests against the engine, in process.
//!
//! The suite (<https://github.com/HL7/fhir-tx-ecosystem-ig>, `tests/`, CC0) is
//! what terminology servers are certified with. The files of the enabled
//! modes are checked in, unmodified, under `backend/testdata/tx-ecosystem`
//! (see its `SOURCE.md`), and `backend/scripts/tx_ecosystem_import.sh` is what
//! puts them there. `TX_ECOSYSTEM_DIR` names another copy of the suite, an
//! upstream checkout for one.
//!
//! Each test ends as one of
//! - `exact`: the response is the expected one, by the rules of the HL7
//!   tester ([`normalise`], then [`compare`]),
//! - `outcome`: the answer is right but the response is not the expected one
//!   (the `result` of a validation, the codes of an expansion, an error of
//!   the expected class),
//! - `fail`,
//! - `unsupported`: the engine does not implement the operation.
//!
//! `tests/tx_ecosystem/baseline.txt` records the status of every test that
//! runs, and a run must reproduce it: a test that got worse fails it, and so
//! does one that got better until the baseline is rewritten with
//! `TX_ECOSYSTEM_UPDATE=1`. `TX_ECOSYSTEM_VERBOSE=1` prints why each test that
//! is not `exact` is not; `TX_ECOSYSTEM_FILTER=<text>` runs the tests whose
//! `suite/test` contains the text, without checking the baseline.
//!
//! # Fidelity
//!
#![doc = include_str!("tx_ecosystem/DIFFERENCES.md")]

#[path = "tx_ecosystem/compare.rs"]
mod compare;
#[path = "tx_ecosystem/corpus.rs"]
mod corpus;
#[path = "tx_ecosystem/engine.rs"]
mod engine;
#[path = "tx_ecosystem/normalise.rs"]
mod normalise;

use compare::Comparer;
use engine::{Answer, Call, Setup};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    io::Write as _,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};

/// The modes whose suites and tests run, and whose files are imported. A
/// suite or test without a mode always runs. Later: `tx.fhir.org` (UCUM among
/// others), `loinc`, `snomed`.
const MODES: &[&str] = &["general"];

/// The FHIR version of the engine: what the suite's version gates are held
/// against, and the tester's `version` variable for an R4 server.
const FHIR_VERSION: &str = "4.0.1";

const BASELINE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/tx_ecosystem/baseline.txt"
);
/// Where the suite is checked in.
const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/tx-ecosystem");
const UPDATE: &str =
    "TX_ECOSYSTEM_UPDATE=1 cargo test -p haste-fhir-terminology --test tx_ecosystem";
const DIFFERENCES: &str = include_str!("tx_ecosystem/DIFFERENCES.md");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Exact,
    Outcome,
    Fail,
    Unsupported,
}

impl Status {
    const ALL: [Status; 4] = [
        Status::Exact,
        Status::Outcome,
        Status::Fail,
        Status::Unsupported,
    ];

    fn name(self) -> &'static str {
        match self {
            Status::Exact => "exact",
            Status::Outcome => "outcome",
            Status::Fail => "fail",
            Status::Unsupported => "unsupported",
        }
    }
}

/// How one test ended and, unless `exact`, why.
struct Verdict {
    status: Status,
    reason: String,
    /// The R4 model refused the request or a resource it needed.
    unreadable: bool,
}

impl Verdict {
    fn new(status: Status, reason: impl Into<String>) -> Self {
        Verdict {
            status,
            reason: reason.into(),
            unreadable: false,
        }
    }
}

struct Ran {
    suite: String,
    test: String,
    verdict: Verdict,
}

fn flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| value == "1")
}

/// Written past the test harness's capture, so a passing run shows it too.
fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
}

fn string<'a>(item: &'a Value, name: &str) -> Option<&'a str> {
    item.get(name).and_then(Value::as_str)
}

/// `name:{mode}` for the first enabled mode the test has one for, else `name`.
fn choose<'a>(test: &'a Value, name: &str) -> Option<&'a str> {
    MODES
        .iter()
        .find_map(|mode| string(test, &format!("{name}:{mode}")))
        .or_else(|| string(test, name))
}

/// A gate is a `major.minor` prefix, negated by a leading `!`.
fn version_gate(gate: &str) -> bool {
    match gate.strip_prefix('!') {
        Some(gate) => !version_gate(gate),
        None => FHIR_VERSION == gate || FHIR_VERSION.starts_with(&format!("{gate}.")),
    }
}

/// Whether a suite or a test runs: its mode is enabled, its version gate
/// lets R4 in, and it needs no server feature (the engine declares none).
fn runs(item: &Value) -> bool {
    string(item, "mode").is_none_or(|mode| MODES.contains(&mode))
        && string(item, "version").is_none_or(version_gate)
        && item.get("feature").is_none()
        && item.get("disabled").and_then(Value::as_bool) != Some(true)
}

fn load(root: &Path, file: &str) -> Result<Value, String> {
    let text =
        std::fs::read_to_string(root.join(file)).map_err(|error| format!("{file}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{file}: {error}"))
}

/// One alternative of a test's `http-code`: a code or a class such as `4xx`.
fn code_matches(choice: &str, status: u16) -> bool {
    match choice.strip_suffix("xx") {
        Some(class) => class.parse() == Ok(status / 100),
        None => choice.parse() == Ok(status),
    }
}

fn result_of(parameters: &Value) -> Option<bool> {
    parameters
        .get("parameter")?
        .as_array()?
        .iter()
        .find(|parameter| string(parameter, "name") == Some("result"))?
        .get("valueBoolean")?
        .as_bool()
}

/// The `system|code` pairs of an expansion, nested ones too: those the
/// expected response requires, and those it only allows.
fn codes(
    contains: Option<&Value>,
    comparer: &Comparer<'_>,
    required: &mut BTreeSet<String>,
    allowed: &mut BTreeSet<String>,
) {
    for item in contains.and_then(Value::as_array).into_iter().flatten() {
        let only = string(item, "$only$").is_none_or(|filter| comparer.passes(filter));
        if let (true, Some(code)) = (only, string(item, "code")) {
            let pair = format!("{}|{code}", string(item, "system").unwrap_or_default());
            if item.get("$optional$").is_none() {
                required.insert(pair.clone());
            }
            allowed.insert(pair);
        }
        codes(item.get("contains"), comparer, required, allowed);
    }
}

/// Whether a successful answer is right where the response is not exact.
fn same_outcome(
    operation: &str,
    expected: &Value,
    actual: &Value,
    comparer: &Comparer<'_>,
) -> bool {
    match operation {
        "validate-code" | "cs-validate-code" => {
            result_of(expected).is_some() && result_of(expected) == result_of(actual)
        }
        "expand" => {
            let contains =
                |value_set: &'_ Value| value_set.get("expansion")?.get("contains").cloned();
            let (mut required, mut allowed) = (BTreeSet::new(), BTreeSet::new());
            codes(
                contains(expected).as_ref(),
                comparer,
                &mut required,
                &mut allowed,
            );
            let (mut found, mut all) = (BTreeSet::new(), BTreeSet::new());
            codes(contains(actual).as_ref(), comparer, &mut found, &mut all);
            expected.get("expansion").is_some()
                && required.is_subset(&all)
                && all.is_subset(&allowed)
        }
        _ => false,
    }
}

/// The request as the HL7 runner sends it: the test's own parameters, then
/// those of its profile.
fn request(root: &Path, test: &Value, operation: &str) -> Result<Value, String> {
    let mut parameters = match choose(test, "request") {
        Some(file) => load(root, file)?,
        None => json!({"resourceType": "Parameters"}),
    };
    let profile = load(
        root,
        string(test, "profile").unwrap_or("parameters-default.json"),
    )?;
    let list = parameters
        .as_object_mut()
        .ok_or("the request is not a JSON object")?
        .entry("parameter")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or("the request's parameter is not a list")?;
    if let (Some(lenient), "validate-code" | "cs-validate-code") = (
        test.get("lenient-display").and_then(Value::as_bool),
        operation,
    ) {
        list.push(json!({"name": "lenient-display-validation", "valueBoolean": lenient}));
    }
    list.extend(
        profile
            .get("parameter")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .cloned(),
    );
    Ok(parameters)
}

fn headers(test: &Value) -> Vec<(String, String)> {
    let language = string(test, "Accept-Language").map(|language| ("Accept-Language", language));
    let own = test
        .get("header")
        .filter(|header| string(header, "mode").is_none_or(|mode| MODES.contains(&mode)))
        .and_then(|header| Some((string(header, "name")?, string(header, "value")?)));
    language
        .into_iter()
        .chain(own)
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

thread_local! {
    /// Set while the engine runs, so its panics are recorded and not printed.
    static IN_ENGINE: Cell<bool> = const { Cell::new(false) };
}

fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(ToString::to_string)
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic without a message".to_string())
}

fn run_test(root: &Path, setup: &Setup, test: &Value, comparer: &Comparer<'_>) -> Verdict {
    let fail = |reason: String| Verdict::new(Status::Fail, reason);
    let operation = string(test, "operation").unwrap_or_default();
    let parameters = match request(root, test, operation) {
        Ok(parameters) => parameters,
        Err(reason) => return fail(reason),
    };
    let headers = headers(test);
    let call = Call {
        operation,
        setup,
        parameters: &parameters,
        headers: &headers,
    };
    IN_ENGINE.set(true);
    let answer = catch_unwind(AssertUnwindSafe(|| engine::invoke(&call)));
    IN_ENGINE.set(false);
    let (status, mut body) = match answer {
        Ok(Answer::Response { status, body }) => (status, body),
        Ok(Answer::Unsupported) => {
            return Verdict::new(Status::Unsupported, format!("operation {operation}"));
        }
        Ok(Answer::Unreadable(reason)) => {
            return Verdict {
                unreadable: true,
                ..fail(format!("not R4: {reason}"))
            };
        }
        Err(panic) => return fail(format!("panic: {}", panic_message(panic.as_ref()))),
    };

    // The http code picks the response to compare with: the first of the
    // test's alternatives it matches, each with its own response or the
    // common one.
    let http_code = string(test, "http-code").unwrap_or("2xx");
    let choices = http_code.split('|').map(str::trim).collect::<Vec<_>>();
    let file_for = |choice: &str| {
        choose(test, &format!("response:{choice}")).or_else(|| choose(test, "response"))
    };
    let expected = |choice: &str| {
        file_for(choice)
            .ok_or_else(|| format!("no response for http-code '{choice}'"))
            .and_then(|file| load(root, file))
    };
    // What the engine said when it refused, which scrubbing is about to drop.
    let refusal = body
        .pointer("/issue/0/diagnostics")
        .and_then(Value::as_str)
        .map(|said| format!(" ({said})"))
        .unwrap_or_default();
    let unsortable = normalise::response(&mut body);

    let matched = choices.iter().find(|choice| code_matches(choice, status));
    let difference = match (matched.map(|choice| expected(choice)), unsortable) {
        (Some(Err(reason)), _) => return fail(reason),
        (Some(Ok(_)), Err(unsortable)) => unsortable,
        (Some(Ok(expected)), Ok(())) => match comparer.compare(&expected, &body) {
            None => return Verdict::new(Status::Exact, ""),
            Some(difference) => difference,
        },
        (None, _) => {
            format!("Response Code fail: should be '{http_code}' but is '{status}'{refusal}")
        }
    };

    // Not the expected response. The answer may still be the right one: an
    // error of an expected class, or the same result or codes.
    let class = |choice: &&&str| {
        choice.starts_with(|digit: char| digit.to_digit(10) == Some(u32::from(status / 100)))
    };
    let right = match choices.iter().find(class) {
        Some(_) if status >= 400 => true,
        Some(choice) => expected(choice)
            .is_ok_and(|expected| same_outcome(operation, &expected, &body, comparer)),
        None => false,
    };
    Verdict::new(
        if right { Status::Outcome } else { Status::Fail },
        difference,
    )
}

fn run_suite(
    root: &Path,
    suite: &Value,
    filter: Option<&str>,
    comparer: &Comparer<'_>,
) -> Vec<Ran> {
    let name = string(suite, "name").unwrap_or_default();
    let tests = suite
        .get("tests")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|test| runs(test))
        .filter(|test| {
            let id = format!("{name}/{}", string(test, "name").unwrap_or_default());
            filter.is_none_or(|filter| id.contains(filter))
        })
        .collect::<Vec<_>>();
    if tests.is_empty() {
        return Vec::new();
    }
    // A setup file that is not JSON fails every test of the suite. One that
    // is not R4 fails the tests that resolve it.
    let setup = suite
        .get("setup")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|file| load(root, file))
        .collect::<Result<Vec<_>, _>>()
        .map(Setup::new);
    tests
        .into_iter()
        .map(|test| Ran {
            suite: name.to_string(),
            test: string(test, "name").unwrap_or_default().to_string(),
            verdict: match &setup {
                Ok(setup) => run_test(root, setup, test, comparer),
                Err(reason) => Verdict::new(Status::Fail, format!("setup: {reason}")),
            },
        })
        .collect()
}

/// Every suite on its own thread, a few at a time.
fn run(root: &Path, suites: &[&Value], filter: Option<&str>) -> Vec<Ran> {
    let comparer = Comparer {
        modes: MODES,
        version: FHIR_VERSION,
    };
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !IN_ENGINE.get() {
            previous(info);
        }
    }));
    let next = AtomicUsize::new(0);
    let ran = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..workers.min(suites.len()) {
            scope.spawn(|| {
                while let Some(suite) = suites.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let results = run_suite(root, suite, filter, &comparer);
                    ran.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .extend(results);
                }
            });
        }
    });
    drop(std::panic::take_hook());
    let mut ran = ran.into_inner().unwrap_or_else(PoisonError::into_inner);
    ran.sort_by(|a, b| (&a.suite, &a.test).cmp(&(&b.suite, &b.test)));
    ran
}

/// A row per suite in the order the suite lists them, then the totals.
fn table(suites: &[&Value], ran: &[Ran]) -> String {
    let count = |suite: Option<&str>, status: Status| {
        ran.iter()
            .filter(|ran| {
                suite.is_none_or(|suite| ran.suite == suite) && ran.verdict.status == status
            })
            .count()
    };
    let row = |name: &str, suite: Option<&str>| {
        let counts = Status::ALL.map(|status| count(suite, status));
        format!(
            "{name:<26}{:>7}{:>9}{:>7}{:>13}{:>7}\n",
            counts[0],
            counts[1],
            counts[2],
            counts[3],
            counts.iter().sum::<usize>()
        )
    };
    let mut table = format!(
        "{:<26}{:>7}{:>9}{:>7}{:>13}{:>7}\n",
        "suite", "exact", "outcome", "fail", "unsupported", "total"
    );
    for name in suites.iter().filter_map(|suite| string(suite, "name")) {
        if ran.iter().any(|ran| ran.suite == name) {
            table.push_str(&row(name, Some(name)));
        }
    }
    table.push_str(&row("total", None));
    table
}

/// Why each test that is not `exact` is not, and where the R4 model refused
/// the suite's R5 content.
fn details(ran: &[Ran]) -> String {
    let mut details = String::new();
    for ran in ran.iter().filter(|ran| ran.verdict.status != Status::Exact) {
        let _ = writeln!(
            details,
            "{:<11} {}/{}: {}",
            ran.verdict.status.name(),
            ran.suite,
            ran.test,
            ran.verdict.reason.chars().take(300).collect::<String>()
        );
    }
    let mut refused = BTreeMap::<&str, usize>::new();
    for ran in ran.iter().filter(|ran| ran.verdict.unreadable) {
        *refused.entry(&ran.suite).or_default() += 1;
    }
    let _ = writeln!(
        details,
        "not R4, by suite ({} in all): {refused:?}",
        refused.values().sum::<usize>()
    );
    details
}

fn baseline(ran: &[Ran]) -> String {
    ran.iter().fold(String::new(), |mut lines, ran| {
        let _ = writeln!(
            lines,
            "{} {}/{}",
            ran.verdict.status.name(),
            ran.suite,
            ran.test
        );
        lines
    })
}

#[test]
fn tx_ecosystem() {
    let root = std::env::var("TX_ECOSYSTEM_DIR")
        .map_or_else(|_| PathBuf::from(CORPUS), PathBuf::from)
        .join("tests");
    assert!(
        root.join("test-cases.json").is_file(),
        "the HL7 terminology tests are not at {}: from backend/, {} imports them",
        root.display(),
        corpus::IMPORT
    );

    let started = Instant::now();
    let cases = load(&root, "test-cases.json").expect("test-cases.json");
    let suites = cases
        .get("suites")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|suite| runs(suite))
        .collect::<Vec<_>>();
    let filter = std::env::var("TX_ECOSYSTEM_FILTER").ok();
    let ran = run(&root, &suites, filter.as_deref());

    say(&format!(
        "tx-ecosystem: modes {MODES:?}, FHIR {FHIR_VERSION}, {} tests in {:.1?}\n{}",
        ran.len(),
        started.elapsed(),
        table(&suites, &ran)
    ));
    if flag("TX_ECOSYSTEM_VERBOSE") || filter.is_some() {
        say(&details(&ran));
    }
    if filter.is_some() {
        return;
    }

    let found = baseline(&ran);
    if flag("TX_ECOSYSTEM_UPDATE") {
        std::fs::write(BASELINE, &found).expect("the baseline is writable");
        say(&format!("tx-ecosystem: wrote {BASELINE}"));
        return;
    }
    let recorded = std::fs::read_to_string(BASELINE).unwrap_or_default();
    let (recorded, found) = (
        recorded.lines().collect::<BTreeSet<_>>(),
        found.lines().collect::<BTreeSet<_>>(),
    );
    let changes = recorded
        .difference(&found)
        .map(|line| format!("- {line}"))
        .chain(found.difference(&recorded).map(|line| format!("+ {line}")))
        .collect::<Vec<_>>();
    assert!(
        changes.is_empty(),
        "the run differs from tests/tx_ecosystem/baseline.txt (- recorded, + this run):\n{}\n\
         A test that got worse is a regression. When every change is intended, rewrite the baseline:\n  {UPDATE}\n",
        changes.join("\n")
    );
}

/// What is checked in under `backend/testdata/tx-ecosystem` is what was
/// imported: no file edited, added or missing, and the files `MODES` need.
#[test]
fn corpus() {
    let differences = corpus::check(Path::new(CORPUS), MODES);
    assert!(
        differences.is_empty(),
        "backend/testdata/tx-ecosystem is not the import of the HL7 tests for modes {MODES:?} \
         ({} differences). The files are upstream's and are not edited: from backend/, \
         {} imports them again.\n{}",
        differences.len(),
        corpus::IMPORT,
        differences
            .iter()
            .take(40)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// Rewrites `backend/testdata/tx-ecosystem` from an upstream checkout. Run by
/// `backend/scripts/tx_ecosystem_import.sh`, which makes the checkout.
#[test]
#[ignore = "rewrites backend/testdata/tx-ecosystem: scripts/tx_ecosystem_import.sh runs it"]
fn import() {
    let variable = |name: &str| {
        std::env::var(name)
            .unwrap_or_else(|_| panic!("{name} is not set: from backend/, run {}", corpus::IMPORT))
    };
    let (source, repository, commit) = (
        variable("TX_ECOSYSTEM_SOURCE"),
        variable("TX_ECOSYSTEM_REPOSITORY"),
        variable("TX_ECOSYSTEM_COMMIT"),
    );
    let upstream = corpus::Upstream {
        repository: &repository,
        commit: &commit,
        differences: DIFFERENCES,
    };
    let count = corpus::import(Path::new(&source), Path::new(CORPUS), MODES, &upstream)
        .unwrap_or_else(|error| panic!("the import failed: {error}"));
    say(&format!(
        "tx-ecosystem: imported {count} files of modes {MODES:?} at {commit}"
    ));
}

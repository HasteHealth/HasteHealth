//! A version of a `SearchParameter` that does not decode takes the
//! parameter out, as a delete of it would, whichever way a process comes to
//! read the write: in the batch it indexes, among the writes it missed, or
//! in the parameters as they stand. Processes that index one project in
//! turns so leave out the same parameters.
//!
//! The log is held in memory, so these need no database.

use haste_repository::types::FHIRMethod;

use super::{
    active,
    log::{Log, Reads},
    overlapping::{index, write_patient},
};
use crate::project_parameters::ParametersByProject;

/// A log that holds the parameters `nick` and `alias`, and a process that
/// has indexed them. Returns where its next batch starts.
async fn indexed() -> (ParametersByProject, Log, i64) {
    let (parameters, log) = (ParametersByProject::default(), Log::default());
    log.write("a", FHIRMethod::Create, &active("nick", "Patient"));
    log.write("b", FHIRMethod::Create, &active("alias", "Patient"));
    assert_eq!(
        index(&parameters, &log, 0).await.unwrap(),
        ["alias", "nick"]
    );
    let after = log.last();
    (parameters, log, after)
}

#[tokio::test]
async fn in_the_batch_a_process_indexes() {
    let (parameters, log, after) = indexed().await;

    log.write_undecoded("a", &active("nick", "Patient"));
    write_patient(&log, "one");

    assert_eq!(index(&parameters, &log, after).await.unwrap(), ["alias"]);
    assert_eq!(
        log.reads(),
        Reads {
            standing: 1,
            ..Reads::default()
        },
        "the batch holds the write"
    );
}

#[tokio::test]
async fn among_the_writes_a_process_missed() {
    let (parameters, log, _) = indexed().await;

    let indexed_elsewhere = log.write_undecoded("a", &active("nick", "Patient"));
    write_patient(&log, "one");

    assert_eq!(
        index(&parameters, &log, indexed_elsewhere).await.unwrap(),
        ["alias"]
    );
    assert_eq!(log.reads().missed, 1);
}

#[tokio::test]
async fn in_the_parameters_as_they_stand() {
    let (_, log, _) = indexed().await;

    let indexed_elsewhere = log.write_undecoded("a", &active("nick", "Patient"));
    write_patient(&log, "one");

    let new_to_the_project = ParametersByProject::default();
    assert_eq!(
        index(&new_to_the_project, &log, indexed_elsewhere)
            .await
            .unwrap(),
        ["alias"]
    );
}

/// The write that stands is the parameter's last, decoded or not.
#[tokio::test]
async fn a_later_version_that_decodes_puts_the_parameter_back() {
    let (parameters, log, after) = indexed().await;

    log.write_undecoded("a", &active("nick", "Patient"));
    log.write("a", FHIRMethod::Update, &active("nick", "Patient"));
    assert_eq!(
        index(&parameters, &log, after).await.unwrap(),
        ["alias", "nick"]
    );

    let after = log.last();
    log.write("b", FHIRMethod::Update, &active("alias", "Patient"));
    log.write_undecoded("b", &active("alias", "Patient"));
    assert_eq!(index(&parameters, &log, after).await.unwrap(), ["nick"]);

    let new_to_the_project = ParametersByProject::default();
    assert_eq!(
        index(&new_to_the_project, &log, log.last()).await.unwrap(),
        ["nick"]
    );
}

/// A batch whose last row does not decode leaves the copy current to that
/// row: the next batch reads nothing from the repository.
#[tokio::test]
async fn the_copy_is_current_to_a_last_row_that_does_not_decode() {
    let (parameters, log, after) = indexed().await;

    write_patient(&log, "one");
    log.write_undecoded("a", &active("nick", "Patient"));
    assert_eq!(index(&parameters, &log, after).await.unwrap(), ["alias"]);

    let after = log.last();
    write_patient(&log, "two");
    assert_eq!(index(&parameters, &log, after).await.unwrap(), ["alias"]);
    assert_eq!(
        log.reads(),
        Reads {
            standing: 1,
            ..Reads::default()
        }
    );
}

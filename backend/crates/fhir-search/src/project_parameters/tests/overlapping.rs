//! Batches of one project indexed at the same time, and a batch that fails
//! or is given up: the copy the process holds stays held, so each batch
//! reads only what the copy lacks, and the copy current to the later
//! sequence is the one kept. A batch may hold only part of the project's
//! rows, given every `SearchParameter` row in its range.
//!
//! The log is held in memory, so these need no database.

use std::sync::Arc;

use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_repository::types::FHIRMethod;

use super::{
    active,
    log::{Log, Reads, project, tenant},
};
use crate::{
    IndexResource,
    memory::SearchParametersIndex,
    project_parameters::{BatchRows, ParametersByProject},
};

fn patient(id: &str) -> Resource {
    FHIRRelease::R4
        .parse_any_type(format!(r#"{{"resourceType":"Patient","id":"{id}"}}"#).as_bytes())
        .expect("a Patient")
}

/// Writes a Patient, as any write that is not to a parameter.
pub(super) fn write_patient(log: &Log, id: &str) -> i64 {
    log.write_of(
        AnyResourceType::Patient,
        id,
        FHIRMethod::Create,
        &patient(id),
    )
}

/// The codes of the project's own parameters a Patient is indexed with,
/// sorted.
fn codes(own: Option<&SearchParametersIndex>) -> Vec<String> {
    let mut codes: Vec<String> = own
        .into_iter()
        .flat_map(|own| own.of_resource_type(&AnyResourceType::Patient))
        .filter_map(|parameter| parameter.search_parameter.code.value.clone())
        .collect();
    codes.sort();
    codes
}

/// Indexes `batch`, rows above `after`, and returns the codes a Patient in
/// it is indexed with.
async fn index_batch(
    parameters: &ParametersByProject,
    log: &Log,
    after: i64,
    batch: &[IndexResource],
) -> Result<Vec<String>, OperationOutcomeError> {
    let own = parameters
        .of_batch(
            log,
            &tenant(),
            &project(),
            BatchRows {
                after,
                up_to: log.last(),
                decoded: batch,
                undecoded: &log.undecoded(after),
            },
        )
        .await?;
    Ok(codes(own.as_deref()))
}

/// [`index_batch`] of every row above `after`.
pub(super) async fn index(
    parameters: &ParametersByProject,
    log: &Log,
    after: i64,
) -> Result<Vec<String>, OperationOutcomeError> {
    index_batch(parameters, log, after, &log.batch(after)).await
}

/// A process that holds the project's parameters as of its first write, and
/// a log that another process has indexed further: the next batch here
/// reads the writes this one missed. Returns where that batch starts.
async fn behind() -> (ParametersByProject, Arc<Log>, i64) {
    let (parameters, log) = (ParametersByProject::default(), Arc::new(Log::default()));

    log.write("a", FHIRMethod::Create, &active("nick", "Patient"));
    assert_eq!(index(&parameters, &log, 0).await.unwrap(), ["nick"]);

    write_patient(&log, "one");
    let indexed_elsewhere = log.write("b", FHIRMethod::Create, &active("alias", "Patient"));
    write_patient(&log, "two");

    assert_eq!(
        log.reads(),
        Reads {
            standing: 1,
            ..Reads::default()
        }
    );
    (parameters, log, indexed_elsewhere)
}

#[tokio::test]
async fn a_batch_that_begins_while_another_reads_works_from_the_copy_held() {
    let (parameters, log, after) = behind().await;

    let held = log.hold_next_read();
    let earlier = tokio::spawn({
        let (parameters, log) = (parameters.clone(), log.clone());
        async move { index(&parameters, &log, after).await }
    });
    held.began.await.unwrap();

    // The batch after it, which holds a parameter of its own.
    let later_from = log.last();
    log.write("c", FHIRMethod::Create, &active("given", "Patient"));
    write_patient(&log, "three");
    assert_eq!(
        index(&parameters, &log, later_from).await.unwrap(),
        ["alias", "given", "nick"]
    );
    assert_eq!(
        log.reads(),
        Reads {
            standing: 1,
            missed: 2,
            ..Reads::default()
        },
        "the later batch read what the copy lacked, not every parameter again"
    );

    held.release.send(()).unwrap();
    assert_eq!(
        earlier.await.unwrap().unwrap(),
        ["alias", "nick"],
        "the earlier batch is indexed with the parameters written before its rows"
    );
}

#[tokio::test]
async fn a_batch_that_finishes_after_a_later_one_does_not_put_its_copy_back() {
    let (parameters, log, after) = behind().await;

    let held = log.hold_next_read();
    let earlier = tokio::spawn({
        let (parameters, log) = (parameters.clone(), log.clone());
        async move { index(&parameters, &log, after).await }
    });
    held.began.await.unwrap();

    let later_from = log.last();
    log.write("c", FHIRMethod::Create, &active("given", "Patient"));
    index(&parameters, &log, later_from).await.unwrap();
    held.release.send(()).unwrap();
    earlier.await.unwrap().unwrap();
    let read = log.reads();

    // The batch after both starts where the later one ended.
    let next_from = log.last();
    write_patient(&log, "three");
    assert_eq!(
        index(&parameters, &log, next_from).await.unwrap(),
        ["alias", "given", "nick"]
    );
    assert_eq!(log.reads(), read, "the copy held is the later batch's");
}

#[tokio::test]
async fn a_batch_whose_read_fails_leaves_the_copy_held() {
    let (parameters, log, after) = behind().await;

    log.fail_next_read();
    assert!(index(&parameters, &log, after).await.is_err());

    // The worker indexes the batch again.
    assert_eq!(
        index(&parameters, &log, after).await.unwrap(),
        ["alias", "nick"]
    );
    assert_eq!(
        log.reads(),
        Reads {
            standing: 1,
            missed: 2,
            ..Reads::default()
        },
        "the batch read what the copy lacked, not every parameter again"
    );
}

#[tokio::test]
async fn a_batch_given_up_while_it_reads_leaves_the_copy_held() {
    let (parameters, log, after) = behind().await;

    let held = log.hold_next_read();
    let given_up = tokio::spawn({
        let (parameters, log) = (parameters.clone(), log.clone());
        async move { index(&parameters, &log, after).await }
    });
    held.began.await.unwrap();
    given_up.abort();
    assert!(given_up.await.unwrap_err().is_cancelled());

    assert_eq!(
        index(&parameters, &log, after).await.unwrap(),
        ["alias", "nick"]
    );
    assert_eq!(
        log.reads(),
        Reads {
            standing: 1,
            missed: 2,
            ..Reads::default()
        },
        "the batch read what the copy lacked, not every parameter again"
    );
}

#[tokio::test]
async fn a_batch_that_writes_a_parameter_leaves_the_one_before_it_as_it_was_read() {
    let (parameters, log) = (ParametersByProject::default(), Arc::new(Log::default()));

    log.write("a", FHIRMethod::Create, &active("nick", "Patient"));
    let first_batch = log.batch(0);
    let first = parameters
        .of_batch(
            &*log,
            &tenant(),
            &project(),
            BatchRows {
                after: 0,
                up_to: log.last(),
                decoded: &first_batch,
                undecoded: &[],
            },
        )
        .await
        .unwrap()
        .expect("the project has a parameter");

    let from = log.last();
    log.write("a", FHIRMethod::Delete, &active("nick", "Patient"));
    log.write("b", FHIRMethod::Create, &active("alias", "Patient"));
    assert_eq!(index(&parameters, &log, from).await.unwrap(), ["alias"]);

    assert_eq!(codes(Some(&first)), ["nick"]);
}

#[tokio::test]
async fn batches_of_parts_of_a_projects_rows_each_hold_its_parameter_rows() {
    let (parameters, log) = (ParametersByProject::default(), Arc::new(Log::default()));

    let after = log.write("a", FHIRMethod::Create, &active("nick", "Patient"));
    assert_eq!(index(&parameters, &log, 0).await.unwrap(), ["nick"]);

    write_patient(&log, "one");
    log.write("b", FHIRMethod::Create, &active("alias", "Patient"));
    write_patient(&log, "two");
    log.write("c", FHIRMethod::Create, &active("given", "Patient"));
    write_patient(&log, "three");

    // Each part: every `SearchParameter` row, and the Patients it is given.
    let part = |patients: &[&str]| -> Vec<IndexResource> {
        log.batch(after)
            .into_iter()
            .filter(|row| {
                row.resource_type == AnyResourceType::SearchParameter
                    || patients.contains(&row.id.as_ref())
            })
            .collect()
    };

    for patients in [&["two"][..], &["one", "three"]] {
        assert_eq!(
            index_batch(&parameters, &log, after, &part(patients))
                .await
                .unwrap(),
            ["alias", "given", "nick"]
        );
    }
    assert_eq!(
        log.reads(),
        Reads {
            standing: 1,
            ..Reads::default()
        },
        "the parts' own rows were all there was to apply"
    );
}

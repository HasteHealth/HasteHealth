//! The executors of R5's own operations: the ones HL7 defines for R5, whose
//! inputs and outputs are generated as R5's (`haste_fhir_generated_ops::r5`).
//! Each runs for a project of R5 alone. What each does is release-neutral, in
//! the module it names.

use haste_fhir_generated_ops::r5::{PatientEverything, ValueSetExpand, ValueSetValidateCode};

// R5's `$validate-code` also answers with the code it matched; none are
// filled, as R4's `display` is not.
super::terminology::executors!(
    ValueSetExpand,
    ValueSetValidateCode {
        code,
        system,
        version,
        codeableConcept,
        issues
    }
);

super::patient_everything::executor!(PatientEverything);

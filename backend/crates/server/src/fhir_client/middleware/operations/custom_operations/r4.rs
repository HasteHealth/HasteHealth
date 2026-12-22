//! The executors of R4's own operations: the ones HL7 defines for R4, whose
//! inputs and outputs are generated as R4's (`haste_fhir_generated_ops::r4`).
//! Each runs for a project of R4 alone, as its definition is R4's. What each
//! does is release-neutral, in the module it names.

use haste_fhir_generated_ops::r4::{PatientEverything, ValueSetExpand, ValueSetValidateCode};

super::terminology::executors!(ValueSetExpand, ValueSetValidateCode {});

super::patient_everything::executor!(PatientEverything);

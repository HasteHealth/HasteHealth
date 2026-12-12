pub mod generated;

// These are the same in every FHIR version and live at the crate root. The
// paths under `r4` are kept for existing imports.
pub use crate::{conversion, datetime};

#[cfg(feature = "sqlx")]
pub use crate::sqlx;
#[cfg(any(test, feature = "testing"))]
pub use crate::strategies;

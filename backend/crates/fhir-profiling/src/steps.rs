//! The work one validation may do.
//!
//! A validation costs what the profile and the value ask for together: every slice is
//! tried on every value of its element, and every entry of a pattern is looked for among
//! the values, so a profile and a resource that each fit in a request can ask for far
//! more work than either is long. Whatever is done once for a value and a part of the
//! profile takes a step, and a validation out of steps ends as too costly.

use std::cell::Cell;

/// The steps one validation may take unless told otherwise. Each example resource of the
/// US Core and CARIN Blue Button packages takes fewer than 4,000 against its profiles.
pub(crate) const MAX_STEPS: u64 = 10_000_000;

/// The steps an evaluation of a discriminator path by the `FHIRPath` engine takes. FHIR's
/// discriminator paths need none: this is for a path written outside them.
pub(crate) const EXPRESSION_STEPS: usize = 1_000;

/// The bytes of text compared in one step.
pub(crate) const BYTES_A_STEP: usize = 64;

/// The steps trying one slice's discriminator on one value takes, besides one for each
/// member name of its path and those of the comparison: about what it costs next to a
/// value read against an element.
pub(crate) const SLICE_STEPS: usize = 4;

/// The steps a validation has left.
pub(crate) struct Steps(Cell<u64>);

impl Steps {
    pub(crate) fn new(steps: u64) -> Self {
        Self(Cell::new(steps))
    }

    /// Takes `count` steps. `false` when that many are not left, and for every call
    /// after: whatever is worked out from then on is dropped with the validation
    /// ([`Steps::spent`]).
    #[inline]
    pub(crate) fn take(&self, count: usize) -> bool {
        let left = self.0.get();
        let count = count as u64;
        let enough = left > count;
        self.0.set(if enough { left - count } else { 0 });
        enough
    }

    /// Whether the validation ran out of steps.
    #[inline]
    pub(crate) fn spent(&self) -> bool {
        self.0.get() == 0
    }
}

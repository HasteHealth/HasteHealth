//! The work one validation may do.
//!
//! A validation costs what the profile and the value ask for together: every slice is
//! tried on every value of its element, and every entry of a pattern is looked for among
//! the values, so a profile and a resource that each fit in a request can ask for far
//! more work than either is long. Whatever is done once for a value and a part of the
//! profile costs one, and a validation that has spent its budget ends as too costly.

use std::cell::Cell;

/// What one validation may cost unless told otherwise. Each example resource of the
/// US Core and CARIN Blue Button packages costs under 4,000 against its profiles.
pub(crate) const MAX_COST: u64 = 10_000_000;

/// What an evaluation of a discriminator path by the `FHIRPath` engine costs. FHIR's
/// discriminator paths need no such evaluation: this is for a path written outside them.
pub(crate) const EXPRESSION_COST: usize = 1_000;

/// The bytes of text compared at a cost of one.
pub(crate) const TEXT_BYTES_PER_COST: usize = 64;

/// What trying one slice's discriminator on one value costs, besides one for each
/// member name of its path and what the comparison costs: about what it takes next to a
/// value read against an element.
pub(crate) const SLICE_COST: usize = 4;

/// What a validation may still cost.
pub(crate) struct Budget(Cell<u64>);

impl Budget {
    pub(crate) fn new(max_cost: u64) -> Self {
        Self(Cell::new(max_cost))
    }

    /// Spends `cost` of it. `false` when that leaves nothing, and for every call after:
    /// whatever is worked out from then on is dropped with the validation
    /// ([`Budget::exhausted`]).
    #[inline]
    pub(crate) fn spend(&self, cost: usize) -> bool {
        let left = self.0.get().saturating_sub(cost as u64);
        self.0.set(left);
        left > 0
    }

    /// Whether the validation has spent all of it.
    #[inline]
    pub(crate) fn exhausted(&self) -> bool {
        self.0.get() == 0
    }
}

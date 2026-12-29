//! Validates a FHIR resource against a profile (a `StructureDefinition` with
//! `derivation = constraint`).
//!
//! A profile is compiled once into a tree the validator walks directly, and
//! that compiled form, the profiles it refers to and the value sets its slices
//! bind are cached for as long as the [`CanonicalResolver`] keeps handing out
//! the same resources. Validating a resource is then a synchronous walk over
//! the value with no path parsing and no resolver calls.
use haste_fhir_client::canonical_resolver::CanonicalResolver;
use haste_fhir_model::{
    AnyResourceType, Resource,
    terminology::{IssueType, TypeDerivationRule},
    views::StructureDefinitionView,
};
use haste_fhir_operation_error::{OperationOutcomeError, Outcome};
use haste_reflect::MetaValue;
use std::sync::Arc;

mod budget;
mod compile;
mod graph;
mod slicing;
mod validate;
mod validators;

/// What one validation of a value against a profile may cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValidationLimits {
    /// The most the validation may cost. Cost is added for each value read against an
    /// element, a type, a slice or an entry of a pattern, for each 64 bytes of text
    /// compared and for each byte of an issue reported. One that would cost more is
    /// refused as `too-costly`.
    pub max_cost: u64,
}

impl Default for ValidationLimits {
    fn default() -> Self {
        Self {
            max_cost: budget::MAX_COST,
        }
    }
}

pub struct FHIRProfileArguments<Resolver: CanonicalResolver> {
    resolver: Arc<Resolver>,
    limits: ValidationLimits,
}

impl<Resolver: CanonicalResolver> FHIRProfileArguments<Resolver> {
    pub fn new(resolver: Arc<Resolver>) -> Self {
        Self {
            resolver,
            limits: ValidationLimits::default(),
        }
    }

    /// The arguments, with `limits` in place of the default ones.
    #[must_use]
    pub fn with_limits(mut self, limits: ValidationLimits) -> Self {
        self.limits = limits;
        self
    }
}

#[derive(Clone)]
pub struct FHIRProfileCTX<'a, Resolver: CanonicalResolver> {
    /// Whether what is compiled from the profile is kept for its next validation.
    kept: bool,
    resolver: Arc<Resolver>,
    profile: Arc<Resource>,
    root: &'a dyn MetaValue,
    limits: ValidationLimits,
}

impl<'a, Resolver: CanonicalResolver> FHIRProfileCTX<'a, Resolver> {
    /// Creates a new FHIR profile context.
    ///
    /// # Errors
    ///
    /// Returns [`OperationOutcomeError`] if `profile` is not a
    /// `StructureDefinition` resource.
    pub fn new(
        resolver: Arc<Resolver>,
        profile: Arc<Resource>,
        root: &'a dyn MetaValue,
    ) -> Result<Self, OperationOutcomeError> {
        if profile.as_structure_definition().is_none() {
            return Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Profile resource must be a StructureDefinition".to_string(),
            ));
        }
        Ok(Self {
            kept: true,
            resolver,
            profile,
            root,
            limits: ValidationLimits::default(),
        })
    }

    /// Validates against the profile this once: what is compiled from it is
    /// dropped with the validation.
    ///
    /// For a profile the resolver does not serve, such as a draft. What is
    /// compiled is kept by the profile's allocation, and a profile given in
    /// its own allocation each time would leave an entry behind each time.
    #[must_use]
    pub fn once(mut self) -> Self {
        self.kept = false;
        self
    }

    /// The context, with `limits` in place of the default ones.
    #[must_use]
    pub fn with_limits(mut self, limits: ValidationLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The `StructureDefinition` of this profile context, of whichever
    /// release it is.
    ///
    /// # Panics
    ///
    /// Panics if the profile is not a `StructureDefinition`, which
    /// [`FHIRProfileCTX::new`] refuses.
    #[must_use]
    pub fn profile(&'a self) -> &'a dyn StructureDefinitionView {
        self.profile
            .as_structure_definition()
            .expect("Invalid state for profile ctx, profile field must be a StructureDefinition.")
    }
}

/// Validates the profile represented by the given context.
///
/// # Errors
///
/// Returns [`OperationOutcomeError`] if:
/// - validating an element fails;
/// - the profile does not have a derivation of `constraint`; or
/// - the value takes more work to validate against the profile than one validation may
///   do (`too-costly`, 422).
pub async fn validate_profile(
    ctx: Arc<FHIRProfileCTX<'_, impl CanonicalResolver>>,
) -> Result<Outcome, OperationOutcomeError> {
    if ctx.profile().derivation() != Some(&TypeDerivationRule::constraint()) {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Only profiles with derivation 'constraint' are supported".to_string(),
        ));
    }
    let graph = graph::graph_for(ctx.resolver.as_ref(), &ctx.profile, ctx.kept).await?;
    Ok(Outcome {
        issue: validate::validate(&graph, ctx.root, ctx.limits.max_cost)?,
    })
}

/// Validates a value against the profile identified by its canonical URL.
///
/// # Errors
///
/// Returns [`OperationOutcomeError`] if resolving the profile fails, if the
/// resolved resource is not a supported profile, or if profile validation fails.
pub async fn validate_profile_by_url(
    args: FHIRProfileArguments<impl CanonicalResolver>,
    canonical_url: &str,
    value: &dyn MetaValue,
) -> Result<Outcome, OperationOutcomeError> {
    let Some(profile) = args
        .resolver
        .resolve(AnyResourceType::StructureDefinition, canonical_url)
        .await?
    else {
        tracing::warn!("Profile with url '{canonical_url}' not found");
        return Ok(Outcome::default());
    };

    let ctx = FHIRProfileCTX::new(args.resolver, profile, value)?.with_limits(args.limits);

    validate_profile(Arc::new(ctx)).await
}

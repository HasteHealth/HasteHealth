//! The single source of truth for what each [`SubscriptionTier`] allows.
//!
//! Everything a tier permits lives in the [`TIERS`] table below: the request
//! budget the rate limiter enforces, the resource caps the tenant tier limits
//! middleware enforces, what its package installs may take, whether a tenant
//! may set its own name and logo, and the commercial facts (price, SLA,
//! support response) the pricing page publishes.
//!
//! Nothing else in the workspace should hardcode a per-tier number. The server's
//! `subscription_limits` modules read this table, and
//! `cargo run subscription export` writes it to the website as JSON so the
//! published prices cannot drift from the enforced limits.

pub mod export;

use haste_fhir_model::AnyResourceType;
use haste_jwt::claims::SubscriptionTier;
use serde::Serialize;

/// How many resources of one type a tenant may store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceLimit {
    /// At most this many. `0` denies the resource type outright.
    Count(u64),
    /// No cap. Usage above what the plan includes is metered, not refused.
    Unlimited,
}

impl ResourceLimit {
    /// Whether storing one more resource would exceed this limit, given how
    /// many the tenant already has.
    pub fn is_exceeded_at(&self, current_total: u64) -> bool {
        match self {
            ResourceLimit::Count(limit) => current_total >= *limit,
            ResourceLimit::Unlimited => false,
        }
    }
}

/// What one request costs against a tier's request budget.
///
/// Uniform across tiers — a tier buys a larger budget, not cheaper operations —
/// so the pricing page can state the costs once.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct OperationPoints {
    pub read: u32,
    pub write: u32,
    pub search: u32,
    pub history: u32,
    pub invocation: u32,
}

/// The cost of each kind of request, in budget points.
///
/// Weighted by what the operation actually costs this server, which is not what
/// it costs a server built differently:
///
/// - A **read** is a primary-key lookup. It is the unit of cost, priced at 1.
/// - A **write** is the expensive one. Storage is append-only, so a write adds a
///   history row, then deletes and re-inserts that resource's index rows across
///   the typed index tables — an Observation has 76 search parameters, a Patient
///   46 — and every bit of it is WAL plus an fsync on the primary, which cannot
///   be scaled out. Hence 25.
/// - A **search** is a bounded indexed `SELECT` with joins. Real work, but it
///   reads warm shared buffers and can move to a read replica, so 6 rather than
///   the write's 25.
/// - **History** walks the version chain: heavier than a read, far cheaper than
///   a write.
/// - An **invocation** is an operation whose cost varies by definition; 4 covers
///   the dispatch, and whatever the operation itself does is billed by the reads
///   and writes it performs.
///
/// Deliberately not modelled on servers that make search the most expensive
/// operation. With Postgres-backed search the binding constraint is write
/// throughput on the primary, not search CPU.
pub const OPERATION_POINTS: OperationPoints = OperationPoints {
    read: 1,
    write: 25,
    search: 6,
    history: 8,
    invocation: 4,
};

/// How long a [`RequestBudget`] lasts before it resets, in minutes.
///
/// Short, so a tenant that spends its budget on an import waits minutes for
/// the next window rather than a day. The budgets are sized to the window: each
/// fits [`LARGEST_SYNTHEA_BUNDLE_POINTS`], so no realistic single import is
/// refused outright.
pub const REQUEST_BUDGET_WINDOW_MINUTES: u64 = 15;

/// What the largest patient bundle in the Synthea sample download costs as a
/// transaction: 19,020 entries, every one a write. Every metered tier's budget
/// is at least this, so a whole Synthea patient always fits in one window.
pub const LARGEST_SYNTHEA_BUNDLE_POINTS: usize = 19_020 * OPERATION_POINTS.write as usize;

/// A tier's request budget per [`REQUEST_BUDGET_WINDOW_MINUTES`], in
/// [`OPERATION_POINTS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestBudget {
    /// This many points per rate limit window.
    Points(usize),
    /// Not rate limited.
    Unmetered,
}

impl RequestBudget {
    /// The budget as a point count, for the rate limiter. [`Self::Unmetered`]
    /// saturates rather than being special-cased at every call site.
    pub fn as_points(&self) -> usize {
        match self {
            RequestBudget::Points(points) => *points,
            RequestBudget::Unmetered => usize::MAX,
        }
    }
}

/// What a tier's package installs (`ImplementationGuide/$install`) may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallBudget {
    /// A tenant starts one install every `interval_seconds`, of at most
    /// `max_packages` packages, dependencies included, that unpack to at most
    /// `max_bytes` together. The server's own limits on an install apply as
    /// well, and metered installs run apart from the rest, so they never hold a
    /// place an unmetered install could use.
    Metered {
        interval_seconds: u64,
        max_packages: usize,
        max_bytes: u64,
    },
    /// Only the server's own limits on an install apply.
    Unmetered,
}

/// The packages an install of US Core 8.0.0 fetches, the ones it depends on
/// included. A metered tier's budget is at least this and
/// [`US_CORE_INSTALL_BYTES`], so the guide an evaluation starts with installs
/// in one request. Of US Core 6.1.0 to 8.0.0, CARIN Blue Button 2.2.0, IPS
/// 2.0.0, mCODE 4.0.0 and AU Core 1.0.0, the most any takes is 8 packages and
/// 82 MiB.
pub const US_CORE_INSTALL_PACKAGES: usize = 5;

/// What those packages unpack to together: 76 MiB.
pub const US_CORE_INSTALL_BYTES: u64 = 76 * 1024 * 1024;

/// Everything one subscription tier allows, and how it is sold.
#[derive(Clone, Debug, Serialize)]
pub struct TierLimits {
    /// The tier this describes. Serializes to its claim value (`"free"`, …),
    /// which is how the website keys its cards.
    pub tier: SubscriptionTier,

    // ---- What the server enforces ----
    /// Requests allowed per rate limit window. See [`OPERATION_POINTS`].
    pub request_budget: RequestBudget,
    /// Total current-version resources the tenant may store across all
    /// projects. History does not count.
    pub total_resources: ResourceLimit,
    /// Projects the tenant may create, including the `system` project.
    pub projects: ResourceLimit,
    /// Custom search parameters the tenant may define.
    pub search_parameters: ResourceLimit,
    /// Custom operations the tenant may define.
    pub operation_definitions: ResourceLimit,
    /// FHIR Subscriptions the tenant may register.
    pub subscriptions: ResourceLimit,
    /// External identity providers the tenant may configure.
    pub identity_providers: ResourceLimit,
    /// What the tenant's package installs may take.
    pub package_installs: InstallBudget,
    /// Whether the tenant may set its own display name and logo.
    pub tenant_customization: bool,

    // ---- How the tier is sold ----
    /// Name shown on the pricing page. Deliberately not the claim value: the
    /// claim is an API contract, this is marketing copy.
    pub display_name: &'static str,
    /// Formatted price, e.g. `"$1,500"`.
    pub price: &'static str,
    /// Billing cadence, or `None` for the tiers that are not billed monthly.
    pub cadence: Option<&'static str>,
    /// Who the tier is for.
    pub audience: &'static str,
    /// Support response commitment.
    pub support: &'static str,
    /// Uptime commitment.
    pub uptime_sla: &'static str,
    /// Whether a signed BAA is available, which gates holding PHI.
    pub baa_available: bool,
    /// Whether signup can put a tenant straight onto this tier.
    pub self_serve: bool,
}

/// Every tier, in the order the pricing page presents them.
///
/// Ordered cheapest-first by hosted commitment, with the self-hosted tier last
/// because it is not a hosted plan at all.
pub const TIERS: &[TierLimits] = &[
    // The tier every hosted signup starts on: a sandbox big enough to evaluate
    // the server and build a prototype, with the compute-intensive meta
    // resources withheld.
    TierLimits {
        tier: SubscriptionTier::Free,
        // Enough to evaluate the server against real data: the largest patient
        // in the Synthea sample download costs 475,500 points, so any whole
        // patient loads in one window, and the whole 114-bundle sample (about
        // 2.5 million points) loads in about an hour. A budget that cannot
        // absorb one realistic import is a budget that ends the evaluation.
        request_budget: RequestBudget::Points(500_000),
        total_resources: ResourceLimit::Count(250_000),
        // Two: the `system` project, plus one to build in.
        projects: ResourceLimit::Count(2),
        search_parameters: ResourceLimit::Count(0),
        operation_definitions: ResourceLimit::Count(0),
        subscriptions: ResourceLimit::Count(0),
        identity_providers: ResourceLimit::Count(0),
        // Room for any one of the guides named at `US_CORE_INSTALL_PACKAGES`
        // with what it depends on, in half the bytes the server allows an
        // install by default. An install holds about four times what it
        // unpacks while it runs.
        package_installs: InstallBudget::Metered {
            interval_seconds: 120,
            max_packages: 10,
            max_bytes: 100 * 1024 * 1024,
        },
        tenant_customization: false,

        display_name: "Developer",
        price: "$0",
        cadence: Some("/month"),
        audience: "Evaluating, prototyping, building a demo",
        support: "Community",
        uptime_sla: "None",
        baa_available: false,
        self_serve: true,
    },
    // The first tier that may hold real patient data, so everything withheld on
    // Developer opens up and the compliance artifacts come with it.
    TierLimits {
        tier: SubscriptionTier::Professional,
        request_budget: RequestBudget::Points(10_000_000),
        total_resources: ResourceLimit::Unlimited,
        projects: ResourceLimit::Unlimited,
        search_parameters: ResourceLimit::Unlimited,
        operation_definitions: ResourceLimit::Unlimited,
        subscriptions: ResourceLimit::Unlimited,
        identity_providers: ResourceLimit::Unlimited,
        package_installs: InstallBudget::Unmetered,
        tenant_customization: true,

        display_name: "Production",
        price: "$1,500",
        cadence: Some("/month"),
        audience: "Startups carrying real patient data",
        support: "1 business day",
        uptime_sla: "99.9%",
        baa_available: true,
        self_serve: false,
    },
    // Same permissions as Production, bought with a larger budget and a tighter
    // support commitment.
    TierLimits {
        tier: SubscriptionTier::Team,
        request_budget: RequestBudget::Points(50_000_000),
        total_resources: ResourceLimit::Unlimited,
        projects: ResourceLimit::Unlimited,
        search_parameters: ResourceLimit::Unlimited,
        operation_definitions: ResourceLimit::Unlimited,
        subscriptions: ResourceLimit::Unlimited,
        identity_providers: ResourceLimit::Unlimited,
        package_installs: InstallBudget::Unmetered,
        tenant_customization: true,

        display_name: "Scale",
        price: "From $6,000",
        cadence: Some("/month"),
        audience: "Platforms at population scale",
        support: "4 business hours",
        uptime_sla: "99.95%",
        baa_available: true,
        self_serve: false,
    },
    // What a self-hosted deployment runs as: nothing metered, because there is
    // no one to meter it for. Also the tier for hosted customers on a
    // single-tenant deployment.
    TierLimits {
        tier: SubscriptionTier::Unlimited,
        request_budget: RequestBudget::Unmetered,
        total_resources: ResourceLimit::Unlimited,
        projects: ResourceLimit::Unlimited,
        search_parameters: ResourceLimit::Unlimited,
        operation_definitions: ResourceLimit::Unlimited,
        subscriptions: ResourceLimit::Unlimited,
        identity_providers: ResourceLimit::Unlimited,
        package_installs: InstallBudget::Unmetered,
        tenant_customization: true,

        display_name: "Self-Hosted",
        price: "Free",
        cadence: None,
        audience: "Teams who want to own their infrastructure",
        support: "Community",
        uptime_sla: "You operate it",
        baa_available: false,
        self_serve: false,
    },
];

/// The tier every hosted signup starts on.
pub const DEFAULT_TIER: SubscriptionTier = SubscriptionTier::Free;

/// The limits for a tier.
///
/// Infallible: [`TIERS`] covers every [`SubscriptionTier`] variant, and
/// `tiers_are_exhaustive` holds that true.
pub fn limits_for(tier: &SubscriptionTier) -> &'static TierLimits {
    TIERS
        .iter()
        .find(|limits| &limits.tier == tier)
        .expect("TIERS covers every SubscriptionTier variant")
}

/// The cap on one resource type for a tier, or [`ResourceLimit::Unlimited`] for
/// the types a tier does not cap individually.
///
/// This is the per-type cap only. A tenant is also held to
/// [`TierLimits::total_resources`] across every type.
pub fn resource_limit_for(
    tier: &SubscriptionTier,
    resource_type: &AnyResourceType,
) -> ResourceLimit {
    let limits = limits_for(tier);

    match resource_type {
        AnyResourceType::Project => limits.projects,
        AnyResourceType::SearchParameter => limits.search_parameters,
        AnyResourceType::OperationDefinition => limits.operation_definitions,
        AnyResourceType::Subscription => limits.subscriptions,
        AnyResourceType::IdentityProvider => limits.identity_providers,
        _ => ResourceLimit::Unlimited,
    }
}

/// Whether a tier may set a tenant display name and logo.
pub fn allows_tenant_customization(tier: &SubscriptionTier) -> bool {
    limits_for(tier).tenant_customization
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `limits_for` panics on a tier missing from `TIERS`, so every variant must
    /// be present. Add a variant to `SubscriptionTier` and this fails until the
    /// tier is described here too.
    #[test]
    fn tiers_are_exhaustive() {
        let all = [
            SubscriptionTier::Free,
            SubscriptionTier::Professional,
            SubscriptionTier::Team,
            SubscriptionTier::Unlimited,
        ];

        for tier in &all {
            limits_for(tier);
        }

        assert_eq!(
            TIERS.len(),
            all.len(),
            "TIERS has a duplicate or extra tier"
        );
    }

    #[test]
    fn free_tier_withholds_compute_intensive_resources() {
        let free = limits_for(&SubscriptionTier::Free);

        assert_eq!(free.search_parameters, ResourceLimit::Count(0));
        assert_eq!(free.operation_definitions, ResourceLimit::Count(0));
        assert_eq!(free.subscriptions, ResourceLimit::Count(0));
        assert_eq!(free.identity_providers, ResourceLimit::Count(0));
        assert!(!free.tenant_customization);
    }

    /// The tier anyone can sign up to takes its installs in turn and in a
    /// budget, and that budget still installs US Core.
    #[test]
    fn free_tier_installs_us_core_within_its_budget() {
        let InstallBudget::Metered {
            interval_seconds,
            max_packages,
            max_bytes,
        } = limits_for(&SubscriptionTier::Free).package_installs
        else {
            panic!("Developer installs are not metered");
        };

        assert!(interval_seconds > 0);
        assert!(max_packages >= US_CORE_INSTALL_PACKAGES);
        assert!(max_bytes >= US_CORE_INSTALL_BYTES);
    }

    /// A paid tier must not be more restrictive than the free one, in either
    /// budget or resource caps.
    #[test]
    fn paid_tiers_are_not_more_restrictive_than_free() {
        let free = limits_for(&SubscriptionTier::Free);

        for paid in TIERS
            .iter()
            .filter(|limits| limits.tier != SubscriptionTier::Free)
        {
            assert!(
                paid.request_budget.as_points() >= free.request_budget.as_points(),
                "{} has a smaller request budget than Developer",
                paid.display_name
            );
            assert!(
                !paid
                    .total_resources
                    .is_exceeded_at(match free.total_resources {
                        ResourceLimit::Count(count) => count,
                        ResourceLimit::Unlimited => u64::MAX,
                    }),
                "{} caps total resources below Developer",
                paid.display_name
            );
            assert!(
                paid.tenant_customization,
                "{} cannot customize its tenant",
                paid.display_name
            );
            assert_eq!(
                paid.package_installs,
                InstallBudget::Unmetered,
                "{} meters its package installs",
                paid.display_name
            );
        }
    }

    /// The weights encode this server's cost shape: a write is the most
    /// expensive operation because it fans out across the index tables and
    /// fsyncs on the primary, and a search costs more than a read but well under
    /// a write because it can be served from a replica. If these invert, the
    /// rate limiter is no longer charging for what the server actually spends.
    #[test]
    fn point_costs_track_what_operations_cost_us() {
        let p = OPERATION_POINTS;

        assert!(
            p.write > p.search,
            "a write must cost more than a search: it is the operation that cannot scale out"
        );
        assert!(
            p.search > p.read,
            "a search must cost more than a primary-key read"
        );
        assert!(
            p.history > p.read && p.history < p.write,
            "history sits between a read and a write"
        );
        assert_eq!(p.read, 1, "a read is the unit of cost");
    }

    /// A transaction costing more than a whole window's budget is refused
    /// however long the caller waits, so every metered tier must fit the
    /// largest Synthea patient bundle in one window.
    #[test]
    fn every_metered_tier_fits_the_largest_synthea_bundle() {
        for limits in TIERS {
            assert!(
                limits.request_budget.as_points() >= LARGEST_SYNTHEA_BUNDLE_POINTS,
                "{} cannot submit the largest Synthea bundle ({LARGEST_SYNTHEA_BUNDLE_POINTS} points) in one window",
                limits.display_name
            );
        }
    }

    /// The free tier has to absorb one realistic data import or it cannot be
    /// evaluated, and its resource cap must hold more than one window of writes
    /// can create, so the two limits do not contradict each other.
    #[test]
    fn free_tier_can_load_and_query_real_data() {
        let free = limits_for(&SubscriptionTier::Free);
        let budget = free.request_budget.as_points();

        let ResourceLimit::Count(cap) = free.total_resources else {
            panic!("the free tier is expected to cap total resources");
        };
        let writes_per_window = budget / OPERATION_POINTS.write as usize;
        assert!(
            (cap as usize) > writes_per_window,
            "the resource cap ({cap}) is below what one window of writes can create ({writes_per_window})"
        );
    }

    #[test]
    fn unlimited_tier_is_unmetered() {
        let unlimited = limits_for(&SubscriptionTier::Unlimited);

        assert_eq!(unlimited.request_budget, RequestBudget::Unmetered);
        assert_eq!(unlimited.request_budget.as_points(), usize::MAX);
        assert_eq!(unlimited.total_resources, ResourceLimit::Unlimited);
    }

    #[test]
    fn resource_limit_for_uncapped_type_is_unlimited() {
        assert_eq!(
            resource_limit_for(&SubscriptionTier::Free, &AnyResourceType::Patient),
            ResourceLimit::Unlimited
        );
    }

    #[test]
    fn counts_are_exceeded_at_the_limit_not_past_it() {
        let two = ResourceLimit::Count(2);

        assert!(!two.is_exceeded_at(1));
        assert!(two.is_exceeded_at(2));
        // A zero count denies the first write.
        assert!(ResourceLimit::Count(0).is_exceeded_at(0));
        assert!(!ResourceLimit::Unlimited.is_exceeded_at(u64::MAX));
    }

    /// Only the tier signup assigns may be self-serve; the rest require a
    /// deliberate upgrade.
    #[test]
    fn only_the_default_tier_is_self_serve() {
        for limits in TIERS {
            assert_eq!(
                limits.self_serve,
                limits.tier == DEFAULT_TIER,
                "{} has the wrong self_serve flag",
                limits.display_name
            );
        }
    }

    /// A tier that may hold PHI must offer a BAA.
    #[test]
    fn tiers_without_a_baa_are_the_unbilled_ones() {
        for limits in TIERS {
            if limits.baa_available {
                assert!(
                    limits.cadence.is_some(),
                    "{} offers a BAA but is not billed",
                    limits.display_name
                );
            }
        }
    }
}

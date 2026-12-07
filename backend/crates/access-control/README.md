# haste-access-control

The policy engine behind Haste Health's attribute-based access control. It evaluates `AccessPolicyV2` and `AccessPolicyV3` resources against an incoming FHIR request and the signed-in principal. The server's authorization middleware runs every policy assigned to the caller through `evaluate_policies` before a request reaches storage, and the `$evaluate-policy` operation exposes the same engines for testing one policy against a request.

## AccessPolicyV3

`v3::evaluate` decides one policy: each rule is `permit`, `deny` or not applicable (its target or condition is false or empty), and a rule whose expression fails is indeterminate, logged with the policy id, the rule and the error, and counted as a deny. Rules combine under the policy's `combining` algorithm (`deny-overrides` by default, `permit-overrides`, `deny-unless-permit`, `permit-unless-deny`, `first-applicable`), nested rules under their parent's.

`v3::evaluate_set` decides the policies a principal's assignments reach, always `deny-overrides`: a deny in one policy wins over a permit in any other, so a guardrail policy cannot be bypassed by a more permissive assignment. A broken policy denies only the requests its failing rule reaches. A permit carries the obligations of every rule that permitted; a result of not applicable means no policy granted the request, and the server refuses it like a deny.

## AccessPolicyV2

`evaluate_policy` decides one V2 policy and answers with a `PermissionLevel`: `Allow`, `Deny` or `Undetermined`. Two engines are supported, chosen by `AccessPolicyV2.engine`:

- `full-access` allows everything.
- `rule-engine` walks the policy's `rule` tree. A rule has an optional `target` expression (should this rule run at all?), a `condition`, an `effect` (`permit`, the default, or `deny`) and nested rules combined with `combineBehavior` `any` or `all-of`. Expressions are FHIRPath or x-fhir-query. `%request` and `%user` are built in, and `attribute` entries fetch more context from the FHIR server (a `read`, `search-type` or `search-system`) and expose the result as `%<attributeId>`.

A policy denies as soon as one of its top-level rules denies. Among a principal's V2 policies, any that allows permits the request; a V2 policy that denies does not decide for the others.

## A principal's policies

`evaluate_policies` decides a request over an `AssignedPolicies` (the V2 and V3 policies a principal's assignments reach). The V3 policies combine as above, and the V2 engine's answer (permit, or not applicable) combines with theirs `deny-overrides`, so a V3 deny always wins over a V2 permit. The answer is a `v3::Decision` and, on a permit, the obligations the caller must enforce; anything but `Permit` is a refusal.

## Install

```bash
cargo add haste-access-control
```

## Usage

```rust
use std::sync::Arc;

use haste_access_control::context::{PolicyContext, PolicyEnvironment, UserInfo};
use haste_access_control::v3::{Decision, Principal};
use haste_access_control::{AssignedPolicies, evaluate_policies};

// The policy resources a principal's assignments reach; other resources are skipped.
let policies: AssignedPolicies = resources.into_iter().collect();

let environment = PolicyEnvironment::new(
    tenant_id,
    project_id,
    fhir_request, // haste_fhir_client::request::FHIRRequest
    Arc::new(UserInfo { id: user_id.clone() }),
);
let context = PolicyContext::new(fhir_client, client_ctx, environment);
let principal = Principal { user: user_id, ..Default::default() };

// `None`: the instance the request reads is not at hand.
let (decision, obligations) = evaluate_policies(context, &principal, &policies, None).await;
// Grant the request only on Decision::Permit, and only once every obligation is enforced.
```

`fhir_client` is an `Arc` of any `haste_fhir_client::FHIRClient<CTX, OperationOutcomeError>`; the V2 engine uses it to resolve `attribute`s, so it should carry the caller's credentials. `evaluate_policies` also looks up, through it, the request-scope attributes the V3 rules reaching the request read (`%target` among them) before evaluating any; its last argument hands it the instance when the caller already holds it, which is then `%target` without a lookup. `evaluate_policy(Arc<PolicyContext>, Arc<AccessPolicyV2>)` evaluates a single V2 policy and returns its `PermissionLevel`; `v3::evaluate(&Environment, &AccessPolicyV3)` evaluates a single V3 policy.

## Links

- [API reference](https://rust.haste.health/haste_access_control/)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/backend/crates/access-control)
- [Rust SDK overview](https://haste.health/docs/api/sdks/rust)
- [Access control guide](https://haste.health/docs/auth/authorization/access_control), with the rule, attribute and variable syntax, and the [identity and access control concepts](https://haste.health/docs/core_concepts/identity_access_control)
- [AccessPolicyV2 schema](https://haste.health/docs/reference/fhir/model/resources/AccessPolicyV2); expressions run on [haste-fhirpath](https://crates.io/crates/haste-fhirpath) and [haste-x-fhir-query](https://crates.io/crates/haste-x-fhir-query)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).

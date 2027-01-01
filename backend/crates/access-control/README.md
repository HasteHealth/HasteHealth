# haste-access-control

The policy engine behind Haste Health's attribute-based access control. It evaluates `AccessPolicyV3` resources, and `AccessPolicyV2` resources translated to V3, against an incoming FHIR request and the signed-in principal. The server's authorization middleware runs every policy assigned to the caller through `evaluate_policies` before a request reaches storage, and the `$evaluate-policy` operation exposes the same engine for testing one policy against requests: a stored policy, or a draft `AccessPolicyV3` that is checked as a save would check it and not stored.

## AccessPolicyV3

`v3::evaluate` decides one policy: each rule is `permit`, `deny` or not applicable (its target or condition is false or empty), and a rule whose expression fails is indeterminate, logged with the policy id, the rule and the error, and counted as a deny. Rules combine under the policy's `combining` algorithm (`deny-overrides` by default, `permit-overrides`, `deny-unless-permit`, `permit-unless-deny`, `first-applicable`), nested rules under their parent's.

`v3::evaluate_explained` decides one policy the same way and also says why: what each rule that was evaluated decided, with the reason when it is not the rule's own type (its target or condition is false or failed, it is a constraint, its nested rules decided), and which attributes had no value. It is for showing an author how a policy reaches its decision, as `$evaluate-policy` does with `explain`; requests are decided through `v3::evaluate`.

`v3::evaluate_set` decides the policies a principal's assignments reach, always `deny-overrides`: a deny in one policy wins over a permit in any other, so a guardrail policy cannot be bypassed by a more permissive assignment. A broken policy denies only the requests its failing rule reaches. A permit carries the obligations of every rule that permitted; a result of not applicable means no policy granted the request, and the server refuses it like a deny.

Constraint rules decide nothing. For a search, `v3::visible` reads them as the rows of the searched type it may return, a `v3::Visible`: a row must match one of the `permit` branches (`None` when every row may be returned) and none of the `deny` branches, each branch the parameters of a constraint's search with the principal's values substituted. Each policy that grants the search makes visible what its applicable permit constraints reach, or every row when it has none; the applicable deny constraints of every policy subtract, so a deny hides rows any other policy grants. A constraint applies when its target and those of the rules it is nested in hold. A request also returns rows of types it is not a request for (an operation's, or those of a search or a history across types): to those a constraint applies when they hold for the request or for a search of the type, so a rule written for requests on a type holds that type's rows whichever request returns them. What a search of one type includes, or reads through a chained parameter or `_list`, is held to what a search of that other type returns (`evaluate_search_of`). Where one cannot be read, the result errs towards hiding rows. The predicate is normalized, and rebuilt per request from the policies and principal-scope attributes the caller keeps.

## AccessPolicyV2

There is no V2 engine. `v2::translate` makes the `AccessPolicyV3` that decides as a V2 policy did, when the policy is loaded:

- `engine` `full-access` is one permit rule.
- A `rule-engine` rule decides as it did in V2: it permits, denies or, where its target is false, decides nothing. A rule without `combineBehavior` permits or denies by its `effect` where its `target` and `condition` hold, and a permit rule denies where its target holds and its condition does not. `any` permits where one of its rules does and denies where every one does; `all-of` denies where one does and permits where every one does. The policy grants a request when one of its rules permits and none denies, so a rule that denies ends the policy, as it did in V2.
- `attribute` entries become principal-scope attributes when their operation reads neither `%request` nor another attribute, and request-scope ones otherwise. `%user.id` reads `%principal.user`, and a search attribute's `%x.entry.resource` reads its resources, `%x`. An operation written in FHIRPath becomes x-fhir-query.

One decision changes, as V3 intends: a deny rule whose condition is false no longer permits (V2 read it as a permit). What V3 cannot express, a computed search-type resource type say, does not translate and is reported; the server then evaluates nothing for the policy. The translation has no manifest: the server builds it as for a stored V3 policy, which checks V3's limits too.

## A principal's policies

`evaluate_policies` decides a request over an `AssignedPolicies` (the V3 policies a principal's assignments reach, and the translated V2 ones). The V3 policies combine as above. The V2 policies keep their place: they are asked only when no V3 policy applies, any that permits grants the request, and one that denies or fails decides nothing (`v3::evaluate_any`). So a V3 deny always wins over a V2 permit. The answer is a `v3::Decision` and, on a permit, the obligations the caller must enforce; anything but `Permit` is a refusal.

`evaluate_search` decides a request the same way and, when it is granted, also returns the `v3::Visible` rows of each resource type a constraint rule names (`v3::constrained_types`): the V3 policies that permit it grant their own, a V2 policy that grants it every row, and the deny constraints of every V3 policy subtract. A type no constraint names is not narrowed. `evaluate_search_of` does so for one resource type, which is all a search of that type returns. The server hands these to the search backend, which applies them in the query.

## Install

```bash
cargo add haste-access-control
```

## Usage

```rust
use std::sync::Arc;

use haste_access_control::context::{PolicyContext, PolicyEnvironment};
use haste_access_control::v3::{Decision, Principal};
use haste_access_control::{AssignedPolicies, evaluate_policies, v2};

// The policies a principal's assignments reach, each with the manifest of what its
// rules read (the server builds it when a V3 policy is saved, and for a translated V2
// policy when it is loaded).
let policies = AssignedPolicies {
    v2: vec![Arc::new(v2::translate(&v2_policy)?)],
    v3: vec![Arc::new(v3_policy)],
};

let environment = PolicyEnvironment::new(
    tenant_id,
    project_id,
    fhir_request,  // haste_fhir_client::request::FHIRRequest
    Channel::Rest, // how the request reached the server, `%request.channel`
);
let context = PolicyContext::new(fhir_client, client_ctx, environment);
let principal = Principal { user: user_id, ..Default::default() };

// `None`: the instance the request reads is not at hand.
let (decision, obligations) = evaluate_policies(context, &principal, &policies, None).await;
// Grant the request only on Decision::Permit, and only once every obligation is enforced.
```

`fhir_client` is an `Arc` of any `haste_fhir_client::FHIRClient<CTX, OperationOutcomeError>`. `evaluate_policies` looks up, through it, the request-scope attributes the rules reaching the request read (`%target` among them) before evaluating any; its last argument hands it the instance when the caller already holds it, which is then `%target` without a lookup. Principal-scope attributes are looked up beforehand with `v3::principal_attributes` and passed in `Principal::attributes`. `v3::evaluate(&Environment, &AccessPolicyV3)` evaluates a single policy, a translated V2 one included.

## Links

- [API reference](https://rust.haste.health/haste_access_control/)
- [Source](https://github.com/HasteHealth/HasteHealth/tree/main/backend/crates/access-control)
- [Rust SDK overview](https://haste.health/docs/api/sdks/rust)
- [Access control guide](https://haste.health/docs/auth/authorization/access_control), with the rule, attribute and variable syntax, and the [identity and access control concepts](https://haste.health/docs/core_concepts/identity_access_control)
- [AccessPolicyV2 schema](https://haste.health/docs/reference/fhir/model/resources/AccessPolicyV2); expressions run on [haste-fhirpath](https://crates.io/crates/haste-fhirpath) and [haste-x-fhir-query](https://crates.io/crates/haste-x-fhir-query)

Part of [Haste Health](https://haste.health), licensed under [Apache-2.0](https://github.com/HasteHealth/HasteHealth/blob/main/LICENSE).

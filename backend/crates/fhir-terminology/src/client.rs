use crate::FHIRTerminology;
use haste_fhir_client::canonical_resolver::CanonicalResolver;
use haste_fhir_generated_ops::generated::{CodeSystemLookup, ValueSetExpand, ValueSetValidateCode};
use haste_fhir_model::r4::{
    datetime::DateTime,
    generated::{
        resources::{
            CodeSystem, CodeSystemConcept, Resource, ResourceType, ValueSet,
            ValueSetComposeInclude, ValueSetComposeIncludeConceptDesignation, ValueSetExpansion,
            ValueSetExpansionContains,
        },
        terminology::{CodesystemContentMode, IssueType},
        types::{FHIRBoolean, FHIRDateTime, FHIRString, FHIRUri},
    },
};
use haste_fhir_operation_error::OperationOutcomeError;
use std::{borrow::Cow, collections::HashMap, io, pin::Pin, sync::Arc};

/// Bounds on one expansion. Value sets include each other by canonical, so
/// nothing else bounds how deep or how wide an expansion gets. One that would
/// pass a limit is refused rather than answered with part of its concepts.
#[derive(Debug, Clone, Copy)]
pub struct ExpansionLimits {
    /// Most concepts an expansion holds, nested `contains` counted.
    pub max_expansion_concepts: usize,
    /// Most bytes the concepts of an expansion take as JSON, each counted
    /// without the concepts nested in it. The concepts don't bound the bytes:
    /// a concept is as large as its code system or value set makes it, each
    /// repeats its system and version, and each include of a code system
    /// copies its concepts again.
    pub max_expansion_bytes: usize,
    /// Most value sets an expansion resolves through `compose.include.valueSet`,
    /// one resolved twice counted twice.
    pub max_included_value_sets: usize,
    /// Most code systems an expansion resolves through `compose.include.system`,
    /// one included twice counted once.
    pub max_included_code_systems: usize,
    /// Longest chain of `compose.include.valueSet` references an expansion follows.
    pub max_value_set_depth: usize,
}

impl Default for ExpansionLimits {
    /// Well above what the FHIR R4 core, US Core and CARIN Blue Button packages
    /// need: their largest code system has 3,156 concepts, their largest
    /// expansion takes under 1 MiB, and no value set of theirs resolves more
    /// than 11 others, includes more than 2 levels deep or includes more than
    /// 4 code systems.
    fn default() -> Self {
        Self {
            max_expansion_concepts: 100_000,
            max_expansion_bytes: 32 * 1024 * 1024,
            max_included_value_sets: 1_000,
            max_included_code_systems: 1_000,
            max_value_set_depth: 32,
        }
    }
}

pub struct FHIRCanonicalTerminology {
    limits: ExpansionLimits,
}

impl Default for FHIRCanonicalTerminology {
    fn default() -> Self {
        Self::new()
    }
}

impl FHIRCanonicalTerminology {
    #[must_use]
    pub fn new() -> Self {
        Self::with_limits(ExpansionLimits::default())
    }

    /// Expands within `limits` instead of the default ones.
    #[must_use]
    pub fn with_limits(limits: ExpansionLimits) -> Self {
        FHIRCanonicalTerminology { limits }
    }
}

async fn resolve_valueset<Resolver: CanonicalResolver>(
    canonical_resolution: Resolver,
    mut input: ValueSetExpand::Input,
) -> Result<Option<Arc<Resource>>, OperationOutcomeError> {
    if input.valueSet.is_some() {
        let mut valueset: Option<ValueSet> = None;
        std::mem::swap(&mut input.valueSet, &mut valueset);
        Ok(valueset.map(|v| Arc::new(Resource::ValueSet(v))))
    } else if let Some(url) = &input.url.as_ref().and_then(|u| u.value.as_ref()) {
        let resolved_resource = canonical_resolution
            .resolve(ResourceType::ValueSet, url)
            .await?;

        Ok(resolved_resource)
    } else {
        Ok(None)
    }
}

/// Past a limit of the expansion: well formed but more than the server
/// expands, so 422 like other limit refusals.
fn too_costly(diagnostic: String) -> OperationOutcomeError {
    let error = OperationOutcomeError::error(IssueType::too_costly(), diagnostic);
    OperationOutcomeError::unprocessable(error.outcome().clone())
}

/// What one expansion has used of its limits.
struct ExpansionState {
    limits: ExpansionLimits,
    /// Canonical of the value set the expansion was asked for.
    root: Option<String>,
    /// Canonicals of the included value sets being expanded, outermost first.
    path: Vec<String>,
    included_value_sets: usize,
    concepts: usize,
    bytes: usize,
    /// The code systems resolved so far by canonical, `None` where the
    /// canonical names none.
    code_systems: HashMap<String, Option<Arc<Resource>>>,
}

/// Counts the bytes written to it and keeps none.
struct ByteCount(usize);

impl io::Write for ByteCount {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl ExpansionState {
    fn new(limits: ExpansionLimits, root: Option<String>) -> Self {
        Self {
            limits,
            root,
            path: Vec::new(),
            included_value_sets: 0,
            concepts: 0,
            bytes: 0,
            code_systems: HashMap::new(),
        }
    }

    /// Records that the value set at `canonical` is about to be expanded
    /// inside the ones already on the path.
    fn enter(&mut self, canonical: &str) -> Result<(), OperationOutcomeError> {
        if self.root.as_deref() == Some(canonical)
            || self.path.iter().any(|entered| entered == canonical)
        {
            let error = OperationOutcomeError::error(
                IssueType::invalid(),
                format!("ValueSet '{canonical}' includes itself through compose.include.valueSet"),
            );
            return Err(OperationOutcomeError::unprocessable(
                error.outcome().clone(),
            ));
        }
        if self.path.len() >= self.limits.max_value_set_depth {
            return Err(too_costly(format!(
                "ValueSet includes other value sets more than {} levels deep",
                self.limits.max_value_set_depth
            )));
        }
        self.included_value_sets += 1;
        if self.included_value_sets > self.limits.max_included_value_sets {
            return Err(too_costly(format!(
                "ValueSet includes more than {} other value sets",
                self.limits.max_included_value_sets
            )));
        }
        self.path.push(canonical.to_string());
        Ok(())
    }

    fn leave(&mut self) {
        self.path.pop();
    }

    /// Counts concepts about to join the expansion, before they are copied.
    fn add_concepts(&mut self, count: usize) -> Result<(), OperationOutcomeError> {
        self.concepts = self.concepts.saturating_add(count);
        if self.concepts > self.limits.max_expansion_concepts {
            return Err(too_costly(format!(
                "ValueSet expands to more than {} concepts",
                self.limits.max_expansion_concepts
            )));
        }
        Ok(())
    }

    /// Counts the bytes of a concept as it joins the expansion, before the
    /// concepts nested in it are copied. Past the limit the expansion holds
    /// at most this one concept too many.
    fn add_bytes(
        &mut self,
        concept: &ValueSetExpansionContains,
    ) -> Result<(), OperationOutcomeError> {
        let mut bytes = ByteCount(0);
        serde_json::to_writer(&mut bytes, concept).map_err(|error| {
            OperationOutcomeError::fatal(
                IssueType::exception(),
                format!("Failed to measure a concept of the expansion: {error}"),
            )
        })?;

        self.bytes = self.bytes.saturating_add(bytes.0);
        if self.bytes > self.limits.max_expansion_bytes {
            return Err(too_costly(format!(
                "ValueSet expands to more than {} bytes",
                self.limits.max_expansion_bytes
            )));
        }
        Ok(())
    }

    /// The code system at `canonical`, resolved once however many includes
    /// name it.
    async fn code_system<Resolver: CanonicalResolver>(
        &mut self,
        canonical_resolution: Resolver,
        canonical: &str,
    ) -> Result<Option<Arc<Resource>>, OperationOutcomeError> {
        if let Some(code_system) = self.code_systems.get(canonical) {
            return Ok(code_system.clone());
        }
        if self.code_systems.len() >= self.limits.max_included_code_systems {
            return Err(too_costly(format!(
                "ValueSet includes more than {} code systems",
                self.limits.max_included_code_systems
            )));
        }

        let code_system = canonical_resolution
            .resolve(ResourceType::CodeSystem, canonical)
            .await?;
        self.code_systems
            .insert(canonical.to_string(), code_system.clone());
        Ok(code_system)
    }
}

fn are_codes_inline(include: &ValueSetComposeInclude) -> bool {
    include.concept.is_some()
}

fn codes_inline_to_expansion(
    include: &ValueSetComposeInclude,
    state: &mut ExpansionState,
) -> Result<Vec<ValueSetExpansionContains>, OperationOutcomeError> {
    include
        .concept
        .as_ref()
        .map_or(Cow::Owned(vec![]), Cow::Borrowed)
        .iter()
        .map(|c| {
            let contains = ValueSetExpansionContains {
                system: include.system.clone(),
                code: Some(c.code.clone()),
                display: c.display.clone(),
                ..Default::default()
            };
            state.add_bytes(&contains)?;
            Ok(contains)
        })
        .collect()
}

fn get_concepts(codesystem: &CodeSystem) -> Result<&[CodeSystemConcept], OperationOutcomeError> {
    match &codesystem.content {
        content_type if content_type == &CodesystemContentMode::not_present() => {
            Err(OperationOutcomeError::error(
                IssueType::not_supported(),
                "CodeSystem content is 'not-present'".to_string(),
            ))
        }
        content_type
            if content_type == &CodesystemContentMode::fragment()
                || content_type == &CodesystemContentMode::complete()
                || content_type == &CodesystemContentMode::supplement() =>
        {
            Ok(codesystem.concept.as_deref().unwrap_or_default())
        }
        _ => Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "CodeSystem content has invalid value".to_string(),
        )),
    }
}

fn count_concepts(concepts: &[CodeSystemConcept]) -> usize {
    concepts
        .iter()
        .map(|c| 1 + c.concept.as_deref().map_or(0, count_concepts))
        .sum()
}

fn code_system_concept_to_valueset_expansion(
    url: Option<&str>,
    version: Option<&str>,
    codesystem_concept: &[CodeSystemConcept],
    state: &mut ExpansionState,
) -> Result<Vec<ValueSetExpansionContains>, OperationOutcomeError> {
    // Borrows the concepts and copies only what the expansion keeps, so a
    // concept's definition and properties are never cloned.
    codesystem_concept
        .iter()
        .map(|c| {
            let mut contains = ValueSetExpansionContains {
                system: url.map(|url| {
                    Box::new(FHIRUri {
                        value: Some(url.to_string()),
                        ..Default::default()
                    })
                }),
                version: version.map(|v| {
                    Box::new(FHIRString {
                        value: Some(v.to_string()),
                        ..Default::default()
                    })
                }),
                code: Some(c.code.clone()),
                display: c.display.clone(),
                designation: c.designation.as_ref().map(|designations| {
                    designations
                        .iter()
                        .map(|d| ValueSetComposeIncludeConceptDesignation {
                            id: d.id.clone(),
                            extension: d.extension.clone(),
                            modifierExtension: d.modifierExtension.clone(),
                            language: d.language.clone(),
                            use_: d.use_.clone(),
                            value: d.value.clone(),
                        })
                        .collect::<Vec<_>>()
                }),
                ..Default::default()
            };
            state.add_bytes(&contains)?;

            contains.contains = c
                .concept
                .as_deref()
                .map(|concepts| {
                    code_system_concept_to_valueset_expansion(url, version, concepts, state)
                })
                .transpose()?;
            Ok(contains)
        })
        .collect()
}

async fn get_valueset_expansion_contains<
    Resolver: CanonicalResolver + Send + Clone + Sync + 'static,
>(
    canonical_resolution: Resolver,
    include: &ValueSetComposeInclude,
    state: &mut ExpansionState,
) -> Result<Vec<ValueSetExpansionContains>, OperationOutcomeError> {
    if are_codes_inline(include) {
        state.add_concepts(include.concept.as_ref().map_or(0, Vec::len))?;
        codes_inline_to_expansion(include, state)
    } else if let Some(valueset_uris) = include.valueSet.as_ref() {
        let mut contains = vec![];
        for valueset_uri in valueset_uris {
            if let Some(valueset_uri) = valueset_uri.value.as_ref() {
                contains.extend(
                    expand_included_valueset(canonical_resolution.clone(), valueset_uri, state)
                        .await?,
                );
            }
        }
        Ok(contains)
    } else if let Some(system) = include.system.as_ref()
        && let Some(uri) = system.value.as_ref()
        && let Some(resource) = state
            .code_system(canonical_resolution.clone(), uri.as_str())
            .await?
        && let Resource::CodeSystem(code_system) = &*resource
    {
        let concepts = get_concepts(code_system)?;
        state.add_concepts(count_concepts(concepts))?;
        code_system_concept_to_valueset_expansion(
            code_system
                .url
                .as_ref()
                .and_then(|url| url.value.as_deref()),
            code_system
                .version
                .as_ref()
                .and_then(|version| version.value.as_deref()),
            concepts,
            state,
        )
    } else {
        Ok(vec![])
    }
}

async fn get_valueset_expansion<Resolver: CanonicalResolver + Sync + Send + Clone + 'static>(
    canonical_resolution: Resolver,
    value_set: &ValueSet,
    state: &mut ExpansionState,
) -> Result<Vec<ValueSetExpansionContains>, OperationOutcomeError> {
    let mut result = Vec::new();
    if let Some(compose) = value_set.compose.as_ref() {
        for include in &compose.include {
            result.extend(
                get_valueset_expansion_contains(canonical_resolution.clone(), include, state)
                    .await?,
            );
        }
    }
    Ok(result)
}

fn valueset_not_resolved() -> OperationOutcomeError {
    OperationOutcomeError::error(
        IssueType::not_found(),
        "ValueSet could not be resolved".to_string(),
    )
}

/// Expands a value set another one includes by canonical. This is where an
/// expansion recurses, so the future is boxed and `state` is checked first.
fn expand_included_valueset<'a, Resolver: CanonicalResolver + Sync + Send + Clone + 'static>(
    canonical_resolution: Resolver,
    canonical: &'a str,
    state: &'a mut ExpansionState,
) -> Pin<
    Box<
        dyn Future<Output = Result<Vec<ValueSetExpansionContains>, OperationOutcomeError>>
            + Send
            + 'a,
    >,
> {
    Box::pin(async move {
        state.enter(canonical)?;

        let resolved = canonical_resolution
            .resolve(ResourceType::ValueSet, canonical)
            .await?;
        let Some(Resource::ValueSet(value_set)) = resolved.as_deref() else {
            return Err(valueset_not_resolved());
        };
        let contains = get_valueset_expansion(canonical_resolution, value_set, state).await?;

        state.leave();
        Ok(contains)
    })
}

async fn expand_valueset<Resolver: CanonicalResolver + Sync + Send + Clone + 'static>(
    canonical_resolution: Resolver,
    input: ValueSetExpand::Input,
    limits: ExpansionLimits,
) -> Result<ValueSetExpand::Output, OperationOutcomeError> {
    let resolved = resolve_valueset(canonical_resolution.clone(), input).await?;

    if let Some(resource) = resolved
        && let Resource::ValueSet(value_set) = &*resource
    {
        let mut state = ExpansionState::new(
            limits,
            value_set.url.as_ref().and_then(|url| url.value.clone()),
        );

        let contains = get_valueset_expansion(canonical_resolution, value_set, &mut state).await?;
        let mut expanded_valueset = value_set.clone();

        expanded_valueset.expansion = Some(ValueSetExpansion {
            contains: Some(contains),
            timestamp: Box::new(FHIRDateTime {
                value: Some(DateTime::Iso8601(chrono::Utc::now())),
                ..Default::default()
            }),
            ..Default::default()
        });

        Ok(ValueSetExpand::Output {
            return_: expanded_valueset,
        })
    } else {
        Err(valueset_not_resolved())
    }
}

impl FHIRTerminology for FHIRCanonicalTerminology {
    async fn expand<Resolver: CanonicalResolver + Send + Clone + Sync + 'static>(
        &self,
        resolver: Resolver,
        input: ValueSetExpand::Input,
    ) -> Result<ValueSetExpand::Output, OperationOutcomeError> {
        expand_valueset(resolver, input, self.limits).await
    }
    async fn validate<Resolver: CanonicalResolver + Send + Clone + Sync + 'static>(
        &self,
        resolver: Resolver,
        input: ValueSetValidateCode::Input,
    ) -> Result<ValueSetValidateCode::Output, OperationOutcomeError> {
        let Some(code) = input.code else {
            return Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "No code provided for validation only support 'code' field validation".to_string(),
            ));
        };

        // Implementation would go here
        let expansion = self
            .expand(
                resolver,
                ValueSetExpand::Input {
                    url: input.url,
                    valueSet: input.valueSet,
                    valueSetVersion: input.valueSetVersion,
                    context: input.context,
                    contextDirection: None,
                    filter: None,
                    date: None,
                    offset: None,
                    count: None,
                    includeDesignations: None,
                    designation: None,
                    includeDefinition: None,
                    activeOnly: None,
                    excludeNested: None,
                    excludeNotForUI: None,
                    excludePostCoordinated: None,
                    displayLanguage: None,
                    exclude_system: None,
                    system_version: None,
                    check_system_version: None,
                    force_system_version: None,
                },
            )
            .await?;

        let valueset = expansion.return_;

        if let Some(expansion) = valueset.expansion
            && let Some(contains) = expansion.contains
        {
            for contain in contains {
                if contain.code.as_ref().is_some_and(|c| c.value == code.value) {
                    return Ok(ValueSetValidateCode::Output {
                        result: FHIRBoolean {
                            value: Some(true),
                            ..Default::default()
                        },
                        display: None,
                        message: Some(FHIRString {
                            value: Some("Code is valid in the ValueSet".to_string()),
                            ..Default::default()
                        }),
                    });
                }
            }
        }

        Ok(ValueSetValidateCode::Output {
            result: FHIRBoolean {
                value: Some(false),
                ..Default::default()
            },
            display: None,
            message: Some(FHIRString {
                value: Some(format!(
                    "Code '{}' is not in the ValueSet",
                    code.value.as_deref().unwrap_or_default()
                )),
                ..Default::default()
            }),
        })
    }
    async fn lookup<Resolver: CanonicalResolver + Send + Clone + Sync + 'static>(
        &self,
        _resolver: Resolver,
        _input: CodeSystemLookup::Input,
    ) -> Result<CodeSystemLookup::Output, OperationOutcomeError> {
        // Implementation would go here
        unimplemented!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::{
        resources::{
            CodeSystemConceptDesignation, CodeSystemConceptProperty,
            CodeSystemConceptPropertyValueTypeChoice, ValueSetCompose,
            ValueSetComposeIncludeConcept,
        },
        terminology::BoundCode,
        types::{Extension, ExtensionValueTypeChoice, FHIRCanonical, FHIRCode},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone)]
    struct InMemoryResolver {
        code_system: Arc<Resource>,
        value_set: Arc<Resource>,
    }

    impl CanonicalResolver for InMemoryResolver {
        fn resolve(
            &self,
            resource_type: ResourceType,
            _canonical_url: &str,
        ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send
        {
            std::future::ready(Ok(Some(if resource_type == ResourceType::CodeSystem {
                self.code_system.clone()
            } else {
                self.value_set.clone()
            })))
        }
    }

    fn code(value: &str) -> FHIRCode {
        FHIRCode {
            value: Some(value.to_string()),
            ..Default::default()
        }
    }

    fn string(value: &str) -> FHIRString {
        FHIRString {
            value: Some(value.to_string()),
            ..Default::default()
        }
    }

    fn uri(value: &str) -> FHIRUri {
        FHIRUri {
            value: Some(value.to_string()),
            ..Default::default()
        }
    }

    fn concept(value: &str, display: &str) -> CodeSystemConcept {
        CodeSystemConcept {
            code: Box::new(code(value)),
            display: Some(Box::new(string(display))),
            ..Default::default()
        }
    }

    fn resolver(
        content: BoundCode<CodesystemContentMode>,
        concepts: Vec<CodeSystemConcept>,
    ) -> InMemoryResolver {
        InMemoryResolver {
            code_system: Arc::new(Resource::CodeSystem(CodeSystem {
                url: Some(Box::new(uri("http://example.org/cs"))),
                version: Some(Box::new(string("1.0.0"))),
                content,
                concept: Some(concepts),
                ..Default::default()
            })),
            value_set: Arc::new(Resource::ValueSet(ValueSet {
                url: Some(Box::new(uri("http://example.org/vs"))),
                compose: Some(ValueSetCompose {
                    include: vec![ValueSetComposeInclude {
                        system: Some(Box::new(uri("http://example.org/cs"))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            })),
        }
    }

    fn input() -> ValueSetExpand::Input {
        ValueSetExpand::Input {
            url: Some(uri("http://example.org/vs")),
            valueSet: None,
            valueSetVersion: None,
            context: None,
            contextDirection: None,
            filter: None,
            date: None,
            offset: None,
            count: None,
            includeDesignations: None,
            designation: None,
            includeDefinition: None,
            activeOnly: None,
            excludeNested: None,
            excludeNotForUI: None,
            excludePostCoordinated: None,
            displayLanguage: None,
            exclude_system: None,
            system_version: None,
            check_system_version: None,
            force_system_version: None,
        }
    }

    async fn expand(resolver: InMemoryResolver) -> Vec<ValueSetExpansionContains> {
        FHIRCanonicalTerminology::new()
            .expand(resolver, input())
            .await
            .unwrap()
            .return_
            .expansion
            .unwrap()
            .contains
            .unwrap()
    }

    #[tokio::test]
    async fn expands_a_flat_code_system() {
        let mut first = concept("a", "Alpha");
        first.definition = Some(Box::new(string("The definition of alpha.")));
        first.property = Some(vec![CodeSystemConceptProperty {
            code: Box::new(code("status")),
            value: CodeSystemConceptPropertyValueTypeChoice::Code(Box::new(code("active"))),
            ..Default::default()
        }]);
        first.designation = Some(vec![CodeSystemConceptDesignation {
            language: Some(Box::new(code("de"))),
            value: Box::new(string("Alfa")),
            ..Default::default()
        }]);

        let contains = expand(resolver(
            CodesystemContentMode::complete(),
            vec![first, concept("b", "Beta")],
        ))
        .await;

        assert_eq!(contains.len(), 2);
        let alpha = &contains[0];
        assert_eq!(
            alpha.system.as_ref().and_then(|s| s.value.as_deref()),
            Some("http://example.org/cs")
        );
        assert_eq!(
            alpha.version.as_ref().and_then(|v| v.value.as_deref()),
            Some("1.0.0")
        );
        assert_eq!(
            alpha.code.as_ref().and_then(|c| c.value.as_deref()),
            Some("a")
        );
        assert_eq!(
            alpha.display.as_ref().and_then(|d| d.value.as_deref()),
            Some("Alpha")
        );
        let designations = alpha.designation.as_ref().unwrap();
        assert_eq!(designations.len(), 1);
        assert_eq!(
            designations[0]
                .language
                .as_ref()
                .and_then(|l| l.value.as_deref()),
            Some("de")
        );
        assert_eq!(designations[0].value.value.as_deref(), Some("Alfa"));
        assert!(alpha.contains.is_none());
        assert!(contains[1].designation.is_none());

        let serialized = serde_json::to_string(&contains).unwrap();
        assert!(!serialized.contains("The definition of alpha."));
        assert!(!serialized.contains("property"));
        assert!(!serialized.contains("status"));
    }

    #[tokio::test]
    async fn expands_a_hierarchical_code_system_into_nested_contains() {
        let mut child = concept("child", "Child");
        child.concept = Some(vec![concept("grandchild", "Grandchild")]);
        let mut parent = concept("parent", "Parent");
        parent.concept = Some(vec![child, concept("sibling", "Sibling")]);

        let contains = expand(resolver(CodesystemContentMode::complete(), vec![parent])).await;

        assert_eq!(contains.len(), 1);
        let children = contains[0].contains.as_ref().unwrap();
        let codes = children
            .iter()
            .map(|c| c.code.as_ref().and_then(|c| c.value.as_deref()))
            .collect::<Vec<_>>();
        assert_eq!(codes, vec![Some("child"), Some("sibling")]);
        let grandchildren = children[0].contains.as_ref().unwrap();
        assert_eq!(grandchildren.len(), 1);
        assert_eq!(
            grandchildren[0]
                .code
                .as_ref()
                .and_then(|c| c.value.as_deref()),
            Some("grandchild")
        );
        assert_eq!(
            grandchildren[0]
                .system
                .as_ref()
                .and_then(|s| s.value.as_deref()),
            Some("http://example.org/cs")
        );
        assert!(children[1].contains.is_none());
    }

    #[tokio::test]
    async fn refuses_a_code_system_whose_content_is_not_present() {
        let error = FHIRCanonicalTerminology::new()
            .expand(
                resolver(
                    CodesystemContentMode::not_present(),
                    vec![concept("a", "Alpha")],
                ),
                input(),
            )
            .await
            .unwrap_err();

        let issue = &error.outcome().issue[0];
        assert_eq!(issue.code, IssueType::not_supported());
        assert_eq!(
            issue.diagnostics.as_ref().and_then(|d| d.value.as_deref()),
            Some("CodeSystem content is 'not-present'")
        );
    }

    /// Resolves each canonical to the resource stored under it.
    #[derive(Clone, Default)]
    struct Canonicals(Arc<HashMap<String, Arc<Resource>>>);

    impl Canonicals {
        fn new(resources: Vec<Resource>) -> Self {
            Canonicals(Arc::new(
                resources
                    .into_iter()
                    .map(|resource| {
                        let url = match &resource {
                            Resource::ValueSet(value_set) => value_set.url.clone(),
                            Resource::CodeSystem(code_system) => code_system.url.clone(),
                            _ => None,
                        };
                        (url.unwrap().value.unwrap(), Arc::new(resource))
                    })
                    .collect(),
            ))
        }
    }

    impl CanonicalResolver for Canonicals {
        fn resolve(
            &self,
            _resource_type: ResourceType,
            canonical_url: &str,
        ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send
        {
            std::future::ready(Ok(self.0.get(canonical_url).cloned()))
        }
    }

    fn include_value_sets(urls: &[&str]) -> ValueSetComposeInclude {
        ValueSetComposeInclude {
            valueSet: Some(
                urls.iter()
                    .map(|url| FHIRCanonical {
                        value: Some((*url).to_string()),
                        ..Default::default()
                    })
                    .collect(),
            ),
            ..Default::default()
        }
    }

    fn include_codes(codes: &[&str]) -> ValueSetComposeInclude {
        ValueSetComposeInclude {
            system: Some(Box::new(uri("http://example.org/cs"))),
            concept: Some(
                codes
                    .iter()
                    .map(|value| ValueSetComposeIncludeConcept {
                        code: Box::new(code(value)),
                        ..Default::default()
                    })
                    .collect(),
            ),
            ..Default::default()
        }
    }

    /// Every concept of the code system at `url`.
    fn include_system(url: &str) -> ValueSetComposeInclude {
        ValueSetComposeInclude {
            system: Some(Box::new(uri(url))),
            ..Default::default()
        }
    }

    /// The code system `http://example.org/cs` of `concepts`.
    fn code_system(concepts: Vec<CodeSystemConcept>) -> Resource {
        Resource::CodeSystem(CodeSystem {
            url: Some(Box::new(uri("http://example.org/cs"))),
            content: CodesystemContentMode::complete(),
            concept: Some(concepts),
            ..Default::default()
        })
    }

    fn value_set(url: &str, include: Vec<ValueSetComposeInclude>) -> Resource {
        Resource::ValueSet(ValueSet {
            url: Some(Box::new(uri(url))),
            compose: Some(ValueSetCompose {
                include,
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    fn input_for(url: &str) -> ValueSetExpand::Input {
        ValueSetExpand::Input {
            url: Some(uri(url)),
            ..input()
        }
    }

    async fn expand_error(resolver: Canonicals, url: &str) -> OperationOutcomeError {
        FHIRCanonicalTerminology::new()
            .expand(resolver, input_for(url))
            .await
            .unwrap_err()
    }

    fn diagnostics(error: &OperationOutcomeError) -> &str {
        error.outcome().issue[0]
            .diagnostics
            .as_ref()
            .and_then(|d| d.value.as_deref())
            .unwrap()
    }

    #[tokio::test]
    async fn refuses_a_value_set_that_includes_itself() {
        let resolver = Canonicals::new(vec![value_set(
            "http://example.org/vs/loop",
            vec![include_value_sets(&["http://example.org/vs/loop"])],
        )]);

        let error = expand_error(resolver, "http://example.org/vs/loop").await;

        assert_eq!(error.outcome().issue[0].code, IssueType::invalid());
        assert_eq!(
            diagnostics(&error),
            "ValueSet 'http://example.org/vs/loop' includes itself through compose.include.valueSet"
        );
    }

    #[tokio::test]
    async fn refuses_value_sets_that_include_each_other() {
        let resolver = Canonicals::new(vec![
            value_set(
                "http://example.org/vs/a",
                vec![include_value_sets(&["http://example.org/vs/b"])],
            ),
            value_set(
                "http://example.org/vs/b",
                vec![include_value_sets(&["http://example.org/vs/a"])],
            ),
        ]);

        let error = expand_error(resolver, "http://example.org/vs/a").await;

        assert_eq!(error.outcome().issue[0].code, IssueType::invalid());
        assert_eq!(
            diagnostics(&error),
            "ValueSet 'http://example.org/vs/a' includes itself through compose.include.valueSet"
        );
    }

    #[tokio::test]
    async fn refuses_to_validate_against_a_value_set_that_includes_itself() {
        let resolver = Canonicals::new(vec![value_set(
            "http://example.org/vs/loop",
            vec![include_value_sets(&["http://example.org/vs/loop"])],
        )]);

        let error = FHIRCanonicalTerminology::new()
            .validate(
                resolver,
                ValueSetValidateCode::Input {
                    url: Some(uri("http://example.org/vs/loop")),
                    context: None,
                    valueSet: None,
                    valueSetVersion: None,
                    code: Some(code("a")),
                    system: None,
                    systemVersion: None,
                    display: None,
                    coding: None,
                    codeableConcept: None,
                    date: None,
                    abstract_: None,
                    displayLanguage: None,
                },
            )
            .await
            .unwrap_err();

        assert_eq!(error.outcome().issue[0].code, IssueType::invalid());
    }

    #[tokio::test]
    async fn expands_a_value_set_reached_through_two_includes() {
        let resolver = Canonicals::new(vec![
            value_set(
                "http://example.org/vs/a",
                vec![include_value_sets(&[
                    "http://example.org/vs/b",
                    "http://example.org/vs/c",
                ])],
            ),
            value_set(
                "http://example.org/vs/b",
                vec![include_value_sets(&["http://example.org/vs/d"])],
            ),
            value_set(
                "http://example.org/vs/c",
                vec![include_value_sets(&["http://example.org/vs/d"])],
            ),
            value_set("http://example.org/vs/d", vec![include_codes(&["x", "y"])]),
        ]);

        let contains = FHIRCanonicalTerminology::new()
            .expand(resolver, input_for("http://example.org/vs/a"))
            .await
            .unwrap()
            .return_
            .expansion
            .unwrap()
            .contains
            .unwrap();

        let codes = contains
            .iter()
            .map(|c| c.code.as_ref().and_then(|c| c.value.as_deref()))
            .collect::<Vec<_>>();
        assert_eq!(codes, vec![Some("x"), Some("y"), Some("x"), Some("y")]);
    }

    /// `http://example.org/vs/0` including `/1` including `/2` and so on, the
    /// last of `included` value sets holding one code.
    fn chain(included: usize) -> Canonicals {
        Canonicals::new(
            (0..=included)
                .map(|level| {
                    let include = if level == included {
                        include_codes(&["a"])
                    } else {
                        include_value_sets(&[&format!("http://example.org/vs/{}", level + 1)])
                    };
                    value_set(&format!("http://example.org/vs/{level}"), vec![include])
                })
                .collect(),
        )
    }

    /// A value set that includes `included` empty value sets.
    fn wide(included: usize) -> Canonicals {
        Canonicals::new(vec![
            value_set(
                "http://example.org/vs/wide",
                vec![include_value_sets(&vec![
                    "http://example.org/vs/empty";
                    included
                ])],
            ),
            value_set("http://example.org/vs/empty", vec![]),
        ])
    }

    /// The number of concepts at the top of the expansion.
    async fn expand_within(
        limits: ExpansionLimits,
        resolver: Canonicals,
        url: &str,
    ) -> Result<usize, OperationOutcomeError> {
        let output = FHIRCanonicalTerminology::with_limits(limits)
            .expand(resolver, input_for(url))
            .await?;
        Ok(output.return_.expansion.unwrap().contains.unwrap().len())
    }

    fn assert_too_costly(result: Result<usize, OperationOutcomeError>, diagnostic: &str) {
        let error = result.unwrap_err();
        assert_eq!(error.outcome().issue[0].code, IssueType::too_costly());
        assert_eq!(diagnostics(&error), diagnostic);
    }

    /// The concepts at the top of the expansion.
    async fn contains(resolver: Canonicals, url: &str) -> Vec<ValueSetExpansionContains> {
        let output = FHIRCanonicalTerminology::new()
            .expand(resolver, input_for(url))
            .await
            .unwrap();
        output.return_.expansion.unwrap().contains.unwrap()
    }

    /// The bytes of `concepts` and the ones nested in them as JSON, each
    /// without its nested ones.
    fn bytes(concepts: &[ValueSetExpansionContains]) -> usize {
        concepts
            .iter()
            .map(|concept| {
                let nested = concept.contains.as_deref().unwrap_or_default();
                let alone = ValueSetExpansionContains {
                    contains: None,
                    ..concept.clone()
                };
                serde_json::to_string(&alone).unwrap().len() + bytes(nested)
            })
            .sum()
    }

    #[tokio::test]
    async fn follows_included_value_sets_up_to_the_depth_limit() {
        let limits = ExpansionLimits::default();
        let url = "http://example.org/vs/0";

        let at_limit = expand_within(limits, chain(limits.max_value_set_depth), url).await;
        assert_eq!(at_limit.unwrap(), 1);

        assert_too_costly(
            expand_within(limits, chain(limits.max_value_set_depth + 1), url).await,
            "ValueSet includes other value sets more than 32 levels deep",
        );
    }

    #[tokio::test]
    async fn refuses_more_included_value_sets_than_the_limit() {
        let limits = ExpansionLimits::default();
        let url = "http://example.org/vs/wide";

        let at_limit = expand_within(limits, wide(limits.max_included_value_sets), url).await;
        assert_eq!(at_limit.unwrap(), 0);

        assert_too_costly(
            expand_within(limits, wide(limits.max_included_value_sets + 1), url).await,
            "ValueSet includes more than 1000 other value sets",
        );
    }

    #[tokio::test]
    async fn refuses_an_expansion_with_more_concepts_than_the_limit() {
        let limits = ExpansionLimits::default();
        // Each include of `codes` adds 1,000 concepts, half of them nested.
        let concepts = (0..500)
            .map(|i| {
                let mut parent = concept(&format!("p{i}"), "Parent");
                parent.concept = Some(vec![concept(&format!("c{i}"), "Child")]);
                parent
            })
            .collect::<Vec<_>>();
        let resolver = |included: usize| {
            Canonicals::new(vec![
                Resource::CodeSystem(CodeSystem {
                    url: Some(Box::new(uri("http://example.org/cs"))),
                    content: CodesystemContentMode::complete(),
                    concept: Some(concepts.clone()),
                    ..Default::default()
                }),
                value_set(
                    "http://example.org/vs/codes",
                    vec![ValueSetComposeInclude {
                        system: Some(Box::new(uri("http://example.org/cs"))),
                        ..Default::default()
                    }],
                ),
                value_set(
                    "http://example.org/vs/wide",
                    vec![include_value_sets(&vec![
                        "http://example.org/vs/codes";
                        included
                    ])],
                ),
            ])
        };
        let url = "http://example.org/vs/wide";
        let includes = limits.max_expansion_concepts / 1_000;

        let at_limit = expand_within(limits, resolver(includes), url).await;
        assert_eq!(at_limit.unwrap(), limits.max_expansion_concepts / 2);

        assert_too_costly(
            expand_within(limits, resolver(includes + 1), url).await,
            "ValueSet expands to more than 100000 concepts",
        );
    }

    #[tokio::test]
    async fn refuses_an_expansion_with_more_bytes_than_the_limit() {
        let limits = ExpansionLimits::default();
        // One concept, large for its designation, that each include copies.
        let mut large = concept("a", "Large");
        large.designation = Some(vec![CodeSystemConceptDesignation {
            value: Box::new(string(&"x".repeat(200_000))),
            ..Default::default()
        }]);
        let url = "http://example.org/vs/repeated";
        let resolver = |includes: usize| {
            Canonicals::new(vec![
                code_system(vec![large.clone()]),
                value_set(url, vec![include_system("http://example.org/cs"); includes]),
            ])
        };
        let includes = limits.max_expansion_bytes / bytes(&contains(resolver(1), url).await);

        let at_limit = expand_within(limits, resolver(includes), url).await;
        assert_eq!(at_limit.unwrap(), includes);

        assert_too_costly(
            expand_within(limits, resolver(includes + 1), url).await,
            "ValueSet expands to more than 33554432 bytes",
        );
    }

    #[tokio::test]
    async fn counts_the_bytes_of_a_concept_however_it_is_included() {
        // A concept and the one nested in it, which carries more than its code.
        let mut child = concept("c", "Child");
        child.code.extension = Some(vec![Extension {
            url: "http://example.org/extension".to_string(),
            value: Some(ExtensionValueTypeChoice::String(Box::new(string(
                "Carried",
            )))),
            ..Default::default()
        }]);
        child.designation = Some(vec![CodeSystemConceptDesignation {
            language: Some(Box::new(code("de"))),
            value: Box::new(string("Kind")),
            ..Default::default()
        }]);
        let mut parent = concept("p", "Parent");
        parent.concept = Some(vec![child]);

        let url = "http://example.org/vs/all";
        let resolver = Canonicals::new(vec![
            code_system(vec![parent]),
            value_set("http://example.org/vs/inline", vec![include_codes(&["x"])]),
            value_set(
                url,
                vec![
                    include_system("http://example.org/cs"),
                    include_codes(&["y", "z"]),
                    include_value_sets(&["http://example.org/vs/inline"]),
                ],
            ),
        ]);
        let within = |max_expansion_bytes: usize| {
            let limits = ExpansionLimits {
                max_expansion_bytes,
                ..ExpansionLimits::default()
            };
            expand_within(limits, resolver.clone(), url)
        };

        let contains = contains(resolver.clone(), url).await;
        assert_eq!(contains.len(), 4);
        let bytes = bytes(&contains);
        assert!(serde_json::to_string(&contains).unwrap().len() > bytes);

        assert_eq!(within(bytes).await.unwrap(), 4);
        assert_too_costly(
            within(bytes - 1).await,
            &format!("ValueSet expands to more than {} bytes", bytes - 1),
        );
    }

    /// Resolves as `Canonicals` does and counts the code systems it is asked for.
    #[derive(Clone)]
    struct Counted {
        canonicals: Canonicals,
        code_systems: Arc<AtomicUsize>,
    }

    impl CanonicalResolver for Counted {
        fn resolve(
            &self,
            resource_type: ResourceType,
            canonical_url: &str,
        ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send
        {
            if resource_type == ResourceType::CodeSystem {
                self.code_systems.fetch_add(1, Ordering::Relaxed);
            }
            self.canonicals.resolve(resource_type, canonical_url)
        }
    }

    #[tokio::test]
    async fn resolves_a_code_system_once_however_often_it_is_included() {
        let known = "http://example.org/cs";
        let unknown = "http://example.org/cs/unknown";
        let url = "http://example.org/vs/repeated";
        let resolver = Counted {
            canonicals: Canonicals::new(vec![
                code_system(vec![concept("a", "Alpha")]),
                value_set("http://example.org/vs/known", vec![include_system(known)]),
                value_set(
                    url,
                    vec![
                        include_system(known),
                        include_system(unknown),
                        include_system(known),
                        include_system(unknown),
                        include_value_sets(&["http://example.org/vs/known"]),
                    ],
                ),
            ]),
            code_systems: Arc::new(AtomicUsize::new(0)),
        };

        let output = FHIRCanonicalTerminology::new()
            .expand(resolver.clone(), input_for(url))
            .await
            .unwrap();

        assert_eq!(output.return_.expansion.unwrap().contains.unwrap().len(), 3);
        assert_eq!(resolver.code_systems.load(Ordering::Relaxed), 2);
    }

    /// A value set that includes `included` code systems, none of them known,
    /// each twice.
    fn many_systems(included: usize) -> Canonicals {
        let systems = (0..included).map(|i| format!("http://example.org/cs/{i}"));
        Canonicals::new(vec![value_set(
            "http://example.org/vs/systems",
            systems
                .flat_map(|system| vec![include_system(&system); 2])
                .collect(),
        )])
    }

    #[tokio::test]
    async fn refuses_more_included_code_systems_than_the_limit() {
        let limits = ExpansionLimits::default();
        let url = "http://example.org/vs/systems";

        let at_limit =
            expand_within(limits, many_systems(limits.max_included_code_systems), url).await;
        assert_eq!(at_limit.unwrap(), 0);

        assert_too_costly(
            expand_within(
                limits,
                many_systems(limits.max_included_code_systems + 1),
                url,
            )
            .await,
            "ValueSet includes more than 1000 code systems",
        );
    }

    #[tokio::test]
    async fn expands_within_the_limits_it_is_given() {
        let limits = ExpansionLimits {
            max_expansion_concepts: 2,
            max_expansion_bytes: 200,
            max_included_value_sets: 3,
            max_included_code_systems: 1,
            max_value_set_depth: 1,
        };

        let chained = "http://example.org/vs/0";
        assert_eq!(expand_within(limits, chain(1), chained).await.unwrap(), 1);
        assert_too_costly(
            expand_within(limits, chain(2), chained).await,
            "ValueSet includes other value sets more than 1 levels deep",
        );

        let included = "http://example.org/vs/wide";
        assert_eq!(expand_within(limits, wide(3), included).await.unwrap(), 0);
        assert_too_costly(
            expand_within(limits, wide(4), included).await,
            "ValueSet includes more than 3 other value sets",
        );

        let inline = "http://example.org/vs/inline";
        let codes =
            |codes: &[&str]| Canonicals::new(vec![value_set(inline, vec![include_codes(codes)])]);
        assert_eq!(
            expand_within(limits, codes(&["a", "b"]), inline)
                .await
                .unwrap(),
            2
        );
        assert_too_costly(
            expand_within(limits, codes(&["a", "b", "c"]), inline).await,
            "ValueSet expands to more than 2 concepts",
        );
        assert_too_costly(
            expand_within(limits, codes(&["a", &"b".repeat(200)]), inline).await,
            "ValueSet expands to more than 200 bytes",
        );

        let systems = "http://example.org/vs/systems";
        assert_eq!(
            expand_within(limits, many_systems(1), systems)
                .await
                .unwrap(),
            0
        );
        assert_too_costly(
            expand_within(limits, many_systems(2), systems).await,
            "ValueSet includes more than 1 code systems",
        );
    }
}

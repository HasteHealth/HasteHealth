use haste_fhir_client::{
    request::{
        DeleteRequest, FHIRRequest, FHIRSearchTypeRequest, HistoryRequest, InvocationRequest,
        SearchRequest, UpdateRequest,
    },
    url::ParsedParameters,
};
use haste_fhir_model::AnyResourceType;
use haste_reflect::MetaValue;

/// How a request reached the server, as `%request.channel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Rest,
    Mcp,
    Operation,
    Bulk,
}

impl Channel {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Channel::Rest => "rest",
            Channel::Mcp => "mcp",
            Channel::Operation => "operation",
            Channel::Bulk => "bulk",
        }
    }
}

#[derive(Debug)]
struct LocalData {
    request_type: String,
    request_level: String,
    resource_type: Option<String>,
    channel: String,
}

// Use Internal Hashmap for storing created Values.
#[derive(Debug)]
pub struct RequestReflection(FHIRRequest, LocalData);

impl RequestReflection {
    #[must_use]
    pub fn new(request: FHIRRequest, channel: Channel) -> Self {
        Self::arrived(request, channel.as_str().to_string())
    }

    /// `request`, which arrived by `channel`.
    fn arrived(request: FHIRRequest, channel: String) -> Self {
        let local_data = LocalData {
            request_level: request_to_level(&request).to_string(),
            request_type: request_to_request_type(&request).to_string(),
            resource_type: request_resource_type(&request)
                .map(|resource_type| resource_type.as_ref().to_string()),
            channel,
        };

        RequestReflection(request, local_data)
    }

    /// [`search_of`] `resource_type`, arrived as this request did. A request
    /// stands for it where it returns rows of a type it is not a request for:
    /// an operation's, or those of a search or a history across types.
    #[must_use]
    pub(crate) fn search_of(&self, resource_type: AnyResourceType) -> Self {
        Self::arrived(search_of(resource_type), self.1.channel.clone())
    }

    /// The resource type the request names, as the request carries it.
    #[must_use]
    pub fn resource_type(&self) -> Option<AnyResourceType> {
        request_resource_type(&self.0)
    }
}

/// The search of every `resource_type` resource: one of the type by no
/// parameter.
#[must_use]
pub fn search_of(resource_type: AnyResourceType) -> FHIRRequest {
    FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
        resource_type,
        parameters: ParsedParameters::new(Vec::new()),
    }))
}

/// For this crate's tests, which mostly do not care how a request arrived.
/// Anything else states the channel ([`RequestReflection::new`]).
#[cfg(test)]
impl From<FHIRRequest> for RequestReflection {
    fn from(request: FHIRRequest) -> Self {
        Self::new(request, Channel::Rest)
    }
}

impl From<RequestReflection> for FHIRRequest {
    fn from(reflection: RequestReflection) -> Self {
        reflection.0
    }
}

/// The resource type a request names, whose name is `%request.resource_type`: absent
/// for a request made of the whole system (a search or a history across all types, a
/// batch) and for an operation.
fn request_resource_type(fhir_request: &FHIRRequest) -> Option<AnyResourceType> {
    match fhir_request {
        FHIRRequest::Create(fhircreate_request) => Some(fhircreate_request.resource_type),
        FHIRRequest::Read(fhirread_request) => Some(fhirread_request.resource_type),
        FHIRRequest::VersionRead(fhirversion_read_request) => {
            Some(fhirversion_read_request.resource_type)
        }
        FHIRRequest::Update(update_request) => match update_request {
            UpdateRequest::Conditional(conditional_update) => {
                Some(conditional_update.resource_type)
            }
            UpdateRequest::Instance(instance_update) => Some(instance_update.resource_type),
        },
        FHIRRequest::Patch(fhirpatch_request) => Some(fhirpatch_request.resource_type),
        FHIRRequest::Delete(delete_request) => match delete_request {
            DeleteRequest::Instance(instance_delete) => Some(instance_delete.resource_type),
            DeleteRequest::Type(type_delete) => Some(type_delete.resource_type),
            DeleteRequest::System(_) => None,
        },
        FHIRRequest::Search(search_request) => match search_request {
            SearchRequest::System(_) => None,
            SearchRequest::Type(type_search_request) => Some(type_search_request.resource_type),
        },
        FHIRRequest::History(history_request) => match history_request {
            HistoryRequest::Instance(instance_history) => Some(instance_history.resource_type),
            HistoryRequest::Type(type_history) => Some(type_history.resource_type),
            HistoryRequest::System(_) => None,
        },
        FHIRRequest::Compartment(compartment_request) => {
            request_resource_type(&compartment_request.request)
        }
        _ => None,
    }
}

static SHARED_FIELDS: &[&str] = &["type", "level", "channel"];

// Type codes pulled from https://hl7.org/fhir/R4/http.html
//
// Instance Level Interactions
// read	Read the current state of the resource
// vread	Read the state of a specific version of the resource
// update	Update an existing resource by its id (or create it if it is new)
// patch	Update an existing resource by posting a set of changes to it
// delete	Delete a resource
// history	Retrieve the change history for a particular resource
// Type Level Interactions
// create	Create a new resource with a server assigned id
// search	Search the resource type based on some filter criteria
// history	Retrieve the change history for a particular resource type
// Whole System Interactions
// capabilities	Get a capability statement for the system
// batch/transaction	Update, create or delete a set of resources in a single interaction
// history	Retrieve the change history for all resources
// search	Search across all resource types based on some filter criteria
fn request_to_request_type(request: &FHIRRequest) -> &'static str {
    match request {
        FHIRRequest::Create(_) => "create",
        FHIRRequest::Read(_) => "read",
        FHIRRequest::VersionRead(_) => "vread",
        FHIRRequest::Update(_) => "update",
        FHIRRequest::Patch(_) => "patch",
        FHIRRequest::Delete(_) => "delete",
        FHIRRequest::Capabilities => "capabilities",
        FHIRRequest::Search(_) => "search",
        FHIRRequest::History(_) => "history",
        FHIRRequest::Invocation(_) => "invoke",
        FHIRRequest::Batch(_) => "batch",
        FHIRRequest::Transaction(_) => "transaction",
        FHIRRequest::Compartment(_) => "compartment",
    }
}

// fn request_resource_type() -> &'static str {}

fn request_to_level(request: &FHIRRequest) -> &'static str {
    match request {
        FHIRRequest::Read(_)
        | FHIRRequest::VersionRead(_)
        | FHIRRequest::Update(_)
        | FHIRRequest::Patch(_) => "instance",
        FHIRRequest::Create(_) => "type",
        FHIRRequest::Search(search_request) => match search_request {
            SearchRequest::Type(_) => "type",
            SearchRequest::System(_) => "system",
        },
        FHIRRequest::Delete(delete_request) => match delete_request {
            DeleteRequest::Instance(_) => "instance",
            DeleteRequest::Type(_) => "type",
            DeleteRequest::System(_) => "system",
        },
        FHIRRequest::History(hl) => match hl {
            HistoryRequest::Instance(_) => "instance",
            HistoryRequest::Type(_) => "type",
            HistoryRequest::System(_) => "system",
        },
        FHIRRequest::Invocation(invocation_request) => match invocation_request {
            InvocationRequest::Instance(_) => "instance",
            InvocationRequest::Type(_) => "type",
            InvocationRequest::System(_) => "system",
        },
        FHIRRequest::Capabilities | FHIRRequest::Batch(_) | FHIRRequest::Transaction(_) => "system",
        FHIRRequest::Compartment(compartment_request) => {
            request_to_level(&compartment_request.request)
        }
    }
}

fn get_request_id(fhir_request: &FHIRRequest) -> Option<&String> {
    match fhir_request {
        FHIRRequest::Read(fhirread_request) => Some(&fhirread_request.id),
        FHIRRequest::VersionRead(fhirversion_read_request) => Some(&fhirversion_read_request.id),
        FHIRRequest::Update(UpdateRequest::Instance(instance)) => Some(&instance.id),
        FHIRRequest::Patch(fhirpatch_request) => Some(&fhirpatch_request.id),
        FHIRRequest::Delete(DeleteRequest::Instance(instance)) => Some(&instance.id),
        FHIRRequest::Compartment(comp) => get_request_id(&comp.request),
        _ => None,
    }
}

impl MetaValue for RequestReflection {
    fn fields(&self) -> &'static [&'static str] {
        SHARED_FIELDS
    }

    fn get_field<'a>(&'a self, field: &str) -> Option<&'a dyn MetaValue> {
        match field {
            "type" => Some(&self.1.request_type),
            "level" => Some(&self.1.request_level),
            "channel" => Some(&self.1.channel),
            "resource_type" => self.1.resource_type.as_ref().map(|v| v as &dyn MetaValue),
            "resource" => match &self.0 {
                FHIRRequest::Create(fhircreate_request) => Some(&fhircreate_request.resource),
                FHIRRequest::Batch(fhirbatch_request) => Some(&fhirbatch_request.resource),
                FHIRRequest::Transaction(fhirtransaction_request) => {
                    Some(&fhirtransaction_request.resource)
                }

                FHIRRequest::Update(UpdateRequest::Conditional(conditional_update)) => {
                    Some(&conditional_update.resource)
                }
                FHIRRequest::Update(UpdateRequest::Instance(instance_update)) => {
                    Some(&instance_update.resource)
                }

                FHIRRequest::Invocation(InvocationRequest::Instance(invocation_request)) => {
                    Some(&invocation_request.parameters)
                }
                FHIRRequest::Invocation(InvocationRequest::Type(invocation_request)) => {
                    Some(&invocation_request.parameters)
                }
                FHIRRequest::Invocation(InvocationRequest::System(invocation_request)) => {
                    Some(&invocation_request.parameters)
                }
                FHIRRequest::Compartment(_)
                | FHIRRequest::Read(_)
                | FHIRRequest::VersionRead(_)
                | FHIRRequest::Patch(_)
                | FHIRRequest::Delete(_)
                | FHIRRequest::Capabilities
                | FHIRRequest::Search(_)
                | FHIRRequest::History(_) => None,
            },
            "id" => get_request_id(&self.0).map(|id| id as &dyn MetaValue),
            "parameters" => match &self.0 {
                FHIRRequest::Search(SearchRequest::Type(type_search_request)) => {
                    Some(&type_search_request.parameters)
                }
                FHIRRequest::Search(SearchRequest::System(system_search_request)) => {
                    Some(&system_search_request.parameters)
                }

                FHIRRequest::Update(UpdateRequest::Conditional(conditional_update)) => {
                    Some(&conditional_update.parameters)
                }

                FHIRRequest::Delete(DeleteRequest::Type(type_delete_request)) => {
                    Some(&type_delete_request.parameters)
                }
                FHIRRequest::Delete(DeleteRequest::System(system_delete_request)) => {
                    Some(&system_delete_request.parameters)
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
        None
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        vec![self]
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.push(self);
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn fhir_type(&self) -> &'static str {
        "BackboneElement"
    }

    fn is_many(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::{
        request::{
            CompartmentRequest, FHIRHistoryInstanceRequest, FHIRHistorySystemRequest,
            FHIRHistoryTypeRequest, FHIRSearchSystemRequest, FHIRSearchTypeRequest,
        },
        url::ParsedParameters,
    };
    use haste_fhir_model::AnyResourceType;

    fn resource_type(request: HistoryRequest) -> Option<String> {
        RequestReflection::from(FHIRRequest::History(request))
            .1
            .resource_type
    }

    #[test]
    fn the_history_of_an_instance_or_a_type_names_its_resource_type() {
        let instance = HistoryRequest::Instance(FHIRHistoryInstanceRequest {
            resource_type: AnyResourceType::Patient,
            id: "p1".to_string(),
            parameters: ParsedParameters::new(vec![]),
        });
        let type_ = HistoryRequest::Type(FHIRHistoryTypeRequest {
            resource_type: AnyResourceType::Observation,
            parameters: ParsedParameters::new(vec![]),
        });

        assert_eq!(resource_type(instance).as_deref(), Some("Patient"));
        assert_eq!(resource_type(type_).as_deref(), Some("Observation"));
    }

    #[test]
    fn the_history_of_the_whole_system_names_no_resource_type() {
        let system = HistoryRequest::System(FHIRHistorySystemRequest {
            parameters: ParsedParameters::new(vec![]),
        });

        assert_eq!(resource_type(system), None);
    }

    fn level(request: FHIRRequest) -> String {
        RequestReflection::from(request).1.request_level
    }

    fn search_observations() -> SearchRequest {
        SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Observation,
            parameters: ParsedParameters::new(vec![]),
        })
    }

    /// A search names its level as a history does: a search across every type is
    /// made of the whole system, one of a type (in a compartment or not) of the type.
    #[test]
    fn a_search_names_its_level() {
        let system = SearchRequest::System(FHIRSearchSystemRequest {
            parameters: ParsedParameters::new(vec![]),
        });
        let compartment = FHIRRequest::Compartment(CompartmentRequest {
            resource_type: AnyResourceType::Patient,
            id: "p1".to_string(),
            request: Box::new(FHIRRequest::Search(search_observations())),
        });

        assert_eq!(level(FHIRRequest::Search(system)), "system");
        assert_eq!(level(FHIRRequest::Search(search_observations())), "type");
        assert_eq!(level(compartment), "type");
    }

    /// What a request stands for, for the rows of another type it returns.
    #[test]
    fn the_search_a_request_stands_for_is_of_the_type_and_arrived_as_it_did() {
        let history = FHIRRequest::History(HistoryRequest::System(FHIRHistorySystemRequest {
            parameters: ParsedParameters::new(vec![]),
        }));
        let search = RequestReflection::new(history, Channel::Mcp)
            .search_of(AnyResourceType::Observation)
            .1;

        assert_eq!(search.request_type, "search");
        assert_eq!(search.request_level, "type");
        assert_eq!(search.resource_type.as_deref(), Some("Observation"));
        assert_eq!(search.channel, "mcp");
    }
}

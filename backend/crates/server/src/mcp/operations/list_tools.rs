use crate::{
    fhir_client::ServerCTX,
    mcp::{
        error::MCPError,
        operations::{
            operation_tools::{discover_operations, operation_to_tool},
            scopes::{allows_any, allows_operation},
        },
        request::ListToolsRequest,
        schemas::types::{ListToolsResult, Tool, ToolAnnotations},
    },
};
use haste_fhir_client::FHIRClient;
use haste_fhir_model::{
    FHIRRelease,
    shared::generated::resources::CapabilityStatementRestResourceSearchParam,
    terminology::{BoundCode, SearchParamType},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::scopes::{Scopes, SmartResourceScopePermission};
use serde_json::json;
use std::sync::Arc;

/// A tool of the FHIR REST API. Each is named for the project's release:
/// `fhir_r4_search` in an R4 project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestTool {
    Search,
    GetSearchParameters,
    GetResourceSchema,
    Read,
    VRead,
    Create,
    Update,
    Patch,
    Delete,
    HistoryInstance,
    HistoryType,
    Capabilities,
    Transaction,
    Batch,
}

impl RestTool {
    const ALL: [RestTool; 14] = [
        RestTool::Search,
        RestTool::GetSearchParameters,
        RestTool::GetResourceSchema,
        RestTool::Read,
        RestTool::VRead,
        RestTool::Create,
        RestTool::Update,
        RestTool::Patch,
        RestTool::Delete,
        RestTool::HistoryInstance,
        RestTool::HistoryType,
        RestTool::Capabilities,
        RestTool::Transaction,
        RestTool::Batch,
    ];

    /// The end of its name, what it does: `search`.
    const fn action(self) -> &'static str {
        match self {
            RestTool::Search => "search",
            RestTool::GetSearchParameters => "get_search_parameters",
            RestTool::GetResourceSchema => "get_resource_schema",
            RestTool::Read => "read",
            RestTool::VRead => "vread",
            RestTool::Create => "create",
            RestTool::Update => "update",
            RestTool::Patch => "patch",
            RestTool::Delete => "delete",
            RestTool::HistoryInstance => "history_instance",
            RestTool::HistoryType => "history_type",
            RestTool::Capabilities => "capabilities",
            RestTool::Transaction => "transaction",
            RestTool::Batch => "batch",
        }
    }

    /// Its name in a project of `release`: `fhir_r4_search`.
    pub fn name(self, release: FHIRRelease) -> String {
        format!("fhir_{}_{}", release.name(), self.action())
    }

    /// The tool `name` names in a project of `release`.
    pub fn parse(release: FHIRRelease, name: &str) -> Option<RestTool> {
        let action = name
            .strip_prefix("fhir_")?
            .strip_prefix(release.name())?
            .strip_prefix('_')?;
        RestTool::ALL
            .into_iter()
            .find(|tool| tool.action() == action)
    }
}

/// Base URL of the `/schemas/fhir/{ResourceType}` endpoint, which serves the
/// JSON Schema of each FHIR type.
pub fn schema_base_url(api_uri: &str) -> String {
    format!("{}/schemas/fhir", api_uri)
}

/// How a value of one search parameter type is written: its syntax, an
/// example and the modifiers the search engine accepts for it.
struct SearchValueSyntax {
    syntax: &'static str,
    example: &'static str,
    modifiers: &'static [&'static str],
}

/// Syntax for a parameter type, or `None` for the composite and special types
/// the search engine does not index.
fn search_value_syntax(type_: &BoundCode<SearchParamType>) -> Option<SearchValueSyntax> {
    Some(match type_.as_str()? {
        "number" => SearchValueSyntax {
            syntax: "number with an optional prefix eq, ne, gt, lt, ge, le, sa, eb or ap",
            example: "gt5",
            modifiers: &[":missing"],
        },
        "date" => SearchValueSyntax {
            syntax: "date or dateTime (YYYY, YYYY-MM-DD or full instant) with an optional \
                     prefix eq, ne, gt, lt, ge, le, sa, eb or ap; a partial date covers its \
                     whole period",
            example: "ge2024-01-01",
            modifiers: &[":missing"],
        },
        "quantity" => SearchValueSyntax {
            syntax: "number[|system|code] with an optional prefix eq, ne, gt, lt, ge, le, sa, \
                     eb or ap",
            example: "gt5.4|http://unitsofmeasure.org|mg",
            modifiers: &[":missing"],
        },
        "string" => SearchValueSyntax {
            syntax: "text matched from the start of each word, case-insensitive; :exact for the \
                     whole value, :contains for anywhere in it",
            example: "Smith",
            modifiers: &[":exact", ":contains", ":text", ":missing"],
        },
        "token" => SearchValueSyntax {
            syntax: "system|code, code alone (any system) or |code (no system); :text matches \
                     the display, :not excludes, :of-type matches identifiers by type",
            example: "http://loinc.org|8867-4",
            modifiers: &[
                ":not", ":text", ":in", ":not-in", ":above", ":below", ":of-type", ":missing",
            ],
        },
        "reference" => SearchValueSyntax {
            syntax: "Type/id, an id alone or a full URL; narrow the target type with :Type \
                     (subject:Patient) and chain into the target's parameters with a dot \
                     (subject.name=Smith)",
            example: "Patient/123",
            modifiers: &[":Type", ":identifier", ":above", ":below", ":missing"],
        },
        "uri" => SearchValueSyntax {
            syntax: "the URI exactly; :below for everything under it, :above for its parents",
            example: "http://hl7.org/fhir/StructureDefinition/Patient",
            modifiers: &[":above", ":below", ":missing"],
        },
        _ => return None,
    })
}

pub fn search_tool_parameters(
    capability_search_params: &[CapabilityStatementRestResourceSearchParam],
) -> serde_json::Value {
    let mut properties: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();

    for capability_parameter in capability_search_params.iter() {
        let name = capability_parameter.name.value.clone().unwrap_or_default();
        let description = capability_parameter
            .documentation
            .as_ref()
            .and_then(|d| d.value.as_ref());

        // Every value is written as a string: a number or date carries its
        // comparison prefix in the text (gt5, ge2024-01-01).
        let Some(value_syntax) = search_value_syntax(&capability_parameter.type_) else {
            continue;
        };

        // `_id` is a token in the definitions but holds a plain logical id.
        let (syntax, example) = if name == "_id" {
            ("the resource's logical id", "abc123")
        } else {
            (value_syntax.syntax, value_syntax.example)
        };

        properties.insert(
            name,
            json!({
                "type": "string",
                "description": description,
                "fhirType": capability_parameter.type_.as_str(),
                "syntax": syntax,
                "example": example,
                "modifiers": value_syntax.modifiers,
            }),
        );
    }

    json!({
        "type": "object",
        "description": "Search parameters by name. Each gives its FHIR type, how a value is \
                        written, an example and the modifiers it accepts (appended to the name, \
                        as in name:exact). Comma-separated values match any of them.",
        "properties": serde_json::Value::Object(properties),
    })
}

/// Schema of the `resourceType` argument the per-type tools share.
///
/// A plain string rather than an enum of every supported type: the enum ran to
/// 155 values and, repeated on 11 tools, was close to half of the tool list.
/// The server validates the type on each call and suggests the closest name on
/// a miss; the capabilities tool lists the full set.
fn resource_type_schema(release: FHIRRelease) -> serde_json::Value {
    json!({
        "type": "string",
        "description": format!(
            "FHIR resource type, e.g. Patient or Observation (case-sensitive). \
             The '{}' tool lists every type this project supports.",
            RestTool::Capabilities.name(release)
        ),
    })
}

fn generate_search_schema(release: FHIRRelease) -> Tool {
    let input_schema = json!({
      "type": "object",
      "properties": {
        "resourceType": resource_type_schema(release),
        "search_parameters": {
          "type": "object",
          "description": format!(
            "Search parameters keyed by name, as in a FHIR query string; the '{}' tool lists \
             the names for a resource type. Values use FHIR search syntax: tokens as system|code, \
             dates, numbers and quantities with a prefix (ge2024-01-01, gt5), references as \
             Type/id. A comma between values matches any of them (OR); an array repeats the \
             parameter so every value must match (AND), e.g. \
             {{\"date\": [\"ge2024-01-01\", \"lt2025-01-01\"]}}. Modifiers go on the name \
             (name:exact, subject:Patient, identifier:missing) and chains use dots \
             (subject.name). Result parameters: _count and _offset to page; _sort (-name for \
             descending); _include and _revinclude (Observation:subject); _elements (comma-separated \
             element names) or _summary=true to shrink each resource; _total=accurate or estimate.",
            RestTool::GetSearchParameters.name(release)),
          "additionalProperties": {
            "oneOf": [
              { "type": "string" },
              { "type": "array", "items": { "type": "string" } },
            ],
          },
        },
      },
      "required": ["resourceType"]
    });

    Tool {
        annotations: Some(ToolAnnotations::read_only()),
        description: Some("Tool for FHIR Resource Search across supported types".to_string()),

        input_schema,
        meta: None,
        name: RestTool::Search.name(release),
        output_schema: Some(haste_sd_to_json_schema::bundle_of_resource(&json!({
            "type": "object"
        }))),
        title: Some("Search FHIR Resources".to_string()),
    }
}

fn generate_get_search_parameters_tool(release: FHIRRelease) -> Tool {
    let input_schema = json!({
      "type": "object",
      "properties": {
        "resourceType": resource_type_schema(release),
      },
      "required": ["resourceType"]
    });

    Tool {
        annotations: Some(ToolAnnotations::read_only()),
        description: Some(
            "Tool to get available search parameters for a given FHIR Resource Type".to_string(),
        ),

        input_schema,
        meta: None,
        name: RestTool::GetSearchParameters.name(release),
        output_schema: Some(json!({
            "type": "object",
            "description": "JSON Schema describing the available search parameters for the specified FHIR Resource Type",
        })),
        title: Some("Search Parameters for a Resource Type".to_string()),
    }
}

fn generate_get_resource_schema_tool(release: FHIRRelease) -> Tool {
    let input_schema = json!({
      "type": "object",
      "properties": {
        "resourceType": resource_type_schema(release),
      },
      "required": ["resourceType"]
    });

    Tool {
        annotations: Some(ToolAnnotations::read_only()),
        description: Some(
            "Tool to get the exact JSON Schema (Draft 2020-12) for a given FHIR Resource Type. \
             Use this to see the full field structure before creating or updating a resource, \
             or to interpret the shape of a resource returned by another tool."
                .to_string(),
        ),

        input_schema,
        meta: None,
        name: RestTool::GetResourceSchema.name(release),
        output_schema: Some(json!({
            "type": "object",
            "description": "JSON Schema describing the structure of the specified FHIR Resource Type",
        })),
        title: Some("JSON Schema for a Resource Type".to_string()),
    }
}

fn generate_read_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::read_only()),
        description: Some(
            "Read a specific FHIR resource by its resource type and logical ID".to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "resourceType": resource_type_schema(release),
                "id": {
                    "type": "string",
                    "description": "The logical ID of the resource to read",
                },
            },
            "required": ["resourceType", "id"]
        }),
        meta: None,
        name: RestTool::Read.name(release),
        output_schema: Some(json!({
            "type": "object",
            "description": format!(
                "The requested FHIR resource. Shape depends on the resourceType - use the '{}' tool to get its exact schema.",
                RestTool::GetResourceSchema.name(release)
            ),
        })),
        title: Some("Read FHIR Resource".to_string()),
    }
}

fn generate_vread_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::read_only()),
        description: Some(
            "Read a specific version of a FHIR resource by resource type, logical ID, and version ID"
                .to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "resourceType": resource_type_schema(release),
                "id": {
                    "type": "string",
                    "description": "The logical ID of the resource",
                },
                "versionId": {
                    "type": "string",
                    "description": "The version ID to read",
                },
            },
            "required": ["resourceType", "id", "versionId"]
        }),
        meta: None,
        name: RestTool::VRead.name(release),
        output_schema: Some(json!({
            "type": "object",
            "description": format!(
                "The requested version of the FHIR resource. Shape depends on the resourceType - use the '{}' tool to get its exact schema.",
                RestTool::GetResourceSchema.name(release)
            ),
        })),
        title: Some("Version Read FHIR Resource".to_string()),
    }
}

fn generate_create_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::write(false, false)),
        description: Some(
            "Create a new FHIR resource. Provide the resourceType and the full resource body."
                .to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "resourceType": resource_type_schema(release),
                "resource": {
                    "type": "object",
                    "description": "The FHIR resource to create. Must include resourceType field matching the resourceType parameter.",
                },
            },
            "required": ["resourceType", "resource"]
        }),
        meta: None,
        name: RestTool::Create.name(release),
        output_schema: Some(json!({
            "type": "object",
            "description": format!(
                "The created FHIR resource with server-assigned ID. Shape depends on the resourceType - use the '{}' tool to get its exact schema.",
                RestTool::GetResourceSchema.name(release)
            ),
        })),
        title: Some("Create FHIR Resource".to_string()),
    }
}

fn generate_update_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::write(true, true)),
        description: Some(
            "Update an existing FHIR resource by its resource type and logical ID. Replaces the entire resource."
                .to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "resourceType": resource_type_schema(release),
                "id": {
                    "type": "string",
                    "description": "The logical ID of the resource to update",
                },
                "resource": {
                    "type": "object",
                    "description": "The complete FHIR resource to replace the existing one. Must include resourceType and id fields.",
                },
            },
            "required": ["resourceType", "id", "resource"]
        }),
        meta: None,
        name: RestTool::Update.name(release),
        output_schema: Some(json!({
            "type": "object",
            "description": format!(
                "The updated FHIR resource. Shape depends on the resourceType - use the '{}' tool to get its exact schema.",
                RestTool::GetResourceSchema.name(release)
            ),
        })),
        title: Some("Update FHIR Resource".to_string()),
    }
}

fn generate_patch_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::write(true, false)),
        description: Some(
            "Partially update a FHIR resource using JSON Patch (RFC 6902). Provide an array of patch operations."
                .to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "resourceType": resource_type_schema(release),
                "id": {
                    "type": "string",
                    "description": "The logical ID of the resource to patch",
                },
                "patches": {
                    "type": "array",
                    "description": "JSON Patch (RFC 6902) operations array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "op": {
                                "type": "string",
                                "enum": ["add", "remove", "replace", "move", "copy", "test"],
                            },
                            "path": {
                                "type": "string",
                                "description": "JSON Pointer (RFC 6901) path to the target location",
                            },
                            "value": {
                                "description": "The value to apply (required for add, replace, test)",
                            },
                            "from": {
                                "type": "string",
                                "description": "Source path for move/copy operations",
                            },
                        },
                        "required": ["op", "path"],
                    },
                },
            },
            "required": ["resourceType", "id", "patches"]
        }),
        meta: None,
        name: RestTool::Patch.name(release),
        output_schema: Some(json!({
            "type": "object",
            "description": format!(
                "The patched FHIR resource. Shape depends on the resourceType - use the '{}' tool to get its exact schema.",
                RestTool::GetResourceSchema.name(release)
            ),
        })),
        title: Some("Patch FHIR Resource".to_string()),
    }
}

fn generate_delete_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::write(true, true)),
        description: Some("Delete a FHIR resource by its resource type and logical ID".to_string()),

        input_schema: json!({
            "type": "object",
            "properties": {
                "resourceType": resource_type_schema(release),
                "id": {
                    "type": "string",
                    "description": "The logical ID of the resource to delete",
                },
            },
            "required": ["resourceType", "id"]
        }),
        meta: None,
        name: RestTool::Delete.name(release),
        output_schema: Some(json!({
            "type": "object",
            "properties": {
                "success": { "type": "boolean" },
                "message": { "type": "string" },
            },
        })),
        title: Some("Delete FHIR Resource".to_string()),
    }
}

fn generate_history_instance_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::read_only()),
        description: Some(
            "Retrieve the version history for a specific FHIR resource instance".to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "resourceType": resource_type_schema(release),
                "id": {
                    "type": "string",
                    "description": "The logical ID of the resource",
                },
                "_count": {
                    "type": "string",
                    "description": "Maximum number of history entries to return",
                },
                "_since": {
                    "type": "string",
                    "description": "Only include history entries after this instant (ISO 8601)",
                },
            },
            "required": ["resourceType", "id"]
        }),
        meta: None,
        name: RestTool::HistoryInstance.name(release),
        output_schema: Some(haste_sd_to_json_schema::bundle_of_resource(&json!({
            "type": "object"
        }))),
        title: Some("Instance History".to_string()),
    }
}

fn generate_history_type_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::read_only()),
        description: Some(
            "Retrieve the version history for all resources of a given type".to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "resourceType": resource_type_schema(release),
                "_count": {
                    "type": "string",
                    "description": "Maximum number of history entries to return",
                },
                "_since": {
                    "type": "string",
                    "description": "Only include history entries after this instant (ISO 8601)",
                },
            },
            "required": ["resourceType"]
        }),
        meta: None,
        name: RestTool::HistoryType.name(release),
        output_schema: Some(haste_sd_to_json_schema::bundle_of_resource(&json!({
            "type": "object"
        }))),
        title: Some("Type History".to_string()),
    }
}

fn generate_capabilities_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::read_only()),
        description: Some(
            "Retrieve the server's CapabilityStatement describing supported resources, operations, and search parameters"
                .to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {},
        }),
        meta: None,
        name: RestTool::Capabilities.name(release),
        output_schema: Some(json!({
            "type": "object",
            "description": "FHIR CapabilityStatement resource describing server capabilities",
        })),
        title: Some("Server Capabilities".to_string()),
    }
}

/// Schema for a transaction or batch Bundle sent to the server.
///
/// Written out here rather than as a `$ref` to the `/schemas/fhir/Bundle`
/// endpoint: MCP clients must not fetch a `$ref` that resolves to a network URI,
/// and should reject a schema they cannot resolve.
fn request_bundle_schema(
    release: FHIRRelease,
    bundle_type: &str,
    description: &str,
) -> serde_json::Value {
    json!({
        "type": "object",
        "description": description,
        "properties": {
            "resourceType": { "const": "Bundle" },
            "type": { "const": bundle_type },
            "entry": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "fullUrl": {
                            "type": "string",
                            "description": "Identifies the entry, so other entries can reference a resource created in this Bundle (for example 'urn:uuid:...').",
                        },
                        "resource": {
                            "type": "object",
                            "description": format!(
                                "The FHIR resource to create or update. Use the '{}' tool to get its exact schema.",
                                RestTool::GetResourceSchema.name(release)
                            ),
                        },
                        "request": {
                            "type": "object",
                            "properties": {
                                "method": {
                                    "enum": ["GET", "HEAD", "POST", "PUT", "DELETE", "PATCH"],
                                },
                                "url": {
                                    "type": "string",
                                    "description": "URL relative to the FHIR base, such as 'Patient', 'Patient/123' or 'Observation?subject=Patient/123'.",
                                },
                                "ifNoneExist": {
                                    "type": "string",
                                    "description": "Search query for a conditional create, such as 'identifier=http://example.org|123'.",
                                },
                                "ifMatch": {
                                    "type": "string",
                                    "description": "ETag the resource must have for the update or delete to proceed, such as 'W/\"3\"'.",
                                },
                            },
                            "required": ["method", "url"],
                        },
                    },
                    "required": ["request"],
                },
            },
        },
        "required": ["resourceType", "type"],
    })
}

/// Schema for the transaction-response or batch-response Bundle the server
/// returns: one entry per request entry, in the same order.
fn response_bundle_schema(bundle_type: &str, description: &str) -> serde_json::Value {
    json!({
        "type": "object",
        "description": description,
        "properties": {
            "resourceType": { "const": "Bundle" },
            "type": { "const": bundle_type },
            "entry": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "resource": { "type": "object" },
                        "response": {
                            "type": "object",
                            "properties": {
                                "status": { "type": "string" },
                                "location": { "type": "string" },
                                "etag": { "type": "string" },
                                "lastModified": { "type": "string" },
                                "outcome": {
                                    "type": "object",
                                    "description": "OperationOutcome describing why this entry failed.",
                                },
                            },
                        },
                    },
                },
            },
        },
        "required": ["resourceType", "type"],
    })
}

fn generate_transaction_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::write(true, false)),
        description: Some(
            "Execute a FHIR transaction Bundle. All entries are processed atomically — if any entry fails, the entire transaction is rolled back."
                .to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "bundle": request_bundle_schema(
                    release,
                    "transaction",
                    "A FHIR Bundle with type 'transaction'. Each entry must have a request element with method and url.",
                ),
            },
            "required": ["bundle"]
        }),
        meta: None,
        name: RestTool::Transaction.name(release),
        output_schema: Some(response_bundle_schema(
            "transaction-response",
            "Transaction response Bundle with one entry per request, containing status and resource outcomes.",
        )),
        title: Some("FHIR Transaction".to_string()),
    }
}

fn generate_batch_tool(release: FHIRRelease) -> Tool {
    Tool {
        annotations: Some(ToolAnnotations::write(true, false)),
        description: Some(
            "Execute a FHIR batch Bundle. Each entry is processed independently — failures in one entry do not affect others."
                .to_string(),
        ),

        input_schema: json!({
            "type": "object",
            "properties": {
                "bundle": request_bundle_schema(
                    release,
                    "batch",
                    "A FHIR Bundle with type 'batch'. Each entry must have a request element with method and url.",
                ),
            },
            "required": ["bundle"]
        }),
        meta: None,
        name: RestTool::Batch.name(release),
        output_schema: Some(response_bundle_schema(
            "batch-response",
            "Batch response Bundle with one entry per request, containing individual status codes and outcomes.",
        )),
        title: Some("FHIR Batch".to_string()),
    }
}

/// Permission a static tool requires, used to decide whether to advertise it.
///
/// Tools that are not tied to one permission (schema lookups, capability
/// statement, bundles) are always listed: they either describe the server
/// rather than touch data, or -- in the case of bundles -- carry requests whose
/// individual entries are scope-checked as they are processed.
fn static_tool_permission(
    release: FHIRRelease,
    tool_name: &str,
) -> Option<SmartResourceScopePermission> {
    match RestTool::parse(release, tool_name)? {
        RestTool::Search | RestTool::HistoryInstance | RestTool::HistoryType => {
            Some(SmartResourceScopePermission::Search)
        }
        RestTool::Read | RestTool::VRead => Some(SmartResourceScopePermission::Read),
        RestTool::Create => Some(SmartResourceScopePermission::Create),
        RestTool::Update | RestTool::Patch => Some(SmartResourceScopePermission::Update),
        RestTool::Delete => Some(SmartResourceScopePermission::Delete),
        _ => None,
    }
}

/// Drop tools the caller's SMART scopes could never permit.
fn filter_by_scopes(release: FHIRRelease, tools: Vec<Tool>, scopes: &Scopes) -> Vec<Tool> {
    tools
        .into_iter()
        .filter(|tool| match static_tool_permission(release, &tool.name) {
            Some(permission) => allows_any(scopes, &permission),
            None => true,
        })
        .collect()
}

pub async fn list_tools<
    Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError> + 'static,
>(
    ctx: Arc<ServerCTX<Client>>,
    _request: &ListToolsRequest,
) -> Result<ListToolsResult, MCPError<serde_json::Value>> {
    let scopes = &ctx.user.claims.scope;
    let release = ctx.fhir_version.release();

    let static_tools = vec![
        generate_search_schema(release),
        generate_get_search_parameters_tool(release),
        generate_get_resource_schema_tool(release),
        generate_read_tool(release),
        generate_vread_tool(release),
        generate_create_tool(release),
        generate_update_tool(release),
        generate_patch_tool(release),
        generate_delete_tool(release),
        generate_history_instance_tool(release),
        generate_history_type_tool(release),
        generate_capabilities_tool(release),
        generate_transaction_tool(release),
        generate_batch_tool(release),
    ];

    let mut tools = filter_by_scopes(release, static_tools, scopes);

    // Every operation the caller can invoke -- the server's built-in ones and any
    // the project has defined -- is advertised as its own tool.
    let operations = discover_operations(ctx.clone()).await?;
    tools.extend(
        operations
            .iter()
            .filter(|operation| allows_operation(scopes, operation))
            .map(operation_to_tool),
    );

    Ok(ListToolsResult {
        tools,
        meta: None,
        next_cursor: None,
    })
}

#[cfg(test)]
mod rest_tool_tests {
    use super::*;

    #[test]
    fn a_tool_is_named_for_the_projects_release() {
        assert_eq!(RestTool::Search.name(FHIRRelease::R4), "fhir_r4_search");
        assert_eq!(
            RestTool::parse(FHIRRelease::R4, "fhir_r4_history_instance"),
            Some(RestTool::HistoryInstance)
        );
        assert_eq!(RestTool::parse(FHIRRelease::R5, "fhir_r4_search"), None);
        assert_eq!(RestTool::parse(FHIRRelease::R4, "fhir_op_everything"), None);
        for release in FHIRRelease::ALL {
            for tool in RestTool::ALL {
                assert_eq!(RestTool::parse(*release, &tool.name(*release)), Some(tool));
            }
        }
    }
}

//! The FHIR data model.
//!
//! The modules at the root are the same in every FHIR version: the data
//! types every version defines the same way ([`shared`]), the date and time
//! primitives ([`datetime`]), downcasts of reflected values ([`conversion`])
//! and, behind features, the Postgres encodings (`sqlx`) and the proptest
//! strategies (`strategies`). [`r4`] holds the rest of the generated R4 model,
//! and re-exports the shared types. `r5` holds R5's, compiled with the `r5`
//! feature: a release after the oldest is built only when asked for.
//!
//! Code that serves every version reads a resource through its [`FHIRRelease`]:
//! [`FHIRRelease::parse`] reads JSON as the release's resource of an
//! [`AnyResourceType`]. It names [`Resource`] by its path here and the issue
//! codes as [`terminology::IssueType`], which name no version: a resource of
//! any release, and the issue codes of every release. A shared data type is
//! under [`types`], and what it reads of a resource every release defines,
//! such as a `SearchParameter`, is a view under [`views`]. A resource every
//! release defines alike (Haste Health's own, and `Binary`) is one struct, a
//! [`VersionAgnosticResource`]: [`Resource::as_version_agnostic`] reads one
//! out of a resource of any release, and [`FHIRRelease::resource`] puts one
//! in.

mod bundle;
pub mod conversion;
pub mod datetime;
mod parameters;
pub mod r4;
#[cfg(feature = "r5")]
pub mod r5;
mod release;
pub mod shared;
mod version_agnostic_resource;
pub mod views;

pub use bundle::{Bundle, BundleEntry, BundleEntryResponse, BundleLink, BundleSignature};
pub use parameters::{ParameterValue, Parameters, ParametersParameter};
pub use release::{PerRelease, Resource};
pub use shared::generated::FHIRRelease;
pub use shared::generated::resources::{AnyResourceType, ResourceTypeError};
/// `BoundCode`, `ValueSetDef` and the value sets every release shares. A
/// release's own value sets are under its module (`r4::generated::terminology`).
pub use shared::generated::terminology;
/// The data types every release shares: the primitives, and complex types
/// such as `Coding`, `Reference` and `Meta`. A release's own data types are
/// under its module (`r4::generated::types`).
pub use shared::generated::types;
pub use version_agnostic_resource::VersionAgnosticResource;
#[cfg(feature = "sqlx")]
pub mod sqlx;
#[cfg(any(test, feature = "testing"))]
pub mod strategies;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        r4::{
            datetime::Date,
            generated::{
                resources::{
                    ClientApplication, ObservationEffectiveTypeChoice, Practitioner, Resource,
                },
                types::{FHIRDateTime, Period},
            },
        },
        terminology::BoundCode,
    };
    use haste_reflect::MetaValue;
    use r4::generated::{resources::Patient, types::Address};

    #[test]
    fn test_enum_with_extension() {
        let mut term_ =
            crate::terminology::BoundCode::<crate::terminology::AdministrativeGender>::new(
                crate::terminology::AdministrativeGender::male()
                    .as_str()
                    .unwrap(),
            )
            .unwrap();

        let e = term_.element_mut();
        *e = r4::generated::types::Element {
            id: Some("test".to_string()),
            ..r4::generated::types::Element::default()
        };

        assert_eq!(term_.fhir_type(), "code");
        let k = term_
            .get_field("value")
            .unwrap()
            .as_any()
            .downcast_ref::<String>()
            .unwrap();
        assert_eq!(k, &"male");
    }

    #[test]
    fn enum_resource_type_variant() {
        let resource = serde_json::from_str::<Resource>(
            r#"{
            "resourceType": "Patient",
            "address": [
                {
                    "use": "home",
                    "line": ["123 Main St"],
                    "_line": [{"id": "hello-world"}],
                    "city": "Anytown",
                    "_city": {
                        "id": "city-id"
                    },
                    "state": "CA",
                    "postalCode": "12345"
                }]
            }"#,
        );

        assert!(matches!(resource, Ok(Resource::Patient(Patient { .. }))));

        let resource = serde_json::from_str::<Resource>(
            r#"{
  "resourceType": "Practitioner",
  "id": "example",
  "text": {
    "status": "generated",
    "div": "<div xmlns=\"http://www.w3.org/1999/xhtml\">\n      <p>Dr Adam Careful is a Referring Practitioner for Acme Hospital from 1-Jan 2012 to 31-Mar\n        2012</p>\n    </div>"
  },
  "identifier": [
    {
      "system": "http://www.acme.org/practitioners",
      "value": "23"
    }
  ],
  "active": true,
  "name": [
    {
      "family": "Careful",
      "given": [
        "Adam"
      ],
      "prefix": [
        "Dr"
      ]
    }
  ],
  "address": [
    {
      "use": "home",
      "line": [
        "534 Erewhon St"
      ],
      "city": "PleasantVille",
      "state": "Vic",
      "postalCode": "3999"
    }
  ],
  "qualification": [
    {
      "identifier": [
        {
          "system": "http://example.org/UniversityIdentifier",
          "value": "12345"
        }
      ],
      "code": {
        "coding": [
          {
            "system": "http://terminology.hl7.org/CodeSystem/v2-0360/2.7",
            "code": "BS",
            "display": "Bachelor of Science"
          }
        ],
        "text": "Bachelor of Science"
      },
      "period": {
        "start": "1995"
      },
      "issuer": {
        "display": "Example University"
      }
    }
  ]
}"#,
        );

        assert!(matches!(
            resource,
            Ok(Resource::Practitioner(Practitioner { .. }))
        ));

        assert_eq!(
            "{\"resourceType\":\"Practitioner\",\"id\":\"example\",\"text\":{\"status\":\"generated\",\"div\":\"<div xmlns=\\\"http://www.w3.org/1999/xhtml\\\">\\n      <p>Dr Adam Careful is a Referring Practitioner for Acme Hospital from 1-Jan 2012 to 31-Mar\\n        2012</p>\\n    </div>\"},\"identifier\":[{\"system\":\"http://www.acme.org/practitioners\",\"value\":\"23\"}],\"active\":true,\"name\":[{\"family\":\"Careful\",\"given\":[\"Adam\"],\"prefix\":[\"Dr\"]}],\"address\":[{\"use\":\"home\",\"line\":[\"534 Erewhon St\"],\"city\":\"PleasantVille\",\"state\":\"Vic\",\"postalCode\":\"3999\"}],\"qualification\":[{\"identifier\":[{\"system\":\"http://example.org/UniversityIdentifier\",\"value\":\"12345\"}],\"code\":{\"coding\":[{\"system\":\"http://terminology.hl7.org/CodeSystem/v2-0360/2.7\",\"code\":\"BS\",\"display\":\"Bachelor of Science\"}],\"text\":\"Bachelor of Science\"},\"period\":{\"start\":\"1995\"},\"issuer\":{\"display\":\"Example University\"}}]}",
            serde_json::to_string(resource.as_ref().unwrap()).unwrap(),
        );
    }

    #[test]
    fn test_valid_address_with_extensions() {
        let address_string = r#"
        {
            "use": "home",
            "line": ["123 Main St"],
            "_line": [{"id": "hello-world"}],
            "city": "Anytown",
            "_city": {
                "id": "city-id"
            },
            "state": "CA",
            "postalCode": "12345"
        }
        "#;
        let address: Address = serde_json::from_str::<Address>(address_string).unwrap();

        let address_use = address.use_.unwrap().as_str();
        assert_eq!(address_use.unwrap(), "home");
        assert_eq!(
            address.line.as_ref().unwrap()[0].value.as_ref().unwrap(),
            &"123 Main St".to_string()
        );
        assert_eq!(
            address.line.as_ref().unwrap()[0].id.as_ref().unwrap(),
            &"hello-world".to_string()
        );
        assert_eq!(
            address.city.as_ref().unwrap().value.as_ref().unwrap(),
            &"Anytown".to_string()
        );
        assert_eq!(address.state.unwrap().value.as_ref().unwrap(), "CA");
        assert_eq!(
            address.postalCode.unwrap().value.unwrap(),
            "12345".to_string()
        );
        assert_eq!(
            address.city.as_ref().unwrap().id.as_ref().unwrap(),
            &"city-id".to_string()
        );
    }

    #[test]
    fn test_invalid_address_with_extensions() {
        let address_string = r#"
        {
            "line": ["123 Main St"],
            "_line": {"id": "hello-world"}
        }
        "#;
        let address = serde_json::from_str::<Address>(address_string);
        assert!(address.is_err());

        let address_string = r#"
        {
            "city": "Anytown",
            "_city": 5
        }
        "#;
        let address = serde_json::from_str::<Address>(address_string);
        assert!(address.is_err());
    }

    #[test]
    fn test_invalid_fields() {
        let address_string = r#"
        {
            "line": ["123 Main St"],
            "_line": [{"id": "hello-world"}],
            "bad_field": "This should not be here"
        }
        "#;

        let address = serde_json::from_str::<Address>(address_string);

        assert!(address.is_err());
    }

    #[test]
    fn test_serialization_bundle() {
        let bundle_string = r#"
        {
  "resourceType": "Bundle",
  "id": "bundle-example",
  "meta": {
    "lastUpdated": "2014-08-18T01:43:30Z"
  },
  "type": "searchset",
  "total": 3,
  "link": [
    {
      "relation": "self",
      "url": "https://example.com/base/MedicationRequest?patient=347&_include=MedicationRequest.medication&_count=2"
    },
    {
      "relation": "next",
      "url": "https://example.com/base/MedicationRequest?patient=347&searchId=ff15fd40-ff71-4b48-b366-09c706bed9d0&page=2"
    }
  ],
  "entry": [
    {
      "fullUrl": "https://example.com/base/MedicationRequest/3123",
      "resource": {
        "resourceType": "MedicationRequest",
        "id": "3123",
        "text": {
          "status": "generated",
          "div": "<div xmlns=\"http://www.w3.org/1999/xhtml\"><p><b>Generated Narrative with Details</b></p><p><b>id</b>: 3123</p><p><b>status</b>: unknown</p><p><b>intent</b>: order</p><p><b>medication</b>: <a>Medication/example</a></p><p><b>subject</b>: <a>Patient/347</a></p></div>"
        },
        "status": "unknown",
        "intent": "order",
        "medicationReference": {
          "reference": "Medication/example"
        },
        "subject": {
          "reference": "Patient/347"
        }
      },
      "search": {
        "mode": "match",
        "score": 1
      }
    },
    {
      "fullUrl": "https://example.com/base/Medication/example",
      "resource": {
        "resourceType": "Medication",
        "id": "example",
        "text": {
          "status": "generated",
          "div": "<div xmlns=\"http://www.w3.org/1999/xhtml\"><p><b>Generated Narrative with Details</b></p><p><b>id</b>: example</p></div>"
        }
      },
      "search": {
        "mode": "include"
      }
    }
  ]
}
        "#;

        let bundle =
            serde_json::from_str::<r4::generated::resources::Bundle>(bundle_string).unwrap();

        assert!(matches!(
            bundle.entry.as_ref().unwrap()[0]
                .resource
                .as_ref()
                .unwrap()
                .fhir_type(),
            "MedicationRequest"
        ));
    }

    #[test]
    fn test_patient_resource() {
        let patient_string = r#"
        {
            "resourceType": "Patient",
            "address": [
                {
                    "use": "home",
                    "line": ["123 Main St"],
                    "_line": [{"id": "hello-world"}],
                    "city": "Anytown",
                    "_city": {
                        "id": "city-id"
                    },
                    "state": "CA",
                    "postalCode": "12345"
                },
                {
                    "use": "home",
                    "line": ["123 Main St"],
                    "_line": [{"id": "hello-world"}],
                    "city": "Anytown",
                    "_city": {
                        "id": "city-id"
                    },
                    "state": "CA",
                    "postalCode": "12345"
                },
                {
                    "use": "home",
                    "line": ["123 Main St"],
                    "_line": [{"id": "hello-world"}],
                    "city": "Anytown",
                    "_city": {
                        "id": "city-id"
                    },
                    "state": "CA",
                    "postalCode": "12345"
                },
                {
                    "use": "home",
                    "line": ["123 Main St"],
                    "_line": [{"id": "hello-world"}],
                    "city": "Anytown",
                    "_city": {
                        "id": "city-id"
                    },
                    "state": "CA",
                    "postalCode": "12345"
                },
                {
                    "use": "home",
                    "line": ["123 Main St"],
                    "_line": [{"id": "hello-world"}],
                    "city": "Anytown",
                    "_city": {
                        "id": "city-id"
                    },
                    "state": "CA",
                    "postalCode": "12345"
                }

            ]
        }
        "#
        .trim();

        let patient = serde_json::from_str::<Patient>(patient_string);

        assert!(matches!(patient, Ok(Patient { .. })));
        assert_eq!(patient.as_ref().unwrap().address.as_ref().unwrap().len(), 5);

        assert_eq!(
            patient.as_ref().unwrap().address.as_ref().unwrap()[0]
                .city
                .as_ref()
                .unwrap()
                .value
                .as_ref()
                .unwrap(),
            "Anytown"
        );

        let k = "{\"resourceType\":\"Patient\",\"address\":[{\"use\":\"home\",\"_line\":[{\"id\":\"hello-world\"}],\"line\":[\"123 Main St\"],\"city\":\"Anytown\",\"_city\":{\"id\":\"city-id\"},\"state\":\"CA\",\"postalCode\":\"12345\"},{\"use\":\"home\",\"_line\":[{\"id\":\"hello-world\"}],\"line\":[\"123 Main St\"],\"city\":\"Anytown\",\"_city\":{\"id\":\"city-id\"},\"state\":\"CA\",\"postalCode\":\"12345\"},{\"use\":\"home\",\"_line\":[{\"id\":\"hello-world\"}],\"line\":[\"123 Main St\"],\"city\":\"Anytown\",\"_city\":{\"id\":\"city-id\"},\"state\":\"CA\",\"postalCode\":\"12345\"},{\"use\":\"home\",\"_line\":[{\"id\":\"hello-world\"}],\"line\":[\"123 Main St\"],\"city\":\"Anytown\",\"_city\":{\"id\":\"city-id\"},\"state\":\"CA\",\"postalCode\":\"12345\"},{\"use\":\"home\",\"_line\":[{\"id\":\"hello-world\"}],\"line\":[\"123 Main St\"],\"city\":\"Anytown\",\"_city\":{\"id\":\"city-id\"},\"state\":\"CA\",\"postalCode\":\"12345\"}]}";

        assert_eq!(k, serde_json::to_string(patient.as_ref().unwrap()).unwrap());

        let patient2 = serde_json::from_str::<Patient>(k).unwrap();
        assert_eq!(serde_json::to_string(&patient2).unwrap(), k);
    }

    #[test]
    fn null_extension_many() {
        let patient_string = r#"
        {
            "resourceType": "Patient",
            "name": [
                {
                    "family": "Doe",
                    "given": ["John", "A."],
                    "_given": [null, {"id": "given-2"}],
                    "prefix": ["Mr."]
                }
            ]
        }"#;

        let patient = serde_json::from_str::<Patient>(patient_string).unwrap();

        assert_eq!(
            patient.name.as_ref().unwrap()[0].given.as_ref().unwrap()[0]
                .value
                .as_ref()
                .unwrap(),
            "John"
        );

        assert!(
            patient.name.as_ref().unwrap()[0].given.as_ref().unwrap()[0]
                .id
                .is_none()
        );

        assert_eq!(
            patient.name.as_ref().unwrap()[0].given.as_ref().unwrap()[1]
                .id
                .as_ref()
                .unwrap(),
            "given-2",
        );

        assert_eq!(
            serde_json::to_string(&patient).unwrap(),
            "{\"resourceType\":\"Patient\",\"name\":[{\"family\":\"Doe\",\"_given\":[null,{\"id\":\"given-2\"}],\"given\":[\"John\",\"A.\"],\"prefix\":[\"Mr.\"]}]}"
        );
    }

    #[test]
    fn test_with_nulls_array_primitives() {
        let patient_string = r#"{
        "resourceType": "Patient",
        "name": [
          {
            "family": "Doe",
            "_given": [
              null,
              {
                "id": "given-2"
              }
            ],
            "given": [
              "John",
              null
            ],
            "prefix": [
              "Mr."
            ]
          }
        ]}"#;

        let patient = serde_json::from_str::<Patient>(patient_string).unwrap();
        assert_eq!(
            serde_json::to_string(&patient).unwrap(),
            "{\"resourceType\":\"Patient\",\"name\":[{\"family\":\"Doe\",\"_given\":[null,{\"id\":\"given-2\"}],\"given\":[\"John\",null],\"prefix\":[\"Mr.\"]}]}"
        );
    }

    #[test]
    fn test_serde_terminology() {
        use crate::terminology::AdministrativeGender;

        let admin_gender = serde_json::from_str::<BoundCode<AdministrativeGender>>("\"male\"");

        assert_eq!(admin_gender.unwrap(), AdministrativeGender::male());
    }

    #[test]
    fn test_serde_primitve() {
        use crate::r4::generated::types::{
            FHIRBoolean, FHIRDate, FHIRDecimal, FHIRInteger, FHIRPositiveInt, FHIRString,
        };

        let date = serde_json::from_str::<FHIRDate>("\"2020-01-01\"");

        assert!(matches!(
            date,
            Ok(FHIRDate {
                value: Some(Date::YearMonthDay(2020, 1, 1)),
                id: None,
                extension: None
            })
        ));

        let date = serde_json::from_str::<FHIRDate>("\"bad\"");

        assert!(date.is_err());

        let fhir_string = serde_json::from_str::<FHIRString>("\"hello\"");

        assert!(matches!(
            fhir_string,
            Ok(FHIRString {
                value: Some(_),
                id: None,
                extension: None
            })
        ));

        let fhir_boolean = serde_json::from_str::<FHIRBoolean>("true");

        assert!(matches!(
            fhir_boolean,
            Ok(FHIRBoolean {
                value: Some(true),
                id: None,
                extension: None
            })
        ));

        let fhir_boolean = serde_json::from_str::<FHIRBoolean>("false");

        assert!(matches!(
            fhir_boolean,
            Ok(FHIRBoolean {
                value: Some(false),
                id: None,
                extension: None
            })
        ));

        let fhir_integer = serde_json::from_str::<FHIRInteger>("42");
        assert!(matches!(
            fhir_integer,
            Ok(FHIRInteger {
                value: Some(42),
                id: None,
                extension: None
            })
        ));

        let fhir_positive_int = serde_json::from_str::<FHIRPositiveInt>("42");

        assert!(matches!(
            fhir_positive_int,
            Ok(FHIRPositiveInt {
                value: Some(42),
                id: None,
                extension: None
            })
        ));

        let invalid_fhir_positive_int = serde_json::from_str::<FHIRPositiveInt>("42.5");
        assert!(invalid_fhir_positive_int.is_err());

        let invalid_positive_int = serde_json::from_str::<FHIRPositiveInt>("-1");
        assert!(invalid_positive_int.is_err());

        let fhir_decimal = serde_json::from_str::<FHIRDecimal>("12.345");
        assert!(matches!(
            fhir_decimal,
            Ok(FHIRDecimal {
                value: Some(value),
                id: None,
                extension: None
            }) if (value - 12.345).abs() < 1e-10
        ));
    }

    #[test]
    fn test_cardinality() {
        let client_application_string = r#"{
        "id": "cli",
        "resourceType": "ClientApplication",
        "name": "CLI",
        "grantType": ["authorization_code"],
        "responseTypes": "token",
        "secret": "testing",
        "redirectUri": [
          "http://localhost:8080/1",
          "http://localhost:8080/2",
          "http://localhost:8080/3",
          "http://localhost:8080/4",
          "http://localhost:8080/5"],
        "scope": "openid system/*.*"
      }"#;

        let client_app = serde_json::from_str::<ClientApplication>(client_application_string);

        assert!(client_app.is_ok());

        let client_application_string = r#"{
        "id": "cli",
        "resourceType": "ClientApplication",
        "name": "CLI",
        "grantType": ["authorization_code"],
        "responseTypes": "token",
        "secret": "testing",
        "redirectUri": [
          "http://localhost:8080/1",
          "http://localhost:8080/2",
          "http://localhost:8080/3",
          "http://localhost:8080/4",
          "http://localhost:8080/5",
          "http://localhost:8080/6"],
        "scope": "openid system/*.*"
      }"#;

        let client_app = serde_json::from_str::<ClientApplication>(client_application_string);

        assert!(client_app.is_err());
    }

    #[test]
    fn test_empty_vec() {
        let patient = r#"{
            "resourceType": "Patient",
            "name": []
        }"#;

        let patient =
            serde_json::from_str::<Patient>(patient).expect("failed to deserialize patient");

        assert!(patient.name.is_none());
    }

    #[test]
    fn test_empty_fields() {
        let patient = r#"{
            "id": "",
            "resourceType": "Patient",
            "name": [{"family": "", "given": [""], "prefix": [""]}]
        }"#;
        let patient = serde_json::from_str::<Patient>(patient).unwrap();

        assert!(patient.name.is_none());

        let patient = r#"{
            "id": "",
            "resourceType": "Patient",
            "name": [{"family": "test", "given": [""], "prefix": [""]}]
        }"#;
        let patient = serde_json::from_str::<Patient>(patient).unwrap();
        let name = patient.name.unwrap()[0].clone();

        assert_eq!(
            name.family
                .as_ref()
                .and_then(|s| s.value.as_ref())
                .map(std::string::String::as_str),
            Some("test")
        );
        assert!(name.given.is_none());
        assert!(name.prefix.is_none());

        let patient = r#"{
            "id": "",
            "resourceType": "Patient",
            "name": [{"family": "", "given": [""], "prefix": ["mr"]}]
        }"#;
        let patient = serde_json::from_str::<Patient>(patient).unwrap();
        let name = patient.name.unwrap()[0].clone();

        assert_eq!(name.prefix.clone().unwrap()[0].value.as_deref(), Some("mr"));
        assert!(name.family.is_none());
        assert!(name.given.is_none());
    }
    #[test]
    fn serialize_typechoicie() {
        let type_choice = ObservationEffectiveTypeChoice::DateTime(Box::new(FHIRDateTime {
            value: Some(r4::datetime::DateTime::Year(1960)),
            ..Default::default()
        }));

        assert_eq!(serde_json::to_string(&type_choice).unwrap(), r#""1960""#);

        let type_choice = ObservationEffectiveTypeChoice::Period(Box::new(Period {
            start: Some(Box::new(FHIRDateTime {
                value: Some(r4::datetime::DateTime::Year(1960)),
                ..Default::default()
            })),
            end: Some(Box::new(FHIRDateTime {
                value: Some(r4::datetime::DateTime::Year(1980)),
                ..Default::default()
            })),
            ..Default::default()
        }));

        assert_eq!(
            serde_json::to_string(&type_choice).unwrap(),
            r#"{"start":"1960","end":"1980"}"#
        );
    }

    /// `document` read from a str, which lends its keys, and from a reader
    /// and a `serde_json::Value`, which cannot.
    fn read_three_ways<T: serde::de::DeserializeOwned>(document: &str) -> [T; 3] {
        let value = serde_json::from_str::<serde_json::Value>(document).unwrap();

        [
            serde_json::from_str(document).unwrap(),
            serde_json::from_reader(document.as_bytes()).unwrap(),
            serde_json::from_value(value).unwrap(),
        ]
    }

    #[test]
    fn a_resource_reads_the_same_from_a_str_a_reader_and_a_value() {
        let document = r#"{
            "resourceType": "Patient",
            "id": "example",
            "meta": {"versionId": "1", "tag": [{"system": "http://example.org/tags", "code": "a"}]},
            "contained": [
                {"resourceType": "Organization", "id": "org", "name": "Clinic", "_name": {"id": "name-id"}}
            ],
            "extension": [
                {"url": "http://example.org/ext", "valueString": "text", "_valueString": {"id": "value-id"}}
            ],
            "identifier": [{"system": "http://example.org/mrn", "value": "12345"}],
            "active": true,
            "_active": {"id": "active-id"},
            "name": [
                {"family": "Chalmers", "given": ["Peter", "James"], "_given": [null, {"id": "given-id"}]}
            ],
            "gender": "male",
            "birthDate": "1974-12-25",
            "_birthDate": {"extension": [{"url": "http://example.org/born", "valueCode": "am"}]},
            "deceasedBoolean": false,
            "multipleBirthInteger": 2,
            "managingOrganization": {"reference": "Organization/1"}
        }"#;

        let written = |patients: [Patient; 3]| patients.map(|p| serde_json::to_string(&p).unwrap());
        let [from_str, from_reader, from_value] = written(read_three_ways::<Patient>(document));
        assert_eq!(from_str, from_reader);
        assert_eq!(from_str, from_value);

        // Through the `Resource` enum, which the contained resource is read
        // through in every case.
        let [resource_from_str, resource_from_reader, resource_from_value] =
            read_three_ways::<Resource>(document).map(|r| serde_json::to_string(&r).unwrap());
        assert_eq!(from_str, resource_from_str);
        assert_eq!(from_str, resource_from_reader);
        assert_eq!(from_str, resource_from_value);

        // Every key found its field: what was read is the whole document.
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&from_str).unwrap(),
            serde_json::from_str::<serde_json::Value>(document).unwrap()
        );
    }

    #[test]
    fn a_key_written_with_an_escape_is_read_as_its_field() {
        let patient = serde_json::from_str::<Patient>(
            r#"{
                "\u0072esourceType": "Patient",
                "\u0069d": "a",
                "\u0061ctive": true,
                "_\u0061ctive": {"id": "b"}
            }"#,
        )
        .unwrap();

        assert_eq!(patient.id.as_deref(), Some("a"));
        let active = patient.active.unwrap();
        assert_eq!(active.value, Some(true));
        assert_eq!(active.id.as_deref(), Some("b"));

        // One that names no field is refused by the name it spells.
        let unknown =
            serde_json::from_str::<Patient>(r#"{"resourceType": "Patient", "\u0062ad": 1}"#)
                .unwrap_err();
        assert!(
            unknown.to_string().contains("unknown field `bad`"),
            "{unknown}"
        );
    }

    #[test]
    fn a_bound_code_is_emptied_and_extended_through_reflection() {
        use crate::{
            r4::generated::types::{Extension, ExtensionValueTypeChoice, FHIRCode},
            terminology::AdministrativeGender,
        };

        let mut patient = Patient {
            gender: Some(AdministrativeGender::male()),
            ..Patient::default()
        };
        let gender = patient.get_field_mut("gender").unwrap();
        // The option holding the code is reached through to the code.
        assert!(gender.as_any_mut().is::<BoundCode<AdministrativeGender>>());

        let mut code = AdministrativeGender::male();
        *code.id_mut() = Some("g".to_string());
        assert!(MetaValue::clear(&mut code));
        assert!(code.empty());

        // An extension can be given to a code that has none, and a code that
        // was only asked for the place of one still serializes as nothing.
        assert!(code.get_field_mut("value").is_none());
        let asked = code.get_field_mut("extension").unwrap() as &mut dyn std::any::Any;
        assert!(asked.is::<Option<Vec<Extension>>>());
        assert!(code.empty() && code.element().is_none());
        *code.extension_mut() = Some(vec![Extension {
            url: "http://x/e".to_string(),
            value: Some(ExtensionValueTypeChoice::Code(Box::new(FHIRCode {
                value: Some("masked".to_string()),
                ..FHIRCode::default()
            }))),
            ..Extension::default()
        }]);
        patient.gender = Some(code);
        assert_eq!(
            serde_json::to_string(&patient).unwrap(),
            "{\"resourceType\":\"Patient\",\"_gender\":{\"extension\":[{\"url\":\"http://x/e\",\"valueCode\":\"masked\"}]}}"
        );
    }

    #[test]
    fn a_default_resource_is_of_its_type_and_does_not_read_back() {
        use crate::r4::generated::resources::ResourceType;

        for name in ResourceType::NAMES {
            let resource_type = ResourceType::try_from(*name).unwrap();
            assert_eq!(resource_type.default_resource().fhir_type(), *name);
        }

        // An Observation requires a status. It has no value, so it is not
        // written, and what is written is not an Observation.
        let observation = ResourceType::Observation.default_resource();
        assert!(matches!(observation, Resource::Observation(_)));
        let json = serde_json::to_string(&observation).unwrap();
        assert_eq!(json, "{\"resourceType\":\"Observation\",\"code\":{}}");
        let read = ResourceType::Observation.deserialize(&json);
        assert!(
            read.unwrap_err()
                .to_string()
                .contains("missing field `status`")
        );
    }
}

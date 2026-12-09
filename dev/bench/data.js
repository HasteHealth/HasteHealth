window.BENCHMARK_DATA = {
  "lastUpdate": 1796846757680,
  "repoUrl": "https://github.com/HasteHealth/HasteHealth",
  "entries": {
    "Criterion": [
      {
        "commit": {
          "author": {
            "email": "ralph@haste.health",
            "name": "RP",
            "username": "confused-moniker"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "b8f3e297dd4db458c4b94dc482de2e5cb055ae58",
          "message": "CI: run the criterion benchmarks on main and keep their history (#1582)",
          "timestamp": "2026-12-08T23:56:55-06:00",
          "tree_id": "cfe7e98561d828b845090e743d1f543319df12ca",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/b8f3e297dd4db458c4b94dc482de2e5cb055ae58"
        },
        "date": 1796800896011,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 32257,
            "range": "± 800",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 32083,
            "range": "± 286",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1226,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7263,
            "range": "± 36",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24492,
            "range": "± 232",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 444341,
            "range": "± 5329",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 518719,
            "range": "± 4010",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1309,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4201,
            "range": "± 348",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5514,
            "range": "± 226",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2177018,
            "range": "± 23811",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1625073,
            "range": "± 20715",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 264,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 223,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 248,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 280,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 450,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 73,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 155,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 25,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 65,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 25674,
            "range": "± 253",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 47644,
            "range": "± 260",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 32787,
            "range": "± 131",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16867,
            "range": "± 80",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 20134,
            "range": "± 127",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9809,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 8121,
            "range": "± 244",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 301,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1209,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 537,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 163,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 282701,
            "range": "± 29398",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4414485,
            "range": "± 333836",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 10900,
            "range": "± 297",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8797,
            "range": "± 190",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2686,
            "range": "± 72",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 13967,
            "range": "± 394",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3334,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8853,
            "range": "± 211",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2655,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 10135332,
            "range": "± 202559",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1491909,
            "range": "± 53881",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "ralph@haste.health",
            "name": "RP",
            "username": "confused-moniker"
          },
          "committer": {
            "email": "noreply@github.com",
            "name": "GitHub",
            "username": "web-flow"
          },
          "distinct": true,
          "id": "208a5e257033cd85e99090d934d8124426425997",
          "message": "Transaction processing through mutable walk (#1585)",
          "timestamp": "2026-12-09T13:21:13-06:00",
          "tree_id": "d0101468322d090efc7dd206496d2d2ea40ec883",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/208a5e257033cd85e99090d934d8124426425997"
        },
        "date": 1796846756331,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 39769,
            "range": "± 250",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 39447,
            "range": "± 230",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 33,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 36,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1630,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8896,
            "range": "± 136",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 29424,
            "range": "± 320",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 608025,
            "range": "± 7561",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 740077,
            "range": "± 11670",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 240,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 275,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 308,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 345,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 574,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 94,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 198,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 85,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2163,
            "range": "± 51",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5790,
            "range": "± 315",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7784,
            "range": "± 407",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3421318,
            "range": "± 147147",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2012506,
            "range": "± 6288",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 32680,
            "range": "± 1733",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 59061,
            "range": "± 208",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 40428,
            "range": "± 261",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 21687,
            "range": "± 421",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24372,
            "range": "± 361",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11967,
            "range": "± 68",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 351045,
            "range": "± 21458",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4936262,
            "range": "± 109657",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 10386,
            "range": "± 327",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 365,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1403,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 679,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 193,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 15112,
            "range": "± 306",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 11001,
            "range": "± 227",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3557,
            "range": "± 39",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 17910,
            "range": "± 207",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4441,
            "range": "± 203",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 10676,
            "range": "± 301",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3403,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 12345670,
            "range": "± 98428",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1943459,
            "range": "± 39658",
            "unit": "ns/iter"
          }
        ]
      }
    ]
  }
}
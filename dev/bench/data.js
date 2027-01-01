window.BENCHMARK_DATA = {
  "lastUpdate": 1798830542869,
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
          "id": "e8db82b582a550dc8f184b53b65407ed6d16b2df",
          "message": "Reflect: list a renamed field by the name it is fetched by (#1586)",
          "timestamp": "2026-12-09T13:24:00-06:00",
          "tree_id": "a006960a2d2a66e5e47bb4792ee9df6d7c927bb2",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/e8db82b582a550dc8f184b53b65407ed6d16b2df"
        },
        "date": 1796849050125,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28554,
            "range": "± 191",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 28585,
            "range": "± 187",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 395433,
            "range": "± 1978",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 452708,
            "range": "± 3000",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1050,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5678,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 17972,
            "range": "± 60",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1028,
            "range": "± 36",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3743,
            "range": "± 391",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4825,
            "range": "± 268",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1985382,
            "range": "± 12631",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1632984,
            "range": "± 9526",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 23862,
            "range": "± 96",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 44860,
            "range": "± 220",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 30194,
            "range": "± 124",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 14489,
            "range": "± 95",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 17380,
            "range": "± 60",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8479,
            "range": "± 49",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 152,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 182,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 206,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 227,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 389,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 58,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 120,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 52,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7268,
            "range": "± 268",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 279,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1093,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 518,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 157,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 215461,
            "range": "± 13840",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3057267,
            "range": "± 41622",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 9274,
            "range": "± 259",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6702,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2294,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11604,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3010,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6608,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2297,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9263053,
            "range": "± 33747",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1512958,
            "range": "± 6930",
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
          "id": "6b085f7a6ddd503a3e5ea5a67f63e90813bd6362",
          "message": "Deidentify: one compiled node per type and the rules reaching into it (#1591)",
          "timestamp": "2026-12-09T14:37:06-06:00",
          "tree_id": "6f1d2491d207ca84e3e1df06ea1e3bf94bcc4f27",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/6b085f7a6ddd503a3e5ea5a67f63e90813bd6362"
        },
        "date": 1796851577049,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28253,
            "range": "± 172",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 28157,
            "range": "± 176",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 402745,
            "range": "± 3575",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 463363,
            "range": "± 2670",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1092,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5650,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 18089,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 155,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 185,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 210,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 226,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 394,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 57,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 120,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 56,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 23655,
            "range": "± 234",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 44485,
            "range": "± 105",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 29981,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 14513,
            "range": "± 55",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 17466,
            "range": "± 74",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8471,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1050,
            "range": "± 22",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3762,
            "range": "± 123",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4955,
            "range": "± 279",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2038771,
            "range": "± 12346",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1674933,
            "range": "± 11116",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 215216,
            "range": "± 13884",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3217622,
            "range": "± 110307",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7338,
            "range": "± 217",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 275,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1094,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 518,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 157,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 9344,
            "range": "± 241",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6670,
            "range": "± 20",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2288,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11718,
            "range": "± 55",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2996,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6515,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2213,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9473645,
            "range": "± 110540",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1496754,
            "range": "± 31798",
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
          "id": "c7f85435c0122f86365b6db767a93f142c701df2",
          "message": "SMART scopes: `_list` needs search on every List (#1593)",
          "timestamp": "2026-12-09T16:13:55-06:00",
          "tree_id": "c5790f7c4ae257f77053045b981696806f5536bf",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/c7f85435c0122f86365b6db767a93f142c701df2"
        },
        "date": 1796857142470,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 39409,
            "range": "± 230",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 39164,
            "range": "± 236",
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
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 21,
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
            "value": 1619,
            "range": "± 51",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8888,
            "range": "± 65",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 29696,
            "range": "± 250",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 620786,
            "range": "± 8632",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 762745,
            "range": "± 11672",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 31763,
            "range": "± 481",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 58731,
            "range": "± 482",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 39740,
            "range": "± 236",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 20971,
            "range": "± 170",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 23660,
            "range": "± 219",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11582,
            "range": "± 71",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2648,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5534,
            "range": "± 130",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7962,
            "range": "± 580",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3793719,
            "range": "± 23772",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2099434,
            "range": "± 24198",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 238,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 278,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 310,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 354,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 586,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 93,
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
            "value": 33,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 89,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 345827,
            "range": "± 29728",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5433978,
            "range": "± 374488",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 10326,
            "range": "± 284",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 385,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1437,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 644,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 201,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14738,
            "range": "± 327",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 11490,
            "range": "± 83",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3497,
            "range": "± 28",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 18362,
            "range": "± 230",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4717,
            "range": "± 43",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 11158,
            "range": "± 52",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3575,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 12480561,
            "range": "± 287687",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1991693,
            "range": "± 55696",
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
          "id": "319940994fc25227ad56857c284534237e469fbe",
          "message": "FHIR Patch: a patch may not leave a resource larger than a request (#1594)",
          "timestamp": "2026-12-09T16:23:43-06:00",
          "tree_id": "cc4efb7f46f634ffd7f32f5f277bb65a4312ee2f",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/319940994fc25227ad56857c284534237e469fbe"
        },
        "date": 1796859918496,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 38140,
            "range": "± 241",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 38044,
            "range": "± 282",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1446,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7853,
            "range": "± 238",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 25690,
            "range": "± 300",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 526609,
            "range": "± 3600",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 615199,
            "range": "± 20134",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 30277,
            "range": "± 308",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 56609,
            "range": "± 303",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 38981,
            "range": "± 436",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 18832,
            "range": "± 126",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 22242,
            "range": "± 351",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11046,
            "range": "± 37",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1419,
            "range": "± 43",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5039,
            "range": "± 370",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 6430,
            "range": "± 300",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2674262,
            "range": "± 15595",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2130075,
            "range": "± 13726",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 201,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 240,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 279,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 303,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 522,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 77,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 156,
            "range": "± 0",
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
            "value": 82,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 287561,
            "range": "± 19408",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4021667,
            "range": "± 73620",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 9976,
            "range": "± 605",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 354,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1384,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 640,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 199,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 12171,
            "range": "± 339",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8849,
            "range": "± 62",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3107,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 15122,
            "range": "± 75",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3999,
            "range": "± 98",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8842,
            "range": "± 123",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3100,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11892686,
            "range": "± 92565",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1822854,
            "range": "± 12817",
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
          "id": "bc0df71ae2e0643fd60faa24a3cfcbbc0f3c1cf0",
          "message": "$viewdefinition-run: the run's patient and groups are read as the caller (#1595)",
          "timestamp": "2026-12-09T17:50:00-06:00",
          "tree_id": "eccc6434e46fb75e0bc5b967a16dfcfec1e92b56",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/bc0df71ae2e0643fd60faa24a3cfcbbc0f3c1cf0"
        },
        "date": 1796862415400,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28173,
            "range": "± 190",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 28149,
            "range": "± 308",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 410516,
            "range": "± 2378",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 461362,
            "range": "± 2461",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1088,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5671,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 18161,
            "range": "± 47",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 23576,
            "range": "± 235",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 44542,
            "range": "± 576",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 30173,
            "range": "± 95",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 15090,
            "range": "± 109",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 18094,
            "range": "± 96",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9211,
            "range": "± 74",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1033,
            "range": "± 32",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3747,
            "range": "± 154",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4915,
            "range": "± 290",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2029667,
            "range": "± 11275",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1692985,
            "range": "± 5676",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 160,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 195,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 210,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 226,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 395,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 58,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 120,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 56,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 216186,
            "range": "± 14079",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3068655,
            "range": "± 46046",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7655,
            "range": "± 382",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 278,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1085,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 514,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 157,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 9395,
            "range": "± 246",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6806,
            "range": "± 49",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2305,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11666,
            "range": "± 50",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3080,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6651,
            "range": "± 49",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2274,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9255409,
            "range": "± 39227",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1523518,
            "range": "± 8986",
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
          "id": "ee020ced75d096065113e4724ac3ce0095fadc3f",
          "message": "Password reset: requests are limited per address and per client (#1598)",
          "timestamp": "2026-12-09T18:05:02-06:00",
          "tree_id": "3dd5abb6255aa65d2a114e39e87e6bf85e810b3b",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/ee020ced75d096065113e4724ac3ce0095fadc3f"
        },
        "date": 1796864580121,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28098,
            "range": "± 395",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 28069,
            "range": "± 146",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1071,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5640,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 18042,
            "range": "± 65",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 400114,
            "range": "± 1783",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 458351,
            "range": "± 1760",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1027,
            "range": "± 20",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3726,
            "range": "± 323",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4964,
            "range": "± 257",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2011820,
            "range": "± 8047",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1651712,
            "range": "± 10980",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 23375,
            "range": "± 56",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 44077,
            "range": "± 103",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 29999,
            "range": "± 78",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 14499,
            "range": "± 44",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 17384,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8525,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 155,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 184,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 208,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 224,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 407,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 57,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 120,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 56,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 213077,
            "range": "± 13942",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 2988622,
            "range": "± 40093",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 9270,
            "range": "± 222",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6738,
            "range": "± 56",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2285,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11566,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3008,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6621,
            "range": "± 132",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2270,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9142789,
            "range": "± 28236",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1479827,
            "range": "± 10792",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7384,
            "range": "± 348",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 275,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1082,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 515,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 156,
            "range": "± 1",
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
          "id": "58aec260b8600e67844331fe8a89d2282ef1a32c",
          "message": "Elasticsearch: the cluster's certificate is checked (#1599)",
          "timestamp": "2026-12-09T18:58:32-06:00",
          "tree_id": "6539a4b1ab96425427300b13c6c61311d23c4321",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/58aec260b8600e67844331fe8a89d2282ef1a32c"
        },
        "date": 1796866866300,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 24325,
            "range": "± 266",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 24500,
            "range": "± 490",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 16,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 361775,
            "range": "± 7703",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 420259,
            "range": "± 20438",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 921,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5186,
            "range": "± 161",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 16991,
            "range": "± 125",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20811,
            "range": "± 477",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 37612,
            "range": "± 1039",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 25828,
            "range": "± 1049",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 12973,
            "range": "± 340",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 16178,
            "range": "± 284",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7582,
            "range": "± 297",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 935,
            "range": "± 104",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3290,
            "range": "± 318",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4298,
            "range": "± 503",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1944089,
            "range": "± 80167",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1335450,
            "range": "± 75018",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 142,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 163,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 179,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 207,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 334,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 57,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 113,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 45,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 219003,
            "range": "± 24756",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3934375,
            "range": "± 472507",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6427,
            "range": "± 419",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 249,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1009,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 475,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 139,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 8058,
            "range": "± 236",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6514,
            "range": "± 167",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1890,
            "range": "± 156",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 9851,
            "range": "± 232",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2434,
            "range": "± 44",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6456,
            "range": "± 149",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1929,
            "range": "± 118",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 8372689,
            "range": "± 560079",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1098234,
            "range": "± 64040",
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
          "id": "924836b4195c16b8020e67b7b74a3b2cf4b6c381",
          "message": "Custom operations: one is not invoked from the code of another (#1601)",
          "timestamp": "2026-12-09T19:51:06-06:00",
          "tree_id": "023b1617dcb348bcd66008257938731da4db66aa",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/924836b4195c16b8020e67b7b74a3b2cf4b6c381"
        },
        "date": 1796869558207,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 21703,
            "range": "± 522",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 22233,
            "range": "± 1599",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 15,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 351288,
            "range": "± 10887",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 400248,
            "range": "± 8414",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 844,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 4910,
            "range": "± 110",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 15716,
            "range": "± 331",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 985,
            "range": "± 66",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3167,
            "range": "± 640",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4180,
            "range": "± 408",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1954314,
            "range": "± 155850",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1322675,
            "range": "± 32857",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20922,
            "range": "± 756",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 37798,
            "range": "± 720",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 26639,
            "range": "± 323",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 12669,
            "range": "± 327",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 15235,
            "range": "± 560",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7371,
            "range": "± 217",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 135,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 155,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 179,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 189,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 307,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 53,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 106,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 43,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 203306,
            "range": "± 23759",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3387448,
            "range": "± 142576",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6566,
            "range": "± 328",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 255,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1013,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 450,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 138,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 8057,
            "range": "± 227",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6143,
            "range": "± 115",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1905,
            "range": "± 38",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 9961,
            "range": "± 228",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2321,
            "range": "± 166",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6186,
            "range": "± 115",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1814,
            "range": "± 142",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 8084939,
            "range": "± 807185",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1089545,
            "range": "± 72187",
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
          "id": "902c32bb260bbaa478980cb20eeee49555c88137",
          "message": "OAuth: a stored consent stays within the client's scopes as they are now (#1602)",
          "timestamp": "2026-12-09T20:06:54-06:00",
          "tree_id": "0897bde31c3f97a2e5aa81eaecf034ccd461eef8",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/902c32bb260bbaa478980cb20eeee49555c88137"
        },
        "date": 1796872298122,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 39845,
            "range": "± 516",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 39561,
            "range": "± 343",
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
            "value": 28,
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
            "value": 35,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 23,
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
            "value": 1535,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8852,
            "range": "± 111",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 29276,
            "range": "± 604",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 627435,
            "range": "± 5087",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 749973,
            "range": "± 7742",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 32668,
            "range": "± 255",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 58644,
            "range": "± 953",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 40534,
            "range": "± 1006",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 21292,
            "range": "± 282",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24076,
            "range": "± 334",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11844,
            "range": "± 203",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2171,
            "range": "± 46",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5716,
            "range": "± 268",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7912,
            "range": "± 438",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3523037,
            "range": "± 35656",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2104332,
            "range": "± 6856",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 237,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 275,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 310,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 345,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 562,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 93,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 198,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 33,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 89,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 348930,
            "range": "± 22646",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 6238780,
            "range": "± 210232",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 15179,
            "range": "± 285",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 11444,
            "range": "± 242",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3454,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 18283,
            "range": "± 306",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4500,
            "range": "± 58",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 11424,
            "range": "± 115",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3455,
            "range": "± 31",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 13029578,
            "range": "± 522464",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 2005297,
            "range": "± 89835",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 10378,
            "range": "± 230",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 361,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1447,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 642,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 192,
            "range": "± 1",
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
          "id": "8bdb696a70f363c8de064df22ff5f740994cfbfa",
          "message": "Constraint check on client id and meta for create paths (#1603)",
          "timestamp": "2026-12-09T21:09:08-06:00",
          "tree_id": "676d2f837b63206f6ce253b7b7965cecc90c179c",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/8bdb696a70f363c8de064df22ff5f740994cfbfa"
        },
        "date": 1796874354129,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 23044,
            "range": "± 1465",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 23012,
            "range": "± 555",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 356749,
            "range": "± 4826",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 411174,
            "range": "± 18578",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 892,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 4977,
            "range": "± 65",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 16272,
            "range": "± 870",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 142,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 165,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 183,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 203,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 333,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 59,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 113,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 19,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 45,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20936,
            "range": "± 1104",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 39142,
            "range": "± 524",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 26852,
            "range": "± 275",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 13227,
            "range": "± 206",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 15975,
            "range": "± 630",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8004,
            "range": "± 110",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 913,
            "range": "± 48",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3535,
            "range": "± 313",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4039,
            "range": "± 217",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1839397,
            "range": "± 128838",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1330261,
            "range": "± 164145",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 215770,
            "range": "± 25884",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3426322,
            "range": "± 357039",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 8070,
            "range": "± 522",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6714,
            "range": "± 436",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2000,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 10123,
            "range": "± 685",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2435,
            "range": "± 107",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6509,
            "range": "± 107",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1960,
            "range": "± 172",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 7828563,
            "range": "± 562283",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1215515,
            "range": "± 130288",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7387,
            "range": "± 724",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 264,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1048,
            "range": "± 52",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 539,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 142,
            "range": "± 5",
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
          "id": "1c7b21204e6eb75de25da034ed8393530b52dd2b",
          "message": "Backend: dependencies to their latest releases (#1604)",
          "timestamp": "2026-12-09T22:40:43-06:00",
          "tree_id": "d41ae9fc7cdac78679ac7d400725ac2db2cd6ffc",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/1c7b21204e6eb75de25da034ed8393530b52dd2b"
        },
        "date": 1796880416366,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 41379,
            "range": "± 419",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 40988,
            "range": "± 343",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 33,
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
            "value": 28,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1593,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 9438,
            "range": "± 111",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 31800,
            "range": "± 233",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 586637,
            "range": "± 8247",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 696347,
            "range": "± 7710",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 246,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 284,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 317,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 358,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 584,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 92,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 197,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 33,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 87,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 33103,
            "range": "± 430",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 60597,
            "range": "± 252",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 41236,
            "range": "± 243",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 21363,
            "range": "± 155",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24837,
            "range": "± 113",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 12291,
            "range": "± 81",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1614,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5372,
            "range": "± 407",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 6871,
            "range": "± 291",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2709234,
            "range": "± 103742",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2215843,
            "range": "± 19302",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 364630,
            "range": "± 26627",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5286888,
            "range": "± 199255",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 10711,
            "range": "± 599",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 383,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1454,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 666,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 204,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14136,
            "range": "± 304",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 11335,
            "range": "± 126",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3306,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 18356,
            "range": "± 236",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3845,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 11292,
            "range": "± 182",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3227,
            "range": "± 49",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 12805414,
            "range": "± 66541",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1750149,
            "range": "± 14317",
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
          "id": "82ad3c5b27a8e2fcd92535f5d0550772834ef096",
          "message": "[Bug] repository: a transaction that buffers more than 7,281 writes fails at commit (65,535 bind parameter limit) (#1606)",
          "timestamp": "2026-12-09T22:46:26-06:00",
          "tree_id": "d97721e58476b4be14adb7229f4d25506d1faa43",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/82ad3c5b27a8e2fcd92535f5d0550772834ef096"
        },
        "date": 1796883233145,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 39169,
            "range": "± 690",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 39078,
            "range": "± 433",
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
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1384,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7436,
            "range": "± 49",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24090,
            "range": "± 200",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 535613,
            "range": "± 18817",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 607304,
            "range": "± 6600",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 28915,
            "range": "± 315",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 54231,
            "range": "± 593",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 37443,
            "range": "± 234",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 18333,
            "range": "± 110",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 21353,
            "range": "± 129",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 10727,
            "range": "± 85",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1411,
            "range": "± 70",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5360,
            "range": "± 270",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 6868,
            "range": "± 333",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2586581,
            "range": "± 43198",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2120076,
            "range": "± 18110",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 249,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 288,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 318,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 353,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 526,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 82,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 152,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 77,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 320114,
            "range": "± 12840",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5021462,
            "range": "± 96376",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 12722,
            "range": "± 315",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 9549,
            "range": "± 152",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3083,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 16416,
            "range": "± 149",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3720,
            "range": "± 104",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 9572,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3096,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 12475458,
            "range": "± 197546",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1639274,
            "range": "± 17142",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 9259,
            "range": "± 306",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 349,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1329,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 603,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 184,
            "range": "± 1",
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
          "id": "6f4eff08112a6e1330fb37a37787ff556e1d19a2",
          "message": "hl7v2: the serializer writes into one buffer (#1607)",
          "timestamp": "2026-12-10T00:28:45-06:00",
          "tree_id": "4be08d606ec4df2b3c3f7474970e189065255a00",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/6f4eff08112a6e1330fb37a37787ff556e1d19a2"
        },
        "date": 1796886329122,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 32066,
            "range": "± 190",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 34456,
            "range": "± 102",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1982,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 44450,
            "range": "± 321",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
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
            "value": 25,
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
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 450418,
            "range": "± 11171",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 522347,
            "range": "± 2421",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1245,
            "range": "± 71",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7309,
            "range": "± 73",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24782,
            "range": "± 225",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 25555,
            "range": "± 468",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 47377,
            "range": "± 245",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 32259,
            "range": "± 158",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16981,
            "range": "± 292",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 20029,
            "range": "± 113",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9668,
            "range": "± 111",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1246,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4185,
            "range": "± 228",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5287,
            "range": "± 191",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2102121,
            "range": "± 17864",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1670693,
            "range": "± 5405",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 193,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 222,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 250,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 282,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 457,
            "range": "± 1",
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
            "value": 154,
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
            "value": 64,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 280802,
            "range": "± 28941",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4071468,
            "range": "± 58918",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 10914,
            "range": "± 194",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8639,
            "range": "± 150",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2551,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 14286,
            "range": "± 197",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3118,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8639,
            "range": "± 47",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2577,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9855235,
            "range": "± 62946",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1362986,
            "range": "± 23896",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 8177,
            "range": "± 162",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 299,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1187,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 551,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 163,
            "range": "± 1",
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
          "id": "13891bc7aed4825a31fdbd3bdacebfc8587d77f7",
          "message": "hl7v2: the MLLP receiver compiles its templates once (#1610)",
          "timestamp": "2026-12-10T00:39:30-06:00",
          "tree_id": "1f3a90e8c002f7d98ec8666178dcbfa6875d81ee",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/13891bc7aed4825a31fdbd3bdacebfc8587d77f7"
        },
        "date": 1796888314630,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 15897,
            "range": "± 1876",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 334589,
            "range": "± 2364",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 16574,
            "range": "± 91",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1295,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 25339,
            "range": "± 186",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 894,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 4837,
            "range": "± 132",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 15622,
            "range": "± 780",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 351857,
            "range": "± 2785",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 408152,
            "range": "± 9600",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 21905,
            "range": "± 865",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 40279,
            "range": "± 457",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 27742,
            "range": "± 358",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 13186,
            "range": "± 960",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 15754,
            "range": "± 304",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7780,
            "range": "± 253",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 945,
            "range": "± 78",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3288,
            "range": "± 219",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4035,
            "range": "± 446",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1811509,
            "range": "± 24932",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1340705,
            "range": "± 13022",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 155,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 175,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 184,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 201,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 326,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 56,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 113,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 44,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6646,
            "range": "± 219",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 258,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1026,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 467,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 140,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 213734,
            "range": "± 26815",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3348472,
            "range": "± 152799",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 8110,
            "range": "± 161",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6620,
            "range": "± 57",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1828,
            "range": "± 214",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 10060,
            "range": "± 612",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2125,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6533,
            "range": "± 264",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1824,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 7383260,
            "range": "± 356752",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 924991,
            "range": "± 41389",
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
          "id": "956236e68e132391c8ec273f09b26b31ce5ad4b7",
          "message": "fhir-model: parse_date and parse_datetime test the regex and read fixed offsets (#1611)",
          "timestamp": "2026-12-10T11:02:00-06:00",
          "tree_id": "8a898f487865639de8893527bab95d11ef71e2fa",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/956236e68e132391c8ec273f09b26b31ce5ad4b7"
        },
        "date": 1796924139777,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 16030,
            "range": "± 1308",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 330672,
            "range": "± 27421",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 17067,
            "range": "± 1253",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1357,
            "range": "± 75",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 27857,
            "range": "± 3848",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 909,
            "range": "± 119",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5014,
            "range": "± 229",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 16022,
            "range": "± 1834",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 357430,
            "range": "± 7186",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 417177,
            "range": "± 46543",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20773,
            "range": "± 1911",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 39766,
            "range": "± 1029",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 27095,
            "range": "± 3733",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 12929,
            "range": "± 905",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 15909,
            "range": "± 421",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7891,
            "range": "± 178",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 939,
            "range": "± 65",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3151,
            "range": "± 395",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 3884,
            "range": "± 268",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1822445,
            "range": "± 45280",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1310545,
            "range": "± 56626",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 19,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 23,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 68,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 55,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 113,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 20,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 45,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 214225,
            "range": "± 31685",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3883401,
            "range": "± 226974",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6497,
            "range": "± 381",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 250,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1019,
            "range": "± 38",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 449,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 134,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 8088,
            "range": "± 531",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6651,
            "range": "± 333",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1850,
            "range": "± 63",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 8316,
            "range": "± 570",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2082,
            "range": "± 81",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6510,
            "range": "± 1860",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1833,
            "range": "± 197",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 7368609,
            "range": "± 357355",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 935258,
            "range": "± 77137",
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
          "id": "bc5f2a845650f29170cb188d4457486075c27f44",
          "message": "jwt: parsing a scope builds no error for a miss and no Vec for a split (#1614)",
          "timestamp": "2026-12-10T11:31:48-06:00",
          "tree_id": "de31c00b5d70dde4abf9a274fc9e98bf30831c8b",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/bc5f2a845650f29170cb188d4457486075c27f44"
        },
        "date": 1796926412865,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 19356,
            "range": "± 955",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 374977,
            "range": "± 24571",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 20706,
            "range": "± 265",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1524,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 31019,
            "range": "± 486",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 24,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1180,
            "range": "± 83",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5205,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 16595,
            "range": "± 1392",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 373062,
            "range": "± 35602",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 423752,
            "range": "± 3112",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 23595,
            "range": "± 1878",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 41356,
            "range": "± 157",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 28185,
            "range": "± 1729",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 13324,
            "range": "± 554",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 15979,
            "range": "± 630",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8914,
            "range": "± 673",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 990,
            "range": "± 56",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3491,
            "range": "± 364",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4209,
            "range": "± 280",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1857358,
            "range": "± 118056",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1567940,
            "range": "± 75587",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 21,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 68,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 54,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 110,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 50,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 61,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 50,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1259,
            "range": "± 80",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 256651,
            "range": "± 16587",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3369224,
            "range": "± 41736",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 8033,
            "range": "± 729",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 278,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1015,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 473,
            "range": "± 28",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 155,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 8796,
            "range": "± 409",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6467,
            "range": "± 63",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2525,
            "range": "± 164",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 8903,
            "range": "± 587",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2744,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6329,
            "range": "± 122",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2537,
            "range": "± 168",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 8047048,
            "range": "± 378359",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1336645,
            "range": "± 55625",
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
          "id": "c2d004d618d61aa8fb89bacbba315a87063b5167",
          "message": "fhir-search Postgres: a chain level joins its type table only when it is read (#1616)",
          "timestamp": "2026-12-10T12:12:44-06:00",
          "tree_id": "df7b0302a099a77401510cb9f65c1825597ae340",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/c2d004d618d61aa8fb89bacbba315a87063b5167"
        },
        "date": 1796929215681,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28144,
            "range": "± 223",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 586711,
            "range": "± 4342",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 30718,
            "range": "± 165",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2715,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 59323,
            "range": "± 1522",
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
            "value": 35,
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
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1599,
            "range": "± 331",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8806,
            "range": "± 64",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 29196,
            "range": "± 600",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 624133,
            "range": "± 14048",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 807474,
            "range": "± 8587",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 34,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 43,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 120,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 93,
            "range": "± 0",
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
            "value": 87,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 37,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 96,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 115,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1908,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2215,
            "range": "± 91",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5611,
            "range": "± 156",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7300,
            "range": "± 308",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3468974,
            "range": "± 44223",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2093206,
            "range": "± 28595",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 32790,
            "range": "± 359",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 58827,
            "range": "± 518",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 40163,
            "range": "± 226",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 21369,
            "range": "± 229",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24289,
            "range": "± 2207",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11825,
            "range": "± 513",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 10602,
            "range": "± 324",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 362,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1486,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 646,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 193,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 349551,
            "range": "± 21346",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5676936,
            "range": "± 318244",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14933,
            "range": "± 330",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 10622,
            "range": "± 304",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3659,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 15577,
            "range": "± 229",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4497,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 10636,
            "range": "± 295",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3689,
            "range": "± 52",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11723003,
            "range": "± 481447",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1977760,
            "range": "± 33814",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "ralph@haste.health",
            "name": "confused-moniker",
            "username": "confused-moniker"
          },
          "committer": {
            "email": "ralph@haste.health",
            "name": "confused-moniker",
            "username": "confused-moniker"
          },
          "distinct": true,
          "id": "02d66dff8e44e6707f796db4aa37aa324a3b4911",
          "message": "clippy fix",
          "timestamp": "2026-12-10T12:58:24-06:00",
          "tree_id": "7c5e7c52267ae6fc3e013bb982664f9fbb83863e",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/02d66dff8e44e6707f796db4aa37aa324a3b4911"
        },
        "date": 1796931897806,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 21943,
            "range": "± 735",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 464946,
            "range": "± 3114",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 23938,
            "range": "± 614",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2136,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 46444,
            "range": "± 310",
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
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 454114,
            "range": "± 8285",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 530143,
            "range": "± 7066",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1289,
            "range": "± 22",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7365,
            "range": "± 48",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24346,
            "range": "± 461",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 25785,
            "range": "± 170",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 47989,
            "range": "± 199",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 32514,
            "range": "± 458",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16782,
            "range": "± 326",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 19792,
            "range": "± 255",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9837,
            "range": "± 195",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1288,
            "range": "± 87",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4165,
            "range": "± 191",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5145,
            "range": "± 262",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2103440,
            "range": "± 59499",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1693242,
            "range": "± 15529",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 96,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 154,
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
            "value": 66,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 28,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 76,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 75,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1595,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 284505,
            "range": "± 31320",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4050910,
            "range": "± 57747",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 8485,
            "range": "± 331",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 304,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1150,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 536,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 171,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 11123,
            "range": "± 331",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 9196,
            "range": "± 255",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2879,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 12064,
            "range": "± 150",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3377,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8899,
            "range": "± 165",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2878,
            "range": "± 134",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9172163,
            "range": "± 311051",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1543852,
            "range": "± 19578",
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
          "id": "1aaad9eb9191ed32e6cd1522eb8babdb4ffd10ba",
          "message": "repository: a write outside a transaction registers and inserts in one statement (#1626)",
          "timestamp": "2026-12-10T16:09:03-06:00",
          "tree_id": "93d27a22b5125c18e4a54c427ed2f3df26f54edc",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/1aaad9eb9191ed32e6cd1522eb8babdb4ffd10ba"
        },
        "date": 1796943415178,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28157,
            "range": "± 383",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 585298,
            "range": "± 2472",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 30805,
            "range": "± 350",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2755,
            "range": "± 35",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 58032,
            "range": "± 346",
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
            "value": 28,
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
            "value": 34,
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
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 633386,
            "range": "± 7446",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 809843,
            "range": "± 10291",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1659,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 9115,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 30037,
            "range": "± 656",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 33005,
            "range": "± 241",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 61611,
            "range": "± 306",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 41351,
            "range": "± 383",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 21674,
            "range": "± 208",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24737,
            "range": "± 253",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11934,
            "range": "± 176",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2208,
            "range": "± 37",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5612,
            "range": "± 197",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7376,
            "range": "± 334",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3465933,
            "range": "± 24694",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2107704,
            "range": "± 19524",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 34,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 41,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 124,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 95,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 198,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 33,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 89,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 37,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 95,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 110,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1923,
            "range": "± 46",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 349438,
            "range": "± 24079",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5036980,
            "range": "± 227777",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14937,
            "range": "± 426",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 10516,
            "range": "± 534",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3662,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 15498,
            "range": "± 204",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4232,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 10434,
            "range": "± 95",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3693,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11508474,
            "range": "± 250497",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1833638,
            "range": "± 26480",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 10512,
            "range": "± 310",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 380,
            "range": "± 28",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1424,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 663,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 194,
            "range": "± 1",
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
          "id": "c4c386094fe819c5ce12842f4a3dc5149f8cc6a7",
          "message": "Reflect: `fields()` returns a static slice, and a list is flattened into one `Vec` (#1627)",
          "timestamp": "2026-12-10T16:16:08-06:00",
          "tree_id": "3daca4286eebd6a3f137ecf4079e20d8dc9d01bb",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/c4c386094fe819c5ce12842f4a3dc5149f8cc6a7"
        },
        "date": 1796945991840,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 21985,
            "range": "± 141",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 462953,
            "range": "± 11711",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 24062,
            "range": "± 1125",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2142,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 46034,
            "range": "± 1846",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 21,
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
            "range": "± 1",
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
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 433271,
            "range": "± 3563",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 481039,
            "range": "± 6584",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1235,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7474,
            "range": "± 132",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24961,
            "range": "± 582",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 24594,
            "range": "± 135",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 47065,
            "range": "± 842",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 31930,
            "range": "± 201",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16161,
            "range": "± 68",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 19483,
            "range": "± 925",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9724,
            "range": "± 81",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1343,
            "range": "± 79",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4284,
            "range": "± 234",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5494,
            "range": "± 414",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2253034,
            "range": "± 41511",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1793987,
            "range": "± 94062",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 95,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 72,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 156,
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
            "value": 70,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 28,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 78,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 75,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1594,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 282584,
            "range": "± 29764",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5780731,
            "range": "± 103932",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 11236,
            "range": "± 251",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8452,
            "range": "± 50",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2811,
            "range": "± 35",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11807,
            "range": "± 275",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3191,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8686,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2798,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9944198,
            "range": "± 456153",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1427515,
            "range": "± 45115",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2335457,
            "range": "± 79271",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 3002669,
            "range": "± 137446",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7735,
            "range": "± 151",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 272,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1179,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 530,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 163,
            "range": "± 1",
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
          "id": "cc6a0efe5d363157f776a115d6cf1bd94bb93eec",
          "message": "R5 Artifacts save in repo (#1628)",
          "timestamp": "2026-12-10T21:29:50-06:00",
          "tree_id": "90a1e7ddf8ca79c6db1f5d09cc9eedffe8175f5a",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/cc6a0efe5d363157f776a115d6cf1bd94bb93eec"
        },
        "date": 1796962946254,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 27513,
            "range": "± 313",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 526284,
            "range": "± 3331",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 29574,
            "range": "± 198",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2137,
            "range": "± 70",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 44125,
            "range": "± 361",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 28,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1385,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7523,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24574,
            "range": "± 167",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 498202,
            "range": "± 11896",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 551346,
            "range": "± 2454",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 94,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 75,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 151,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 74,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 33,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 88,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 77,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1776,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1351,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4901,
            "range": "± 281",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5840,
            "range": "± 283",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2562689,
            "range": "± 15806",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2103333,
            "range": "± 11778",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 28801,
            "range": "± 1387",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 54449,
            "range": "± 215",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 37249,
            "range": "± 154",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 17588,
            "range": "± 94",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 21329,
            "range": "± 129",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 10687,
            "range": "± 67",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 279679,
            "range": "± 19105",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3966371,
            "range": "± 55511",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 8759,
            "range": "± 679",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 319,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1345,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 626,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 192,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 11726,
            "range": "± 352",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8705,
            "range": "± 45",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3052,
            "range": "± 22",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 12138,
            "range": "± 188",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3752,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8564,
            "range": "± 50",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3019,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 10696385,
            "range": "± 113898",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1704207,
            "range": "± 13166",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2191683,
            "range": "± 12030",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2583836,
            "range": "± 19337",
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
          "id": "682e26ddcddd445d0ffe92d4abb9bbe089728068",
          "message": "Migrate codegen to toml and use toml in codegen command (#1629)",
          "timestamp": "2026-12-11T00:26:44-06:00",
          "tree_id": "4aa6d7f8658eba41bdf5eabcb6845a4edbedb886",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/682e26ddcddd445d0ffe92d4abb9bbe089728068"
        },
        "date": 1796973425878,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28560,
            "range": "± 317",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 592885,
            "range": "± 6496",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 31615,
            "range": "± 357",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2778,
            "range": "± 20",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 59108,
            "range": "± 339",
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
            "value": 28,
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
            "value": 34,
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
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1621,
            "range": "± 22",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8899,
            "range": "± 69",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 29320,
            "range": "± 176",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 597094,
            "range": "± 3329",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 716464,
            "range": "± 15183",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 31889,
            "range": "± 687",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 59061,
            "range": "± 254",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 39395,
            "range": "± 201",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 20670,
            "range": "± 370",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24430,
            "range": "± 173",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11769,
            "range": "± 101",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2274,
            "range": "± 55",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5626,
            "range": "± 219",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7610,
            "range": "± 386",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3499116,
            "range": "± 46367",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2105202,
            "range": "± 9669",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 35,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 44,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 42,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 118,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 90,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 197,
            "range": "± 3",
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
            "value": 86,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 37,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 96,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 100,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1943,
            "range": "± 24",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 350781,
            "range": "± 23531",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5856007,
            "range": "± 340441",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 9653,
            "range": "± 231",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 345,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1469,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 643,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 194,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 15033,
            "range": "± 307",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 11271,
            "range": "± 194",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3655,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 15927,
            "range": "± 141",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4149,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 11220,
            "range": "± 391",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3662,
            "range": "± 32",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11654506,
            "range": "± 259510",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1910088,
            "range": "± 323075",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 3371335,
            "range": "± 46815",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 4097378,
            "range": "± 168302",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "email": "ralph@haste.health",
            "name": "confused-moniker",
            "username": "confused-moniker"
          },
          "committer": {
            "email": "ralph@haste.health",
            "name": "confused-moniker",
            "username": "confused-moniker"
          },
          "distinct": true,
          "id": "3ba79a471f190ed8d01785e691e4a6c126f04059",
          "message": "Codegen docs: drop the claim that a test catches stale generated files\n\nhaste-codegen has no test that compares the checked-in generated files with\nwhat the manifest generates, so AGENTS.md and the crate README no longer say\n`cargo test -p haste-codegen` fails on drift.",
          "timestamp": "2026-12-11T00:33:36-06:00",
          "tree_id": "ad012a5ccb2afefdbf49bdc72ca869bcadfed2f1",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/3ba79a471f190ed8d01785e691e4a6c126f04059"
        },
        "date": 1796975629529,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 15898,
            "range": "± 666",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 328270,
            "range": "± 6665",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 16878,
            "range": "± 364",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1277,
            "range": "± 38",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 26331,
            "range": "± 1515",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 874,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 4853,
            "range": "± 155",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 15792,
            "range": "± 1173",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 368747,
            "range": "± 2669",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 409414,
            "range": "± 6168",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 920,
            "range": "± 55",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3158,
            "range": "± 528",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 3805,
            "range": "± 281",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1862099,
            "range": "± 31318",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1329306,
            "range": "± 34480",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 21439,
            "range": "± 314",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 40612,
            "range": "± 418",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 27632,
            "range": "± 718",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 12785,
            "range": "± 98",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 15921,
            "range": "± 145",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7837,
            "range": "± 190",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 72,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 58,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 115,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 46,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 19,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 52,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 53,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1065,
            "range": "± 43",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 221102,
            "range": "± 26470",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3372987,
            "range": "± 169013",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1697569,
            "range": "± 37042",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 1940598,
            "range": "± 70856",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 9823,
            "range": "± 558",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6955,
            "range": "± 53",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2038,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 8552,
            "range": "± 83",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2256,
            "range": "± 110",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6861,
            "range": "± 290",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2053,
            "range": "± 62",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 7448495,
            "range": "± 452500",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 987967,
            "range": "± 17535",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6244,
            "range": "± 266",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 241,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1043,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 467,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 141,
            "range": "± 1",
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
          "id": "d02b327d6b114021556b46f8a3920bb5294e14fe",
          "message": "Codegen generic structs for generation (#1633)",
          "timestamp": "2026-12-11T11:54:40-06:00",
          "tree_id": "e2322b5d6f0edb0d2417969705545daa22f19b15",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/d02b327d6b114021556b46f8a3920bb5294e14fe"
        },
        "date": 1797014708868,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28352,
            "range": "± 1067",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 585362,
            "range": "± 22897",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 31197,
            "range": "± 234",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2786,
            "range": "± 67",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 57899,
            "range": "± 1125",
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
            "value": 34,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 36,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 21,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 31,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 350429,
            "range": "± 22118",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 6222756,
            "range": "± 270946",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 608013,
            "range": "± 12778",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 757426,
            "range": "± 12230",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 27,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 36,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 43,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 120,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 89,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 236,
            "range": "± 13",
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
            "value": 88,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 37,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 94,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 95,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1921,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2185,
            "range": "± 61",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5788,
            "range": "± 454",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7340,
            "range": "± 514",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3384206,
            "range": "± 51741",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2113954,
            "range": "± 25675",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 32372,
            "range": "± 333",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 60784,
            "range": "± 475",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 40794,
            "range": "± 431",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 21141,
            "range": "± 296",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24492,
            "range": "± 211",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11834,
            "range": "± 162",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1547,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8741,
            "range": "± 192",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 29103,
            "range": "± 335",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 3493612,
            "range": "± 76734",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 3811542,
            "range": "± 77708",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 18228,
            "range": "± 209",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 10849,
            "range": "± 87",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3773,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 15285,
            "range": "± 510",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4476,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 10929,
            "range": "± 255",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3784,
            "range": "± 57",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11645312,
            "range": "± 318731",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1980697,
            "range": "± 26684",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 9894,
            "range": "± 325",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 342,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1474,
            "range": "± 78",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 642,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 194,
            "range": "± 1",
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
          "id": "95eafe69758c98693edfaf85d14b3c833a923e3a",
          "message": "Requests and bundle entries are parsed as the request's FHIR version (#1634)",
          "timestamp": "2026-12-11T12:22:49-06:00",
          "tree_id": "6424a36b1cb8d2db7c90eb85cc018b6c73faad30",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/95eafe69758c98693edfaf85d14b3c833a923e3a"
        },
        "date": 1797016950671,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 16147,
            "range": "± 1064",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 340307,
            "range": "± 5373",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 16907,
            "range": "± 263",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1341,
            "range": "± 60",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 28171,
            "range": "± 1836",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 218954,
            "range": "± 27729",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3485663,
            "range": "± 322795",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 363742,
            "range": "± 17828",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 407546,
            "range": "± 3728",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 21,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 25,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 24,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 73,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 59,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 122,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 47,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 55,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 53,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1098,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 948,
            "range": "± 51",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3382,
            "range": "± 335",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4022,
            "range": "± 352",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1866700,
            "range": "± 72722",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1415041,
            "range": "± 38679",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20994,
            "range": "± 1102",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 40616,
            "range": "± 739",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 27869,
            "range": "± 625",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 13243,
            "range": "± 240",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 16351,
            "range": "± 293",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8339,
            "range": "± 219",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 959,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5249,
            "range": "± 72",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 17207,
            "range": "± 497",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1897799,
            "range": "± 161138",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2354124,
            "range": "± 394147",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 11076,
            "range": "± 304",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6977,
            "range": "± 244",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2180,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 8896,
            "range": "± 184",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2729,
            "range": "± 69",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 7088,
            "range": "± 78",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2131,
            "range": "± 182",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 7721724,
            "range": "± 667785",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1163172,
            "range": "± 84787",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6363,
            "range": "± 323",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 241,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1072,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 545,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 144,
            "range": "± 1",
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
          "id": "eb86408323d3f5c94bdc6ea778662cb09b80f31e",
          "message": "A system context takes the FHIR version of the project it acts in (#1635)",
          "timestamp": "2026-12-11T13:07:15-06:00",
          "tree_id": "b971ce08c22c4a735f26c4e3b0d87804202787b7",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/eb86408323d3f5c94bdc6ea778662cb09b80f31e"
        },
        "date": 1797019472333,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 22660,
            "range": "± 814",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 471907,
            "range": "± 3942",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 24930,
            "range": "± 672",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2184,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 46172,
            "range": "± 246",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 284364,
            "range": "± 29408",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5522953,
            "range": "± 166540",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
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
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 447943,
            "range": "± 11673",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 507693,
            "range": "± 3039",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1334,
            "range": "± 178",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4586,
            "range": "± 245",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5772,
            "range": "± 540",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2373480,
            "range": "± 60936",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1886249,
            "range": "± 186698",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 25388,
            "range": "± 569",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 49238,
            "range": "± 265",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 33595,
            "range": "± 321",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16390,
            "range": "± 107",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 19632,
            "range": "± 147",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9719,
            "range": "± 192",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 96,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 72,
            "range": "± 1",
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
            "value": 66,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 29,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 75,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1536,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1202,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7346,
            "range": "± 143",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24499,
            "range": "± 189",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7700,
            "range": "± 122",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 271,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1130,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 542,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 163,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2384511,
            "range": "± 87178",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2958180,
            "range": "± 98751",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14237,
            "range": "± 241",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8582,
            "range": "± 225",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2769,
            "range": "± 75",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11751,
            "range": "± 305",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3362,
            "range": "± 52",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8608,
            "range": "± 129",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2814,
            "range": "± 22",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 10401593,
            "range": "± 577968",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1620961,
            "range": "± 48680",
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
          "id": "95d40a5130eda3916a0d51a98a528fb9c9e9b478",
          "message": "Public routes verification on fhir versions (#1637)",
          "timestamp": "2026-12-11T14:02:00-06:00",
          "tree_id": "1c2e43981eb201bd9eea2fe743f1a7409e91f6ac",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/95d40a5130eda3916a0d51a98a528fb9c9e9b478"
        },
        "date": 1797022421368,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28267,
            "range": "± 410",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 588526,
            "range": "± 5496",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 31155,
            "range": "± 203",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2814,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 57532,
            "range": "± 474",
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
            "value": 34,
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
            "value": 29,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 351477,
            "range": "± 22529",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5134600,
            "range": "± 239957",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 613934,
            "range": "± 43756",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 795548,
            "range": "± 5101",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2154,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5549,
            "range": "± 639",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7300,
            "range": "± 356",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3536473,
            "range": "± 100437",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2113239,
            "range": "± 15609",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 33369,
            "range": "± 301",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 62142,
            "range": "± 689",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 41201,
            "range": "± 288",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 21748,
            "range": "± 385",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24842,
            "range": "± 213",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11959,
            "range": "± 481",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 18198,
            "range": "± 218",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 10456,
            "range": "± 235",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3847,
            "range": "± 65",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 14857,
            "range": "± 604",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4518,
            "range": "± 35",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 11234,
            "range": "± 194",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3769,
            "range": "± 28",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11573178,
            "range": "± 162369",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 2005130,
            "range": "± 39535",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1627,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8919,
            "range": "± 68",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 29796,
            "range": "± 189",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 34,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 119,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 89,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 197,
            "range": "± 2",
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
            "value": 87,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 37,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 94,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 95,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1945,
            "range": "± 48",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 3286818,
            "range": "± 41153",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 3834030,
            "range": "± 32265",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 9698,
            "range": "± 101",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 332,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1456,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 663,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 200,
            "range": "± 2",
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
          "id": "b3deecb0d813cdee96e7912bbc3962ce9af68222",
          "message": "Model: date, conversion, sqlx and strategy helpers leave `r4` (#1639)",
          "timestamp": "2026-12-11T15:28:06-06:00",
          "tree_id": "c47710adeee4504f606f84f2d3b4a9e5ada24c46",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/b3deecb0d813cdee96e7912bbc3962ce9af68222"
        },
        "date": 1797027400608,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28297,
            "range": "± 589",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 587263,
            "range": "± 5213",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 31076,
            "range": "± 271",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2830,
            "range": "± 117",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 58871,
            "range": "± 1341",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 19,
            "range": "± 1",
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
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 34,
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
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 349515,
            "range": "± 23670",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4895838,
            "range": "± 102565",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 626080,
            "range": "± 32097",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 734455,
            "range": "± 10618",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 26,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 34,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 42,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 42,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 120,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 90,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 196,
            "range": "± 23",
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
            "value": 88,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 37,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 94,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 95,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1905,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 2054,
            "range": "± 48",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5787,
            "range": "± 597",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7147,
            "range": "± 298",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3382280,
            "range": "± 21926",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2092839,
            "range": "± 7425",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 32639,
            "range": "± 359",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 59986,
            "range": "± 301",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 41047,
            "range": "± 288",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 21234,
            "range": "± 244",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 24811,
            "range": "± 151",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 11931,
            "range": "± 59",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1599,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8897,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 30977,
            "range": "± 1161",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 18040,
            "range": "± 147",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 10964,
            "range": "± 229",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3834,
            "range": "± 330",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 15036,
            "range": "± 391",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4539,
            "range": "± 39",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 11118,
            "range": "± 183",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3790,
            "range": "± 52",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11408930,
            "range": "± 99512",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1967520,
            "range": "± 22850",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 9647,
            "range": "± 329",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 323,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1468,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 642,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 192,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 3346353,
            "range": "± 28309",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 3684554,
            "range": "± 36240",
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
          "id": "64f72fcd676f0fd34aaa253fc992994533946e4f",
          "message": "Setup shared datatypes between fhir versions (#1640)",
          "timestamp": "2026-12-11T18:30:40-06:00",
          "tree_id": "88243089fd7f6a65a11265146bd3e4214e5cb170",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/64f72fcd676f0fd34aaa253fc992994533946e4f"
        },
        "date": 1797037941145,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 21780,
            "range": "± 443",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 463675,
            "range": "± 16814",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 23763,
            "range": "± 152",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2089,
            "range": "± 231",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 43841,
            "range": "± 2030",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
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
            "value": 25,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 21,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 282572,
            "range": "± 29630",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5454578,
            "range": "± 458441",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 449197,
            "range": "± 4983",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 491272,
            "range": "± 5618",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1313,
            "range": "± 65",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4299,
            "range": "± 200",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5106,
            "range": "± 227",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2130255,
            "range": "± 208529",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1705918,
            "range": "± 34900",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 24836,
            "range": "± 541",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 48194,
            "range": "± 334",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 31689,
            "range": "± 466",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16402,
            "range": "± 1140",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 19604,
            "range": "± 473",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9820,
            "range": "± 70",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 95,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 156,
            "range": "± 0",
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
            "name": "fhir-model::datetime_serialize/date year",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 76,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1497,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1228,
            "range": "± 39",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7157,
            "range": "± 63",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24075,
            "range": "± 153",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 3084490,
            "range": "± 798845",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 4548839,
            "range": "± 748286",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14665,
            "range": "± 692",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8984,
            "range": "± 123",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2767,
            "range": "± 72",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11931,
            "range": "± 205",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3767,
            "range": "± 48",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8939,
            "range": "± 217",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2827,
            "range": "± 35",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11821881,
            "range": "± 206088",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1605967,
            "range": "± 448154",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7742,
            "range": "± 245",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 267,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1162,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 526,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 164,
            "range": "± 1",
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
          "id": "633797a92735c6264e7199a024d0a5a3efd997fa",
          "message": "Model: Extension is shared, with each release's own values (#1641)",
          "timestamp": "2026-12-11T22:54:22-06:00",
          "tree_id": "fb6bf15a0b825efe0d9ce5a5c04dadccf34f496f",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/633797a92735c6264e7199a024d0a5a3efd997fa"
        },
        "date": 1797053686784,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 22582,
            "range": "± 399",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 472067,
            "range": "± 4514",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 24506,
            "range": "± 329",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2079,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 43809,
            "range": "± 134",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 286193,
            "range": "± 29285",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4334201,
            "range": "± 427717",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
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
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1286,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7985,
            "range": "± 274",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 27320,
            "range": "± 1152",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1264,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4209,
            "range": "± 110",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5129,
            "range": "± 276",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2112800,
            "range": "± 10005",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1743670,
            "range": "± 33957",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 25610,
            "range": "± 703",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 47237,
            "range": "± 250",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 32382,
            "range": "± 449",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16012,
            "range": "± 370",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 19374,
            "range": "± 174",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9660,
            "range": "± 118",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 95,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 72,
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
            "value": 67,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 71,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 75,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1539,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 8003,
            "range": "± 375",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 283,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1191,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 535,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 163,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 443084,
            "range": "± 5586",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 495929,
            "range": "± 6289",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14892,
            "range": "± 403",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8726,
            "range": "± 92",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2914,
            "range": "± 57",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11988,
            "range": "± 342",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3149,
            "range": "± 64",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 9024,
            "range": "± 91",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2762,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9323334,
            "range": "± 247063",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1391196,
            "range": "± 24412",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2320291,
            "range": "± 22313",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2819077,
            "range": "± 24048",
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
          "id": "06acfd149f68d91ebeffc8b9c91a968d8f50b983",
          "message": "Beginning migration of haste artifacts (#1642)",
          "timestamp": "2026-12-12T01:53:54-06:00",
          "tree_id": "69817cdf98dbbe03232e72f8a19eed58be5fd348",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/06acfd149f68d91ebeffc8b9c91a968d8f50b983"
        },
        "date": 1797064039778,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 14889,
            "range": "± 95",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 310566,
            "range": "± 1332",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 15885,
            "range": "± 144",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1203,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 24093,
            "range": "± 170",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 15,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 205655,
            "range": "± 22901",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3064561,
            "range": "± 58874",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 872,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 4578,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 14848,
            "range": "± 623",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 845,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 2960,
            "range": "± 518",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 3471,
            "range": "± 321",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1665106,
            "range": "± 13302",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1254462,
            "range": "± 11010",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 65,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 54,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 109,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 42,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 46,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 48,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 987,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 19386,
            "range": "± 714",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 37085,
            "range": "± 303",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 24911,
            "range": "± 111",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 12054,
            "range": "± 237",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 14614,
            "range": "± 115",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7206,
            "range": "± 35",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 10160,
            "range": "± 72",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6165,
            "range": "± 57",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1897,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 7973,
            "range": "± 246",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2097,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6048,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1909,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 6504134,
            "range": "± 52870",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 913400,
            "range": "± 5051",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 336560,
            "range": "± 5072",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 372522,
            "range": "± 16524",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 5757,
            "range": "± 498",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 215,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 956,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 428,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 130,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1568350,
            "range": "± 19781",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 1790052,
            "range": "± 386066",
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
          "id": "1e7d3092412c048e515be6cdebe030a2dd53c7cf",
          "message": "Move haste artifacts version agnostic (#1643)",
          "timestamp": "2026-12-12T01:58:54-06:00",
          "tree_id": "6f2bf644a79141e588434d87050c905536491bad",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/1e7d3092412c048e515be6cdebe030a2dd53c7cf"
        },
        "date": 1797066470347,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 23115,
            "range": "± 319",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 476189,
            "range": "± 9078",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 24960,
            "range": "± 252",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2032,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 40143,
            "range": "± 493",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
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
            "value": 25,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 284509,
            "range": "± 30450",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4436792,
            "range": "± 186784",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1242,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7316,
            "range": "± 55",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24310,
            "range": "± 283",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1267,
            "range": "± 37",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4285,
            "range": "± 179",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5132,
            "range": "± 306",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2120737,
            "range": "± 15011",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1700245,
            "range": "± 36048",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 24812,
            "range": "± 350",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 47666,
            "range": "± 291",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 32002,
            "range": "± 199",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16465,
            "range": "± 351",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 19866,
            "range": "± 212",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9581,
            "range": "± 87",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 455268,
            "range": "± 1734",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 529114,
            "range": "± 2691",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 31,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 96,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 72,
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
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 65,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 76,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 75,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1492,
            "range": "± 20",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2287392,
            "range": "± 35499",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2857286,
            "range": "± 44956",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7890,
            "range": "± 275",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 274,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1236,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 536,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 163,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14880,
            "range": "± 217",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8695,
            "range": "± 154",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2985,
            "range": "± 50",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 12233,
            "range": "± 396",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3238,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8763,
            "range": "± 196",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2945,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9134550,
            "range": "± 83210",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1397185,
            "range": "± 26072",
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
          "id": "8f06759f1055a16f1867a460554a4367792bd833",
          "message": "MLLP: the frame size limit is checked before every read (#1644)",
          "timestamp": "2026-12-12T11:49:56-06:00",
          "tree_id": "f253738e90ab9e29a537659db405dbdc38acf4da",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/8f06759f1055a16f1867a460554a4367792bd833"
        },
        "date": 1797100026381,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 16797,
            "range": "± 733",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 347346,
            "range": "± 6293",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 17158,
            "range": "± 1214",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1357,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 27298,
            "range": "± 1657",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 231831,
            "range": "± 28391",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3717278,
            "range": "± 262437",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 18,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 18,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 376160,
            "range": "± 7488",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 403116,
            "range": "± 4523",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 961,
            "range": "± 86",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3280,
            "range": "± 477",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 3938,
            "range": "± 198",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1854527,
            "range": "± 113115",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1378939,
            "range": "± 103856",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 21554,
            "range": "± 416",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 41548,
            "range": "± 421",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 28442,
            "range": "± 898",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 13118,
            "range": "± 733",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 16397,
            "range": "± 478",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8044,
            "range": "± 108",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 16,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 26,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 70,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 59,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 120,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 47,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 19,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 53,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 50,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1086,
            "range": "± 87",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 10742,
            "range": "± 135",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6522,
            "range": "± 53",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2059,
            "range": "± 112",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 8539,
            "range": "± 379",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2225,
            "range": "± 206",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6603,
            "range": "± 193",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2062,
            "range": "± 261",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 7085048,
            "range": "± 122107",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 969562,
            "range": "± 20062",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 932,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5045,
            "range": "± 81",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 16394,
            "range": "± 1093",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6307,
            "range": "± 651",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 232,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1010,
            "range": "± 60",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 452,
            "range": "± 96",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 141,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1674753,
            "range": "± 73649",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2160489,
            "range": "± 166339",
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
          "id": "e2fa46d63b400b7294edc0a52a5acc169dab7ca1",
          "message": "Search: token and reference values are grouped by one helper (#1648)",
          "timestamp": "2026-12-12T12:18:42-06:00",
          "tree_id": "4a3b5eefaabcdec1c9f59fdb2f692857ea7b2666",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/e2fa46d63b400b7294edc0a52a5acc169dab7ca1"
        },
        "date": 1797102193464,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 14994,
            "range": "± 706",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 316486,
            "range": "± 10943",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 16397,
            "range": "± 486",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1270,
            "range": "± 76",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 25602,
            "range": "± 472",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 213503,
            "range": "± 30399",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3409250,
            "range": "± 97851",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 17,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 17,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 346253,
            "range": "± 18721",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 392090,
            "range": "± 17696",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 915,
            "range": "± 109",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3117,
            "range": "± 629",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 3778,
            "range": "± 356",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1815251,
            "range": "± 133936",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1259670,
            "range": "± 61636",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20338,
            "range": "± 833",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 37527,
            "range": "± 2227",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 26382,
            "range": "± 660",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 12212,
            "range": "± 204",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 15894,
            "range": "± 1047",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7850,
            "range": "± 238",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 13,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 22,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 66,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 56,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 107,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 44,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 47,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 48,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1031,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 898,
            "range": "± 38",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 4770,
            "range": "± 88",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 15662,
            "range": "± 1127",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6078,
            "range": "± 140",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 228,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1023,
            "range": "± 37",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 458,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 133,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1657863,
            "range": "± 63661",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 1860210,
            "range": "± 118076",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 10159,
            "range": "± 588",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6455,
            "range": "± 169",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1969,
            "range": "± 125",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 8355,
            "range": "± 837",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2226,
            "range": "± 64",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6468,
            "range": "± 257",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2028,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 6822989,
            "range": "± 140267",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 931048,
            "range": "± 62172",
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
          "id": "67b379978f192e5cd1e87793bbd82b079c3dd5b5",
          "message": "Server build: the stylesheet's packages come from the lockfile, without install scripts (#1656)",
          "timestamp": "2026-12-12T12:53:44-06:00",
          "tree_id": "38b1a36ff31070f16b75e98e97566237b639c790",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/67b379978f192e5cd1e87793bbd82b079c3dd5b5"
        },
        "date": 1797105413231,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 23216,
            "range": "± 256",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 443171,
            "range": "± 3840",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 25236,
            "range": "± 370",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1822,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 38189,
            "range": "± 183",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 27,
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
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 245220,
            "range": "± 16619",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3312965,
            "range": "± 42142",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1176,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 6403,
            "range": "± 53",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 20898,
            "range": "± 808",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1159,
            "range": "± 36",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4217,
            "range": "± 178",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5012,
            "range": "± 338",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2209070,
            "range": "± 14228",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1820528,
            "range": "± 20582",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 25559,
            "range": "± 323",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 49367,
            "range": "± 244",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 33628,
            "range": "± 936",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 15694,
            "range": "± 135",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 19194,
            "range": "± 659",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9626,
            "range": "± 190",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 25,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 81,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 64,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 129,
            "range": "± 2",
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
            "value": 70,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 82,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 67,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 1636,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 435625,
            "range": "± 5025",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 480605,
            "range": "± 9715",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7624,
            "range": "± 309",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 277,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1223,
            "range": "± 61",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 569,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 172,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2037295,
            "range": "± 3349",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2231334,
            "range": "± 10905",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 12897,
            "range": "± 194",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 7650,
            "range": "± 496",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2393,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 10534,
            "range": "± 174",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2995,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 7644,
            "range": "± 287",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2376,
            "range": "± 61",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9161239,
            "range": "± 146130",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1351035,
            "range": "± 10986",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "RP",
            "username": "confused-moniker",
            "email": "ralph@haste.health"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "44e5ce7a3224eb64d8dec599039ea226e77e1d97",
          "message": "r5/3.2g issue type is imported from the model root (#1687)",
          "timestamp": "2026-12-13T23:04:56Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/44e5ce7a3224eb64d8dec599039ea226e77e1d97"
        },
        "date": 1797215143118,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 28172,
            "range": "± 345",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 586798,
            "range": "± 12369",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 30862,
            "range": "± 215",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2814,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 58904,
            "range": "± 663",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 34,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 43,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 116,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 89,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 197,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 33,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 44,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 63,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 840,
            "range": "± 24",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 56,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 1268,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 350130,
            "range": "± 21977",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4820490,
            "range": "± 53984",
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
            "value": 35,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 21,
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
            "name": "deidentify::transform/observation",
            "value": 2056,
            "range": "± 28",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 5579,
            "range": "± 79",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 7128,
            "range": "± 289",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 3340856,
            "range": "± 37807",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2096130,
            "range": "± 28697",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 25239,
            "range": "± 405",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 52150,
            "range": "± 295",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 33812,
            "range": "± 218",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 17640,
            "range": "± 120",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 22135,
            "range": "± 195",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 10205,
            "range": "± 144",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 598436,
            "range": "± 8869",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 709564,
            "range": "± 8543",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 5,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 1,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 2775,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 2779,
            "range": "± 24",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 345395,
            "range": "± 8893",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 80899,
            "range": "± 793",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 174006,
            "range": "± 38233",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 64493,
            "range": "± 5994",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 236780,
            "range": "± 1577",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 79055,
            "range": "± 657",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 174885,
            "range": "± 38265",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 64638,
            "range": "± 5963",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 18276,
            "range": "± 148",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 10742,
            "range": "± 82",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 3340,
            "range": "± 150",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 15026,
            "range": "± 101",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 4151,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 10960,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 3312,
            "range": "± 144",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 11382773,
            "range": "± 71243",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1941149,
            "range": "± 28852",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 7429,
            "range": "± 259",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 212,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1460,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 668,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 131,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 3126548,
            "range": "± 25217",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 3587274,
            "range": "± 44251",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 212,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1964,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 2023,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 1000,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 6447,
            "range": "± 56",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 786,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1552,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 214,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 27409,
            "range": "± 339",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 27819,
            "range": "± 400",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 999,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 12988,
            "range": "± 59",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 7513,
            "range": "± 70",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1559,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 213,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 427952,
            "range": "± 6367",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 432469,
            "range": "± 6159",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 1002,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 125257,
            "range": "± 469",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 109420,
            "range": "± 1124",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1556,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1570,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 8821,
            "range": "± 129",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 29024,
            "range": "± 250",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "RP",
            "username": "confused-moniker",
            "email": "ralph@haste.health"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "6cda5d3b6caa1583194328333942676ecc742116",
          "message": "The capability statement is the release's own resource (#1707)",
          "timestamp": "2026-12-15T02:50:37Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/6cda5d3b6caa1583194328333942676ecc742116"
        },
        "date": 1797321176368,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 15686,
            "range": "± 139",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 327471,
            "range": "± 9958",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 16447,
            "range": "± 763",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1344,
            "range": "± 74",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 27778,
            "range": "± 1494",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 356321,
            "range": "± 3452",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4601620,
            "range": "± 519457",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 17690,
            "range": "± 256",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 35121,
            "range": "± 500",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 23462,
            "range": "± 311",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 12547,
            "range": "± 787",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 16525,
            "range": "± 183",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 6857,
            "range": "± 360",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 19,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 19,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 922,
            "range": "± 44",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3109,
            "range": "± 279",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4083,
            "range": "± 410",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1916884,
            "range": "± 148342",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1314529,
            "range": "± 21787",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 355721,
            "range": "± 16897",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 395751,
            "range": "± 27006",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 5308,
            "range": "± 427",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 150,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 984,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 462,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 92,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 170,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1502,
            "range": "± 43",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1577,
            "range": "± 31",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 692,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 2885,
            "range": "± 150",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 585,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1055,
            "range": "± 64",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 169,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 22135,
            "range": "± 461",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 21805,
            "range": "± 457",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 686,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 6763,
            "range": "± 138",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6059,
            "range": "± 319",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1064,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 165,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 324657,
            "range": "± 23263",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 323902,
            "range": "± 10832",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 683,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 64930,
            "range": "± 964",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 86024,
            "range": "± 2580",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1032,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 845,
            "range": "± 53",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 4614,
            "range": "± 150",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 15368,
            "range": "± 1031",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 10833,
            "range": "± 441",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6802,
            "range": "± 173",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1965,
            "range": "± 32",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 8603,
            "range": "± 93",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2355,
            "range": "± 112",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6803,
            "range": "± 178",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1971,
            "range": "± 32",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 7018223,
            "range": "± 220256",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1163669,
            "range": "± 69829",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 7,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 3,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 1730,
            "range": "± 58",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 1807,
            "range": "± 101",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 469,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 471,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 33,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 38,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 720,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 63,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 63,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 238387,
            "range": "± 17650",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 41164,
            "range": "± 517",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 127016,
            "range": "± 26127",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 43404,
            "range": "± 4889",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 150473,
            "range": "± 2323",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 42110,
            "range": "± 2422",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 127382,
            "range": "± 26923",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 43705,
            "range": "± 5142",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1733502,
            "range": "± 46600",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 1915543,
            "range": "± 134403",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 26,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 71,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 57,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 119,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 19,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 20,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 24,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 38,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 522,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 34,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 820,
            "range": "± 16",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "RP",
            "username": "confused-moniker",
            "email": "ralph@haste.health"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "99eba4a1d7709e3756b78f7f26fd0ceb6523dbfe",
          "message": "OpDef version agnostic view (#1711)",
          "timestamp": "2026-12-15T23:13:07Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/99eba4a1d7709e3756b78f7f26fd0ceb6523dbfe"
        },
        "date": 1797399093357,
        "tool": "cargo",
        "benches": [
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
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
            "value": 25,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 22085,
            "range": "± 256",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 44733,
            "range": "± 473",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 29419,
            "range": "± 346",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16653,
            "range": "± 225",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 20912,
            "range": "± 171",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8711,
            "range": "± 69",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 186,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1637,
            "range": "± 37",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1678,
            "range": "± 35",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 814,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 3914,
            "range": "± 47",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 676,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1223,
            "range": "± 24",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 186,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 23263,
            "range": "± 243",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 23585,
            "range": "± 285",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 814,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 9945,
            "range": "± 183",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6718,
            "range": "± 54",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1217,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 186,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 356363,
            "range": "± 1641",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 359462,
            "range": "± 2126",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 814,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 96507,
            "range": "± 1808",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 100141,
            "range": "± 1636",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1221,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 444120,
            "range": "± 4611",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5242761,
            "range": "± 360004",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14333,
            "range": "± 269",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8925,
            "range": "± 252",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2540,
            "range": "± 20",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11752,
            "range": "± 63",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3191,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8750,
            "range": "± 231",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2557,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9321411,
            "range": "± 194888",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1491548,
            "range": "± 24600",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message",
            "value": 21859,
            "range": "± 323",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 462464,
            "range": "± 3015",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 23626,
            "range": "± 218",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2062,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 43606,
            "range": "± 179",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 292952,
            "range": "± 5357",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 59896,
            "range": "± 939",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 154463,
            "range": "± 34677",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 52475,
            "range": "± 5459",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 197386,
            "range": "± 1369",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 56589,
            "range": "± 409",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 152599,
            "range": "± 33703",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 51761,
            "range": "± 5328",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1283,
            "range": "± 48",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4170,
            "range": "± 230",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5158,
            "range": "± 246",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2147250,
            "range": "± 20394",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1753997,
            "range": "± 35552",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 10,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 2340,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 2372,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 670,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 680,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 53,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 62,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 63,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 977,
            "range": "± 38",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 80,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 76,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1151,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 6893,
            "range": "± 168",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 23467,
            "range": "± 610",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2320814,
            "range": "± 44136",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2932885,
            "range": "± 71341",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 97,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 73,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 155,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 50,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 638,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 43,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 987,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 435112,
            "range": "± 6331",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 494177,
            "range": "± 8232",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6370,
            "range": "± 308",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 181,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1138,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 541,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 110,
            "range": "± 1",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "committer": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "id": "d2f94a9d7432d70e3b660f8628d95faef144ac3a",
          "message": "Set versions to 0.131.21",
          "timestamp": "2026-12-17T07:55:13Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/d2f94a9d7432d70e3b660f8628d95faef144ac3a"
        },
        "date": 1797527451775,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 27330,
            "range": "± 463",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 519470,
            "range": "± 7065",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 29312,
            "range": "± 476",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2111,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 42967,
            "range": "± 619",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 30,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 372755,
            "range": "± 7844",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4156789,
            "range": "± 46452",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 25377,
            "range": "± 371",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 50922,
            "range": "± 639",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 33913,
            "range": "± 679",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 17541,
            "range": "± 355",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 22407,
            "range": "± 292",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9507,
            "range": "± 146",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 491468,
            "range": "± 9318",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 553033,
            "range": "± 7214",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1328,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7215,
            "range": "± 98",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 23745,
            "range": "± 511",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 261551,
            "range": "± 7290",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 52674,
            "range": "± 4988",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 123731,
            "range": "± 23328",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 47675,
            "range": "± 2883",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 195874,
            "range": "± 2703",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 52787,
            "range": "± 848",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 123986,
            "range": "± 23393",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 48042,
            "range": "± 2899",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2216933,
            "range": "± 24304",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2560796,
            "range": "± 30368",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 92,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 74,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 150,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 29,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 28,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 33,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 46,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 719,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 1024,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1286,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4774,
            "range": "± 349",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5816,
            "range": "± 286",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2488054,
            "range": "± 30069",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 2038591,
            "range": "± 19514",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14894,
            "range": "± 241",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8700,
            "range": "± 243",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2720,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 12014,
            "range": "± 304",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3478,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8635,
            "range": "± 137",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2716,
            "range": "± 45",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 10282084,
            "range": "± 245771",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1612756,
            "range": "± 25053",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6806,
            "range": "± 438",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 204,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1323,
            "range": "± 22",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 615,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 127,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 237,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 2011,
            "range": "± 32",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 2072,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 1032,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 4035,
            "range": "± 66",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 807,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1460,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 235,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 30817,
            "range": "± 752",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 30789,
            "range": "± 568",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 1027,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 9103,
            "range": "± 136",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 8375,
            "range": "± 115",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1472,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 236,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 463291,
            "range": "± 9297",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 465020,
            "range": "± 8296",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 1027,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 85238,
            "range": "± 1112",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 123683,
            "range": "± 1495",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1478,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 10,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 5,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 2385,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 2398,
            "range": "± 35",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 723,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 710,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 105,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 110,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 52,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 912,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 90,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 86,
            "range": "± 1",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "RP",
            "username": "confused-moniker",
            "email": "ralph@haste.health"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "4317b3eee06b8a999320490f14f8b34f72e830ab",
          "message": "CLI Profile for version (#1728)",
          "timestamp": "2026-12-18T03:30:40Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/4317b3eee06b8a999320490f14f8b34f72e830ab"
        },
        "date": 1797612886530,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 22598,
            "range": "± 229",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 474174,
            "range": "± 6695",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 24229,
            "range": "± 1391",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2068,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 43941,
            "range": "± 366",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 17,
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
            "value": 25,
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
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 441026,
            "range": "± 11606",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 4839441,
            "range": "± 119460",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 22392,
            "range": "± 129",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 45311,
            "range": "± 310",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 29835,
            "range": "± 163",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 16600,
            "range": "± 131",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 21107,
            "range": "± 84",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8829,
            "range": "± 88",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 434713,
            "range": "± 5862",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 496083,
            "range": "± 1559",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1151,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 6913,
            "range": "± 253",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24362,
            "range": "± 679",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 296410,
            "range": "± 5598",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 58838,
            "range": "± 268",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 148205,
            "range": "± 31997",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 57411,
            "range": "± 5145",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 199819,
            "range": "± 3896",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 57624,
            "range": "± 486",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 146982,
            "range": "± 31672",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 57051,
            "range": "± 4981",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 189,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1685,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1734,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 825,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 4242,
            "range": "± 75",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 657,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1168,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 189,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 24185,
            "range": "± 159",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 24405,
            "range": "± 175",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 824,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 10242,
            "range": "± 31",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6526,
            "range": "± 22",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1172,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 188,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 367524,
            "range": "± 1953",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 371150,
            "range": "± 3716",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 829,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 96906,
            "range": "± 1065",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 95172,
            "range": "± 271",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1169,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1276,
            "range": "± 36",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4185,
            "range": "± 170",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5113,
            "range": "± 213",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2122099,
            "range": "± 22174",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1694717,
            "range": "± 11329",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 10,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 2301,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 2368,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 665,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 631,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 46,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 51,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 68,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 988,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 80,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 76,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2285421,
            "range": "± 28734",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2820483,
            "range": "± 15276",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 14266,
            "range": "± 110",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8559,
            "range": "± 206",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2442,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 12027,
            "range": "± 294",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3051,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8831,
            "range": "± 221",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2483,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9270908,
            "range": "± 96250",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1462848,
            "range": "± 21955",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 96,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 72,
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
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 27,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 25,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 51,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 635,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 42,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 1004,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6249,
            "range": "± 222",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 180,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1162,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 558,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 110,
            "range": "± 0",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "RP",
            "username": "confused-moniker",
            "email": "ralph@haste.health"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "df3cb653aeb59d0a600be50a12367db8e8c002f2",
          "message": "R5's unit tests run in a job of their own (#1739)",
          "timestamp": "2026-12-19T06:16:28Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/df3cb653aeb59d0a600be50a12367db8e8c002f2"
        },
        "date": 1797696392959,
        "tool": "cargo",
        "benches": [
          {
            "name": "hl7v2::simple message",
            "value": 20473,
            "range": "± 158",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 394299,
            "range": "± 1682",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 21918,
            "range": "± 118",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1590,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 32574,
            "range": "± 310",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 12024,
            "range": "± 81",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6861,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2073,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 9772,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2695,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6844,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2119,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 8718276,
            "range": "± 48275",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1390989,
            "range": "± 9880",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 73,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 57,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 118,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 25,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 42,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 572,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 34,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 932,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 290777,
            "range": "± 14266",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3357645,
            "range": "± 17439",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20056,
            "range": "± 58",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 39827,
            "range": "± 71",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 26431,
            "range": "± 74",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 14120,
            "range": "± 48",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 17910,
            "range": "± 106",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7442,
            "range": "± 87",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1728906,
            "range": "± 10892",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2084100,
            "range": "± 9721",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 5296,
            "range": "± 322",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 161,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1014,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 489,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 101,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 8,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 1811,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 1833,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 494,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 502,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 102,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 102,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 709,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 78,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 73,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 395475,
            "range": "± 1043",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 442879,
            "range": "± 2808",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1043,
            "range": "± 31",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3759,
            "range": "± 142",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4582,
            "range": "± 227",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2005436,
            "range": "± 8877",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1692957,
            "range": "± 12880",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1039,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5548,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 17835,
            "range": "± 67",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 200029,
            "range": "± 5808",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 45553,
            "range": "± 247",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 97147,
            "range": "± 16772",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 39597,
            "range": "± 2608",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 153040,
            "range": "± 680",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 46108,
            "range": "± 286",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 96797,
            "range": "± 16584",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 39743,
            "range": "± 2714",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 182,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1565,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1618,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 785,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 3185,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 628,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1113,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 181,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 23551,
            "range": "± 175",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 23734,
            "range": "± 177",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 782,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 7154,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6444,
            "range": "± 31",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1110,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 181,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 356187,
            "range": "± 2803",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 358363,
            "range": "± 3246",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 787,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 66907,
            "range": "± 149",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 94455,
            "range": "± 557",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1112,
            "range": "± 4",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "committer": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "id": "507c20faa6dbd5a2c8fc13e9100bc510c57cc255",
          "message": "Set versions to 0.134.2",
          "timestamp": "2026-12-21T23:03:43Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/507c20faa6dbd5a2c8fc13e9100bc510c57cc255"
        },
        "date": 1797964144787,
        "tool": "cargo",
        "benches": [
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
            "value": 25,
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
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 297852,
            "range": "± 1658",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 60109,
            "range": "± 300",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 149907,
            "range": "± 32185",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 51908,
            "range": "± 5099",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 193979,
            "range": "± 716",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 59386,
            "range": "± 241",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 148635,
            "range": "± 31640",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 52036,
            "range": "± 5059",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 193,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1713,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1769,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 840,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 4260,
            "range": "± 59",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 672,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1261,
            "range": "± 20",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 191,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 24004,
            "range": "± 304",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 24257,
            "range": "± 310",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 842,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 9719,
            "range": "± 37",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6533,
            "range": "± 92",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1268,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 190,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 367567,
            "range": "± 4308",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 374099,
            "range": "± 4415",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 846,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 96465,
            "range": "± 492",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 97284,
            "range": "± 1249",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1257,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6576,
            "range": "± 336",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 185,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1207,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 579,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 118,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::es_index/bulk_lines/synthea_744",
            "value": 17427975,
            "range": "± 768044",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 13951,
            "range": "± 255",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8360,
            "range": "± 89",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2478,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11466,
            "range": "± 99",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3224,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8440,
            "range": "± 172",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2514,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9192643,
            "range": "± 56568",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1471963,
            "range": "± 14240",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 22490,
            "range": "± 261",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 46302,
            "range": "± 162",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 29877,
            "range": "± 289",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 17110,
            "range": "± 153",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 23104,
            "range": "± 283",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 8779,
            "range": "± 88",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message",
            "value": 23187,
            "range": "± 312",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 475545,
            "range": "± 3148",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 25008,
            "range": "± 138",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2046,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 43485,
            "range": "± 95",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1363,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4153,
            "range": "± 500",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5217,
            "range": "± 1674",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2186775,
            "range": "± 15941",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1719825,
            "range": "± 20503",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 447392,
            "range": "± 5805",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5003279,
            "range": "± 136035",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 436093,
            "range": "± 3232",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 496739,
            "range": "± 3588",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 95,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 71,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 160,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 25,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 50,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 665,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 44,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 989,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 10,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 2318,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 2403,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 614,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 664,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release, by the model's writer",
            "value": 663,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 46,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 116,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 70,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 1056,
            "range": "± 24",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 80,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 75,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2262525,
            "range": "± 30932",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2820329,
            "range": "± 36068",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1205,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7046,
            "range": "± 47",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 23402,
            "range": "± 190",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "RP",
            "username": "confused-moniker",
            "email": "ralph@haste.health"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "b71b4d77cfb9660571bf4817973ddc676ac7a399",
          "message": "set debuginfo unpacked to save space (#1787)",
          "timestamp": "2026-12-24T05:32:54Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/b71b4d77cfb9660571bf4817973ddc676ac7a399"
        },
        "date": 1798135364444,
        "tool": "cargo",
        "benches": [
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 327818,
            "range": "± 15988",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3567760,
            "range": "± 49468",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 896,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 2978,
            "range": "± 184",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 3637,
            "range": "± 146",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 1754725,
            "range": "± 32501",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1254667,
            "range": "± 26359",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 351224,
            "range": "± 12646",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 386730,
            "range": "± 8423",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message",
            "value": 14927,
            "range": "± 291",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 323676,
            "range": "± 7216",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 16399,
            "range": "± 308",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1235,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 23837,
            "range": "± 1053",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 6,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 3,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 1679,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 1665,
            "range": "± 64",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 432,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 430,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release, by the model's writer",
            "value": 435,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 30,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 77,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 47,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 674,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 58,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 57,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 12,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 875,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 4753,
            "range": "± 313",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 15411,
            "range": "± 386",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1593722,
            "range": "± 19122",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 1945742,
            "range": "± 139399",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::es_index/bulk_lines/synthea_744",
            "value": 11346304,
            "range": "± 425106",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::own_parameters/synthea_744",
            "value": 1261,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 9471,
            "range": "± 83",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6053,
            "range": "± 204",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1763,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 7927,
            "range": "± 60",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2007,
            "range": "± 46",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6075,
            "range": "± 75",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1759,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 6549550,
            "range": "± 79274",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 872056,
            "range": "± 9625",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 4845,
            "range": "± 383",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 150,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 996,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 461,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 96,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 222390,
            "range": "± 1766",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 38894,
            "range": "± 285",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 115992,
            "range": "± 23816",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 39827,
            "range": "± 4673",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 140693,
            "range": "± 1192",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 39035,
            "range": "± 1898",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 113949,
            "range": "± 22615",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 40123,
            "range": "± 4613",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 66,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 54,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 108,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 16,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 21,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 481,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 28,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 662,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 173,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1532,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1586,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 737,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 3047,
            "range": "± 172",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 604,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1111,
            "range": "± 48",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/4",
            "value": 597,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/4",
            "value": 481,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/4",
            "value": 404,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/4",
            "value": 603,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/4",
            "value": 831,
            "range": "± 38",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 168,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 21733,
            "range": "± 368",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 21698,
            "range": "± 1231",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 719,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 6594,
            "range": "± 247",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6114,
            "range": "± 71",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1092,
            "range": "± 24",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/64",
            "value": 6616,
            "range": "± 99",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/64",
            "value": 5637,
            "range": "± 379",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/64",
            "value": 6301,
            "range": "± 143",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/64",
            "value": 10802,
            "range": "± 252",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/64",
            "value": 7363,
            "range": "± 461",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 168,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 338073,
            "range": "± 9871",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 350396,
            "range": "± 8925",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 713,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 64903,
            "range": "± 2261",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 89250,
            "range": "± 1530",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1086,
            "range": "± 18",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/1024",
            "value": 63027,
            "range": "± 3430",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/1024",
            "value": 62811,
            "range": "± 585",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/1024",
            "value": 63423,
            "range": "± 713",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/1024",
            "value": 131233,
            "range": "± 4026",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/1024",
            "value": 104732,
            "range": "± 2466",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 17600,
            "range": "± 377",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 34048,
            "range": "± 505",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 22588,
            "range": "± 605",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 12207,
            "range": "± 423",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 16197,
            "range": "± 451",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 6633,
            "range": "± 173",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "committer": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "id": "ac2c43f058a0b934cbd13c42c02f7d919c83fbae",
          "message": "Set versions to 0.134.4",
          "timestamp": "2026-12-25T02:03:47Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/ac2c43f058a0b934cbd13c42c02f7d919c83fbae"
        },
        "date": 1798222181196,
        "tool": "cargo",
        "benches": [
          {
            "name": "fhirpath::path/4",
            "value": 184,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1595,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1653,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 788,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 3279,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 657,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1167,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/4",
            "value": 669,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/4",
            "value": 527,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/4",
            "value": 435,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/4",
            "value": 667,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/4",
            "value": 862,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 184,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 23670,
            "range": "± 217",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 23812,
            "range": "± 219",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 788,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 7383,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6731,
            "range": "± 150",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1167,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/64",
            "value": 7940,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/64",
            "value": 7103,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/64",
            "value": 7650,
            "range": "± 85",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/64",
            "value": 13139,
            "range": "± 100",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/64",
            "value": 8188,
            "range": "± 40",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 184,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 359382,
            "range": "± 1502",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 361764,
            "range": "± 1420",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 788,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 69636,
            "range": "± 194",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 98653,
            "range": "± 2599",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1169,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/1024",
            "value": 78029,
            "range": "± 231",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/1024",
            "value": 79634,
            "range": "± 362",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/1024",
            "value": 77300,
            "range": "± 284",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/1024",
            "value": 165313,
            "range": "± 523",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/1024",
            "value": 117313,
            "range": "± 925",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20380,
            "range": "± 145",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 41398,
            "range": "± 127",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 27320,
            "range": "± 107",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 14359,
            "range": "± 90",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 18591,
            "range": "± 209",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7783,
            "range": "± 178",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1079,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3806,
            "range": "± 258",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4732,
            "range": "± 4454",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2078144,
            "range": "± 8075",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1713622,
            "range": "± 8153",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1037,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5764,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 18436,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 297512,
            "range": "± 4151",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3425182,
            "range": "± 14233",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 73,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 57,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 118,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 35,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 557,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 842,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 5952,
            "range": "± 505",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 183,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1050,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 514,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 108,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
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
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 396328,
            "range": "± 2616",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 442608,
            "range": "± 1013",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message",
            "value": 20734,
            "range": "± 105",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 394232,
            "range": "± 2193",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 21952,
            "range": "± 146",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1532,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 31023,
            "range": "± 249",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1798976,
            "range": "± 15517",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2073105,
            "range": "± 8154",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 201899,
            "range": "± 3576",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 43585,
            "range": "± 363",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 96943,
            "range": "± 16666",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 39387,
            "range": "± 2734",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 153941,
            "range": "± 652",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 43681,
            "range": "± 277",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 97349,
            "range": "± 16878",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 39753,
            "range": "± 2740",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::es_index/bulk_lines/synthea_744",
            "value": 14423561,
            "range": "± 126429",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::own_parameters/synthea_744",
            "value": 1621,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 11383,
            "range": "± 89",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6660,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1892,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 9601,
            "range": "± 58",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2355,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6631,
            "range": "± 24",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1888,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 8670668,
            "range": "± 45961",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1296424,
            "range": "± 12856",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 8,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 1823,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 1866,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 503,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 504,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release, by the model's writer",
            "value": 509,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 104,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 129,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 731,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 77,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "committer": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "id": "26dc7b654803e76dc35519b0d0958eba6a2a40db",
          "message": "Set versions to 0.135.0",
          "timestamp": "2026-12-26T07:37:42Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/26dc7b654803e76dc35519b0d0958eba6a2a40db"
        },
        "date": 1798305473622,
        "tool": "cargo",
        "benches": [
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 6463,
            "range": "± 285",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 183,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1181,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 557,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 117,
            "range": "± 2",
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
            "value": 19,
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
            "value": 25,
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
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message",
            "value": 21557,
            "range": "± 176",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 451607,
            "range": "± 9720",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 23457,
            "range": "± 371",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 2023,
            "range": "± 70",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 42443,
            "range": "± 540",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1269,
            "range": "± 38",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 7340,
            "range": "± 106",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 24405,
            "range": "± 369",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 299290,
            "range": "± 7478",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 59084,
            "range": "± 1628",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 150843,
            "range": "± 32316",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 53138,
            "range": "± 6699",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 198617,
            "range": "± 4062",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 57575,
            "range": "± 1671",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 148104,
            "range": "± 35199",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 52097,
            "range": "± 5705",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 430156,
            "range": "± 18174",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 478488,
            "range": "± 9851",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 10,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 2344,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 2391,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 665,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 669,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release, by the model's writer",
            "value": 643,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 48,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 118,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 70,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 1011,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 84,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 75,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 26,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 30,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 96,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 72,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 156,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 27,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 45,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 50,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 677,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 42,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 1158,
            "range": "± 31",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 448022,
            "range": "± 3667",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 5441700,
            "range": "± 349728",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 22874,
            "range": "± 404",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 46601,
            "range": "± 412",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 30318,
            "range": "± 141",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 17249,
            "range": "± 199",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 22935,
            "range": "± 312",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 9302,
            "range": "± 36",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 191,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1622,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1691,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 844,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 4386,
            "range": "± 31",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 689,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1229,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/4",
            "value": 743,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/4",
            "value": 569,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/4",
            "value": 522,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/4",
            "value": 833,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/4",
            "value": 1047,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 191,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 22783,
            "range": "± 608",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 23035,
            "range": "± 574",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 843,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 10467,
            "range": "± 165",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6407,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1221,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/64",
            "value": 9743,
            "range": "± 177",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/64",
            "value": 8471,
            "range": "± 134",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/64",
            "value": 9421,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/64",
            "value": 17286,
            "range": "± 356",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/64",
            "value": 10770,
            "range": "± 126",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 190,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 354378,
            "range": "± 8864",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 357356,
            "range": "± 8996",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 844,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 100583,
            "range": "± 2519",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 94991,
            "range": "± 335",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1225,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/1024",
            "value": 106214,
            "range": "± 1740",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/1024",
            "value": 99136,
            "range": "± 1162",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/1024",
            "value": 106809,
            "range": "± 2635",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/1024",
            "value": 226995,
            "range": "± 2323",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/1024",
            "value": 158623,
            "range": "± 1038",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 2185139,
            "range": "± 46898",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2846161,
            "range": "± 292841",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 13642,
            "range": "± 210",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 8995,
            "range": "± 94",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2462,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 11696,
            "range": "± 377",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 3076,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 8659,
            "range": "± 147",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2462,
            "range": "± 22",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 9571859,
            "range": "± 3122807",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1471015,
            "range": "± 67991",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::es_index/bulk_lines/synthea_744",
            "value": 17843977,
            "range": "± 816922",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::own_parameters/synthea_744",
            "value": 1537,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1354,
            "range": "± 82",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 4233,
            "range": "± 253",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 5246,
            "range": "± 10858",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2172965,
            "range": "± 59848",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1718723,
            "range": "± 39203",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "committer": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "id": "8a925a58da71179affb5bed1ca92e9af4de2eb0e",
          "message": "Set versions to 0.136.1",
          "timestamp": "2026-12-27T00:31:55Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/8a925a58da71179affb5bed1ca92e9af4de2eb0e"
        },
        "date": 1798394034963,
        "tool": "cargo",
        "benches": [
          {
            "name": "fhir-search::decimal_range/45",
            "value": 14,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 17,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 5567,
            "range": "± 374",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 166,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1061,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 524,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 109,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::es_index/bulk_lines/synthea_744",
            "value": 14319626,
            "range": "± 200613",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::own_parameters/synthea_744",
            "value": 1623,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1065,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3813,
            "range": "± 140",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4606,
            "range": "± 8787",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2036182,
            "range": "± 14937",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1687132,
            "range": "± 9936",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 298477,
            "range": "± 7747",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3367341,
            "range": "± 31962",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 183,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1605,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1660,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 799,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 3288,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 657,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1173,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/4",
            "value": 670,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/4",
            "value": 529,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/4",
            "value": 439,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/4",
            "value": 669,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/4",
            "value": 858,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 186,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 23728,
            "range": "± 74",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 23935,
            "range": "± 82",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 804,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 7572,
            "range": "± 24",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6727,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1182,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/64",
            "value": 8000,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/64",
            "value": 6918,
            "range": "± 39",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/64",
            "value": 7756,
            "range": "± 38",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/64",
            "value": 13382,
            "range": "± 60",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/64",
            "value": 7987,
            "range": "± 28",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 183,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 360281,
            "range": "± 1463",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 361778,
            "range": "± 703",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 806,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 70862,
            "range": "± 141",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 98026,
            "range": "± 477",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1177,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/1024",
            "value": 79518,
            "range": "± 378",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/1024",
            "value": 79941,
            "range": "± 468",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/1024",
            "value": 78684,
            "range": "± 298",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/1024",
            "value": 167605,
            "range": "± 869",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/1024",
            "value": 113362,
            "range": "± 497",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message",
            "value": 20966,
            "range": "± 237",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 400361,
            "range": "± 3164",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 21981,
            "range": "± 118",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1560,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 31205,
            "range": "± 243",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 56,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 119,
            "range": "± 19",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 35,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 557,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 32,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 849,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1731329,
            "range": "± 12232",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2027876,
            "range": "± 9532",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 8,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 1880,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 1857,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 498,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 494,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release, by the model's writer",
            "value": 499,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 93,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 115,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 45,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 696,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 77,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 11430,
            "range": "± 275",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6717,
            "range": "± 28",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 1988,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 9563,
            "range": "± 59",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2597,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6723,
            "range": "± 23",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 1960,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 8563334,
            "range": "± 32718",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1361926,
            "range": "± 5925",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20560,
            "range": "± 262",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 41746,
            "range": "± 139",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 27483,
            "range": "± 84",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 14559,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 18938,
            "range": "± 82",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7706,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 202121,
            "range": "± 1113",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 46485,
            "range": "± 1740",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 96275,
            "range": "± 16292",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 39311,
            "range": "± 2691",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 153936,
            "range": "± 686",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 47320,
            "range": "± 1888",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 95530,
            "range": "± 16478",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 39210,
            "range": "± 2486",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 397870,
            "range": "± 1546",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 442310,
            "range": "± 1368",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1045,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5459,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 17574,
            "range": "± 58",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "RP",
            "username": "confused-moniker",
            "email": "ralph@haste.health"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "2fa54b33f5b742e530c5e7746e7458b61de0d8b6",
          "message": "Middleware Client secret into table + extensions (#1805)",
          "timestamp": "2026-12-28T18:36:55Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/2fa54b33f5b742e530c5e7746e7458b61de0d8b6"
        },
        "date": 1798494070335,
        "tool": "cargo",
        "benches": [
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 74,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 58,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 118,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 35,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 557,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 849,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20492,
            "range": "± 418",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 41568,
            "range": "± 269",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 27550,
            "range": "± 181",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 14543,
            "range": "± 37",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 18935,
            "range": "± 51",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7824,
            "range": "± 41",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::es_index/bulk_lines/synthea_744",
            "value": 14568560,
            "range": "± 125840",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::own_parameters/synthea_744",
            "value": 1640,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 20,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 296811,
            "range": "± 2231",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3387534,
            "range": "± 14712",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 11524,
            "range": "± 218",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6651,
            "range": "± 30",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2022,
            "range": "± 17",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 9574,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2561,
            "range": "± 13",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6620,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2020,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 8586314,
            "range": "± 26105",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1359004,
            "range": "± 10451",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message",
            "value": 20911,
            "range": "± 137",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 401776,
            "range": "± 2522",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 21893,
            "range": "± 156",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1567,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 31222,
            "range": "± 340",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 183,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1603,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1651,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 796,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 3123,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 659,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1161,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/4",
            "value": 679,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/4",
            "value": 522,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/4",
            "value": 443,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/4",
            "value": 674,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/4",
            "value": 870,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 183,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 24155,
            "range": "± 100",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 24334,
            "range": "± 93",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 799,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 6965,
            "range": "± 33",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6716,
            "range": "± 122",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1166,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/64",
            "value": 8070,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/64",
            "value": 6841,
            "range": "± 58",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/64",
            "value": 7945,
            "range": "± 29",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/64",
            "value": 13597,
            "range": "± 56",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/64",
            "value": 8185,
            "range": "± 36",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 183,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 360741,
            "range": "± 818",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 361782,
            "range": "± 810",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 799,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 63342,
            "range": "± 207",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 97936,
            "range": "± 1000",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1164,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/1024",
            "value": 79572,
            "range": "± 216",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/1024",
            "value": 80378,
            "range": "± 324",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/1024",
            "value": 80029,
            "range": "± 318",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/1024",
            "value": 169491,
            "range": "± 884",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/1024",
            "value": 115263,
            "range": "± 425",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 8,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 1827,
            "range": "± 10",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 1871,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 507,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 506,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release, by the model's writer",
            "value": 518,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 94,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 116,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 46,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 708,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 78,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 203632,
            "range": "± 3044",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 46272,
            "range": "± 218",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 96794,
            "range": "± 16505",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 39163,
            "range": "± 2636",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 154602,
            "range": "± 1179",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 46890,
            "range": "± 255",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 95912,
            "range": "± 16595",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 39925,
            "range": "± 2497",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1010,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5671,
            "range": "± 20",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 18340,
            "range": "± 93",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 5965,
            "range": "± 587",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 167,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1071,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 531,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 110,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 396593,
            "range": "± 4212",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 441205,
            "range": "± 2023",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1753467,
            "range": "± 11948",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2057343,
            "range": "± 10016",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1094,
            "range": "± 20",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3828,
            "range": "± 228",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4635,
            "range": "± 10291",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2027972,
            "range": "± 15249",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1698175,
            "range": "± 16174",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "committer": {
            "name": "github-actions[bot]",
            "username": "github-actions[bot]",
            "email": "41898282+github-actions[bot]@users.noreply.github.com"
          },
          "id": "6294ddb8722e6ec8403f2a08639b5162d644978e",
          "message": "Set versions to 0.140.3",
          "timestamp": "2027-01-01T07:26:52Z",
          "url": "https://github.com/HasteHealth/HasteHealth/commit/6294ddb8722e6ec8403f2a08639b5162d644978e"
        },
        "date": 1798830541571,
        "tool": "cargo",
        "benches": [
          {
            "name": "fhir-model::raw_json_complex_patient",
            "value": 11278,
            "range": "± 133",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde",
            "value": 6561,
            "range": "± 21",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::raw_json_complex_patient_serde serialize",
            "value": 2040,
            "range": "± 16",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serde",
            "value": 9479,
            "range": "± 56",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::hl7_general_patient_example_serialize_serde",
            "value": 2590,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde deserialize",
            "value": 6594,
            "range": "± 25",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::complex_patient_serde serialize",
            "value": 2068,
            "range": "± 14",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde",
            "value": 8592226,
            "range": "± 45280",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::synthia_transaction_bundle_serde serialize",
            "value": 1347655,
            "range": "± 11071",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/4",
            "value": 184,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/4",
            "value": 1597,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/4",
            "value": 1651,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/4",
            "value": 801,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/4",
            "value": 3114,
            "range": "± 15",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/4",
            "value": 657,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/4",
            "value": 1172,
            "range": "± 4",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/4",
            "value": 679,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/4",
            "value": 517,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/4",
            "value": 447,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/4",
            "value": 688,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/4",
            "value": 882,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/64",
            "value": 189,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/64",
            "value": 23595,
            "range": "± 104",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/64",
            "value": 23779,
            "range": "± 98",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/64",
            "value": 808,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/64",
            "value": 7059,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/64",
            "value": 6787,
            "range": "± 108",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/64",
            "value": 1183,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/64",
            "value": 7943,
            "range": "± 42",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/64",
            "value": 6834,
            "range": "± 37",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/64",
            "value": 7749,
            "range": "± 45",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/64",
            "value": 13320,
            "range": "± 75",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/64",
            "value": 8301,
            "range": "± 114",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::path/1024",
            "value": 185,
            "range": "± 1",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq/1024",
            "value": 359908,
            "range": "± 1985",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::where_eq_value/1024",
            "value": 363237,
            "range": "± 2062",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::exists_ne/1024",
            "value": 811,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::descendants/1024",
            "value": 64482,
            "range": "± 239",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::select/1024",
            "value": 98646,
            "range": "± 683",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::arith/1024",
            "value": 1175,
            "range": "± 5",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union/1024",
            "value": 79536,
            "range": "± 337",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::union_elements/1024",
            "value": 80982,
            "range": "± 430",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::distinct/1024",
            "value": 80518,
            "range": "± 233",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::intersect/1024",
            "value": 168231,
            "range": "± 693",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::equivalent/1024",
            "value": 118432,
            "range": "± 1733",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_1000",
            "value": 297797,
            "range": "± 7621",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-terminology::expand_synthetic_10000",
            "value": 3389958,
            "range": "± 14785",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/deserialize",
            "value": 202043,
            "range": "± 1913",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/serialize",
            "value": 58285,
            "range": "± 139",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/clone",
            "value": 98609,
            "range": "± 16891",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/release_own/drop",
            "value": 39511,
            "range": "± 2457",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/deserialize",
            "value": 153195,
            "range": "± 538",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/serialize",
            "value": 57439,
            "range": "± 400",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/clone",
            "value": 97913,
            "range": "± 16567",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::extension_values/shared/drop",
            "value": 39773,
            "range": "± 2632",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::row_decode/Patient row",
            "value": 8397,
            "range": "± 61",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::row_decode/Observation row",
            "value": 1622,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::row_decode/744 rows",
            "value": 3225496,
            "range": "± 7306",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::row_decode/Bundle body",
            "value": 6455837,
            "range": "± 14308",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_us-core-7",
            "value": 411424,
            "range": "± 2733",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::corpus_carin-bb",
            "value": 440318,
            "range": "± 2214",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation",
            "value": 1080,
            "range": "± 27",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/observation_traced",
            "value": 3757,
            "range": "± 275",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/patient",
            "value": 4676,
            "range": "± 6592",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::transform/record",
            "value": 2081704,
            "range": "± 11318",
            "unit": "ns/iter"
          },
          {
            "name": "deidentify::compile",
            "value": 1678723,
            "range": "± 7197",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date year",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date month",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/date day",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime day",
            "value": 22,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/dateTime full",
            "value": 72,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/instant",
            "value": 57,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_parse/time",
            "value": 122,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/date year",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_render/dateTime day",
            "value": 23,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date year",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/date day",
            "value": 24,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/dateTime full",
            "value": 35,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/20 dates",
            "value": 555,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/instant",
            "value": 31,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::datetime_serialize/Observation",
            "value": 840,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message",
            "value": 20459,
            "range": "± 117",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message",
            "value": 392692,
            "range": "± 2143",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message round trip",
            "value": 21791,
            "range": "± 106",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::simple message serialize",
            "value": 1606,
            "range": "± 11",
            "unit": "ns/iter"
          },
          {
            "name": "hl7v2::large message serialize",
            "value": 32974,
            "range": "± 217",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45",
            "value": 13,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/45.123",
            "value": 18,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/-0.000123",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/123456789.5",
            "value": 21,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1e2",
            "value": 15,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::decimal_range/1.5E-3",
            "value": 19,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect collect_references bundle",
            "value": 1775319,
            "range": "± 4038",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::reflect descendants bundle",
            "value": 2074444,
            "range": "± 10549",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::es_index/bulk_lines/synthea_744",
            "value": 14343246,
            "range": "± 31185",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::own_parameters/synthea_744",
            "value": 1568,
            "range": "± 7",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::index_synthea_patient",
            "value": 5994,
            "range": "± 588",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::fp_performance_simple",
            "value": 168,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_performance",
            "value": 1062,
            "range": "± 6",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_complex",
            "value": 518,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhirpath::parser_test_simple",
            "value": 109,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/synthea_patient",
            "value": 20573,
            "range": "± 202",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/observation",
            "value": 41697,
            "range": "± 164",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion/encounter",
            "value": 27451,
            "range": "± 89",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/synthea_patient",
            "value": 14581,
            "range": "± 71",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/observation",
            "value": 18909,
            "range": "± 74",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-search::index_conversion_pruned/encounter",
            "value": 7761,
            "range": "± 34",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_1_categories",
            "value": 1058,
            "range": "± 26",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_50_categories",
            "value": 5664,
            "range": "± 35",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-profiling::validate_vital_signs_200_categories",
            "value": 18278,
            "range": "± 111",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, R4's own",
            "value": 8,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type name, for a release",
            "value": 4,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/type defined in the release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/own type to any",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, R4's own",
            "value": 1481,
            "range": "± 9",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::request/body, through the release",
            "value": 1517,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, R4's own",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/type, any release",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, R4's own",
            "value": 567,
            "range": "± 2",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release",
            "value": 566,
            "range": "± 3",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/to JSON, any release, by the model's writer",
            "value": 524,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, R4's own",
            "value": 97,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/into an entry, any release",
            "value": 122,
            "range": "± 8",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, borrowed",
            "value": 0,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::resource/entry's resource, moved out and back",
            "value": 41,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an outcome of 3 issues",
            "value": 719,
            "range": "± 12",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/a FHIR version",
            "value": 76,
            "range": "± 0",
            "unit": "ns/iter"
          },
          {
            "name": "fhir-model::codes/an issue type",
            "value": 74,
            "range": "± 0",
            "unit": "ns/iter"
          }
        ]
      }
    ]
  }
}
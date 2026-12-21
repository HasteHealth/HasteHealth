-- A FHIR release's StructureDefinitions, ValueSets, CodeSystems and
-- SearchParameters are served from memory (see the repository migration of
-- the same name), so the index rows of the copies loaded into the system
-- tenant go: their anchors, and by those anchors' keys their rows in the
-- shared parameter tables and the four types' own. Only R4 projects had
-- copies. Hand-written; a data change only.
WITH anchors AS (
    DELETE FROM r4_resource_idx
    WHERE tenant = 'system'
      AND project = 'system'
      AND resource_type IN ('StructureDefinition', 'ValueSet', 'CodeSystem', 'SearchParameter')
    RETURNING res_key
),
strings AS (DELETE FROM r4_param_string_idx WHERE res_key IN (SELECT res_key FROM anchors)),
tokens AS (DELETE FROM r4_param_token_idx WHERE res_key IN (SELECT res_key FROM anchors)),
dates AS (DELETE FROM r4_param_date_idx WHERE res_key IN (SELECT res_key FROM anchors)),
numbers AS (DELETE FROM r4_param_number_idx WHERE res_key IN (SELECT res_key FROM anchors)),
quantities AS (DELETE FROM r4_param_quantity_idx WHERE res_key IN (SELECT res_key FROM anchors)),
uris AS (DELETE FROM r4_param_uri_idx WHERE res_key IN (SELECT res_key FROM anchors)),
refs AS (DELETE FROM r4_param_reference_idx WHERE res_key IN (SELECT res_key FROM anchors)),
structure_definitions AS (
    DELETE FROM r4_structuredefinition_idx WHERE res_key IN (SELECT res_key FROM anchors)
),
value_sets AS (DELETE FROM r4_valueset_idx WHERE res_key IN (SELECT res_key FROM anchors)),
code_systems AS (DELETE FROM r4_codesystem_idx WHERE res_key IN (SELECT res_key FROM anchors))
DELETE FROM r4_searchparameter_idx WHERE res_key IN (SELECT res_key FROM anchors);

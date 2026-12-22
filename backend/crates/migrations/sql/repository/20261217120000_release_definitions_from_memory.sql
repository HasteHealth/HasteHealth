-- A FHIR release's StructureDefinitions, ValueSets, CodeSystems and
-- SearchParameters (HL7's and Haste Health's own) are served from memory, so
-- the copies `admin migrate artifacts` loaded into the system tenant go. The
-- search migration of the same name deletes their index rows. Hand-written; a
-- data change only.
DELETE FROM resources
WHERE tenant = 'system'
  AND project = 'system'
  AND resource_type IN ('StructureDefinition', 'ValueSet', 'CodeSystem', 'SearchParameter');

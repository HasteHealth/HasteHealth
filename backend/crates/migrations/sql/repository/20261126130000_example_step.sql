-- An example of a migration with a step. Its step,
-- backend/crates/migrations/src/repository/m20261126130000_example_step.rs,
-- runs first, in the transaction that then applies this file. Neither
-- changes anything.
DO $$ BEGIN RAISE NOTICE 'hello'; END $$;

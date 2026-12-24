# Haste Health Worker

## Commands

| Command                          | Runs                                    |
| -------------------------------- | --------------------------------------- |
| `haste-health worker`            | Search indexing and async jobs together |
| `haste-health worker indexing`   | Search indexing only                    |
| `haste-health worker async-jobs` | Async jobs only                         |

Run the two separately to scale them on their own. Every deployment needs both
running somewhere. The settings below are the indexing worker's. The async-job
worker reads the [server configuration](./server_configuration.md) instead: its
lease, polling and concurrency come from the `jobs` section (`HASTE_JOBS.*`).
It also removes orphaned Binary documents from document storage every
`document_storage.sweep_interval_seconds` (a day by default).

## Configuration

Worker configuration is loaded with [Figment](https://docs.rs/figment), merging two sources in order (`backend/src/commands/worker.rs`):

```rust
let config: Arc<search_indexing::WorkerEnvironment> = Arc::new(
    Figment::new()
        .merge(Toml::file("haste.toml"))
        .merge(Env::prefixed("HASTE_"))
        .extract()?,
);
```

1. **`haste.toml`** — read relative to the process's working directory (i.e. `backend/` when running `cargo run worker` from there). If the file doesn't exist, this step is silently skipped.
2. **`HASTE_`-prefixed environment variables** — merged _after_ the TOML file, so **environment variables win** on any key present in both.

Any field not set by either source falls back to the default documented below.

This is the same `HASTE_` prefix and TOML file used by the [server](./server_configuration.md), so a single `haste.toml`/environment can configure both processes, though `repo`/`search` are defined independently for the worker (`WorkerEnvironment` in `backend/crates/worker/src/search_indexing/mod.rs`) and only support the fields listed below.

### Environment variable naming

- Top-level fields: `HASTE_<FIELD>`, e.g. `HASTE_MAX_CONCURRENT_LIMIT`.
- Nested sections: `HASTE_<SECTION>.<field>` — the prefix plus the section name, then a **literal dot**, then the field name as it appears in TOML (lowercase), e.g. `HASTE_REPO.database_url`, `HASTE_SEARCH.username`.
- Sections that pick a backend via a tag (`repo`, `search`) need that tag set too, e.g. `HASTE_REPO.backend=postgres`.

### Reference

#### Top level

| Key                    | Env var                      | Default | Notes                                                                                 |
| ---------------------- | ---------------------------- | ------- | ------------------------------------------------------------------------------------- |
| `max_concurrent_limit` | `HASTE_MAX_CONCURRENT_LIMIT` | `1000`  | Max number of resources fetched/indexed per tenant on each pass of the indexing loop. |
| `poll_interval_ms`     | `HASTE_POLL_INTERVAL_MS`     | `100`   | How long the loop sleeps after a pass in which no project had anything new to index. Passes that found rows run back to back. |
| `project_concurrency`  | `HASTE_PROJECT_CONCURRENCY`  | `10`    | How many projects one pass claims and indexes at the same time. Its earlier name, `tenant_concurrency` (`HASTE_TENANT_CONCURRENCY`), is still read; the worker does not start when both names are given. |
| `lease_seconds`        | `HASTE_LEASE_SECONDS`        | `30`    | How long a claim holds a project for this worker. See [Leases](#leases).              |

#### Leases

Any number of indexing workers can run against one database. Each pass, a
worker claims projects that have rows to index and that no other worker holds,
the ones claimed longest ago first, and holds each for `lease_seconds`: the
lease is recorded in the project's row of `feed_cursors`. While a batch is being
indexed its lease is renewed every third of `lease_seconds`, so a batch may take
longer than a lease. Acknowledging the batch moves the project's position and
ends the lease.

A worker that dies, or loses its database connection for a whole lease, stops
renewing, and another worker claims its projects once their leases run out. The
first worker's batch is then not acknowledged, and its rows are indexed again by
the second. A batch whose write to the search index failed also keeps its lease
until it runs out, so that project is retried after up to `lease_seconds`. A
shorter lease recovers sooner; one shorter than a few seconds risks losing
projects to a slow renewal.

A worker that has lost a project may still have a write on its way to the
search index. The index refuses it once it would undo what a later worker
wrote:

- Each claim of a project has a higher epoch than the claims before it. The
  Postgres index keeps, in `search_index_lease_epochs`, the highest epoch each
  project has been written under, and a write under a lower one writes nothing.
  A later claim's first write waits for earlier claims' writes still under way.
- Elasticsearch takes each document with its row's sequence as the document's
  version and refuses an older one. It remembers the version of a deleted
  document for `index.gc_deletes`, which the server sets to 5 minutes on its
  indexes: a version of a deleted resource that reaches the index later than
  that is indexed again.

Epochs come from a sequence of the repository database. If that database is
set back to an earlier time under a Postgres search index that is not, the
index holds higher epochs than the workers claim, and every batch is refused
with `the search index has been written to under lease epoch ...` until
`search_index_lease_epochs` is emptied. Such an index holds rows newer than the
repository's and is to be built again in any case.

#### Rows that cannot be indexed

A row the search index rejects (a value it cannot hold), and a row the worker
cannot decode (its resource type is one this build of the server does not
have, or its body is not a resource of that type as this build reads it), is
recorded in `failed_search_indexing` with the reason, and the project is
indexed past it. The row is not searchable; the `$indexing-errors` operation
lists what a project has recorded. For a body that cannot be decoded the
reason is where reading stopped, as a line and a column (in bytes) of the
body as Postgres writes it as text (`resource::text`), and never what was
read there. A version of a `SearchParameter` that cannot be decoded also
takes the parameter out of what the project is indexed with, as a delete of
it would, until a version that decodes is written.

A row stored as a FHIR version this build has no model of is not recorded
this way: the server is the wrong one for the project, so the read fails and
the project is not indexed until a build that has the version runs.

#### `[repo]` — resource storage backend

Tagged by `backend`; only `postgres` exists today.

| Key                    | Env var                      | Default                                                      |
| ---------------------- | ---------------------------- | ------------------------------------------------------------ |
| `repo.backend`         | `HASTE_REPO.backend`         | `postgres`                                                   |
| `repo.database_url`    | `HASTE_REPO.database_url`    | `postgresql://postgres:postgres@localhost:5432/haste_health` |
| `repo.max_connections` | `HASTE_REPO.max_connections` | `10`                                                         |

#### `[search]` — search index backend

Tagged by `backend`: either `postgres` or `elasticsearch`. Defaults to
`postgres`, which indexes into its own database and so needs no extra service;
the shipped `haste.toml` and the Docker Compose files set it explicitly. Pick
`elasticsearch` to index into an Elasticsearch cluster instead.

With `backend = "postgres"`:

| Key                      | Env var                        | Default                                                        |
| ------------------------ | ------------------------------ | -------------------------------------------------------------- |
| `search.backend`         | `HASTE_SEARCH.backend`         | `postgres`                                                     |
| `search.database_url`    | `HASTE_SEARCH.database_url`    | `postgresql://postgres:postgres@127.0.0.1/haste_health_search` |
| `search.max_connections` | `HASTE_SEARCH.max_connections` | `20`                                                           |

The search index is kept in its own database, separate from `repo.database_url`,
so the two never share tables. Point the worker at the same `search` settings as
the server, so it indexes where the server reads.

With `backend = "elasticsearch"`:

| Key                               | Env var                                 | Default                 |
| --------------------------------- | --------------------------------------- | ----------------------- |
| `search.backend`                  | `HASTE_SEARCH.backend`                  | `elasticsearch`         |
| `search.url`                      | `HASTE_SEARCH.url`                      | `http://localhost:9200` |
| `search.username`                 | `HASTE_SEARCH.username`                 | `elastic`               |
| `search.password`                 | `HASTE_SEARCH.password`                 | `elastic`               |
| `search.ca_certificate`           | `HASTE_SEARCH.ca_certificate`           | unset                   |
| `search.insecure_skip_tls_verify` | `HASTE_SEARCH.insecure_skip_tls_verify` | `false`                 |

The worker checks an `https` cluster's certificate as the server does: against
the system's certificate authorities and the host name in the URL, plus the CA
certificates in the PEM file `search.ca_certificate` names. Give it the same
values as the server.

### Example `haste.toml`

```toml
max_concurrent_limit = 1000
poll_interval_ms = 100
project_concurrency = 10
lease_seconds = 30

[repo]
backend = "postgres"
database_url = "postgresql://postgres:postgres@localhost:5432/haste_health"
max_connections = 10

[search]
backend = "postgres"
database_url = "postgresql://postgres:postgres@localhost:5432/haste_health_search"
max_connections = 20
```

### Example environment variables (container deployment)

```bash
HASTE_MAX_CONCURRENT_LIMIT=1000

HASTE_REPO.backend=postgres
HASTE_REPO.database_url=postgresql://postgres:postgres@postgres:5432/haste_health
HASTE_REPO.max_connections=10

HASTE_SEARCH.backend=postgres
HASTE_SEARCH.database_url=postgresql://postgres:postgres@postgres:5432/haste_health_search
HASTE_SEARCH.max_connections=20
```

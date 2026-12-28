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

| Key                    | Env var                      | Default    | Notes                                                                                 |
| ---------------------- | ---------------------------- | ---------- | ------------------------------------------------------------------------------------- |
| `max_concurrent_limit` | `HASTE_MAX_CONCURRENT_LIMIT` | `1000`     | The most rows read from a project in one statement, and the most a lane writes to the search index in one transaction or bulk request. |
| `poll_interval_ms`     | `HASTE_POLL_INTERVAL_MS`     | `100`      | How often the worker looks for projects with rows to index, and for more rows in the projects it is indexing. While rows keep coming it looks again at once. |
| `project_concurrency`  | `HASTE_PROJECT_CONCURRENCY`  | `10`       | How many projects the worker indexes at the same time: each is a [run](#runs). Its earlier name, `tenant_concurrency` (`HASTE_TENANT_CONCURRENCY`), is still read; the worker does not start when both names are given. |
| `lanes_per_run`        | `HASTE_LANES_PER_RUN`        | `8`        | How many writes to the search index one project may have in flight. See [Runs](#runs). |
| `write_concurrency`    | `HASTE_WRITE_CONCURRENCY`    | see notes  | The most writes to the search index in flight, over every project. Unset, it is one less than `search.max_connections` with the Postgres index, and `16` with Elasticsearch. Each write to the Postgres index holds one of the pool's connections, so more than the pool has only makes writes wait for one. |
| `max_bytes_in_flight`  | `HASTE_MAX_BYTES_IN_FLIGHT`  | `67108864` | The most the worker holds of rows it has read and not yet acknowledged, over every project, in bytes of their resources as the repository stores them (larger resources are stored compressed, and a resource takes several times this in memory). A read may pass it by its last row. The projects being read share it equally. |
| `extract_threads`      | `HASTE_EXTRACT_THREADS`      | see notes  | How many threads extract what is indexed from resources. Unset, one for each of the machine's processors; fewer are enough where the worker shares its processors with the search index. See [Runs](#runs). |
| `lease_seconds`        | `HASTE_LEASE_SECONDS`        | `30`       | How long a claim holds a project for this worker. See [Leases](#leases).              |
| `split_lag_rows`       | `HASTE_SPLIT_LAG_ROWS`       | unset      | How many rows a project has still to be indexed when this worker splits it into slots, to be merged again once it is quiet. Unset, the worker splits no project. See [Split projects](#split-projects). |

#### Runs

The worker indexes a project as a run, and up to `project_concurrency` projects
at the same time. A run holds the project's lease and has three parts:

- A reader reads the project's rows in the order they were written, up to
  `max_concurrent_limit` rows at a time. It reads on while the project is
  behind, and stops while the run holds more than half its share of
  `max_bytes_in_flight` or a lane's queue is full, so a search index slower
  than the repository slows the reads and not the worker's memory. A read
  takes what it may return from what the worker's runs have left of
  `max_bytes_in_flight` between them: a project that holds more than its
  share, because it was read alone and others are read now, leaves them less
  until it is written. A run that holds nothing reads at least one row
  whatever is left, so no project waits for another to be written.
- `lanes_per_run` lanes write the rows to the search index. A resource's lane
  is a hash of its type and id, so every version of a resource is written by
  one lane, in the order written. A lane has one write in flight, and each
  write holds what reached the lane while the write before it was in flight:
  its rows of one read while the index keeps up, up to `max_concurrent_limit`
  rows while it does not. Lanes write at the same time, up to
  `write_concurrency` of them over all the worker's runs. A read that returns
  few rows (`max_concurrent_limit` divided by `lanes_per_run`, or fewer) is
  written whole by one lane, so a project that is written to a little at a
  time has one write in flight and not a small one a lane. The lanes are used
  from the first read that returns more, once those writes are done.
- A lane's write first extracts what is indexed from its rows: every search
  parameter's expression is evaluated against every resource. That takes
  processor time and no waiting, so it runs on `extract_threads` threads of
  its own, a write's rows split between them. The threads that read, write
  and renew leases are not held by it.
- The project's position moves to a row once that row and every row read
  before it is written, whichever lane wrote them.

While the worker has a run to spare, a run that has caught up keeps its lease
for a second: a project that is written to steadily is claimed once, and each
write to it is indexed at the worker's next look with no claim. A project being
indexed alone is read to its end without a pause.

Once a claim takes the worker's last free run, or finds none free, another
project may be waiting. A run then gives its lease back as soon as it has
caught up, or after a quarter of a second of reading, and the next claim takes
the project claimed longest ago: projects with rows to index take turns, and
none waits for another to be indexed to its end. With more projects being
written to than `project_concurrency`, a project waits for its turn before its
rows are indexed.

A claim looks at every project that is not being indexed, so it takes longer
the more projects there are. A worker whose runs are all in use lets as much
time pass after a claim as the claim took before it claims again, unless every
run has ended first: one claim then starts a run for each that ended
meanwhile, and claiming takes at most half the worker's time.

Rows are in flight for as long as their run lasts. A run that stops for any
reason leaves the project's position below every row not yet written, and the
next run of the project, in this worker or another, reads on from there. Rows
above the position that were written already are written again.

#### Split projects

One run reads a project's rows in order, so a project written to faster than
one run indexes it falls behind however many workers there are. Such a project
can be split:

```sh
haste-health admin index split --tenant <tenant> --project <project>
```

A split project's rows fall into 16 slots, by a hash of each resource's type
and id, and each slot is indexed by a run of its own, under a lease of its own
(a row of `feed_cursors` for each slot). Every version of a resource is in one
slot, so it is still indexed in the order written. The project is then indexed
by up to 16 runs at once: as many as a worker has runs to spare, and the rest
by other workers.

- The slots start where the project's run had reached. That run stops at its
  next lease renewal, and what it had written past that point is written
  again.
- Slots are indexed apart, so a split project's resources are no longer
  indexed in the order written: a write may be searchable before an earlier
  write to another resource. A resource's own versions still are.
- A slot's run is one of its worker's `project_concurrency` runs. Indexing all
  16 slots at once takes workers with 16 runs between them.
- A claim cannot tell which slot a new row is in. Each write to a split
  project has every slot that is not being indexed claimed and read, and all
  but one of those reads return nothing. While the project is written to only
  a little this is work for nothing, and other projects wait longer for a
  run: merge a project once the load that it was split for is over.
- Split a project once every worker runs a version that has this command. An
  older worker claims each of a split project's cursors as if it were the
  whole project's: no row is lost, and every row is indexed many times.

```sh
haste-health admin index merge --tenant <tenant> --project <project>
```

A merged project is indexed by one run again, from the lowest position its
slots reached: what the other slots had indexed past it is indexed again,
which is nothing once every slot has caught up. Merge then. The search index
remembers a delete for an hour (Postgres) or 5 minutes (Elasticsearch), see
"Leases" below. Merged while one slot is further behind the others than
that, a resource that another slot indexed and saw deleted longer ago is
searchable again until the run reaches its delete.

Both commands act on the search backend the configuration names, and fail on
a project they do not apply to (one that is split already, or not split).
Neither waits for the runs under way: those move no cursor afterwards, and
what they had written past their cursors is written again.

##### Splitting a project that falls behind

A worker that has `split_lag_rows` set splits a project by itself. A run that
has read a batch of a project's rows, and finds that many rows or more of the
project still to index, stops reading, writes what it has read and splits the
project where it stands: nothing is written again. The rows left are indexed
through the slots, by every worker.

- The run counts the rows left once a second at most, from an index, and
  only while it is behind.
- Set it well above what a run indexes in the time a project may be behind
  (several seconds of the project's indexing rate, tens of thousands of rows
  at least): a split project costs what is listed above for as long as it is
  split, which a short burst is not worth.
- Set it once every worker runs a version that indexes slots, as for the
  command.

A project that a worker split is merged by a worker, any of them whether it
has `split_lag_rows` set or not, once the project has no row left to index, no
slot of it is being indexed, and none has been for 5 minutes: nothing was
written to the project for as long. An import that comes in bursts less than
5 minutes apart keeps its project split throughout. Such a merge has nothing
indexed again.

A project that `admin index split` split is merged by `admin index merge`
alone, and that command merges a project a worker split as well.

A slot's rows are read through the index `resources_slot_sequence_idx`, which
`admin migrate repo` builds without blocking writes. On a large `resources`
table that migration takes as long as the build. A build that fails leaves an
invalid index of that name: drop it and migrate again.

#### Leases

Any number of indexing workers can run against one database. A worker claims
projects that have rows to index and that no other worker holds, the ones
claimed longest ago first, and holds each for `lease_seconds`: the lease is
recorded in the project's row of `feed_cursors`. While a project's run lasts
its lease is renewed every third of `lease_seconds`, so a run may last longer
than a lease. The run moves the project's position as its rows are written,
only while its lease holds the project, and ends the lease when it ends.

A worker that dies, or loses its database connection for a whole lease, stops
renewing, and another worker claims its projects once their leases run out. The
first worker's runs then move no position, and the rows they had not
acknowledged are indexed again by the second. A run that a failed write to the
search index stopped, or a panic in one of its tasks, also keeps its lease until
it runs out, so that project is retried after up to `lease_seconds`. A shorter
lease recovers sooner; one shorter than a few seconds risks losing projects to
a slow renewal.

A worker that has lost a project may still have a write on its way to the
search index. The index holds each resource at the sequence of the last of its
rows it was given, and does not write an older one:

- The Postgres index keeps a deleted resource's row, marked as deleted and
  left out of every search, so that a version from before the delete is older
  than what the index holds and writes nothing. A worker removes these rows an
  hour after their delete: a version of a deleted resource that reaches the
  index later than that is indexed again. Until then each takes about 360
  bytes.
- Elasticsearch takes each document with its row's sequence as the document's
  version and refuses an older one. It remembers the version of a deleted
  document for `index.gc_deletes`, which the server sets to 5 minutes on its
  indexes: a version of a deleted resource that reaches the index later than
  that is indexed again.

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
| `search.refresh_policy`           | `HASTE_SEARCH.refresh_policy`           | `none`                  |
| `search.refresh_interval`         | `HASTE_SEARCH.refresh_interval`         | unset                   |

The worker checks an `https` cluster's certificate as the server does: against
the system's certificate authorities and the host name in the URL, plus the CA
certificates in the PEM file `search.ca_certificate` names. Give it the same
values as the server.

`search.refresh_policy` is when a bulk request of the worker answers, and so
when a project's cursor moves past the resources it wrote:

| `search.refresh_policy` | A bulk request answers                                                     |
| ----------------------- | -------------------------------------------------------------------------- |
| `none`                  | As soon as its resources are written. They are searchable after the index's next refresh, up to one `refresh_interval` later. |
| `wait_until`            | Once that refresh has made them searchable. Each lane then writes once an interval, so a project is indexed at no more than `lanes_per_run` x `max_concurrent_limit` resources an interval. |
| `immediate`             | After a refresh made for the request. Searchable at once, at the cost of a refresh for every request. |

A request that writes a SearchParameter refreshes at once under every policy.
`search.refresh_interval` is the index's refresh interval, which `admin migrate
search` sets: see the [server's settings](server_configuration.md).

### Example `haste.toml`

```toml
max_concurrent_limit = 1000
poll_interval_ms = 100
project_concurrency = 10
lanes_per_run = 8
max_bytes_in_flight = 67108864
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

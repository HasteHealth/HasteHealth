
| Context | Invocation                                                   |
| ------- | ------------------------------------------------------------ |
| npm     | `npm install -g haste-health`, then `haste-health <command>` |
| npx     | `npx haste-health <command>`                                 |
| Source  | `cargo run <command>`                                        |
| Binary  | `./haste-health <command>`                                   |
| Docker  | `docker run <image> <command>`                               |

## Shell completion

With `haste-health` on your `PATH`, add the line for your shell to its startup file.
Tab then completes commands, options, FHIR resource types and saved profile names.
See the [CLI setup guide](https://haste.health/docs/tutorials/cli#shell-completion).

| Shell | Startup file                  | Line                                     |
| ----- | ----------------------------- | ---------------------------------------- |
| zsh   | `~/.zshrc`, after `compinit`  | `source <(COMPLETE=zsh haste-health)`    |
| bash  | `~/.bashrc`                   | `eval "$(COMPLETE=bash haste-health)"` |
| fish  | `~/.config/fish/config.fish`  | `COMPLETE=fish haste-health \| source`  |


# Command-Line Help for `haste-health`

This document contains the help content for the `haste-health` command-line program.

**Command Overview:**

* [`haste-health`↴](#haste-health)
* [`haste-health fhirpath`↴](#haste-health-fhirpath)
* [`haste-health generate`↴](#haste-health-generate)
* [`haste-health generate search-migration`↴](#haste-health-generate-search-migration)
* [`haste-health generate test-scripts`↴](#haste-health-generate-test-scripts)
* [`haste-health artifacts`↴](#haste-health-artifacts)
* [`haste-health artifacts build`↴](#haste-health-artifacts-build)
* [`haste-health artifacts diff`↴](#haste-health-artifacts-diff)
* [`haste-health subscription`↴](#haste-health-subscription)
* [`haste-health subscription export`↴](#haste-health-subscription-export)
* [`haste-health subscription show`↴](#haste-health-subscription-show)
* [`haste-health server`↴](#haste-health-server)
* [`haste-health server start`↴](#haste-health-server-start)
* [`haste-health api`↴](#haste-health-api)
* [`haste-health api create`↴](#haste-health-api-create)
* [`haste-health api read`↴](#haste-health-api-read)
* [`haste-health api version-read`↴](#haste-health-api-version-read)
* [`haste-health api patch`↴](#haste-health-api-patch)
* [`haste-health api update`↴](#haste-health-api-update)
* [`haste-health api transaction`↴](#haste-health-api-transaction)
* [`haste-health api batch`↴](#haste-health-api-batch)
* [`haste-health api history-system`↴](#haste-health-api-history-system)
* [`haste-health api history-type`↴](#haste-health-api-history-type)
* [`haste-health api history-instance`↴](#haste-health-api-history-instance)
* [`haste-health api search-type`↴](#haste-health-api-search-type)
* [`haste-health api search-system`↴](#haste-health-api-search-system)
* [`haste-health api invoke-system`↴](#haste-health-api-invoke-system)
* [`haste-health api invoke-type`↴](#haste-health-api-invoke-type)
* [`haste-health api capabilities`↴](#haste-health-api-capabilities)
* [`haste-health api delete-instance`↴](#haste-health-api-delete-instance)
* [`haste-health api delete-type`↴](#haste-health-api-delete-type)
* [`haste-health api delete-system`↴](#haste-health-api-delete-system)
* [`haste-health api invoke-instance`↴](#haste-health-api-invoke-instance)
* [`haste-health profile`↴](#haste-health-profile)
* [`haste-health profile list`↴](#haste-health-profile-list)
* [`haste-health profile show`↴](#haste-health-profile-show)
* [`haste-health profile create`↴](#haste-health-profile-create)
* [`haste-health profile use`↴](#haste-health-profile-use)
* [`haste-health profile delete`↴](#haste-health-profile-delete)
* [`haste-health login`↴](#haste-health-login)
* [`haste-health worker`↴](#haste-health-worker)
* [`haste-health worker indexing`↴](#haste-health-worker-indexing)
* [`haste-health worker async-jobs`↴](#haste-health-worker-async-jobs)
* [`haste-health testscript`↴](#haste-health-testscript)
* [`haste-health testscript run`↴](#haste-health-testscript-run)
* [`haste-health admin`↴](#haste-health-admin)
* [`haste-health admin tenant`↴](#haste-health-admin-tenant)
* [`haste-health admin tenant create`↴](#haste-health-admin-tenant-create)
* [`haste-health admin user`↴](#haste-health-admin-user)
* [`haste-health admin user create`↴](#haste-health-admin-user-create)
* [`haste-health admin user set-password`↴](#haste-health-admin-user-set-password)
* [`haste-health admin client`↴](#haste-health-admin-client)
* [`haste-health admin client create`↴](#haste-health-admin-client-create)
* [`haste-health admin migrate`↴](#haste-health-admin-migrate)
* [`haste-health admin migrate repo`↴](#haste-health-admin-migrate-repo)
* [`haste-health admin migrate search`↴](#haste-health-admin-migrate-search)
* [`haste-health admin migrate all`↴](#haste-health-admin-migrate-all)
* [`haste-health admin keys`↴](#haste-health-admin-keys)
* [`haste-health admin keys rotate`↴](#haste-health-admin-keys-rotate)
* [`haste-health admin keys rewrap`↴](#haste-health-admin-keys-rewrap)
* [`haste-health admin keys status`↴](#haste-health-admin-keys-status)
* [`haste-health admin document-storage`↴](#haste-health-admin-document-storage)
* [`haste-health admin document-storage sweep`↴](#haste-health-admin-document-storage-sweep)
* [`haste-health admin index`↴](#haste-health-admin-index)
* [`haste-health admin index split`↴](#haste-health-admin-index-split)
* [`haste-health admin index merge`↴](#haste-health-admin-index-merge)
* [`haste-health hl7v2`↴](#haste-health-hl7v2)
* [`haste-health hl7v2 receiver`↴](#haste-health-hl7v2-receiver)
* [`haste-health hl7v2 sender`↴](#haste-health-hl7v2-sender)
* [`haste-health package`↴](#haste-health-package)
* [`haste-health package install`↴](#haste-health-package-install)
* [`haste-health package uninstall`↴](#haste-health-package-uninstall)
* [`haste-health package list`↴](#haste-health-package-list)
* [`haste-health doc`↴](#haste-health-doc)

## `haste-health`

Haste Health binary.

**Usage:** `haste-health <COMMAND>`

###### **Subcommands:**

* `fhirpath` — Evaluate a FHIRPath expression against a FHIR resource read from stdin
* `generate` — Generators that need the server (PG search migration, TestScripts). The Rust model is generated by `cargo codegen`
* `artifacts` — Patch externally provided (HL7) artifacts without editing the upstream files
* `subscription` — Publish what each subscription tier allows
* `server` — Run the FHIR server
* `api` — Make FHIR REST API calls against the active profile's server
* `profile` — Manage named server connection profiles used by other commands
* `login` — Log in as a human user via the browser (authorization_code + PKCE flow)
* `worker` — Run the background workers (search indexing and async jobs), or only the one named
* `testscript` — Run FHIR TestScript resources against the active profile's server
* `admin` — Server-side administrative operations (tenants, users, clients, migrations)
* `hl7v2` — Bridge HL7v2 messages to and from the FHIR server
* `package` — Install FHIR packages (implementation guides) into the active profile's project
* `doc` — Generate Markdown documentation for this CLI's commands



## `haste-health fhirpath`

Evaluate a FHIRPath expression against a FHIR resource read from stdin

**Usage:** `haste-health fhirpath <FHIRPATH>`

###### **Arguments:**

* `<FHIRPATH>` — FHIRPath expression to evaluate



## `haste-health generate`

Generators that need the server (PG search migration, TestScripts). The Rust model is generated by `cargo codegen`

**Usage:** `haste-health generate <COMMAND>`

###### **Subcommands:**

* `search-migration` — Migrate the configured PG search database, then write a migration creating what the search schema still lacks, if anything
* `test-scripts` — Generate FHIR TestScript resources



## `haste-health generate search-migration`

Migrate the configured PG search database, then write a migration creating what the search schema still lacks, if anything

**Usage:** `haste-health generate search-migration [OPTIONS] --directory <DIRECTORY>`

###### **Options:**

* `-d`, `--directory <DIRECTORY>` — The PG search migrations directory
* `-n`, `--name <NAME>` — The new migration's description, after its version in the file name

  Default value: `search_schema`



## `haste-health generate test-scripts`

Generate FHIR TestScript resources

**Usage:** `haste-health generate test-scripts [OPTIONS] --output <OUTPUT>`

###### **Options:**

* `-i`, `--input <INPUT>` — Input file(s) or directories describing the TestScripts to generate. Repeatable
* `-o`, `--output <OUTPUT>` — Output directory for the generated TestScript JSON files



## `haste-health artifacts`

Patch externally provided (HL7) artifacts without editing the upstream files

**Usage:** `haste-health artifacts <COMMAND>`

###### **Subcommands:**

* `build` — Apply a package's patches and rules to its upstream files and write the `.min.json` outputs
* `diff` — List every change the patches and rules make to the upstream resources



## `haste-health artifacts build`

Apply a package's patches and rules to its upstream files and write the `.min.json` outputs

**Usage:** `haste-health artifacts build [OPTIONS] <MANIFEST>...`

###### **Arguments:**

* `<MANIFEST>` — Patch manifest(s), e.g. `../artifacts/r4/hl7-core/patches/manifest.toml`

###### **Options:**

* `--check` — Fail if any output is out of date instead of writing it



## `haste-health artifacts diff`

List every change the patches and rules make to the upstream resources

**Usage:** `haste-health artifacts diff [OPTIONS] <MANIFEST>...`

###### **Arguments:**

* `<MANIFEST>` — Patch manifest(s), e.g. `../artifacts/r4/hl7-core/patches/manifest.toml`

###### **Options:**

* `-r`, `--resource <RESOURCE>` — Only show resources whose `ResourceType/id` contains this text
* `-o`, `--origin <ORIGIN>` — Only show changes whose origin (`patch <file>` or `rule <name>`) contains this text
* `--summary` — Print a count of changes per origin instead of the changes



## `haste-health subscription`

Publish what each subscription tier allows

**Usage:** `haste-health subscription <COMMAND>`

###### **Subcommands:**

* `export` — Write the subscription tiers to JSON for the website's pricing page
* `show` — Print what each tier allows, as a table



## `haste-health subscription export`

Write the subscription tiers to JSON for the website's pricing page

**Usage:** `haste-health subscription export [OPTIONS]`

###### **Options:**

* `-o`, `--output <OUTPUT>` — Where to write the tiers

  Default value: `../frontend/packages/website/static/pricing/tiers.json`
* `--check` — Fail if the output is out of date instead of writing it



## `haste-health subscription show`

Print what each tier allows, as a table

**Usage:** `haste-health subscription show`



## `haste-health server`

Run the FHIR server

**Usage:** `haste-health server <COMMAND>`

###### **Subcommands:**

* `start` — Start the HTTP server. Configuration is read from `haste.toml` and `HASTE_*` env vars



## `haste-health server start`

Start the HTTP server. Configuration is read from `haste.toml` and `HASTE_*` env vars

**Usage:** `haste-health server start`



## `haste-health api`

Make FHIR REST API calls against the active profile's server

**Usage:** `haste-health api <COMMAND>`

###### **Subcommands:**

* `create` — Create a resource (`POST [base]/[type]`)
* `read` — Read the current version of a resource (`GET [base]/[type]/[id]`)
* `version-read` — Read a specific historical version of a resource (`GET [base]/[type]/[id]/_history/[vid]`)
* `patch` — Apply a JSON Patch to a resource (`PATCH [base]/[type]/[id]`)
* `update` — Create or replace a resource at a known ID (`PUT [base]/[type]/[id]`)
* `transaction` — Submit a transaction Bundle (`POST [base]`, type `transaction`)
* `batch` — Submit a batch Bundle (`POST [base]`, type `batch`)
* `history-system` — Fetch the system-wide history (`GET [base]/_history`)
* `history-type` — Fetch the history of a resource type (`GET [base]/[type]/_history`)
* `history-instance` — Fetch the history of a single resource instance (`GET [base]/[type]/[id]/_history`)
* `search-type` — Search a resource type (`GET [base]/[type]?...`)
* `search-system` — Search across all resource types (`GET [base]?...`)
* `invoke-system` — Invoke a system-level operation (`POST [base]/$[operation_name]`)
* `invoke-type` — Invoke a type-level operation (`POST [base]/[type]/$[operation_name]`)
* `capabilities` — Fetch the server's CapabilityStatement (`GET [base]/metadata`)
* `delete-instance` — Delete a single resource instance (`DELETE [base]/[type]/[id]`)
* `delete-type` — Delete all resources of a type matching search parameters (`DELETE [base]/[type]?...`)
* `delete-system` — Delete all resources matching system-level search parameters (`DELETE [base]?...`)
* `invoke-instance` — Invoke an instance-level operation (`POST [base]/[type]/[id]/$[operation_name]`)



## `haste-health api create`

Create a resource (`POST [base]/[type]`)

**Usage:** `haste-health api create [OPTIONS] <RESOURCE_TYPE>`

###### **Arguments:**

* `<RESOURCE_TYPE>` — FHIR resource type to create

###### **Options:**

* `-d`, `--data <DATA>` — Resource JSON, inline
* `-f`, `--file <FILE>` — Path to a file containing the resource JSON



## `haste-health api read`

Read the current version of a resource (`GET [base]/[type]/[id]`)

**Usage:** `haste-health api read <RESOURCE_TYPE> <ID>`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<ID>`



## `haste-health api version-read`

Read a specific historical version of a resource (`GET [base]/[type]/[id]/_history/[vid]`)

**Usage:** `haste-health api version-read <RESOURCE_TYPE> <ID> <VERSION_ID>`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<ID>`
* `<VERSION_ID>`



## `haste-health api patch`

Apply a JSON Patch to a resource (`PATCH [base]/[type]/[id]`)

**Usage:** `haste-health api patch [OPTIONS] <RESOURCE_TYPE> <ID>`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<ID>`

###### **Options:**

* `-d`, `--data <DATA>` — JSON Patch document, inline
* `-f`, `--file <FILE>` — Path to a file containing the JSON Patch document



## `haste-health api update`

Create or replace a resource at a known ID (`PUT [base]/[type]/[id]`)

**Usage:** `haste-health api update [OPTIONS] <RESOURCE_TYPE> <ID>`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<ID>`

###### **Options:**

* `-d`, `--data <DATA>` — Resource JSON, inline
* `-f`, `--file <FILE>` — Path to a file containing the resource JSON



## `haste-health api transaction`

Submit a transaction Bundle (`POST [base]`, type `transaction`)

**Usage:** `haste-health api transaction [OPTIONS]`

###### **Options:**

* `-d`, `--data <DATA>` — Bundle JSON, inline
* `-p`, `--parallel <PARALLEL>` — Submit the same bundle this many times concurrently. Defaults to 1
* `-f`, `--file <FILE>` — Path to a file containing the Bundle JSON
* `-o`, `--output <OUTPUT>` — Print each response bundle to stdout

  Possible values: `true`, `false`




## `haste-health api batch`

Submit a batch Bundle (`POST [base]`, type `batch`)

**Usage:** `haste-health api batch [OPTIONS]`

###### **Options:**

* `-d`, `--data <DATA>` — Bundle JSON, inline
* `-f`, `--file <FILE>` — Path to a file containing the Bundle JSON
* `-o`, `--output <OUTPUT>` — Print the response bundle to stdout

  Possible values: `true`, `false`




## `haste-health api history-system`

Fetch the system-wide history (`GET [base]/_history`)

**Usage:** `haste-health api history-system [PARAMETERS]`

###### **Arguments:**

* `<PARAMETERS>` — FHIR search-style parameters, e.g. `_since=2024-01-01`



## `haste-health api history-type`

Fetch the history of a resource type (`GET [base]/[type]/_history`)

**Usage:** `haste-health api history-type <RESOURCE_TYPE> [PARAMETERS]`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<PARAMETERS>` — FHIR search-style parameters, e.g. `_since=2024-01-01`



## `haste-health api history-instance`

Fetch the history of a single resource instance (`GET [base]/[type]/[id]/_history`)

**Usage:** `haste-health api history-instance <RESOURCE_TYPE> <ID> [PARAMETERS]`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<ID>`
* `<PARAMETERS>` — FHIR search-style parameters, e.g. `_since=2024-01-01`



## `haste-health api search-type`

Search a resource type (`GET [base]/[type]?...`)

**Usage:** `haste-health api search-type <RESOURCE_TYPE> [PARAMETERS]`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<PARAMETERS>` — FHIR search parameters, e.g. `name=eve&_count=20`



## `haste-health api search-system`

Search across all resource types (`GET [base]?...`)

**Usage:** `haste-health api search-system [PARAMETERS]`

###### **Arguments:**

* `<PARAMETERS>` — FHIR search parameters, e.g. `_lastUpdated=gt2024-01-01`



## `haste-health api invoke-system`

Invoke a system-level operation (`POST [base]/$[operation_name]`)

**Usage:** `haste-health api invoke-system [OPTIONS] <OPERATION_NAME>`

###### **Arguments:**

* `<OPERATION_NAME>`

###### **Options:**

* `-d`, `--data <DATA>` — Parameters resource JSON, inline
* `-f`, `--file <FILE>` — Path to a file containing the Parameters resource JSON



## `haste-health api invoke-type`

Invoke a type-level operation (`POST [base]/[type]/$[operation_name]`)

**Usage:** `haste-health api invoke-type [OPTIONS] <RESOURCE_TYPE> <OPERATION_NAME>`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<OPERATION_NAME>`

###### **Options:**

* `-d`, `--data <DATA>` — Parameters resource JSON, inline
* `-f`, `--file <FILE>` — Path to a file containing the Parameters resource JSON



## `haste-health api capabilities`

Fetch the server's CapabilityStatement (`GET [base]/metadata`)

**Usage:** `haste-health api capabilities`



## `haste-health api delete-instance`

Delete a single resource instance (`DELETE [base]/[type]/[id]`)

**Usage:** `haste-health api delete-instance <RESOURCE_TYPE> <ID>`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<ID>`



## `haste-health api delete-type`

Delete all resources of a type matching search parameters (`DELETE [base]/[type]?...`)

**Usage:** `haste-health api delete-type <RESOURCE_TYPE> [PARAMETERS]`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<PARAMETERS>` — FHIR search parameters selecting which resources to delete



## `haste-health api delete-system`

Delete all resources matching system-level search parameters (`DELETE [base]?...`)

**Usage:** `haste-health api delete-system [PARAMETERS]`

###### **Arguments:**

* `<PARAMETERS>` — FHIR search parameters selecting which resources to delete



## `haste-health api invoke-instance`

Invoke an instance-level operation (`POST [base]/[type]/[id]/$[operation_name]`)

**Usage:** `haste-health api invoke-instance [OPTIONS] <RESOURCE_TYPE> <ID> <OPERATION_NAME>`

###### **Arguments:**

* `<RESOURCE_TYPE>`
* `<ID>`
* `<OPERATION_NAME>`

###### **Options:**

* `-d`, `--data <DATA>` — Parameters resource JSON, inline
* `-f`, `--file <FILE>` — Path to a file containing the Parameters resource JSON



## `haste-health profile`

Manage named server connection profiles used by other commands

**Usage:** `haste-health profile <COMMAND>`

###### **Subcommands:**

* `list` — List all profiles. `*` marks the active one
* `show` — Show a profile's settings (never secrets or tokens). Defaults to the active profile
* `create` — Create a profile and make it active. Prompts for anything not passed as an option
* `use` — Switch the active profile that other commands use. Without NAME, pick from a list
* `delete` — Delete a profile and its stored secrets. Without NAME, pick from a list



## `haste-health profile list`

List all profiles. `*` marks the active one

**Usage:** `haste-health profile list`



## `haste-health profile show`

Show a profile's settings (never secrets or tokens). Defaults to the active profile

**Usage:** `haste-health profile show [NAME]`

###### **Arguments:**

* `<NAME>` — Profile name



## `haste-health profile create`

Create a profile and make it active. Prompts for anything not passed as an option

**Usage:** `haste-health profile create [OPTIONS] [NAME]`

###### **Arguments:**

* `<NAME>` — Profile name

###### **Options:**

* `-r`, `--fhir-url <FHIR_URL>` — Base URL of the FHIR server
* `--fhir-version <FHIR_VERSION>` — FHIR version the server speaks at that URL. Defaults to r4

  Possible values: `r4`, `r5`

* `--auth-mode <AUTH_MODE>` — How the CLI authenticates for this profile

  Possible values:
  - `authorization-code`:
    A human logs in through the browser (authorization_code + PKCE) with a public client. Run `haste-health login` afterwards to sign in
  - `client-credentials`:
    A confidential (server-to-server) client authenticated with a client secret
  - `basic-auth`:
    HTTP basic authentication with a username and password
  - `none`:
    No authentication: requests are sent anonymously

* `-d`, `--discovery-uri <DISCOVERY_URI>` — OIDC discovery (`.well-known/openid-configuration`) URI. Used by authorization-code and client-credentials
* `--client-id <CLIENT_ID>` — OAuth client ID. Used by authorization-code and client-credentials
* `--client-secret <CLIENT_SECRET>` — OAuth client secret, for client-credentials. Stored in the secrets file, not the profile
* `--redirect-uri <REDIRECT_URI>` — Loopback redirect URI for authorization-code (must be registered on the client). Defaults to `http://127.0.0.1:8976/callback`
* `--scope <SCOPE>` — OAuth scope to request. Defaults to `openid profile fhirUser offline_access user/*.*` for authorization-code and `openid system/*.*` for client-credentials
* `--username <USERNAME>` — Username, for basic-auth
* `--password <PASSWORD>` — Password, for basic-auth. Stored in the secrets file, not the profile



## `haste-health profile use`

Switch the active profile that other commands use. Without NAME, pick from a list

**Usage:** `haste-health profile use [NAME]`

###### **Arguments:**

* `<NAME>` — Profile name



## `haste-health profile delete`

Delete a profile and its stored secrets. Without NAME, pick from a list

**Usage:** `haste-health profile delete [OPTIONS] [NAME]`

###### **Arguments:**

* `<NAME>` — Profile name

###### **Options:**

* `-y`, `--yes` — Delete without asking for confirmation



## `haste-health login`

Log in as a human user via the browser (authorization_code + PKCE flow)

**Usage:** `haste-health login [OPTIONS]`

###### **Options:**

* `--no-browser` — Print the authorization URL instead of opening a browser



## `haste-health worker`

Run the background workers (search indexing and async jobs), or only the one named

**Usage:** `haste-health worker [COMMAND]`

###### **Subcommands:**

* `indexing` — Run only the search-indexing worker
* `async-jobs` — Run only the async-job worker



## `haste-health worker indexing`

Run only the search-indexing worker

**Usage:** `haste-health worker indexing`



## `haste-health worker async-jobs`

Run only the async-job worker

**Usage:** `haste-health worker async-jobs`



## `haste-health testscript`

Run FHIR TestScript resources against the active profile's server

**Usage:** `haste-health testscript <COMMAND>`

###### **Subcommands:**

* `run` — Run every TestScript resource found under the given input path(s), in parallel, and write a transaction Bundle of the resulting TestReports



## `haste-health testscript run`

Run every TestScript resource found under the given input path(s), in parallel, and write a transaction Bundle of the resulting TestReports

**Usage:** `haste-health testscript run [OPTIONS]`

###### **Options:**

* `-i`, `--input <INPUT>` — File or directory to search for TestScript resources (JSON). Repeatable
* `-o`, `--output <OUTPUT>` — Write the resulting TestReport bundle to this file instead of stdout
* `-w`, `--wait-between-operations-ms <WAIT_BETWEEN_OPERATIONS_MS>` — Delay between operations within a TestScript, in milliseconds
* `--index-wait-ms <INDEX_WAIT_MS>` — Before a search, an operation or a conditional delete/update, wait up to this many milliseconds for the TestScript's latest writes to be indexed. Search indexing is asynchronous; this waits only as long as it takes
* `--allow-failure <TESTSCRIPT_ID>` — A TestScript id whose failure is known and shouldn't fail the run. Its TestReport is still recorded as `fail`. Repeatable



## `haste-health admin`

Server-side administrative operations (tenants, users, clients, migrations)

**Usage:** `haste-health admin <COMMAND>`

###### **Subcommands:**

* `tenant` — Manage tenants
* `user` — Manage users
* `client` — Manage OIDC ClientApplication resources
* `migrate` — Run repository and search migrations
* `keys` — Manage the keys that encrypt tenants' secrets
* `document-storage` — Maintain the document storage that holds large Binary content
* `index` — Change how a project is indexed for search



## `haste-health admin tenant`

Manage tenants

**Usage:** `haste-health admin tenant <COMMAND>`

###### **Subcommands:**

* `create` — Create a tenant and its owner user



## `haste-health admin tenant create`

Create a tenant and its owner user

**Usage:** `haste-health admin tenant create [OPTIONS] --id <ID> --owner-email <OWNER_EMAIL> --owner-password <OWNER_PASSWORD>`

###### **Options:**

* `-i`, `--id <ID>` — Tenant ID to create
* `-s`, `--subscription-tier <SUBSCRIPTION_TIER>` — Subscription tier to assign. Defaults to Free

  Possible values: `free`, `professional`, `team`, `unlimited`

* `--owner-email <OWNER_EMAIL>` — Email address for the tenant's owner user
* `--owner-password <OWNER_PASSWORD>` — Password for the tenant's owner user



## `haste-health admin user`

Manage users

**Usage:** `haste-health admin user <COMMAND>`

###### **Subcommands:**

* `create` — Create an admin user within a tenant
* `set-password` — Set a user's password, accept their invitation and revoke their refresh tokens



## `haste-health admin user create`

Create an admin user within a tenant

**Usage:** `haste-health admin user create --email <EMAIL> --password <PASSWORD> --tenant <TENANT>`

###### **Options:**

* `-e`, `--email <EMAIL>` — Email address for the new user
* `-p`, `--password <PASSWORD>` — Password for the new user
* `-t`, `--tenant <TENANT>` — Tenant to create the user in



## `haste-health admin user set-password`

Set a user's password, accept their invitation and revoke their refresh tokens

**Usage:** `haste-health admin user set-password --email <EMAIL> --password <PASSWORD> --tenant <TENANT>`

###### **Options:**

* `-e`, `--email <EMAIL>` — Email address of the user
* `-p`, `--password <PASSWORD>` — New password for the user
* `-t`, `--tenant <TENANT>` — Tenant the user belongs to



## `haste-health admin client`

Manage OIDC ClientApplication resources

**Usage:** `haste-health admin client <COMMAND>`

###### **Subcommands:**

* `create` — Create a ClientApplication and, for client-credentials clients, an AccessPolicyV2 granting it full access



## `haste-health admin client create`

Create a ClientApplication and, for client-credentials clients, an AccessPolicyV2 granting it full access

**Usage:** `haste-health admin client create [OPTIONS] --id <ID> --tenant <TENANT> --project <PROJECT>`

###### **Options:**

* `-i`, `--id <ID>` — OIDC client ID to create
* `-s`, `--secret <SECRET>` — The secret of a --grant-type client-credentials client. Without it the server generates one and prints it once: it is stored as a hash and cannot be read again. Ignored (and unset, making the client public) for --grant-type authorization-code
* `-t`, `--tenant <TENANT>` — Tenant to create the client in
* `-p`, `--project <PROJECT>` — Project to create the client in
* `--grant-type <GRANT_TYPE>` — OAuth grant type the client uses to authenticate

  Default value: `client-credentials`

  Possible values:
  - `client-credentials`:
    A confidential (server-to-server) client authenticated with a client secret
  - `authorization-code`:
    A public client (no secret) a human logs into via the browser (authorization_code + PKCE)

* `--redirect-uri <REDIRECT_URI>` — Loopback redirect URI(s) to allow, e.g. http://127.0.0.1:8976/callback. Required for --grant-type authorization-code
* `--scope <SCOPE>` — OAuth scope to grant the client. Defaults depend on --grant-type



## `haste-health admin migrate`

Run repository and search migrations

**Usage:** `haste-health admin migrate <COMMAND>`

###### **Subcommands:**

* `repo` — Run pending repository (Postgres) migrations, including the document storage table
* `search` — Run pending search index (Postgres or Elasticsearch) migrations
* `all` — Run all of the above: search, then repo



## `haste-health admin migrate repo`

Run pending repository (Postgres) migrations, including the document storage table

**Usage:** `haste-health admin migrate repo`



## `haste-health admin migrate search`

Run pending search index (Postgres or Elasticsearch) migrations

**Usage:** `haste-health admin migrate search`



## `haste-health admin migrate all`

Run all of the above: search, then repo

**Usage:** `haste-health admin migrate all`



## `haste-health admin keys`

Manage the keys that encrypt tenants' secrets

**Usage:** `haste-health admin keys <COMMAND>`

###### **Subcommands:**

* `rotate` — Give a tenant a new encryption key and move its secrets to it. The replaced key is retired and kept: it still reads earlier backups
* `rewrap` — Wrap every tenant key under the platform key the settings name (`security.platform_key`). Run it after changing the platform key, with the key it replaced still in the settings as a retired one. No secret is touched
* `status` — List each tenant's key versions, with their dates, the platform key that wraps each and how many secrets each encrypts



## `haste-health admin keys rotate`

Give a tenant a new encryption key and move its secrets to it. The replaced key is retired and kept: it still reads earlier backups.

A running server can store secrets under the retired key for five more minutes, so the command waits that long and moves the secrets once more before it reports. It can be run again after an interruption.

**Usage:** `haste-health admin keys rotate [OPTIONS]`

###### **Options:**

* `-t`, `--tenant <TENANT>` — The tenant whose key to rotate
* `--all` — Rotate the key of every tenant that has one
* `--older-than-days <OLDER_THAN_DAYS>` — Give a new key only to a tenant whose key is at least this many days old. Secrets still under a retired key are moved either way

  Default value: `0`
* `--finish` — Create no new key: only move the secrets still under a retired key, which finishes a rotation that was interrupted
* `--no-wait` — Do not wait for running servers to stop using the retired key. Run again with --finish five minutes later



## `haste-health admin keys rewrap`

Wrap every tenant key under the platform key the settings name (`security.platform_key`). Run it after changing the platform key, with the key it replaced still in the settings as a retired one. No secret is touched

**Usage:** `haste-health admin keys rewrap`



## `haste-health admin keys status`

List each tenant's key versions, with their dates, the platform key that wraps each and how many secrets each encrypts

**Usage:** `haste-health admin keys status [OPTIONS]`

###### **Options:**

* `-t`, `--tenant <TENANT>` — Only this tenant's keys



## `haste-health admin document-storage`

Maintain the document storage that holds large Binary content

**Usage:** `haste-health admin document-storage <COMMAND>`

###### **Subcommands:**

* `sweep` — Remove stored Binary content that no resource version refers to: left behind by a rolled back transaction or a write that failed after the upload. Prints a JSON report



## `haste-health admin document-storage sweep`

Remove stored Binary content that no resource version refers to: left behind by a rolled back transaction or a write that failed after the upload. Prints a JSON report

**Usage:** `haste-health admin document-storage sweep [OPTIONS]`

###### **Options:**

* `--older-than-hours <OLDER_THAN_HOURS>` — Keep documents younger than this many hours, which may belong to a write still in progress

  Default value: `24`
* `--dry-run` — Count what would be removed without removing anything



## `haste-health admin index`

Change how a project is indexed for search

**Usage:** `haste-health admin index <COMMAND>`

###### **Subcommands:**

* `split` — Have a project indexed as 16 slots, each by a run of its own, so that several workers index it at once. For a project written to faster than one run indexes it. What the project's run had indexed since its cursor last moved is indexed again
* `merge` — Have a split project indexed as one run again, from the lowest position its slots reached: what the other slots had indexed past it is indexed again



## `haste-health admin index split`

Have a project indexed as 16 slots, each by a run of its own, so that several workers index it at once. For a project written to faster than one run indexes it. What the project's run had indexed since its cursor last moved is indexed again

**Usage:** `haste-health admin index split --tenant <TENANT> --project <PROJECT>`

###### **Options:**

* `-t`, `--tenant <TENANT>` — Tenant of the project
* `-p`, `--project <PROJECT>` — Project to split



## `haste-health admin index merge`

Have a split project indexed as one run again, from the lowest position its slots reached: what the other slots had indexed past it is indexed again

**Usage:** `haste-health admin index merge --tenant <TENANT> --project <PROJECT>`

###### **Options:**

* `-t`, `--tenant <TENANT>` — Tenant of the project
* `-p`, `--project <PROJECT>` — Project to merge



## `haste-health hl7v2`

Bridge HL7v2 messages to and from the FHIR server

**Usage:** `haste-health hl7v2 <COMMAND>`

###### **Subcommands:**

* `receiver` — Listen for MLLP-framed HL7v2 messages, convert them to FHIR, and submit them
* `sender` — Send HL7v2 messages over MLLP



## `haste-health hl7v2 receiver`

Listen for MLLP-framed HL7v2 messages, convert them to FHIR, and submit them

**Usage:** `haste-health hl7v2 receiver [OPTIONS] --port <PORT> --main <MAIN> --template-dir <TEMPLATE_DIR>`

###### **Options:**

* `-a`, `--address <ADDRESS>` — Address to bind the MLLP listener to

  Default value: `0.0.0.0`
* `-p`, `--port <PORT>` — Port to bind the MLLP listener to
* `-m`, `--main <MAIN>` — Entry template file name (resolved within --template-dir) used to convert incoming HL7v2 messages to FHIR
* `-t`, `--template-dir <TEMPLATE_DIR>` — Directory containing the conversion templates
* `--max-connections <MAX_CONNECTIONS>` — Maximum connections served at once. Further senders wait rather than being refused, since a refused connection looks like an outage

  Default value: `64`
* `--idle-timeout-secs <IDLE_TIMEOUT_SECS>` — Close a connection that sends nothing for this long, in seconds. Bounds half-open sockets, which TCP alone will not detect

  Default value: `300`
* `--read-timeout-secs <READ_TIMEOUT_SECS>` — Give up on a partially received message after this long, in seconds

  Default value: `30`



## `haste-health hl7v2 sender`

Send HL7v2 messages over MLLP

**Usage:** `haste-health hl7v2 sender [OPTIONS] --address <ADDRESS> --port <PORT>`

###### **Options:**

* `-a`, `--address <ADDRESS>` — Address of the MLLP receiver to send to
* `-p`, `--port <PORT>` — Port of the MLLP receiver to send to
* `-f`, `--file <FILE>` — File containing the HL7v2 message to send. Reads stdin when absent
* `--timeout-secs <TIMEOUT_SECS>` — How long to wait for the ACK, in seconds

  Default value: `30`



## `haste-health package`

Install FHIR packages (implementation guides) into the active profile's project

**Usage:** `haste-health package <COMMAND>`

###### **Subcommands:**

* `install` — Install packages, with the packages they depend on
* `uninstall` — Uninstall a package: delete what it installed. Packages it depends on stay installed
* `list` — List the installed packages



## `haste-health package install`

Install packages, with the packages they depend on

**Usage:** `haste-health package install [OPTIONS] <PACKAGES>...`

###### **Arguments:**

* `<PACKAGES>` — What to install: `name@version` from the package registry (for example `hl7.fhir.us.core@6.1.0`, `hl7.fhir.us.core@6.1.x`, or a name alone for the latest), a package tarball (`.tgz`), or a package folder (one holding `package.json`)

###### **Options:**

* `--no-dependencies` — Install only the packages given, not the packages they depend on
* `--examples` — Also install the example resources of the packages given
* `--json` — Print the server's response (a Parameters resource) instead of a summary



## `haste-health package uninstall`

Uninstall a package: delete what it installed. Packages it depends on stay installed

**Usage:** `haste-health package uninstall <NAME>`

###### **Arguments:**

* `<NAME>` — The package name, for example `hl7.fhir.us.core`

###### **Options:**

* `--version <VERSION>` — Only uninstall if this version is the one installed



## `haste-health package list`

List the installed packages

**Usage:** `haste-health package list`



## `haste-health doc`

Generate Markdown documentation for this CLI's commands

**Usage:** `haste-health doc --output <OUTPUT>`

###### **Options:**

* `-o`, `--output <OUTPUT>` — Output markdown file path



<hr/>

<small><i>
    This document was generated automatically by
    <a href="https://crates.io/crates/clap-markdown"><code>clap-markdown</code></a>.
</i></small>

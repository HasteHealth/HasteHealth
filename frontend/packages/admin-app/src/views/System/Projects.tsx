import {
  ArrowRightIcon,
  ArrowTopRightOnSquareIcon,
  BoltIcon,
  CommandLineIcon,
  PencilSquareIcon,
  PlusIcon,
  TrashIcon,
} from "@heroicons/react/24/outline";
import classNames from "classnames";
import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useAtomValue } from "jotai";

import { Loading, Toaster } from "@haste-health/components";
import {
  code,
  id,
  Project,
} from "@haste-health/fhir-types/lib/generated/r4/types";
import {
  FHIR_VERSION,
  FHIR_VERSIONS_SUPPORTED,
  fhirVersion as versionOfRelease,
  releaseName,
} from "@haste-health/fhir-types/versions";

import { getClient } from "../../db/client";
import {
  getErrorMessage,
  MIN_SLUG_LENGTH,
  openProject,
  slugifyProjectName,
  uniqueProjectSlug,
} from "../../utilities";
import { FHIRVersionBadge } from "../../components/FHIRVersionBadge";
import { generatePath, useNavigate } from "react-router";
import { getFHIRVersion } from "../../db/fhirVersion";

/** What a new project is unless another version is picked: the oldest. */
const DEFAULT_FHIR_VERSION = FHIR_VERSIONS_SUPPORTED[0];

/**
 * Picks the FHIR version of a new project, among those this console has
 * types for. The server refuses one it does not serve.
 */
function VersionChoice({
  disabled,
  onChange,
  value,
}: Readonly<{
  disabled: boolean;
  onChange: (fhirVersion: FHIR_VERSION) => void;
  value: FHIR_VERSION;
}>) {
  return (
    <div
      aria-label="FHIR version"
      className="inline-flex shrink-0 items-stretch rounded-md border border-line-strong bg-surface p-0.5"
      role="radiogroup"
    >
      {FHIR_VERSIONS_SUPPORTED.map((fhirVersion) => (
        <button
          aria-checked={fhirVersion === value}
          className={classNames(
            "rounded-sm px-3 py-1.5 text-sm font-medium disabled:cursor-not-allowed",
            fhirVersion === value
              ? "bg-primary text-on-primary"
              : "text-ink-body hover:bg-surface-muted",
          )}
          disabled={disabled}
          key={fhirVersion}
          onClick={() => onChange(fhirVersion)}
          role="radio"
          title={`Create a FHIR ${releaseName(fhirVersion).toUpperCase()} project`}
          type="button"
        >
          {releaseName(fhirVersion).toUpperCase()}
        </button>
      ))}
    </div>
  );
}

/** The system project is this console itself, so it is never opened or edited. */
function isSystemProject(project: Project) {
  return project.id === "system";
}

/** What the typed name will be addressed as, or why it cannot be. */
function SlugHint({
  adjusted,
  finalSlug,
  slug,
  typed,
}: Readonly<{
  adjusted: boolean;
  finalSlug: string;
  slug: string;
  typed: boolean;
}>) {
  if (typed && !slug) {
    return (
      <span className="text-amber-700 dark:text-warning">
        Add more letters or numbers: an address needs at least {MIN_SLUG_LENGTH}{" "}
        characters.
      </span>
    );
  }
  if (!finalSlug) return null;

  return (
    <span className="text-ink-muted">
      Address: <span className="font-mono text-ink-body">{finalSlug}</span>
      {adjusted && (
        <span className="text-amber-700 dark:text-warning">
          {" "}
          ({slug} is taken, so this one is free)
        </span>
      )}
    </span>
  );
}

/**
 * The inline create form on the landing page.
 *
 * Posts the Project directly, so a first sandbox needs no trip through the
 * raw editor. That editor still handles what this leaves out, such as
 * identity providers.
 */
function CreateProjectForm({
  onCreated,
  takenIds,
}: Readonly<{
  onCreated: (project: Project) => void;
  /** Ids already in use, so the slug shown is one that is actually free. */
  takenIds: string[];
}>) {
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const [name, setName] = useState("");
  const [projectVersion, setProjectVersion] = useState(DEFAULT_FHIR_VERSION);
  const [creating, setCreating] = useState(false);

  const trimmed = name.trim();
  const slug = useMemo(() => slugifyProjectName(trimmed), [trimmed]);
  const finalSlug = useMemo(
    () => (slug ? uniqueProjectSlug(slug, takenIds) : ""),
    [slug, takenIds],
  );
  /** Set when the name's own slug was taken and a suffix had to be added. */
  const adjusted = Boolean(slug) && finalSlug !== slug;

  const submit = useCallback(
    (event: React.FormEvent) => {
      event.preventDefault();
      if (!trimmed || !finalSlug || creating) {
        return;
      }

      setCreating(true);
      Toaster.promise(
        client
          // The id travels in the body: the Project middleware keeps
          // `project.id` and only generates one when absent. A PUT cannot be
          // used, as updating a Project requires it to exist.
          .create({}, fhirVersion, {
            resourceType: "Project",
            id: finalSlug,
            name: trimmed,
            fhirVersion: releaseName(projectVersion) as code,
          } as Project)
          .then((created) => {
            const project = created as Project;
            setName("");
            onCreated(project);
            // A project is its own subdomain, so it opens in a new tab.
            if (project.id) {
              openProject(project.id);
            }
            return project;
          })
          .finally(() => {
            setCreating(false);
          }),
        {
          loading: "Creating project…",
          success: (created) =>
            `Opening ${(created as Project).name ?? "project"} in a new tab`,
          error: (err) => getErrorMessage(err),
        },
      );
    },
    [
      client,
      creating,
      fhirVersion,
      finalSlug,
      onCreated,
      projectVersion,
      trimmed,
    ],
  );

  return (
    <div className="space-y-2">
      <form className="flex flex-col gap-2 sm:flex-row" onSubmit={submit}>
        <label className="sr-only" htmlFor="new-project-name">
          Project name
        </label>
        <input
          aria-describedby="new-project-slug"
          className="min-w-0 flex-1 rounded-md border border-line-strong bg-surface px-3 py-2 text-sm text-ink placeholder:text-ink-subtle focus:border-brand-500 focus:outline-hidden focus:ring-1 focus:ring-brand-500"
          disabled={creating}
          id="new-project-name"
          onChange={(event) => setName(event.target.value)}
          placeholder="My sandbox"
          value={name}
        />
        <VersionChoice
          disabled={creating}
          onChange={setProjectVersion}
          value={projectVersion}
        />
        <button
          className="inline-flex shrink-0 items-center justify-center gap-2 rounded-md bg-primary px-4 py-2 text-sm font-semibold text-on-primary hover:bg-primary-hover disabled:cursor-not-allowed disabled:bg-line-strong"
          disabled={creating || !finalSlug}
          type="submit"
        >
          {creating ? "Creating…" : "Create and open"}
          <ArrowRightIcon className="h-4 w-4" />
        </button>
      </form>

      {/* The id is the address, so it is shown before the write. */}
      <p className="min-h-5 text-xs" id="new-project-slug">
        <SlugHint
          adjusted={adjusted}
          finalSlug={finalSlug}
          slug={slug}
          typed={Boolean(trimmed)}
        />
      </p>
      <p className="text-xs text-ink-muted">
        A project keeps the FHIR version it is created with.
      </p>
    </div>
  );
}

/**
 * The banner above the project grid, carrying the create form so the first
 * thing on the page is also the first thing to do.
 */
function GettingStarted({
  onCreated,
  hasProjects,
  takenIds,
}: Readonly<{
  onCreated: (project: Project) => void;
  hasProjects: boolean;
  takenIds: string[];
}>) {
  return (
    <section className="overflow-hidden rounded-lg border border-brand-100 dark:border-primary-line bg-gradient-to-br from-primary-soft to-surface p-6 shadow-xs">
      <div className="flex items-start gap-3">
        <span className="hidden rounded-md bg-brand-600/10 p-2 text-brand-700 dark:text-brand-400 sm:block">
          <BoltIcon className="h-5 w-5" />
        </span>
        <div className="min-w-0 flex-1 space-y-4">
          <div className="space-y-1">
            <h2 className="text-lg font-semibold text-ink">
              {hasProjects
                ? "Spin up another sandbox"
                : "Try the FHIR API in a sandbox"}
            </h2>
            <p className="max-w-2xl text-sm text-ink-body">
              A project is an isolated FHIR server with its own data, its own
              users and the full REST API. Name one and it opens in a new tab,
              ready for creating resources and running searches.
            </p>
          </div>

          <div className="max-w-xl">
            <CreateProjectForm onCreated={onCreated} takenIds={takenIds} />
          </div>

          <p className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-ink-muted">
            <span className="inline-flex items-center gap-1">
              <CommandLineIcon className="h-3.5 w-3.5" />
              Opens the console, where every resource type is browsable and
              editable
            </span>
            <a
              className="text-brand-700 dark:text-brand-400 hover:underline"
              href="https://haste.health"
              rel="noreferrer"
              target="_blank"
            >
              Read the docs
            </a>
          </p>
        </div>
      </div>
    </section>
  );
}

function ProjectCard({
  project,
  highlight,
  onDelete,
}: Readonly<{
  project: Project;
  /** Set on a project created in this session, so it is easy to spot. */
  highlight: boolean;
  onDelete: (id: string) => void;
}>) {
  const navigate = useNavigate();
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const system = isSystemProject(project);
  const projectVersion = versionOfRelease(project.fhirVersion as string);

  return (
    <article
      className={
        highlight
          ? "flex flex-col rounded-lg border-2 border-brand-500 bg-surface shadow-xs ring-2 ring-brand-100 dark:ring-primary-ring"
          : "flex flex-col rounded-lg border border-line bg-surface shadow-xs transition hover:border-brand-300 hover:shadow-md"
      }
    >
      <button
        className="group flex-1 rounded-t-lg p-5 text-left hover:bg-primary-soft/40 disabled:cursor-not-allowed disabled:bg-surface-muted disabled:hover:bg-surface-muted"
        disabled={system}
        onClick={() => openProject(project.id as string)}
        title={
          system ? "The system project has no console" : "Open in a new tab"
        }
      >
        <div className="flex items-start justify-between gap-2">
          <h3 className="truncate text-base font-semibold text-ink group-disabled:text-ink-subtle">
            {project.name ?? "Unnamed Project"}
          </h3>
          <ArrowTopRightOnSquareIcon className="mt-0.5 h-4 w-4 shrink-0 text-ink-subtle group-hover:text-brand-600 dark:group-hover:text-brand-400 group-disabled:invisible" />
        </div>
        <p className="mt-1 truncate font-mono text-xs text-ink-muted">
          {project.id}
        </p>
        <div className="mt-3 flex flex-wrap items-center gap-2">
          {projectVersion ? (
            <FHIRVersionBadge fhirVersion={projectVersion} />
          ) : (
            // A version this console has no types for is still named.
            <span className="inline-flex items-center rounded-full bg-surface-muted px-2 py-0.5 text-xs font-medium text-ink-muted ring-1 ring-inset ring-line">
              FHIR {project.fhirVersion?.toUpperCase()}
            </span>
          )}
          {system && (
            <span className="inline-flex items-center rounded-full bg-surface-muted px-2 py-0.5 text-xs font-medium text-ink-muted ring-1 ring-inset ring-line">
              This console
            </span>
          )}
          {project.identityProvider?.length ? (
            <span className="inline-flex items-center rounded-full bg-surface-muted px-2 py-0.5 text-xs font-medium text-ink-body ring-1 ring-inset ring-line">
              {project.identityProvider.length} identity provider
              {project.identityProvider.length === 1 ? "" : "s"}
            </span>
          ) : null}
        </div>
        {/* Kept even when hidden, so cards in a row stay aligned. */}
        <span className="mt-4 inline-flex items-center gap-1 text-xs font-medium text-brand-700 dark:text-brand-400 group-hover:underline group-disabled:invisible">
          Open console
          <ArrowRightIcon className="h-3.5 w-3.5" />
        </span>
      </button>

      <div className="flex items-center justify-end gap-1 border-t border-line px-4 py-2">
        {confirmingDelete ? (
          <>
            <span className="mr-auto text-xs text-ink-body">
              Delete this project?
            </span>
            <button
              className="rounded-sm px-2 py-1 text-xs font-medium text-ink-body hover:bg-surface-muted"
              onClick={() => setConfirmingDelete(false)}
            >
              Cancel
            </button>
            <button
              className="rounded-sm bg-red-600 px-2 py-1 text-xs font-medium text-white hover:bg-red-700"
              onClick={() => {
                onDelete(project.id!);
                setConfirmingDelete(false);
              }}
            >
              Delete
            </button>
          </>
        ) : (
          <>
            <button
              title="Edit project settings"
              disabled={system}
              className="rounded-sm p-1.5 text-ink-muted hover:bg-surface-muted hover:text-ink disabled:cursor-not-allowed disabled:text-ink-subtle"
              onClick={() =>
                navigate(
                  generatePath("/r/Project/:id", {
                    id: project.id as string,
                  }),
                )
              }
            >
              <PencilSquareIcon className="h-4 w-4" />
            </button>
            <button
              title="Delete project"
              disabled={system}
              className="rounded-sm p-1.5 text-ink-muted hover:bg-error-soft hover:text-error disabled:cursor-not-allowed disabled:text-ink-subtle"
              onClick={() => setConfirmingDelete(true)}
            >
              <TrashIcon className="h-4 w-4" />
            </button>
          </>
        )}
      </div>
    </article>
  );
}

/** The tile closing the grid; the full editor, for what the form omits. */
function NewProjectCard() {
  const navigate = useNavigate();

  return (
    <button
      className="flex min-h-36 flex-col items-center justify-center gap-1 rounded-lg border-2 border-dashed border-line-strong bg-surface/50 p-5 text-ink-muted hover:border-brand-400 hover:text-brand-700 dark:hover:text-brand-300"
      onClick={() => navigate(generatePath("/r/Project/new", {}))}
      type="button"
    >
      <PlusIcon className="h-6 w-6" />
      <span className="text-sm font-medium">New project</span>
      <span className="text-center text-xs text-ink-subtle">
        With identity providers and access policies
      </span>
    </button>
  );
}

export default function Projects() {
  const [projects, setProjects] = useState<Project[]>([]);
  const client = useAtomValue(getClient);
  const fhirVersion = useAtomValue(getFHIRVersion);
  const [loading, setLoading] = useState(true);
  /** The project created in this session, highlighted in the grid. */
  const [createdId, setCreatedId] = useState<string | undefined>(undefined);

  /**
   * Reloads the list. Writes are followed by one of these: the grid reflects
   * a search, and the index is written asynchronously.
   */
  const refresh = useCallback(
    () =>
      client
        .search_type({}, fhirVersion, "Project", [
          { name: "_sort", value: ["_lastUpdated"] },
        ])
        .then((res) => {
          setProjects(res.resources);
        })
        .catch(() => {
          Toaster.error("Failed to load projects.");
        }),
    [client],
  );

  useEffect(() => {
    setLoading(true);
    refresh().finally(() => {
      setLoading(false);
    });
  }, [refresh]);

  const handleDelete = useCallback(
    (projectId: string) => {
      Toaster.promise(
        client
          .delete_instance({}, fhirVersion, "Project", projectId as id)
          .then(() => {
            setProjects((prev) => prev.filter((p) => p.id !== projectId));
            void refresh();
          }),
        {
          loading: "Deleting project…",
          success: () => "Project deleted",
          error: (err) => getErrorMessage(err),
        },
      );
    },
    [client, refresh],
  );

  const handleCreated = useCallback(
    (project: Project) => {
      setCreatedId(project.id);
      // Show the card at once, then reconcile with the index.
      setProjects((prev) => [project, ...prev]);
      void refresh();
    },
    [refresh],
  );

  const { ordered, sandboxCount, takenIds } = useMemo(() => {
    const sandboxes = projects.filter((p) => !isSystemProject(p));
    return {
      // Sandboxes first, the system project last. On a first run it is
      // dropped too: a card that cannot be opened is noise beside the form.
      ordered:
        sandboxes.length > 0
          ? [...sandboxes, ...projects.filter(isSystemProject)]
          : [],
      sandboxCount: sandboxes.length,
      // Only as fresh as the last search, so the server can still reject a
      // slug this believes is free.
      takenIds: projects.flatMap((p): string[] =>
        p.id ? [p.id as string] : [],
      ),
    };
  }, [projects]);

  return (
    <div className="flex w-full flex-col gap-6">
      <header className="space-y-1">
        <h1 className="text-2xl font-semibold text-ink">Projects</h1>
        <p className="text-sm text-ink-muted">
          Isolated FHIR sandboxes. Open one to use its API, or manage the users
          and identity providers that reach it.
        </p>
      </header>

      {!loading && (
        <GettingStarted
          hasProjects={sandboxCount > 0}
          takenIds={takenIds}
          onCreated={handleCreated}
        />
      )}

      {loading ? (
        <div className="flex items-center gap-2 text-sm text-ink-muted">
          <Loading />
          <span>Loading projects…</span>
        </div>
      ) : (
        // On a first run the form above is the whole page.
        sandboxCount > 0 && (
          <section className="space-y-3">
            <h2 className="text-sm font-medium text-ink-body">
              Your projects ({sandboxCount})
            </h2>
            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
              {ordered.map((project) => (
                <ProjectCard
                  key={project.id}
                  highlight={project.id === createdId}
                  project={project}
                  onDelete={handleDelete}
                />
              ))}
              <NewProjectCard />
            </div>
          </section>
        )
      )}
    </div>
  );
}

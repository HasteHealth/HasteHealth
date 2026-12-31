import React, { type CSSProperties, type ReactNode } from "react";
import clsx from "clsx";
import Link from "@docusaurus/Link";

import { Icon, type IconName } from "../site/icons";
import { IconTile } from "../site/ui";
import styles from "./styles.module.css";

/*
 * The product grid under the hero: one tile per part of the platform, on four
 * columns, with the FHIR API, the part everything else is built on, taking a
 * double tile. Each tile is a link to its docs, with one small illustration
 * drawn from real request and resource shapes: one panel, saying one thing,
 * in type no smaller than 12px. Hovering a tile lets the illustration respond
 * (see styles.module.css); nothing in it depends on the hover to be
 * understood.
 *
 * The narrow tiles are about 180px wide inside at the `lg` breakpoint and
 * 260px on a wide screen. An illustration fits both without cutting its text
 * short: it wraps, or (by a container query on its panel) drops or stacks
 * what there is no room for.
 *
 * A part with a panel of its own further down the page (agents over MCP;
 * sign-in, access policies and audit under "Security and governance") has no
 * tile here, so the page says each thing once.
 */

type Product = {
  id: string;
  icon: IconName;
  title: string;
  body: string;
  href: string;
  art: ReactNode;
  /** Where the tile sits in the grid beyond a single cell. */
  className?: string;
};

/** The element's place in a tile's hover sequence: `style={seq(i)}`. */
function seq(index: number): CSSProperties {
  return { "--i": index } as CSSProperties;
}

/** Code, paths and other values a reader would type. */
const MONO = "font-mono text-[0.8125rem] leading-5";
/** The same, at the smallest size the page sets type in. */
const MONO_SMALL = "font-mono text-[0.75rem] leading-5";

// ---------------------------------------------------------------------------
// Illustration parts
// ---------------------------------------------------------------------------

/**
 * The white panel an illustration is drawn on. It is a container, so what is
 * inside can ask how wide it is (`@max-[15rem]:hidden`).
 */
function Panel({
  children,
  className,
}: Readonly<{ children: ReactNode; className?: string }>) {
  return (
    <div
      className={clsx(
        "@container min-w-0 overflow-hidden rounded-xl border border-slate-200 bg-white",
        className,
      )}
    >
      {children}
    </div>
  );
}

/**
 * The strip that heads a panel. `asideFrom` is a container-query class
 * (`@[22.5rem]:inline`): the aside is then shown only on a panel that wide,
 * and a narrower one gives the whole strip to a long label.
 */
function PanelBar({
  label,
  aside,
  asideFrom,
}: Readonly<{ label: string; aside?: string; asideFrom?: string }>) {
  return (
    <div
      className={clsx(
        MONO_SMALL,
        "flex items-center gap-3 border-b border-slate-200 bg-slate-50 px-3 py-2 text-slate-600",
      )}
    >
      <span className="min-w-0 truncate">{label}</span>
      {aside ? (
        <span
          className={clsx(
            "ml-auto shrink-0 whitespace-nowrap",
            asideFrom && ["hidden", asideFrom],
          )}
        >
          {aside}
        </span>
      ) : null}
    </div>
  );
}

/** Code inside a panel, free of the theme's block styling. */
function Code({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <pre
      className={clsx(
        MONO,
        "m-0 overflow-x-auto rounded-none border-0 bg-transparent px-3 py-2.5 text-slate-700",
      )}
    >
      <code className="border-0 bg-transparent p-0 font-mono text-[length:inherit] text-inherit">
        {children}
      </code>
    </pre>
  );
}

const KEYWORD = "font-semibold text-ink-950";
const STRING = "text-brand-800";

// ---------------------------------------------------------------------------
// Illustrations
// ---------------------------------------------------------------------------

/**
 * A chained search, a transaction, an operation, history and a delete. Each
 * path is short enough to show whole in the tile at its narrowest.
 */
const REQUESTS = [
  { method: "GET", path: "/Observation?patient.name=williams", status: "200" },
  { method: "POST", path: "/", note: "Bundle, transaction", status: "200" },
  { method: "GET", path: "/Patient/kin5pxcy/$everything", status: "200" },
  { method: "GET", path: "/Observation/f3n8wq2k/_history", status: "200" },
  { method: "DELETE", path: "/Encounter/9hd2kq7m", status: "204" },
];

function ApiArt() {
  return (
    <Panel>
      <PanelBar
        label="/w/acme-health/production/api/v1/fhir"
        aside="FHIR R4"
        asideFrom="@[22.5rem]:inline"
      />
      {/* One line a request where the panel is wide enough for the longest
          path; on a phone the path takes a line of its own, under the
          method and the status. */}
      <ul className="m-0 list-none divide-y divide-slate-100 p-0">
        {REQUESTS.map((request, index) => (
          <li
            key={`${request.method} ${request.path}`}
            className={clsx(
              MONO,
              "flex flex-wrap items-center gap-x-3 gap-y-0.5 px-3 py-2.5",
            )}
          >
            <span className="w-14 shrink-0 font-semibold text-ink-900">
              {request.method}
            </span>
            <span className="order-last min-w-0 basis-full truncate text-slate-700 @[26rem]:order-none @[26rem]:flex-1 @[26rem]:basis-0">
              {request.path}
              {request.note ? (
                <span className="text-slate-500"> {request.note}</span>
              ) : null}
            </span>
            <span
              className={clsx(styles.status, "ml-auto shrink-0")}
              style={seq(index)}
            >
              {request.status}
            </span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

const PROJECTS = ["production", "staging", "sandbox"];

function TenantArt() {
  return (
    <Panel>
      <div className="flex items-center justify-between gap-3 border-b border-slate-200 bg-slate-50 px-3 py-2">
        <span className="text-[0.8125rem] font-semibold text-ink-950">
          acme-health
        </span>
        <span className="text-[0.75rem] text-slate-600">tenant</span>
      </div>
      <ul className="m-0 ml-5 list-none space-y-1 border-l border-slate-200 py-2.5 pl-2 pr-2">
        {PROJECTS.map((project, index) => (
          <li
            key={project}
            className={clsx(
              styles.accent,
              "flex items-center justify-between gap-2 rounded-lg border border-transparent px-2 py-1.5 text-[0.8125rem] font-medium text-slate-700",
            )}
            style={seq(index)}
          >
            {project}
            <span className="text-[0.75rem] font-normal text-slate-500">
              project
            </span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

/** A view's rows. A `wideOnly` column is left out of a narrow panel. */
const COLUMNS = [
  { name: "id", wideOnly: true },
  { name: "family", wideOnly: false },
  { name: "birth_date", wideOnly: false },
];
const ROWS = [
  ["kin5px", "Williams", "1961-04-12"],
  ["8dm3qt", "Okafor", "1974-09-30"],
  ["2sh9rk", "Lindqvist", "1988-01-05"],
];
const WIDE_ONLY = "@max-[15rem]:hidden";

function SqlArt() {
  return (
    <Panel>
      <PanelBar label="ViewDefinition" aside="csv" />
      <table
        className={clsx(MONO, "m-0 table w-full table-auto border-collapse")}
      >
        <thead>
          <tr className="border-0 bg-transparent">
            {COLUMNS.map((column) => (
              <th
                key={column.name}
                className={clsx(
                  column.wideOnly && WIDE_ONLY,
                  "border-0 border-b border-slate-200 bg-transparent px-1.5 py-1.5 text-left font-medium text-slate-600 first:pl-3 last:pr-3",
                )}
              >
                {column.name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {ROWS.map((row, index) => (
            <tr
              key={row[0]}
              className={clsx(styles.accent, "border-0 bg-transparent")}
              style={seq(index)}
            >
              {row.map((cell, column) => (
                <td
                  key={cell}
                  className={clsx(
                    COLUMNS[column].wideOnly && WIDE_ONLY,
                    "whitespace-nowrap border-0 border-b border-slate-100 px-1.5 py-2 text-slate-700 first:pl-3 last:pr-3",
                    index === ROWS.length - 1 && "border-b-0",
                  )}
                >
                  {cell}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </Panel>
  );
}

function OpsArt() {
  return (
    <Panel>
      <PanelBar label="OperationDefinition" aside="$recent-bp · v3" />
      <Code>
        <span className={KEYWORD}>export default async function</span> ()
        {" {"}
        {"\n  "}
        <span className={KEYWORD}>const</span> bp ={" "}
        <span className={KEYWORD}>await</span> fhir.searchType(
        {"\n    "}
        <span className={STRING}>&quot;Observation&quot;</span>,
        {"\n    { code: "}
        <span className={STRING}>&quot;85354-9&quot;</span>
        {", _count: 4 },"}
        {"\n  );"}
        {"\n  "}
        <span className={KEYWORD}>return</span>
        {" { readings: bp.total };"}
        <span className={styles.caret} aria-hidden="true" />
        {"\n}"}
      </Code>
    </Panel>
  );
}

const CODES = [
  ["85354-9", "Blood pressure panel"],
  ["8480-6", "Systolic blood pressure"],
  ["8462-4", "Diastolic blood pressure"],
];

function TerminologyArt() {
  return (
    <Panel>
      <PanelBar label="$expand" aside="LOINC" />
      {/* Code beside its display where the panel has the room, above it
          where it has not. */}
      <ul className="m-0 list-none divide-y divide-slate-100 p-0">
        {CODES.map(([code, display], index) => (
          <li
            key={code}
            className="flex flex-col items-start gap-1 px-3 py-2 text-[0.8125rem] leading-5 text-slate-700 @[15.75rem]:flex-row @[15.75rem]:items-center @[15.75rem]:gap-3"
          >
            <span
              className={clsx(
                styles.accent,
                MONO_SMALL,
                "shrink-0 rounded-md border border-slate-200 px-1.5 text-slate-600",
              )}
              style={seq(index)}
            >
              {code}
            </span>
            <span className="min-w-0">{display}</span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

/** `code` marks a detail that is a command, set in the code font. */
const TOOLING = [
  { name: "Admin console", detail: "Tenants, users, policies and apps" },
  { name: "CLI", detail: "haste-health admin client create", code: true },
  { name: "SDKs", detail: "TypeScript, Rust and React" },
];

function ToolingArt() {
  return (
    <Panel>
      <ul className="m-0 list-none divide-y divide-slate-100 p-0">
        {TOOLING.map((tool, index) => (
          <li
            key={tool.name}
            className={clsx(styles.accent, "px-3 py-2.5")}
            style={seq(index)}
          >
            <div className="text-[0.8125rem] font-semibold leading-5 text-ink-950">
              {tool.name}
            </div>
            <div
              className={clsx(
                tool.code ? MONO_SMALL : "text-[0.8125rem] leading-5",
                "text-slate-600",
              )}
            >
              {tool.detail}
            </div>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

// ---------------------------------------------------------------------------
// Standards
// ---------------------------------------------------------------------------

/**
 * The interoperability standards the server implements, as a trust row.
 * Each one links to the page that shows it in use.
 */
const STANDARDS = [
  {
    name: "HL7 FHIR R4 and R5",
    role: "resources and REST API",
    href: "/docs/api/rest_api/fhir/intro",
  },
  {
    name: "SMART on FHIR",
    role: "app launch and scopes",
    href: "/docs/auth/authentication/smart_on_fhir",
  },
  {
    name: "OAuth 2.0",
    role: "tokens and clients",
    href: "/docs/category/oauth-grant-types",
  },
  {
    name: "OpenID Connect",
    role: "sign-in and federation",
    href: "/docs/auth/authentication/federated_login",
  },
  {
    name: "Model Context Protocol",
    role: "AI agents",
    href: "/docs/api/rest_api/model_context_protocol/endpoint",
  },
  {
    name: "SQL on FHIR",
    role: "analytics views",
    href: "/docs/guides/sql_on_fhir",
  },
  { name: "HL7v2", role: "interface feeds", href: "/docs/guides/hl7v2" },
  {
    name: "FHIRPath",
    role: "policies and views",
    href: "/docs/auth/authorization/access_control",
  },
];

/** The grid's last row: what the platform is built on, one link per cell. */
function StandardsRow() {
  return (
    <div className="grid min-w-0 overflow-hidden rounded-2xl border border-slate-200 bg-white sm:col-span-2 lg:col-span-4 lg:grid-cols-[minmax(0,1fr)_minmax(0,3fr)]">
      <div className="border-b border-slate-200 p-6 lg:border-b-0 lg:border-r">
        <p className="m-0 text-[0.8125rem] font-semibold uppercase tracking-[0.16em] text-slate-500">
          Open standards
        </p>
        <p className="m-0 mt-2 text-[0.9375rem] leading-relaxed text-slate-600">
          Built on the standards your stack already speaks, so what you
          integrate today keeps working with the next vendor.
        </p>
      </div>
      {/* Hairlines between the cells: a 1px gap over a slate background. */}
      <ul className="m-0 grid list-none grid-cols-2 gap-px bg-slate-200 p-0 sm:grid-cols-4">
        {STANDARDS.map((standard) => (
          <li key={standard.name} className="bg-white">
            <Link
              to={standard.href}
              className="group/standard flex h-full flex-col px-4 py-5 no-underline transition-colors hover:bg-brand-50/60 hover:no-underline"
            >
              <span className="flex items-center gap-1.5 text-[0.9375rem] font-semibold tracking-tight text-ink-950 group-hover/standard:text-brand-900">
                {standard.name}
                <Icon
                  name="arrowRight"
                  className="h-3.5 w-3.5 shrink-0 text-slate-300 transition-colors group-hover/standard:text-brand-700"
                />
              </span>
              <span className="mt-1 text-[0.8125rem] text-slate-500">
                {standard.role}
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </div>
  );
}

// ---------------------------------------------------------------------------
// The grid
// ---------------------------------------------------------------------------

function Tile({ product }: Readonly<{ product: Product }>) {
  return (
    <Link
      to={product.href}
      className={clsx(
        styles.tile,
        "group flex h-full min-w-0 flex-col rounded-2xl border border-slate-200 bg-white no-underline hover:no-underline",
        product.className,
      )}
    >
      <div className="p-6">
        <div className="flex items-center gap-3">
          <IconTile name={product.icon} size="sm" />
          <h3 className="m-0 text-[1.125rem] font-semibold tracking-tight text-ink-950">
            {product.title}
          </h3>
          <Icon
            name="arrowRight"
            className="ml-auto h-4 w-4 shrink-0 text-slate-300 transition-colors group-hover:text-brand-700"
          />
        </div>
        <p className="m-0 mt-3 text-[0.9375rem] leading-relaxed text-slate-600">
          {product.body}
        </p>
      </div>
      <div className="flex flex-1 flex-col justify-end px-6 pb-6">
        {product.art}
      </div>
    </Link>
  );
}

export default function ProductGrid() {
  // Four columns, in the order a buyer asks about them: the data API (wide),
  // getting data out for analytics, keeping customers apart; then their own
  // logic beside the data (wide), terminology, tooling; then the standards row
  // across all four.
  const products: Product[] = [
    {
      id: "api",
      icon: "database",
      title: "FHIR R4 and R5 API",
      body: "Every R4 or R5 resource type, one version per project, with create, read, update, patch, delete, history, transactions and batches. Search supports modifiers, chains, _include, _revinclude and Patient/$everything.",
      href: "/docs/api/rest_api/fhir/intro",
      art: <ApiArt />,
      className: "sm:col-span-2",
    },
    {
      id: "sql",
      icon: "table",
      title: "SQL on FHIR",
      body: "ViewDefinitions flatten resources into CSV, JSON or NDJSON on demand. Point a BI tool at clinical data without building an ETL pipeline.",
      href: "/docs/guides/sql_on_fhir",
      art: <SqlArt />,
    },
    {
      id: "tenancy",
      icon: "layers",
      title: "Multi-tenant",
      body: "Tenants and projects are enforced at the storage and search layers, so one deployment serves every customer, environment or business unit.",
      href: "/docs/core_concepts/platform_architecture",
      art: <TenantArt />,
    },
    {
      id: "ops",
      icon: "code",
      title: "Custom operations",
      body: "Your own FHIR operations as sandboxed TypeScript in an embedded Deno runtime, stored and versioned as OperationDefinition resources. No fork required.",
      href: "/docs/reference/fhir/model/resources/OperationDefinition",
      art: <OpsArt />,
      className: "sm:col-span-2",
    },
    {
      id: "terminology",
      icon: "clipboard",
      title: "Terminology",
      body: "CodeSystems and ValueSets are resources like any other, with $expand and $validate-code for the codes your apps and policies depend on.",
      href: "/docs/category/terminology",
      art: <TerminologyArt />,
    },
    {
      id: "tooling",
      icon: "server",
      title: "Console, CLI and SDKs",
      body: "An admin console for tenants, users and policies, a CLI for scripting and CI, and SDKs for TypeScript, Rust and React.",
      href: "/docs/guides/admin_app",
      art: <ToolingArt />,
    },
  ];

  return (
    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
      {products.map((product) => (
        <Tile key={product.id} product={product} />
      ))}
      <StandardsRow />
    </div>
  );
}

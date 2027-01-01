import { themes as prismThemes } from "prism-react-renderer";
import type { Config } from "@docusaurus/types";
import type * as Preset from "@docusaurus/preset-classic";
import tailwind from "@tailwindcss/postcss";
import autoprefixer from "autoprefixer";
import blogSections from "./plugins/blog-sections";
import homepageFacts from "./plugins/homepage-facts";

// This runs in Node.js - Don't use client-side code here (browser APIs, JSX...)

const config: Config = {
  title: "Haste Health",
  tagline: "The open-source FHIR server for AI-native health apps",
  favicon: "/img/favicon.ico",
  trailingSlash: false,

  headTags: [
    {
      tagName: "meta",
      attributes: {
        name: "algolia-site-verification",
        content: "2EFDB046F281A382",
      },
    },
    // Site-wide Organization structured data (schema.org). Individual pages
    // should NOT repeat this block; the generated FHIR reference pages carry
    // their own per-resource structured data (scripts/generate/fhir.mjs).
    {
      tagName: "script",
      attributes: { type: "application/ld+json" },
      innerHTML: JSON.stringify({
        "@context": "https://schema.org",
        "@type": "Organization",
        name: "Haste Health",
        url: "https://haste.health",
        logo: "https://haste.health/img/logo.svg",
        description:
          "Haste Health is an open-source, self-hosted FHIR R4 and R5 server and clinical data repository that normalizes Epic, Oracle Health, HL7v2, and any FHIR API into one API for apps and AI agents.",
        sameAs: ["https://github.com/hastehealth/hastehealth"],
      }),
    },
  ],

  onBrokenLinks: "throw",

  clientModules: ["./src/clientModules/navbarDropdowns.ts"],

  // Future flags, see https://docusaurus.io/docs/api/docusaurus-config#future
  future: {
    v4: true, // Improve compatibility with the upcoming Docusaurus v4
    // Disabled: the eager Git VCS strategy (enabled by v4's faster defaults)
    // throws a hard error when the site isn't built inside a Git worktree
    // (e.g. a Docker image that only copies the frontend/ subtree, with no .git).
    experimental_vcs: false,
  },

  // Set the production url of your site here
  url: "https://haste.health",
  // Set the /<baseUrl>/ pathname under which your site is served
  // For GitHub pages deployment, it is often '/<projectName>/'
  baseUrl: "/",

  // GitHub pages deployment config.
  // If you aren't using GitHub pages, you don't need these.
  organizationName: "hastehealth", // Usually your GitHub org/user name.
  projectName: "hastehealth", // Usually your repo name.

  // Even if you don't use internationalization, you can use this field to set
  // useful metadata like html lang. For example, if your site is Chinese, you
  // may want to replace "en" with "zh-Hans".
  i18n: {
    defaultLocale: "en",
    locales: ["en"],
  },

  markdown: {
    mermaid: true,
  },
  themes: ["@docusaurus/theme-mermaid"],

  plugins: [
    function myPlugin(context, options) {
      return {
        name: "docusaurus-tailwindcss",
        configurePostCss(postcssOptions) {
          // Appends TailwindCSS and AutoPrefixer.

          postcssOptions.plugins.push(tailwind, autoprefixer);
          return postcssOptions;
        },
      };
    },
    // Conformance and MCP totals for the homepage, read from the generated
    // reports at build time.
    homepageFacts,
    blogSections,
  ],

  presets: [
    [
      "@docusaurus/preset-classic",
      {
        sitemap: {
          lastmod: "date",
          changefreq: "weekly",
          priority: 0.5,
          filename: "sitemap.xml",
        },
        docs: {
          sidebarPath: "./sidebars.ts",
          editUrl:
            "https://github.com/hastehealth/hastehealth/tree/main/frontend/packages/website/",
        },
        gtag: {
          trackingID: "G-HH00J38YZ5",
        },
        blog: {
          authorsBasePath: "team",
          blogDescription:
            "Engineering writing and monthly feature updates from the team building Haste Health.",
          blogSidebarTitle: "All posts",
          blogSidebarCount: "ALL",
          // The index lists every post under its section
          // (src/theme/BlogListPage), so it is one page.
          postsPerPage: "ALL",

          showReadingTime: true,
          feedOptions: {
            type: ["rss", "atom"],
            xslt: true,
          },
          // Useful options to enforce blogging best practices
          onInlineTags: "warn",
          onInlineAuthors: "warn",
          onUntruncatedBlogPosts: "warn",
        },
        theme: {
          customCss: "./src/css/custom.css",
        },
      } satisfies Preset.Options,
    ],
  ],

  themeConfig: {
    // Default social card (og:image / twitter:image), 1200x630, for any page
    // that doesn't set its own `image` in Layout/frontmatter.
    //
    // Generated, not hand-made: `pnpm generate social-card` builds
    // static/img/social-card.svg and rasterizes it. Its headline has to match
    // the homepage H1 in src/pages/index.tsx, and its proof figures come from
    // the same conformance report the site renders. Edit
    // scripts/generate/social-card.mjs and regenerate; a PNG edited by hand is
    // overwritten and will drift from the site's copy again.
    image: "img/social-card.png",
    // Global <meta> tags injected on every page. Per-page title/description
    // (set via Layout props or frontmatter) always take precedence over
    // these defaults, but keywords/robots/twitter card have no per-page
    // equivalent in Docusaurus, so they're set once here.
    metadata: [
      {
        name: "keywords",
        content:
          "FHIR server, open source FHIR server, FHIR clinical data repository, FHIR CDR, HL7 FHIR R4 API, HL7 FHIR R5 API, HL7v2 to FHIR, SMART on FHIR, OAuth2 provider, healthcare interoperability, MCP AI agents, self-hosted FHIR server, Medplum alternative, Aidbox alternative, headless EHR",
      },
      { name: "robots", content: "index, follow" },
      { name: "twitter:card", content: "summary_large_image" },
      { property: "og:site_name", content: "Haste Health" },
      { property: "og:type", content: "website" },
    ],
    colorMode: {
      defaultMode: "light",
      disableSwitch: true,
      respectPrefersColorScheme: false,
    },
    navbar: {
      // title: "haste.health",
      logo: {
        alt: "haste.health",
        src: "img/logo_text.svg",
        style: {
          width: "128px",
        },
      },
      // Buyer-first: what the platform does, proof it works (Conformance),
      // then Docs; everything else sits under Resources. One primary CTA.
      items: [
        {
          type: "dropdown",
          label: "Platform",
          position: "left",
          items: [
            { label: "Overview", to: "/docs/overview/what_is_haste_health" },
            {
              label: "Architecture",
              to: "/docs/core_concepts/platform_architecture",
            },
            {
              label: "AI agents & MCP",
              to: "/docs/api/rest_api/model_context_protocol/endpoint",
            },
            { label: "SQL on FHIR analytics", to: "/docs/guides/sql_on_fhir" },
            {
              label: "Identity & access control",
              to: "/docs/core_concepts/identity_access_control",
            },
          ],
        },
        {
          to: "/docs/reference/conformance/overview",
          label: "Conformance",
          position: "left",
          activeBaseRegex: "^/docs/reference/conformance/",
        },
        {
          to: "/docs/getting_started/quick_start",
          label: "Docs",
          position: "left",
          // Every other /docs page, not the reference sections under Resources.
          activeBaseRegex: "^/docs/(?!reference/(fhir|conformance)/)",
        },
        {
          to: "/pricing",
          label: "Pricing",
          position: "left",
        },
        {
          type: "dropdown",
          label: "Resources",
          position: "left",
          items: [
            {
              label: "FHIR R4 reference",
              to: "/docs/reference/fhir/model/resources/",
            },
            {
              label: "FHIR R5 reference",
              to: "/docs/reference/fhir/r5/model/resources/",
            },
            { label: "REST API", to: "/docs/api/rest_api/fhir/intro" },
            { label: "SDKs", to: "/docs/category/sdks" },
            { label: "Blog", to: "/blog" },
            { label: "Contact", to: "/contact" },
          ],
        },
        {
          type: "search",
          position: "right",
        },
        {
          href: "https://github.com/hastehealth/hastehealth",
          "aria-label": "GitHub repository",
          className: "header-github-link",
          position: "right",
        },
        {
          to: "https://api.haste.health/auth/login",
          label: "Log in",
          position: "right",
        },
        {
          to: "https://calendly.com/rp-haste/book-a-demo",
          label: "Book a demo",
          position: "right",
          className: "navbar-button navbar-button--secondary",
        },
        {
          to: "https://api.haste.health/auth/signup",
          label: "Start for free",
          position: "right",
          className: "navbar-button navbar-button--primary",
        },
      ],
    },
    footer: {
      style: "dark",
      links: [
        {
          title: "Docs",
          items: [
            {
              label: "Getting Started",
              to: "/docs/getting_started/quick_start",
            },
            {
              label: "Core Concepts",
              to: "/docs/core_concepts/platform_architecture",
            },
            {
              label: "API Reference",
              to: "/docs/api/rest_api/fhir/intro",
            },
          ],
        },
        {
          title: "Community",
          items: [
            {
              label: "Pricing",
              to: "/pricing",
            },
            {
              label: "Contact",
              to: "/contact",
            },
            {
              label: "Report an Issue",
              href: "https://github.com/hastehealth/hastehealth/issues",
            },
            {
              label: "Request a Feature",
              href: "/docs/rfc/how_to_submit",
            },
            // {
            //   label: "Stack Overflow",
            //   href: "https://stackoverflow.com/questions/tagged/docusaurus",
            // },
            // {
            //   label: "Discord",
            //   href: "https://discordapp.com/invite/docusaurus",
            // },
            // {
            //   label: "X",
            //   href: "https://x.com/docusaurus",
            // },
          ],
        },
        {
          title: "More",
          items: [
            {
              label: "Blog",
              to: "/blog",
            },
            {
              label: "GitHub",
              href: "https://github.com/hastehealth/hastehealth",
            },
          ],
        },
      ],

      copyright: `Copyright © ${new Date().getFullYear()} Haste Health, Inc.`,
    },
    prism: {
      theme: prismThemes.github,
      darkTheme: prismThemes.dracula,
    },
    // Diagrams in the docs take the site's palette (src/css/custom.css)
    // instead of Mermaid's default lilac. Mermaid derives its shades from
    // these, and only understands hex.
    mermaid: {
      theme: { light: "base", dark: "base" },
      options: {
        themeVariables: {
          fontFamily: "system-ui, -apple-system, 'Segoe UI', sans-serif",
          primaryColor: "#f0fdfa", // brand-50
          primaryBorderColor: "#00786f", // brand-800
          primaryTextColor: "#011315", // ink-950
          lineColor: "#62748e", // slate-500
          secondaryColor: "#f8fafc", // slate-50
          tertiaryColor: "#ffffff",
          edgeLabelBackground: "#ffffff",
          noteBkgColor: "#f8fafc",
          noteBorderColor: "#cad5e2", // slate-300
          noteTextColor: "#314158", // slate-700
        },
      },
    },
    algolia: {
      // The application ID provided by Algolia
      appId: "9M3PZB2S4M",

      // Public API key: it is safe to commit it
      apiKey: "06ecebc0265bb31186be933a6c982863",

      indexName: "Haste Health",

      // Optional: see doc section below
      contextualSearch: true,

      // Optional: Specify domains where the navigation should occur through window.location instead on history.push. Useful when our Algolia config crawls multiple documentation sites and we want to navigate with window.location.href to them.
      externalUrlRegex: "external\\.com|domain\\.com",

      // // Optional: Replace parts of the item URLs from Algolia. Useful when using the same search index for multiple deployments using a different baseUrl. You can use regexp or string in the `from` param. For example: localhost:3000 vs myCompany.com/docs
      // replaceSearchResultPathname: {
      //   from: "/docs/", // or as RegExp: /\/docs\//
      //   to: "/",
      // },

      // Optional: Algolia search parameters
      searchParameters: {},

      // Optional: path for search page that enabled by default (`false` to disable it)
      searchPagePath: "search",

      // Optional: whether the insights feature is enabled or not on Docsearch (`false` by default)
      insights: false,

      // Optional: whether you want to use the new Ask AI feature (undefined by default)
      // askAi: "YOUR_ALGOLIA_ASK_AI_ASSISTANT_ID",

      //... other Algolia params
    },
  } satisfies Preset.ThemeConfig,
};

export default config;

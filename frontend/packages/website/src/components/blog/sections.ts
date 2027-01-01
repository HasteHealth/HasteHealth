/*
 * The sections of the blog. The index page (src/theme/BlogListPage) lists the
 * posts under them and the sidebar beside a post (src/theme/BlogSidebar/Content)
 * groups its links the same way.
 *
 * A post is in the section whose tag its front matter carries, and the build
 * fails on a post in none or in two (plugins/blog-sections.ts). This file is
 * read by that plugin too, in Node.js: no client-side code here.
 */

export type Section = {
  /** Also the section's anchor on the index: /blog#feature-updates. */
  id: string;
  /** The tag (a key of blog/tags.yml) that puts a post in the section. */
  tag: string;
  title: string;
  description: string;
  /** List the posts under the year they are dated, a row each. */
  byYear?: boolean;
  /** What a post is called in a list under the section's heading. */
  label?: (title: string) => string;
  /** What such a list says of a post, given its description. */
  summary?: (description: string) => string;
};

export const SECTIONS: readonly Section[] = [
  {
    id: "engineering",
    tag: "engineering",
    title: "Engineering",
    description:
      "How Haste Health is built: design decisions, benchmarks and what we learned along the way.",
  },
  {
    id: "feature-updates",
    tag: "feature-update",
    title: "Feature updates",
    description:
      "What shipped each month, with links to the pull requests behind it.",
    byYear: true,
    // "December 2026 Feature Updates" is "December 2026" under this heading,
    // and its description opens by saying again which month it covers:
    // "December 2026 feature updates - FHIR R5 beside R4, ...".
    label: (title) => title.replace(/ feature updates$/i, ""),
    summary: (description) => {
      const rest = description.replace(/^[^-]*feature updates[^-]* - /i, "");
      return rest.charAt(0).toUpperCase() + rest.slice(1);
    },
  },
  {
    id: "announcements",
    tag: "announcement",
    title: "Announcements",
    description: "News from the team.",
  },
];

/** The id of the one section a post with these tags is in. */
export function sectionOf(tags: readonly string[]): string {
  const found = SECTIONS.filter((section) => tags.includes(section.tag));
  if (found.length === 1) return found[0].id;
  const wanted = SECTIONS.map((section) => section.tag).join(", ");
  throw new Error(
    found.length === 0
      ? `has none of the tags that put a post in a section of the blog (${wanted})`
      : `is in ${found.length} sections of the blog (${found.map((section) => section.tag).join(", ")}): keep one of those tags`,
  );
}

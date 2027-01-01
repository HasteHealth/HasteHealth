import { usePluginData } from "@docusaurus/useGlobalData";
import type { BlogSections } from "@site/plugins/blog-sections";

/**
 * The id of each post's section (./sections.ts), by the post's permalink.
 * Worked out at build time by plugins/blog-sections.ts from the posts' tags.
 */
export function useBlogSections(): BlogSections {
  return usePluginData("blog-sections") as BlogSections;
}

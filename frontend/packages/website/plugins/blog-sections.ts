import type { Plugin } from "@docusaurus/types";

import { sectionOf } from "../src/components/blog/sections";

// This runs in Node.js - Don't use client-side code here (browser APIs, JSX...)

/**
 * Which section of the blog each post is in, by the post's permalink.
 *
 * The blog's sidebar is given a post's title, link and date and nothing else,
 * so it cannot tell a feature update from an article. This publishes the one
 * thing it lacks, and the index page reads the same table, so the two cannot
 * disagree. A post that belongs to no section fails the build here rather
 * than going missing from both.
 */
export type BlogSections = Record<string, string>;

export const PLUGIN_NAME = "blog-sections";

const BLOG_PLUGIN = "docusaurus-plugin-content-blog";

/** What this reads of the blog plugin's content. */
type BlogContent = {
  blogPosts: {
    metadata: {
      /** The post's file, as `@site/blog/...`. */
      source: string;
      permalink: string;
      frontMatter: { tags?: (string | { label: string })[] };
    };
  }[];
};

export default function blogSectionsPlugin(): Plugin<void> {
  return {
    name: PLUGIN_NAME,
    allContentLoaded({ allContent, actions }) {
      const blog = allContent[BLOG_PLUGIN]?.default as BlogContent | undefined;
      if (!blog) throw new Error(`${PLUGIN_NAME}: the site has no blog`);

      const sections: BlogSections = {};
      for (const { metadata } of blog.blogPosts) {
        // A tag written out in the post itself is an object; one from
        // blog/tags.yml, as a section's is, is its key.
        const tags = (metadata.frontMatter.tags ?? []).filter(
          (tag): tag is string => typeof tag === "string",
        );
        try {
          sections[metadata.permalink] = sectionOf(tags);
        } catch (error) {
          throw new Error(`${metadata.source} ${(error as Error).message}`);
        }
      }
      actions.setGlobalData(sections);
    },
  };
}

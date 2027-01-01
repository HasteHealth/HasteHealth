import React, { memo, type ReactNode } from "react";
import clsx from "clsx";
import type { Props } from "@theme/BlogSidebar/Content";
import Heading from "@theme/Heading";

import { SECTIONS } from "@site/src/components/blog/sections";
import { useBlogSections } from "@site/src/components/blog/useBlogSections";

import styles from "./styles.module.css";

/**
 * The sidebar's links under the blog's sections, in place of one list of
 * every post (or the stock grouping by year). A section with no post to show
 * is left out.
 */
function BlogSidebarContent({
  items,
  yearGroupHeadingClassName,
  ListComponent,
}: Props): ReactNode {
  const sectionOf = useBlogSections();

  return (
    <>
      {SECTIONS.map((section) => {
        const own = items.filter(
          (item) => sectionOf[item.permalink] === section.id,
        );
        if (own.length === 0) return null;
        const { label } = section;
        return (
          <div role="group" key={section.id}>
            <Heading
              as="h3"
              className={clsx(yearGroupHeadingClassName, styles.section)}
            >
              {section.title}
            </Heading>
            <ListComponent
              items={
                label
                  ? own.map((item) => ({ ...item, title: label(item.title) }))
                  : own
              }
            />
          </div>
        );
      })}
    </>
  );
}

export default memo(BlogSidebarContent);

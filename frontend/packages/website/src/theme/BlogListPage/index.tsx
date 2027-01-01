import React, { type ReactNode } from "react";
import clsx from "clsx";
import Link from "@docusaurus/Link";
import useDocusaurusContext from "@docusaurus/useDocusaurusContext";
import type { Props } from "@theme/BlogListPage";
import BlogListPageStructuredData from "@theme/BlogListPage/StructuredData";
import Heading from "@theme/Heading";
import Layout from "@theme/Layout";
import SearchMetadata from "@theme/SearchMetadata";

import { SECTIONS, type Section } from "@site/src/components/blog/sections";
import { useBlogSections } from "@site/src/components/blog/useBlogSections";
import { Icon } from "@site/src/components/site/icons";
import site from "@site/src/components/site/styles.module.css";
import { Container, PageHero } from "@site/src/components/site/ui";

/*
 * The blog's index: every post, under the section it belongs to
 * (src/components/blog/sections.ts), in place of the stock page, which runs
 * the posts themselves one after another in full. It needs every post, so the
 * blog is not paginated (`postsPerPage` in docusaurus.config.ts).
 */

type Post = Props["items"][number]["content"]["metadata"];

/** An article: a card with what the post is about and how long it is. */
function PostCard({ post }: Readonly<{ post: Post }>) {
  const { i18n } = useDocusaurusContext();
  // As a post's own page writes its date.
  const dateFormat = new Intl.DateTimeFormat(i18n.currentLocale, {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });

  return (
    <Link
      to={post.permalink}
      className={clsx(
        site.card,
        "block rounded-2xl border border-slate-200 bg-white p-6 no-underline hover:no-underline md:p-7",
      )}
    >
      <p className="m-0 text-[0.9375rem] text-slate-500">
        <time dateTime={post.date}>
          {dateFormat.format(new Date(post.date))}
        </time>
        {post.readingTime === undefined
          ? null
          : ` · ${Math.ceil(post.readingTime)} min read`}
      </p>
      <h3 className="mt-2 text-xl font-semibold leading-snug tracking-tight text-ink-950 text-balance md:text-2xl">
        {post.title}
      </h3>
      <p className="mt-2 text-base leading-relaxed text-slate-600">
        {post.description}
      </p>
      <span className="mt-4 inline-flex items-center gap-1.5 text-base font-semibold text-brand-800">
        Read the post
        <Icon name="arrowRight" className={clsx("h-4 w-4", site.arrow)} />
      </span>
    </Link>
  );
}

/** The posts of one year of a section that lists by year, a row each. */
function Year({
  year,
  posts,
  section,
}: Readonly<{ year: number; posts: Post[]; section: Section }>) {
  const { label = (title) => title, summary = (description) => description } =
    section;

  return (
    <div>
      <h3 className="m-0 text-[0.8125rem] font-semibold uppercase tracking-[0.16em] text-slate-500">
        {year}
      </h3>
      <ul className="m-0 mt-3 list-none divide-y divide-slate-200 border-y border-slate-200 p-0">
        {posts.map((post) => (
          <li key={post.permalink}>
            <Link
              to={post.permalink}
              className="group grid items-baseline gap-x-6 gap-y-1 py-4 no-underline hover:no-underline sm:grid-cols-[9.5rem_minmax(0,1fr)_auto]"
            >
              <span className="text-base font-semibold text-ink-950 transition-colors group-hover:text-brand-800">
                {label(post.title)}
              </span>
              <span className="line-clamp-2 text-[0.9375rem] leading-relaxed text-slate-600">
                {summary(post.description)}
              </span>
              <Icon
                name="arrowRight"
                className={clsx(
                  "hidden h-4 w-4 self-center text-slate-400 transition-colors group-hover:text-brand-800 sm:block",
                  site.arrow,
                )}
              />
            </Link>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** The posts newest first, as they came, under the year each is dated. */
function byYear(posts: Post[]): [number, Post[]][] {
  const years = new Map<number, Post[]>();
  for (const post of posts) {
    const year = new Date(post.date).getUTCFullYear();
    years.set(year, [...(years.get(year) ?? []), post]);
  }
  return [...years];
}

function SectionBlock({
  section,
  posts,
}: Readonly<{ section: Section; posts: Post[] }>) {
  return (
    <section
      aria-labelledby={section.id}
      className="border-t border-slate-200 py-10 first:border-t-0 first:pt-0 md:py-14"
    >
      <div className="grid gap-x-12 gap-y-6 lg:grid-cols-[17rem_minmax(0,1fr)]">
        <div className="lg:sticky lg:top-24 lg:self-start">
          <Heading
            as="h2"
            id={section.id}
            className="m-0 text-2xl font-semibold tracking-tight text-ink-950 md:text-[1.75rem]"
          >
            {section.title}
          </Heading>
          <p className="m-0 mt-2 text-base leading-relaxed text-slate-600">
            {section.description}
          </p>
        </div>
        <div className="space-y-8">
          {section.byYear ? (
            byYear(posts).map(([year, ofYear]) => (
              <Year key={year} year={year} posts={ofYear} section={section} />
            ))
          ) : (
            <div className="space-y-4">
              {posts.map((post) => (
                <PostCard key={post.permalink} post={post} />
              ))}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}

export default function BlogListPage(props: Props): ReactNode {
  const { metadata, items } = props;
  const sectionOf = useBlogSections();
  const posts = items.map((item) => item.content.metadata);

  return (
    <Layout
      wrapperClassName="bg-white"
      title={metadata.blogTitle}
      description={metadata.blogDescription}
    >
      <SearchMetadata tag="blog_posts_list" />
      <BlogListPageStructuredData {...props} />
      <main id="tw-scope" className="text-ink-950">
        <PageHero title={metadata.blogTitle}>
          {metadata.blogDescription}
        </PageHero>
        <Container className="pb-8 md:pb-12">
          <div className="mx-auto max-w-[66rem]">
            {SECTIONS.map((section) => {
              const own = posts.filter(
                (post) => sectionOf[post.permalink] === section.id,
              );
              return own.length === 0 ? null : (
                <SectionBlock key={section.id} section={section} posts={own} />
              );
            })}
          </div>
        </Container>
      </main>
    </Layout>
  );
}

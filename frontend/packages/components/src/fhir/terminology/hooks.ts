/** What the terminology editors load and ask of a server while a resource is edited. */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { messageOf } from "./server";
import type { TerminologyServer } from "./server";
import type { CodeSystem, ValueSet } from "./types";
import { type ExpansionRow, PROBES, expansionRows, probed } from "./valueSet";

/** What a server expanded a value set to. */
export interface Expansion {
  /** The codes of the latest answer; kept while a newer one is on its way. */
  rows: readonly ExpansionRow[];
  /** Why the server did not expand it. */
  error?: string;
  /** An expansion is under way, or waiting for typing to pause. */
  running: boolean;
  /** Nothing has been expanded yet. */
  empty: boolean;
}

const NOTHING: Expansion = { rows: [], running: false, empty: true };

/**
 * Expands `draft` whenever it changes, once typing has paused for `delay`
 * milliseconds. An answer for an older draft is dropped.
 */
export function useExpansion(
  draft: ValueSet | undefined,
  expand: TerminologyServer["expand"],
  delay = 600,
): Expansion {
  const [state, setState] = useState<Expansion>(NOTHING);
  const latest = useRef(0);
  const call = useRef(expand);
  call.current = expand;
  // The same rules are the same request, whichever object holds them.
  const body = useMemo(() => (draft ? JSON.stringify(draft) : ""), [draft]);
  const enabled = expand !== undefined && draft?.compose !== undefined;

  useEffect(() => {
    if (!enabled) {
      // An answer still on its way is of rules that are no longer there.
      latest.current++;
      setState(NOTHING);
      return undefined;
    }
    const run = ++latest.current;
    setState((current) => ({ ...current, running: true }));
    const timer = setTimeout(() => {
      call
        .current?.(JSON.parse(body) as ValueSet)
        .then((expanded) => {
          if (run !== latest.current) return;
          setState({
            rows: expansionRows(expanded.expansion?.contains),
            running: false,
            empty: false,
          });
        })
        .catch((error: unknown) => {
          if (run !== latest.current) return;
          setState({
            rows: [],
            error: messageOf(error),
            running: false,
            empty: false,
          });
        });
    }, delay);
    return () => clearTimeout(timer);
  }, [body, enabled, delay]);

  return state;
}

/** What a server's expansion applies; unknown until it has been asked. */
export interface Support {
  filters?: boolean;
  exclusions?: boolean;
  /** A rule with a code system and value sets selects what is in both. */
  intersections?: boolean;
}

/**
 * Asks the server, once, whether its expansion applies filters, exclusions and
 * rules that name both a code system and value sets, so that the preview can
 * say when it shows more than the rules select.
 */
export function useSupport(expand: TerminologyServer["expand"]): Support {
  const [support, setSupport] = useState<Support>({});
  // Asked once for as long as there is a server, whatever function asks it.
  const call = useRef(expand);
  call.current = expand;
  const available = expand !== undefined;
  useEffect(() => {
    const ask = call.current;
    if (!ask) return undefined;
    let current = true;
    for (const probe of ["filters", "exclusions", "intersections"] as const) {
      ask(PROBES[probe])
        .then((expanded) => {
          const rows = expansionRows(expanded.expansion?.contains);
          if (current && rows.length > 0) {
            setSupport((known) => ({
              ...known,
              [probe]: probed(probe, rows),
            }));
          }
        })
        // A server that refuses the question has not answered it.
        .catch(() => undefined);
    }
    return () => {
      current = false;
    };
  }, [available]);
  return support;
}

/** A code system a rule names, as far as the project holds it. */
export type Held =
  | { state: "loading" }
  | { state: "missing" }
  | { state: "found"; codeSystem: CodeSystem };

/**
 * The code systems at `urls`, loaded as they are named, once typing has paused
 * for `delay` milliseconds: a URL being typed is not asked for letter by letter.
 */
export function useCodeSystems(
  urls: readonly string[],
  resolve: TerminologyServer["codeSystem"],
  delay = 400,
): ReadonlyMap<string, Held> {
  const [held, setHeld] = useState<ReadonlyMap<string, Held>>(new Map());
  const asked = useRef(new Set<string>());
  const key = urls.join("\n");
  useEffect(() => {
    if (!resolve) return undefined;
    const timer = setTimeout(() => {
      for (const url of key === "" ? [] : key.split("\n")) {
        if (asked.current.has(url)) continue;
        asked.current.add(url);
        const settle = (value: Held) =>
          setHeld((current) => new Map(current).set(url, value));
        settle({ state: "loading" });
        resolve(url)
          .then((codeSystem) =>
            settle(
              codeSystem
                ? { state: "found", codeSystem }
                : { state: "missing" },
            ),
          )
          .catch(() => settle({ state: "missing" }));
      }
    }, delay);
    return () => clearTimeout(timer);
  }, [key, resolve, delay]);
  return held;
}

/** The rows of a long list that are in view, for a list of rows of one height. */
export interface Window {
  /** Goes on the element that scrolls. */
  ref: React.RefObject<HTMLDivElement | null>;
  onScroll: () => void;
  /** The first row to draw, and the one after the last. */
  start: number;
  end: number;
  /** The height of the rows not drawn, before and after those that are. */
  before: number;
  after: number;
  /** Scrolls the row at `index` into view. */
  show: (index: number) => void;
}

/** How many rows beyond the ones in view are drawn, so scrolling shows no gap. */
const OVERSCAN = 12;

export function useWindow(
  count: number,
  rowHeight: number,
  /** The height of what is above the rows inside the scrolling element. */
  offset = 0,
): Window {
  const ref = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ top: 0, height: 800 });
  const measure = useCallback(() => {
    const element = ref.current;
    if (!element) return;
    setView((current) =>
      current.top === element.scrollTop &&
      current.height === element.clientHeight
        ? current
        : { top: element.scrollTop, height: element.clientHeight },
    );
  }, []);
  useEffect(measure, [measure, count]);
  // Its height follows the window's and what is above it.
  useEffect(() => {
    const element = ref.current;
    if (!element) return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [measure]);

  const start = Math.max(
    0,
    Math.floor((view.top - offset) / rowHeight) - OVERSCAN,
  );
  const end = Math.min(
    count,
    Math.ceil((view.top - offset + view.height) / rowHeight) + OVERSCAN,
  );
  const show = useCallback(
    (index: number) => {
      const element = ref.current;
      if (!element) return;
      const top = offset + index * rowHeight;
      if (top < element.scrollTop + offset) element.scrollTop = top - offset;
      else if (top + rowHeight > element.scrollTop + element.clientHeight) {
        element.scrollTop = top + rowHeight - element.clientHeight;
      }
    },
    [offset, rowHeight],
  );
  return {
    ref,
    onScroll: measure,
    start,
    end,
    before: start * rowHeight,
    after: (count - end) * rowHeight,
    show,
  };
}

/**
 * The height from the top of an element to the bottom of the window, less
 * `margin`: what the element can take and still be seen whole, scrolling by
 * itself, whatever the page it is in puts above it. Where the page has been
 * scrolled to does not change it. The first of the pair goes on the element as
 * its `ref`.
 */
export function useRemaining(
  margin: number,
  least = 240,
): [(element: HTMLElement | null) => void, number | undefined] {
  const [element, setElement] = useState<HTMLElement | null>(null);
  const [height, setHeight] = useState<number>();
  useEffect(() => {
    if (!element) return undefined;
    const measure = () => {
      let top = element.getBoundingClientRect().top + window.scrollY;
      for (let parent = element.parentElement; parent; ) {
        top += parent.scrollTop;
        parent = parent.parentElement;
      }
      setHeight(Math.max(least, Math.floor(window.innerHeight - top - margin)));
    };
    // What is above the element moves it, and resizes something that holds it.
    const observer = new ResizeObserver(measure);
    for (let parent = element.parentElement; parent; ) {
      observer.observe(parent);
      parent = parent.parentElement;
    }
    window.addEventListener("resize", measure);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [element, margin, least]);
  return [setElement, height];
}

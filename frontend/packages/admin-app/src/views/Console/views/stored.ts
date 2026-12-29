/**
 * What an editor keeps in this browser beside a resource: the author's own
 * working data (a profile's test data, say), which is not part of the resource.
 */
import { useEffect, useRef, useState } from "react";

/** A resource not yet saved has no id; what is kept for it waits under this key. */
const UNSAVED = "new";

/**
 * How long what was kept for a resource being created is that resource's: its
 * saved self takes it within this long of its editor being left, and so does
 * the same page opened again. After that it is what an abandoned one left
 * behind, and the next resource created does not start with it.
 */
const ADOPT_WITHIN_MS = 2 * 60 * 1000;

interface Stored<T> {
  items: T[];
  at: number;
}

function storageKey(prefix: string, id: string | undefined): string {
  return `${prefix}:${window.location.host}:${id ?? UNSAVED}`;
}

function read<T>(key: string): Stored<T> | undefined {
  try {
    const stored = window.localStorage.getItem(key);
    return stored ? (JSON.parse(stored) as Stored<T>) : undefined;
  } catch {
    return undefined;
  }
}

function write<T>(key: string, items: T[]): void {
  try {
    window.localStorage.setItem(
      key,
      JSON.stringify({ items, at: Date.now() } satisfies Stored<T>),
    );
  } catch {
    // Storage is full or unavailable: the items last while the page does.
  }
}

/**
 * The items kept under `prefix` for the resource `id`, by project, so they are
 * there the next time the resource is opened. A resource saved a moment ago takes
 * what was kept while it was being created.
 */
export function useStoredItems<T>(
  prefix: string,
  id: string | undefined,
): [T[], (items: T[]) => void] {
  const key = storageKey(prefix, id);
  const recent = (stored: Stored<T>) =>
    Date.now() - stored.at < ADOPT_WITHIN_MS;
  const load = (): T[] => {
    const own = read<T>(key);
    if (own && (id !== undefined || recent(own))) return own.items;
    const unsaved = id ? read<T>(storageKey(prefix, undefined)) : undefined;
    if (unsaved && recent(unsaved)) {
      write(key, unsaved.items);
      window.localStorage.removeItem(storageKey(prefix, undefined));
      return unsaved.items;
    }
    return [];
  };
  const [items, setItems] = useState<T[]>(load);
  const latest = useRef(items);
  latest.current = items;
  // Another resource shown in the same panel has its own.
  useEffect(() => {
    setItems(load());
    return () => {
      // A resource being created is saved, or left, now: what was kept for it
      // waits from now, however long ago it was last changed.
      if (id === undefined && latest.current.length > 0) {
        write(key, latest.current);
      }
    };
    // `key` stands for the resource.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  return [
    items,
    (next) => {
      setItems(next);
      write(key, next);
    },
  ];
}

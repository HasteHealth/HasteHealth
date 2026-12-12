import { useSetAtom } from "jotai";
import React from "react";

import { openSearchModalAtom } from "./SearchModal";

function Search() {
  const openSearchModal = useSetAtom(openSearchModalAtom);

  return (
    <>
      <button
        onClick={() => openSearchModal(() => true)}
        className="cursor-pointer flex grow max-w-screen-sm py-2 p-3 border rounded-lg space-x-2 items-center shadow-xs hover:shadow-md focus:outline-hidden"
      >
        <span className="text-left flex-1 text-ink-subtle text-sm">
          Search...
        </span>
        <span className="flex-none text-ink-subtle font-semibold">⌘K</span>
      </button>
      <div>
        <React.Suspense fallback={<div />}></React.Suspense>
      </div>
    </>
  );
}

export default Search;

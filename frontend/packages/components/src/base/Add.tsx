import { PlusIcon } from "@heroicons/react/24/outline";
import React from "react";

export function Add({
  onChange,
  children,
}: Readonly<{ onChange: () => void; children?: React.ReactNode }>) {
  return (
    <button
      type="button"
      className="flex items-center text-xs text-primary cursor-pointer hover:text-primary-hover"
      onClick={() => {
        onChange();
      }}
    >
      <PlusIcon className=" h-4 w-4 mr-1" /> {children || "Add"}
    </button>
  );
}

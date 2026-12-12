import classNames from "classnames";
import React, { DetailedHTMLProps, InputHTMLAttributes } from "react";

interface TagProps
  extends DetailedHTMLProps<
    InputHTMLAttributes<HTMLSpanElement>,
    HTMLSpanElement
  > {
  className?: string;
  children: React.ReactNode;
  color?:
    | "blue"
    | "gray"
    | "red"
    | "green"
    | "yellow"
    | "indigo"
    | "purple"
    | "pink";
}

export function Tag({
  className,
  children,
  color = "blue",
  ...spanProps
}: Readonly<TagProps>) {
  return (
    <span
      {...spanProps}
      className={classNames(
        className,
        "text-nowrap inline-block rounded-sm text-xs font-medium me-2 px-2.5 py-0.5",
        {
          "hover:bg-brand-200 hover:text-brand-900 bg-brand-200 text-brand-800 dark:bg-primary-soft dark:text-brand-200 dark:hover:bg-primary-soft dark:hover:text-brand-100":
            color === "blue",
          "bg-surface-muted ring-1 ring-inset ring-line text-ink-body hover:text-ink hover:ring-line-strong":
            color === "gray",
          "hover:bg-red-200 hover:text-red-900 bg-red-100 text-red-800 dark:bg-red-500/15 dark:text-red-300 dark:hover:bg-red-500/25 dark:hover:text-red-200":
            color === "red",
          "hover:bg-green-200 hover:text-green-900 bg-green-100 text-green-800 dark:bg-green-500/15 dark:text-green-300 dark:hover:bg-green-500/25 dark:hover:text-green-200":
            color === "green",
          "hover:bg-yellow-200 hover:text-yellow-900 bg-yellow-100 text-yellow-800 dark:bg-yellow-500/15 dark:text-yellow-300 dark:hover:bg-yellow-500/25 dark:hover:text-yellow-200":
            color === "yellow",
          "hover:bg-indigo-200 hover:text-indigo-900 bg-indigo-100 text-indigo-800 dark:bg-indigo-500/15 dark:text-indigo-300 dark:hover:bg-indigo-500/25 dark:hover:text-indigo-200":
            color === "indigo",
          "hover:bg-purple-200 hover:text-purple-900 bg-purple-100 text-purple-800 dark:bg-purple-500/15 dark:text-purple-300 dark:hover:bg-purple-500/25 dark:hover:text-purple-200":
            color === "purple",
          "hover:bg-pink-200 hover:text-pink-900 bg-pink-100 text-pink-800 dark:bg-pink-500/15 dark:text-pink-300 dark:hover:bg-pink-500/25 dark:hover:text-pink-200":
            color === "pink",
        },
      )}
    >
      {children}
    </span>
  );
}

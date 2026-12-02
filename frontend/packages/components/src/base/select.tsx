import { Combobox, Transition } from "@headlessui/react";
import { CheckIcon, ChevronUpDownIcon } from "@heroicons/react/20/solid";
import classNames from "classnames";
import React, { Fragment, useState } from "react";

import { DisplayIssues, Label, inputClassNames } from "./containers";

export type Option = { value: string | number; label: string };
export interface SelectProps {
  value?: string | number;
  options: Array<Option>;
  onChange?: (value: Option) => void;
  issue?: string;
  label?: string;
  id?: string;
  ariaLabel?: string;
  open?: boolean;
  required?: boolean;
}

export const Select = ({
  value,
  options,
  label,
  id,
  ariaLabel,
  issue,
  open = false,
  onChange,
  required,
}: SelectProps) => {
  const [query, setQuery] = useState("");

  const filteredOptions =
    query === ""
      ? options
      : options.filter((option) =>
          option.label
            .toLowerCase()
            .replace(/\s+/g, "")
            .includes(query.toLowerCase().replace(/\s+/g, "")),
        );

  return (
    <Combobox
      value={
        value
          ? options.find((o) => o.value === value) || {
              value,
              label: value,
            }
          : undefined
      }
      onChange={onChange}
      nullable
    >
      <div className="relative">
        <div className="flex flex-col grow gap-0.5">
          <Label
            required={required}
            label={label}
            className={classNames(
              "block text-xs font-medium leading-4 text-ink-body",
            )}
          />
          <div className="relative">
            <Combobox.Input
              id={id}
              aria-label={ariaLabel}
              className={classNames(
                "outline-hidden w-full leading-5 focus:ring-0",
                // Not with an issue: the error colour has to win.
                { "text-ink": !issue },
                inputClassNames({
                  hideBorder: false,
                  issues: issue ? [issue] : [],
                }),
              )}
              displayValue={(option: Option) => option && option.label}
              onChange={(event) => setQuery(event.target.value)}
            />
            <Combobox.Button
              aria-label="Open options"
              className={classNames(
                "absolute inset-y-0 right-0 flex cursor-pointer items-center pr-2",
              )}
            >
              <ChevronUpDownIcon
                className="h-5 w-5 text-ink-subtle"
                aria-hidden="true"
              />
            </Combobox.Button>
          </div>
          <DisplayIssues issues={issue ? [issue] : []} />
        </div>
        <Transition
          as={Fragment}
          leave="transition ease-in duration-100"
          leaveFrom="opacity-100"
          leaveTo="opacity-0"
          afterLeave={() => setQuery("")}
        >
          {/* Above sticky table headers (z-10) and console panels (z-20). */}
          <Combobox.Options className="z-30 absolute mt-1 max-h-60 w-full overflow-auto rounded-md bg-surface py-1 text-base shadow-lg ring-1 ring-line focus:outline-hidden sm:text-sm">
            {query.length > 0 && open && (
              <Combobox.Option
                value={{ value: query, label: query }}
                className={({ active }) =>
                  classNames(
                    "relative cursor-default select-none py-2 pl-10 pr-4",
                    {
                      "bg-primary text-on-primary": active,
                      "text-ink": !active,
                    },
                  )
                }
              >
                Create "{query}"
              </Combobox.Option>
            )}
            {filteredOptions.map((option: Option) => (
              <Combobox.Option
                key={option.value}
                className={({ active }) =>
                  classNames(
                    "relative cursor-default select-none py-2 pl-10 pr-4",
                    {
                      "bg-primary text-on-primary": active,
                      "text-ink": !active,
                    },
                  )
                }
                value={option}
              >
                {({ selected, active }) => (
                  <>
                    <span
                      className={classNames("block truncate", {
                        "font-medium": selected,
                        "font-normal": !selected,
                      })}
                    >
                      {option.label}
                    </span>
                    {selected ? (
                      <span
                        className={classNames(
                          "absolute inset-y-0 left-0 flex items-center pl-3",
                          {
                            "text-on-primary": active,
                            "text-primary": !active,
                          },
                        )}
                      >
                        <CheckIcon className="h-5 w-5" aria-hidden="true" />
                      </span>
                    ) : null}
                  </>
                )}
              </Combobox.Option>
            ))}
          </Combobox.Options>
        </Transition>
      </div>
    </Combobox>
  );
};

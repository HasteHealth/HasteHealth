import classNames from "classnames";
import React, { HTMLProps } from "react";

export const inputClassNames = ({
  hideBorder,
  issues,
}: {
  hideBorder: boolean;
  issues: string[];
}) =>
  classNames(
    "min-h-8",
    "flex relative px-2 py-1 group-aria-disabled:bg-surface-muted",
    "placeholder-ink-subtle disabled:bg-surface-muted disabled:text-ink-muted disabled:border-line",
    "focus:outline-hidden focus:border-primary focus:ring-primary block w-full rounded-md sm:text-sm ",
    "invalid:border-error invalid:text-error focus:invalid:border-error focus:invalid:ring-error disabled:shadow-none",
    {
      border: !hideBorder,
      "focus:ring-1": !hideBorder,
      "border-line-strong": issues.length === 0,
      "border-error text-error": issues.length !== 0,
    },
  );

export const DisplayIssues = ({ issues }: { issues: string[] }) => {
  return (
    issues.length !== 0 && (
      <div className="text-sm mt-1 text-error">{issues.join(".\n")}</div>
    )
  );
};

interface LabelProps extends HTMLProps<HTMLLabelElement> {
  label?: string;
  required?: boolean;
}

export const Label = (props: LabelProps) =>
  props.label && (
    <label
      {...props}
      className={classNames(props.className, {
        required: props.required,
      })}
    >
      {props.label}
    </label>
  );

export interface ContainerProps {
  children: React.ReactNode;
  issues?: string[];
  label?: string;
  disabled?: boolean;
  inlineLabel?: boolean;
  hideBorder?: boolean;
  labelProps?: HTMLProps<HTMLLabelElement>;
  required?: boolean;
  inputContainerClass?: string;
}

export const InputContainer = ({
  children,
  issues = [],
  label,
  required,
  inlineLabel = false,
  hideBorder = false,
  disabled = false,
  labelProps,
  inputContainerClass,
}: ContainerProps) => (
  <div
    className={classNames("group grow", {
      "flex flex-row items-center justify-center": inlineLabel,
    })}
    aria-disabled={disabled}
  >
    <Label
      {...labelProps}
      label={label}
      required={required}
      className={classNames(
        {
          "mb-0.5 block text-xs font-medium leading-4 text-ink-body":
            !inlineLabel,
          "mr-2 text-xs font-medium leading-4 text-ink-body": inlineLabel,
        },
        labelProps?.className,
      )}
    />

    <div
      className={classNames(
        inputClassNames({ hideBorder, issues }),
        inputContainerClass,
      )}
    >
      {children}
    </div>
    <DisplayIssues issues={issues} />
  </div>
);

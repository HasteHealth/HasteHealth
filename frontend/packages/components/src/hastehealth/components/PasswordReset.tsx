import React from "react";

import { OperationOutcome } from "@haste-health/fhir-types/r4/types";

import { Container } from "./Container";

export type PasswordResetProps = {
  title?: string;
  header?: string;
  error?: OperationOutcome;
  logo?: string;
  action: string;
  code: string;
};

export const PasswordResetForm = ({
  title = "HasteHealth",
  header = "Password Reset",
  code,
  logo,
  error,
  action,
}: PasswordResetProps) => {
  return (
    <Container logo={logo} title={title}>
      <div>
        {error?.issue?.map((issue) => {
          return (
            <div
              key={issue.diagnostics || issue.code}
              className="text-sm text-error"
            >
              {issue.diagnostics || issue.code}
            </div>
          );
        })}
      </div>
      <h1 className="text-xl font-bold leading-tight tracking-tight text-ink md:text-2xl">
        {header}
      </h1>
      <form className="space-y-4 md:space-y-6" action={action} method="POST">
        <input type="hidden" name="code" id="code" value={code} />
        <div>
          <label
            htmlFor="password"
            className="block mb-2 text-sm font-medium text-ink-body"
          >
            Enter your Password
          </label>
          <input
            type="password"
            name="password"
            id="password"
            placeholder="••••••••"
            className="bg-surface-muted border border-line-strong text-ink sm:text-sm rounded-lg focus:ring-primary focus:border-primary block w-full p-2.5"
            required={true}
          />
        </div>
        <div>
          <label
            htmlFor="passwordConfirm"
            className="block mb-2 text-sm font-medium text-ink-body"
          >
            Confirm your Password
          </label>
          <input
            type="password"
            name="passwordConfirm"
            id="passwordConfirm"
            placeholder="••••••••"
            className="bg-surface-muted border border-line-strong text-ink sm:text-sm rounded-lg focus:ring-primary focus:border-primary block w-full p-2.5"
            required={true}
          />
        </div>
        <button
          type="submit"
          className="w-full text-on-primary bg-primary hover:bg-primary-hover focus:ring-4 focus:outline-hidden focus:ring-primary-ring font-medium rounded-lg text-sm px-5 py-2.5 text-center"
        >
          Continue
        </button>
      </form>
    </Container>
  );
};

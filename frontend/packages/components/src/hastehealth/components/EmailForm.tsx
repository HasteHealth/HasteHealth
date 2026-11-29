import React from "react";

import { Container } from "./Container";

export type EmailFormProps = {
  email?: string;
  title?: string;
  logo?: string;
  header?: string;
  action: string;
  errors?: string[];
};

export const EmailForm = ({
  email,
  errors = [],
  title = "HasteHealth",
  header = "Signup",
  logo,
  action,
}: EmailFormProps) => {
  return (
    <Container logo={logo} title={title}>
      <div>
        {Array.isArray(errors) &&
          errors.map((error) => {
            return (
              <div key={error} className="text-sm text-error">
                {error}
              </div>
            );
          })}
      </div>
      <h1 className="text-xl font-bold leading-tight tracking-tight text-ink md:text-2xl">
        {header}
      </h1>
      <form className="space-y-4 md:space-y-6" action={action} method="POST">
        <div>
          <label
            htmlFor="email"
            className="block mb-2 text-sm font-medium text-ink-body"
          >
            Enter your email
          </label>
          <input
            type="email"
            name="email"
            id="email"
            defaultValue={email}
            className="bg-surface-muted border border-line-strong text-ink sm:text-sm rounded-lg focus:ring-primary focus:border-primary block w-full p-2.5"
            placeholder="name@company.com"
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

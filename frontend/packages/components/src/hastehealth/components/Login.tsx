import React from "react";

import { Container } from "./Container";

export type IdentityProvider = {
  url: string;
  title: string;
  logo?: string;
};

export type LoginProps = {
  email?: string;
  title?: string;
  logo?: string;
  action: string;
  errors?: string[];
  messages?: string[];
  signupURL?: string;
  hidePassword?: boolean;
  forgotPasswordURL?: string;
  federatedProviders?: IdentityProvider[];
};

export const Login = ({
  email,
  title = "HasteHealth",
  federatedProviders,
  errors,
  messages,
  logo,
  action,
  signupURL,
  hidePassword,
  forgotPasswordURL,
}: LoginProps) => (
  <Container logo={logo} title={title}>
    <div>
      {messages?.map((message) => {
        return (
          <div
            key={message}
            className="text-sm text-green-600 dark:text-green-400"
          >
            {message}
          </div>
        );
      })}
    </div>
    <div>
      {errors?.map((error) => {
        return (
          <div key={error} className="text-sm text-error">
            {error}
          </div>
        );
      })}
    </div>
    <h1 className="text-xl font-bold leading-tight tracking-tight text-ink md:text-2xl">
      Sign in to your account
    </h1>
    <form className="space-y-4 md:space-y-6" action={action} method="POST">
      <div>
        <label
          htmlFor="email"
          className="block mb-2 text-sm font-medium text-ink-body"
        >
          Your email
        </label>
        <input
          type="email"
          name="email"
          id="email"
          defaultValue={email ?? ""}
          className="bg-surface-muted border border-line-strong text-ink sm:text-sm rounded-lg focus:ring-primary focus:border-primary block w-full p-2.5"
          placeholder="name@company.com"
          required={true}
        />
      </div>
      {!hidePassword && (
        <div>
          <label
            htmlFor="password"
            className="block mb-2 text-sm font-medium text-ink-body"
          >
            Password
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
      )}
      <div className="flex items-center justify-between">
        <div className="flex items-start">
          <div className="flex items-center h-5">
            <input
              id="remember"
              aria-describedby="remember"
              type="checkbox"
              className="w-4 h-4 border border-line-strong rounded-sm bg-surface-muted focus:ring-3 focus:ring-primary-ring"
              defaultChecked={true}
              required={true}
            />
          </div>
          <div className="ml-3 text-sm">
            <label htmlFor="remember" className="text-ink-muted">
              Remember me
            </label>
          </div>
        </div>
        {forgotPasswordURL && (
          <a
            href={forgotPasswordURL}
            className="text-sm font-medium text-primary hover:underline"
          >
            Forgot password?
          </a>
        )}
      </div>
      <button
        type="submit"
        className="w-full text-on-primary bg-primary hover:bg-primary-hover focus:ring-4 focus:outline-hidden focus:ring-primary-ring font-medium rounded-lg text-sm px-5 py-2.5 text-center"
      >
        Sign in
      </button>
      {signupURL && (
        <p className="text-sm font-light text-ink-muted">
          Don’t have an account yet?{" "}
          <a
            href={signupURL}
            className="font-medium text-primary hover:underline"
          >
            Sign up
          </a>
        </p>
      )}
    </form>
    {federatedProviders && (
      <div className="mt-4 space-y-2">
        {federatedProviders.map((provider) => (
          <a
            key={provider.title}
            href={provider.url}
            className="space-x-2 flex content-center justify-center border border-line-strong bg-surface text-ink-body hover:bg-surface-muted focus:ring-4 focus:outline-hidden focus:ring-line font-medium rounded-lg text-sm px-5 py-2.5 text-center"
          >
            {provider.logo && (
              <div className="flex flex-col justify-center">
                <img alt="logo" src={provider.logo} className="block w-4 h-4" />
              </div>
            )}
            <div>Sign in with {provider.title}</div>
          </a>
        ))}
      </div>
    )}
  </Container>
);

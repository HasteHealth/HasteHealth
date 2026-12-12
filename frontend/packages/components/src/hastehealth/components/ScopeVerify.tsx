import { ExclamationCircleIcon } from "@heroicons/react/20/solid";
import React from "react";

import { Container } from "./Container";

export interface ScopeVerifyProps {
  title?: string;
  logo?: string;

  // Pulled from authorize endpoint where scope post should ultimatley go too.
  authorizeParameters: {
    client_id: string;
    response_type: string;
    state: string;
    code_challenge: string;
    code_challenge_method: string;

    scope?: string;
    redirect_uri?: string;
  };

  client: {
    name: string;
    logoUri?: string;
  };

  postURL: string;
}

export const ScopeVerifyForm = ({
  title = "HasteHealth",
  authorizeParameters,
  client,
  logo,
  postURL,
}: ScopeVerifyProps) => {
  return (
    <Container logo={logo} title={title}>
      <div>
        <div className="flex flex-col justify-center items-center mb-6 text-2xl font-semibold text-ink space-y-2">
          <div>
            {client.logoUri ? (
              <img
                className="w-12 h-12 rounded-full"
                src={client.logoUri}
                alt="logo"
              />
            ) : (
              <div className="flex justify-center items-center w-12 h-12 rounded-full bg-primary-soft text-primary">
                <div>{client.name.substring(0, 1).toUpperCase()}</div>
              </div>
            )}
          </div>
          <div>{client.name}</div>
        </div>
      </div>
      <div>
        <span className="text-sm text-ink-muted">
          The above app is requesting the following permissions. Please review
          and either consent or deny access for the app.
        </span>
      </div>

      <div className="max-h-72 overflow-auto rounded-lg border border-line">
        <table className="border-collapse w-full text-ink">
          {authorizeParameters.scope?.split(" ").map((scope) => (
            <tr className="border-b border-line last:border-b-0" key={scope}>
              <td className="p-4 wrap-anywhere">{scope}</td>
              <td>
                <div className="items-center justify-center flex">
                  <ExclamationCircleIcon className="w-6 h-6 text-ink-subtle" />
                </div>
              </td>
            </tr>
          ))}
        </table>
      </div>
      <div className="justify-center items-center flex space-x-4">
        <form action={postURL} method="POST">
          {Object.keys(authorizeParameters).map((key) => (
            <input
              readOnly
              key={key}
              name={key}
              className="hidden"
              type="text"
              value={
                authorizeParameters[key as keyof typeof authorizeParameters]
              }
            />
          ))}
          <input
            readOnly
            className="hidden"
            name="accept"
            type="checkbox"
            checked={true}
          />
          <button
            type="submit"
            className="w-full text-on-primary bg-primary hover:bg-primary-hover focus:ring-4 focus:outline-hidden focus:ring-primary-ring font-medium rounded-lg text-sm px-5 py-2.5 text-center"
          >
            Allow
          </button>
        </form>
        <form action={postURL} method="POST">
          {Object.keys(authorizeParameters).map((key) => (
            <input
              readOnly
              key={key}
              name={key}
              className="hidden"
              type="text"
              value={
                authorizeParameters[key as keyof typeof authorizeParameters]
              }
            />
          ))}
          <input
            readOnly
            className="hidden"
            name="accept"
            type="checkbox"
            checked={false}
          />
          <button
            type="submit"
            className="w-full border border-line-strong bg-surface text-ink-body hover:bg-surface-muted focus:ring-4 focus:outline-hidden focus:ring-line font-medium rounded-lg text-sm px-5 py-2.5 text-center"
          >
            Deny
          </button>
        </form>
      </div>
    </Container>
  );
};

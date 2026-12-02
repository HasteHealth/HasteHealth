import React from "react";

import { TenantClaim, TenantId } from "@haste-health/jwt/types";

import { Container } from "./Container";

export interface TenantSelectProps {
  email: string;
  tenants: TenantClaim<string>[];
  generateTenantURL: (email: string, tenantId: TenantId) => string;
  title?: string;
  logo?: string;
}

export const InitialDisplay = ({ value }: { value: string }) => {
  const initial = value.substring(0, 1).toUpperCase();

  return (
    <div className="w-8 h-8 flex justify-center items-center rounded-full bg-primary-soft text-primary">
      <span className="font-bold">{initial}</span>
    </div>
  );
};

export const TenantSelect = ({
  email,
  tenants,
  title,
  logo,
  generateTenantURL,
}: TenantSelectProps) => {
  return (
    <Container logo={logo} title={title}>
      <h1 className="text-xl font-bold leading-tight tracking-tight text-ink md:text-2xl">
        Choose a tenant
      </h1>
      <ul className="space-y-2">
        {tenants.map((t) => {
          return (
            <li key={t.id}>
              <a
                href={generateTenantURL(email, t.id)}
                className="p-2 flex cursor-pointer hover:bg-primary-soft"
              >
                <div className="flex items-center space-x-4 rtl:space-x-reverse">
                  <div className="shrink-0">
                    <InitialDisplay value={t.id as string} />
                  </div>
                  <div className="flex-1 min-w-0">
                    <p className="text-sm font-medium text-ink truncate">
                      {t.id}
                    </p>
                    <p className="text-sm text-ink-muted truncate">
                      {t.userRole}
                    </p>
                  </div>
                  <div className="inline-flex items-center text-base font-semibold text-ink"></div>
                </div>
              </a>
            </li>
          );
        })}
      </ul>
    </Container>
  );
};

/**
 * The declared variables over HTTP (CORE-382): the instance layer and a Projet's. A
 * read masks every secret (`value: null`); a write replaces the whole layer, a secret
 * sent with `value: null` keeping its stored value.
 */

import { request } from "../../shared/http/client";
import type { DeclaredVar } from "../../shared/generated/DeclaredVar";

export function fetchInstanceEnv(): Promise<DeclaredVar[]> {
  return request("GET", "/settings/env");
}

export function saveInstanceEnv(vars: DeclaredVar[]): Promise<DeclaredVar[]> {
  return request("PUT", "/settings/env", { body: vars, label: "Saving environment variables" });
}

export function fetchProjectEnv(projectId: string): Promise<DeclaredVar[]> {
  return request("GET", `/projects/${encodeURIComponent(projectId)}/env`);
}

export function saveProjectEnv(projectId: string, vars: DeclaredVar[]): Promise<DeclaredVar[]> {
  return request("PUT", `/projects/${encodeURIComponent(projectId)}/env`, {
    body: vars,
    label: "Saving project environment variables",
  });
}

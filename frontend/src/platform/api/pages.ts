/**
 * The HTTP client of the mounted pages: `GET /pages` lists every mount with its
 * reading guide; `GET /pages/<name>/answers` says whether the app of a mount de port
 * takes a connection.
 */

import type { PageMount } from "../../shared/generated/PageMount";
import { ApiError, request } from "../../shared/http/client";

/**
 * A mount as the list gives it. A mount de port adds its entry link through PDO
 * (`<Public URL>/pages/<name>/open`), its own origin (`<name>.<Pages domain>`), and the
 * provided Runner its app runs on (absent: the daemon's machine).
 */
export type ListedPageMount = PageMount & {
  entry?: string;
  origin?: string;
  runner?: string | null;
};

/** Whether the app of a mount de port takes a connection, and why not. */
export interface PortAnswers {
  answers: boolean;
  reason?: string;
}

export function fetchPageMounts(): Promise<ListedPageMount[]> {
  return request<ListedPageMount[]>("GET", "/pages", { label: "GET /pages" });
}

/**
 * Whether the app of the mount de port `name` answers; `null` when no mount has that name.
 * For a mount de port only: under a mount de répertoire, `answers` is one of its files.
 */
export async function fetchPortAnswers(name: string): Promise<PortAnswers | null> {
  try {
    return await request<PortAnswers>("GET", `/pages/${encodeURIComponent(name)}/answers`, {
      label: "GET /pages/answers",
    });
  } catch (cause) {
    if (cause instanceof ApiError && cause.status === 404) return null;
    throw cause;
  }
}

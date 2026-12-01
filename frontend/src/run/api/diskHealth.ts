/**
 * The Santé du disque (`GET /disk/health`, CORE-396): each filesystem that
 * holds Runs, its level, and the footprint of each Run, for an administrator;
 * the level alone for anyone else. Read in the background: silent.
 */

import type { DiskHealth } from "../../shared/generated/DiskHealth";
import { request } from "../../shared/http/client";

export function fetchDiskHealth(): Promise<DiskHealth> {
  return request<DiskHealth>("GET", "/disk/health", { label: "GET /disk/health", silent: true });
}

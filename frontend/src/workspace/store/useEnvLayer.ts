import { useCallback, useEffect, useMemo, useState } from "react";
import type { DeclaredVar } from "../../shared/generated/DeclaredVar";
import { fetchInstanceEnv, fetchProjectEnv, saveInstanceEnv, saveProjectEnv } from "../api/envVars";
import { mergeInherited, rowErrors, rowsOf, sameLayer, toDeclared, type EnvRow, type InheritedVar } from "../model/envVars";

/** Which stored layer: the instance's, or a Projet's. */
export type EnvLayerScope = { kind: "instance" } | { kind: "project"; projectId: string };

function fetchLayer(scope: EnvLayerScope): Promise<DeclaredVar[]> {
  return scope.kind === "instance" ? fetchInstanceEnv() : fetchProjectEnv(scope.projectId);
}

function messageOf(error: unknown, fallback: string): string {
  return error instanceof Error ? error.message : fallback;
}

/**
 * One stored layer of declared variables as a draft (CORE-382): loaded when `scope`
 * names one, edited as rows, written whole by `save` (a `400` naming a variable is kept
 * in `error`). `scope` `null` holds an empty draft, nothing loaded nor written.
 *
 * Until the layer has loaded (`ready`), it is neither edited nor written: a write
 * replaces the whole layer, so one made without it would erase what is stored.
 */
export function useEnvLayer(scope: EnvLayerScope | null) {
  const key = scope === null ? null : scope.kind === "instance" ? "instance" : `project:${scope.projectId}`;
  const [loaded, setLoaded] = useState<DeclaredVar[]>([]);
  const [rows, setRows] = useState<EnvRow[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  // The key of the layer loaded; `null` (no scope) needs no load.
  const [loadedKey, setLoadedKey] = useState<string | null>(null);
  const ready = key === null || loadedKey === key;

  useEffect(() => {
    if (scope === null) return;
    let cancelled = false;
    fetchLayer(scope)
      .then((vars) => {
        if (cancelled) return;
        setLoaded(vars);
        setRows(rowsOf(vars));
        setError(null);
        setLoadedKey(key);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(messageOf(cause, "Failed to load the environment variables"));
      });
    return () => {
      cancelled = true;
    };
    // `key` names the scope: a fresh object for the same layer reads nothing again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  const edit = useCallback((next: EnvRow[]) => {
    setRows(next);
    setError(null);
  }, []);

  const dirty = useMemo(() => ready && !sameLayer(rows, loaded), [ready, rows, loaded]);
  const valid = useMemo(() => rowErrors(rows).size === 0, [rows]);

  /** Write the layer (to `target` when the scope was only known at save time). */
  const save = useCallback(
    async (target: EnvLayerScope | null = scope): Promise<boolean> => {
      if (target === null || !ready) return true;
      setSaving(true);
      setError(null);
      try {
        const body = toDeclared(rows);
        const saved =
          target.kind === "instance" ? await saveInstanceEnv(body) : await saveProjectEnv(target.projectId, body);
        setLoaded(saved);
        setRows(rowsOf(saved));
        return true;
      } catch (cause) {
        setError(messageOf(cause, "Failed to save the environment variables"));
        return false;
      } finally {
        setSaving(false);
      }
    },
    [scope, rows, ready],
  );

  const reset = useCallback(() => {
    setRows(rowsOf(loaded));
    setError(null);
  }, [loaded]);

  return { rows, edit, loaded, ready, dirty, valid, error, saving, save, reset };
}

/**
 * The layers a Run launched in `projectId` inherits (instance, then the Projet's),
 * merged by name; read while `active`. A layer that fails to load is left out.
 */
export function useInheritedEnv(projectId: string | null, active: boolean): InheritedVar[] {
  const [layers, setLayers] = useState<{ instance: DeclaredVar[]; project: DeclaredVar[] }>({
    instance: [],
    project: [],
  });
  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    void Promise.all([
      fetchInstanceEnv().catch(() => []),
      projectId ? fetchProjectEnv(projectId).catch(() => []) : Promise.resolve([]),
    ]).then(([instance, project]) => {
      if (!cancelled) setLayers({ instance, project });
    });
    return () => {
      cancelled = true;
    };
  }, [projectId, active]);
  return useMemo(
    () =>
      mergeInherited([
        { layer: "instance", vars: layers.instance },
        { layer: "project", vars: projectId ? layers.project : [] },
      ]),
    [layers, projectId],
  );
}

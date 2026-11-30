/**
 * Settings › General › Environment variables (CORE-382): the instance layer of the
 * declared variables, the lowest one. Its own resource (`/settings/env`), written at once
 * like every panel with its own persistence: a pause after the last edit, only when every
 * name is declarable; an edit still waiting when Settings closes is written on the way out.
 */

import { useEffect, useRef, useState } from "react";
import { Globe, Info } from "lucide-react";
import type { SettingsSection } from "../../model/settingsCategories";
import { fetchInstanceEnv, saveInstanceEnv } from "../../../workspace/api/envVars";
import { rowErrors, rowsOf, toDeclared, type EnvRow } from "../../../workspace/model/envVars";
import EnvVarsEditor from "../../../workspace/components/envVars/EnvVarsEditor";
import { Chip } from "../../../shared/ui/kit";
import { RowError, SettingRow } from "./fields";
import Section, { SectionExtra } from "./Section";

/** The pause after the last keystroke before the layer is written. */
export const ENV_SAVE_DELAY_MS = 600;

type SaveState = { status: "idle" | "saving" | "saved" } | { status: "failed"; message: string };

export const INSTANCE_ENV_NOTE =
  "The lowest layer: a Project, a Run or a node redefines a name above it. Passed by the launch file, never on a command line. Reserved: PATH, HOME, PDO_*.";

export default function EnvironmentSection({ section }: { section: SettingsSection }) {
  const [rows, setRows] = useState<EnvRow[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [save, setSave] = useState<SaveState>({ status: "idle" });
  // The layer last sent (or loaded): an edit is written only when it differs.
  const sent = useRef<string>("");
  const pending = useRef<string | null>(null);
  const mounted = useRef(true);

  useEffect(() => {
    let cancelled = false;
    fetchInstanceEnv()
      .then((vars) => {
        if (cancelled) return;
        const loaded = rowsOf(vars);
        sent.current = JSON.stringify(toDeclared(loaded));
        setRows(loaded);
      })
      .catch((error: unknown) => {
        if (!cancelled) setLoadError(error instanceof Error ? error.message : "Failed to load the variables");
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const write = useRef((payload: string) => {
    pending.current = null;
    sent.current = payload;
    if (mounted.current) setSave({ status: "saving" });
    saveInstanceEnv(JSON.parse(payload))
      .then(() => {
        if (mounted.current && sent.current === payload) setSave({ status: "saved" });
      })
      .catch((error: unknown) => {
        if (sent.current !== payload) return;
        sent.current = "";
        if (mounted.current) {
          setSave({ status: "failed", message: error instanceof Error ? error.message : "Failed to save" });
        }
      });
  });

  const valid = rows !== null && rowErrors(rows).size === 0;
  const serialized = rows === null ? null : JSON.stringify(toDeclared(rows));
  useEffect(() => {
    if (serialized === null || !valid || serialized === sent.current) {
      pending.current = null;
      return;
    }
    pending.current = serialized;
    const timer = window.setTimeout(() => write.current(serialized), ENV_SAVE_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [serialized, valid]);
  useEffect(() => {
    mounted.current = true;
    const flush = write.current;
    return () => {
      mounted.current = false;
      if (pending.current != null) flush(pending.current);
    };
  }, []);

  const status =
    save.status === "saving" ? (
      <span className="set-faint text-xs">Saving…</span>
    ) : save.status === "saved" ? (
      <span className="set-faint text-xs" data-testid="settings-env-saved">
        Saved
      </span>
    ) : save.status === "failed" ? (
      <RowError title={save.message} testId="settings-env-save-error">
        Not saved
      </RowError>
    ) : null;

  return (
    <Section
      section={section}
      badge={<Chip icon={Globe}>Instance</Chip>}
      tools={
        <span role="status" aria-live="polite">
          {status}
        </span>
      }
    >
      <SettingRow
        label="Variables"
        help="Put in the environment of every session; a value may cite {run_id}, {node_id}, {iter}, {run_dir}, {worktree} or {repo}"
        keywords="environment variables env secret token instance"
        kind="wide"
        top
        testId="setting-row-env"
        note={save.status === "failed" ? save.message : (loadError ?? undefined)}
        noteTone="failed"
      >
        <div className="set-grow">
          <EnvVarsEditor
            rows={rows ?? []}
            onChange={(next) => {
              setRows(next);
              setSave((current) => (current.status === "saved" ? { status: "idle" } : current));
            }}
            layer="instance"
            disabled={rows === null}
            testId="settings-env"
          />
        </div>
      </SettingRow>
      <SectionExtra testId="settings-env-note">
        <p className="env-ed__note">
          <Info size={12} strokeWidth={1.5} aria-hidden />
          {INSTANCE_ENV_NOTE}
        </p>
      </SectionExtra>
    </Section>
  );
}

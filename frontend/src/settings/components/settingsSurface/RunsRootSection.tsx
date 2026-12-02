/**
 * Sandbox & worktrees › Runs root (CORE-383): where a new Run's folder goes. Set, a Run of
 * a repository lives in `<root>/<repository>/<run id>/`; empty, in its repository. Saved
 * with the instance form; the preview under the field follows what is typed.
 */

import { FolderTree, Globe, Info, SquareDashed } from "lucide-react";
import { Chip, TextInput } from "../../../shared/ui/kit";
import { isRunsRoot } from "../../model/draft";
import { runsRootPreview } from "../../model/runsRootPreview";
import { runsRootSourceNote } from "../../model/sourceNotes";
import { RowError, SettingRow } from "./fields";
import type { FormSectionProps } from "./GeneralSections";
import Section, { SectionExtra } from "./Section";

export const RUNS_ROOT_SCOPE_NOTE =
  "New Runs only: existing Runs keep their folder; .pdo/pipelines/ stays in the repository.";

export default function RunsRootSection({
  section,
  values,
  settings,
  dirty,
  setField,
  repoName,
}: FormSectionProps & { /** The repository the preview names. */ repoName: string }) {
  const invalid = !isRunsRoot(values.runsRoot);
  const preview = runsRootPreview(invalid ? "" : values.runsRoot, repoName);
  return (
    <Section section={section} badge={<Chip icon={Globe}>Instance</Chip>}>
      <SettingRow
        label="Runs root"
        help="Where a new Run's folder goes: <root>/<repository>/<run id>/; empty, in the repository (<repo>/.pdo/runs)"
        source={runsRootSourceNote(settings.runs_root)}
        keywords="runs root folder directory run_dir work no repository"
        kind="wide"
        dirty={dirty.has("runs-root")}
        htmlFor="setting-runs-root"
        testId="setting-row-runs-root"
      >
        {invalid && (
          <RowError title="An absolute path, or one starting with ~/" testId="setting-runs-root-invalid">
            ~/ or /
          </RowError>
        )}
        <TextInput
          id="setting-runs-root"
          data-testid="setting-runs-root"
          mono
          spellCheck={false}
          placeholder="Empty: in each repository, <repo>/.pdo/runs"
          value={values.runsRoot}
          onChange={(e) => setField("runsRoot", e.target.value)}
          invalid={invalid}
        />
      </SettingRow>
      <SectionExtra testId="setting-runs-root-preview">
        <div className="set-paths">
          <p className="set-paths__line">
            <FolderTree size={12} strokeWidth={1.5} aria-hidden />
            <span>A new Run of {repoName}:</span>
            <span className="set-paths__path" title={preview.repoRun} data-testid="runs-root-preview-repo">
              {preview.repoRun}
            </span>
          </p>
          <p className="set-paths__line">
            <SquareDashed size={12} strokeWidth={1.5} aria-hidden />
            <span>A Run without repository:</span>
            <span className="set-paths__path" title={preview.noRepoRun} data-testid="runs-root-preview-no-repo">
              {preview.noRepoRun}
            </span>
          </p>
          <p className="set-paths__line">
            <Info size={12} strokeWidth={1.5} aria-hidden />
            <span>{RUNS_ROOT_SCOPE_NOTE}</span>
          </p>
        </div>
      </SectionExtra>
    </Section>
  );
}

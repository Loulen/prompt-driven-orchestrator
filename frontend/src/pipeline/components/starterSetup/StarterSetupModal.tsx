import { useEffect, useRef, useState } from "react";
import { Briefcase, FolderPlus, LayoutTemplate } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Banner, Button, Modal } from "../../../shared/ui/kit";
import FormRow from "../../../shared/ui/FormRow";
import MidPath from "../../../shared/ui/MidPath";
import ProjectCombobox from "../../../run/components/newRun/ProjectCombobox";
import SourceBranchField from "../../../workspace/components/SourceBranchField";
import ProjectEditModal from "../../../workspace/components/ProjectEditModal";
import { useRecentReposStore } from "../../../stores/recentReposStore";
import { STARTER_PIPELINES } from "../../model/starterPipelines";
import { useStarterSetupForm, type StarterSetupForm } from "./useStarterSetupForm";
import "./starterSetup.css";

/** Project, Repo and Branch: New Run's pickers, on the Projet's primary repository. */
function WhereRows({ form, onNewProject }: { form: StarterSetupForm; onNewProject: () => void }) {
  const { t } = useTranslation("pipeline");
  const { projects, offered, projectId, chooseProject, project, primary, createProjectRefused, branchList } = form;
  if (projects !== null && projects.length === 0) {
    return (
      <FormRow label={t("starterSetup.field.project")}>
        <span className="ln-faint ln-none">
          <Briefcase size={13} strokeWidth={1.5} aria-hidden />
          {t("starterSetup.noProjectYet")}
        </span>
        <Button
          size="sm"
          icon={FolderPlus}
          onClick={onNewProject}
          disabledReason={createProjectRefused}
          data-autofocus
          data-testid="starter-setup-new-project"
        >
          {t("starterSetup.newProject")}
        </Button>
      </FormRow>
    );
  }
  return (
    <>
      <FormRow label={t("starterSetup.field.project")} htmlFor="launch-project">
        <ProjectCombobox value={projectId} onChange={chooseProject} projects={offered} allowNone={false} />
        {createProjectRefused === undefined && (
          <Button size="sm" icon={FolderPlus} onClick={onNewProject} data-testid="starter-setup-new-project">
            {t("starterSetup.newProjectShort")}
          </Button>
        )}
      </FormRow>
      {project && primary && (
        <FormRow label={t("starterSetup.field.repo")} title={t("starterSetup.field.repoTitle")}>
          <MidPath path={primary} testId="starter-setup-repo" />
          <span className="d-chip ln-pill" title={t("starterSetup.primaryTitle", { project: project.name })}>
            {t("starterSetup.primary")}
          </span>
        </FormRow>
      )}
      {project && primary && (
        <FormRow label={t("starterSetup.field.branch")} htmlFor="starter-source-branch" title={t("starterSetup.field.branchTitle")}>
          <div className="ln-branch">
            <SourceBranchField
              id="starter-source-branch"
              ariaLabel={t("starterSetup.field.branch")}
              value={form.sourceBranch}
              onChange={form.setSourceBranch}
              branches={branchList.branches}
              defaultSource={branchList.defaultSource}
              loading={branchList.loading}
              fetching={branchList.fetching}
              lastFetchAt={branchList.lastFetchAt}
              fetchError={branchList.fetchError}
              onFetch={branchList.refetch}
              onReread={branchList.reread}
              onFastForward={branchList.fastForward}
              testIdPrefix="starter-source-branch"
            />
          </div>
        </FormRow>
      )}
    </>
  );
}

/**
 * Ctrl+K › « Set up starter pipelines… » (CORE-522): what the agent of the
 * Run d'initialisation will do, the five starter pipelines, then where it
 * works (New Run's Project and branch pickers, the primary repository
 * read-only). With no Projet, « New project » opens the Project modal; the
 * Projet created is chosen and the focus moves to « Set up ». « Set up »
 * (Ctrl+Enter) calls the setup route: the window locks, then closes on the
 * Run created; a refusal stays in the window, in a Banner.
 */
export default function StarterSetupModal({ onClose, onCreated }: { onClose: () => void; onCreated: (runId: string) => void }) {
  const { t } = useTranslation("pipeline");
  const form = useStarterSetupForm(onCreated);
  const { hold, pending, failure, existing, focusSetUp, focusedSetUp } = form;
  const [creating, setCreating] = useState(false);
  const recentRepos = useRecentReposStore((s) => s.recentRepos);
  const setUp = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!focusSetUp || hold !== null || creating) return;
    setUp.current?.focus();
    focusedSetUp();
  }, [focusSetUp, hold, creating, focusedSetUp]);

  return (
    <Modal
      size="m"
      title={t("starterSetup.title")}
      icon={<LayoutTemplate size={14} strokeWidth={1.5} aria-hidden />}
      onClose={onClose}
      locked={pending ? t("starterSetup.locked") : undefined}
      // The Project window nested in it has its own Ctrl+Enter.
      onSubmit={creating ? undefined : form.submit}
      data-testid="starter-setup"
      footerNote={t("starterSetup.submitHint")}
      actions={
        <>
          <Button onClick={onClose} disabled={pending}>
            {t("starterSetup.cancel")}
          </Button>
          <Button
            ref={setUp}
            tone="primary"
            icon={LayoutTemplate}
            disabledReason={hold ? t(`starterSetup.hold.${hold}`) : undefined}
            pending={pending ? t("starterSetup.pending") : undefined}
            onClick={form.submit}
            data-testid="starter-setup-submit"
          >
            {t("starterSetup.submit")}
          </Button>
        </>
      }
    >
      <div className="ss-body">
        <p className="ss-lead">{t("starterSetup.lead")}</p>
        <ul className="ss-starters" data-testid="starter-setup-starters">
          {STARTER_PIPELINES.map((name) => (
            <li key={name}>
              <span className="d-chip d-chip--mono">{name}</span>
              <span className="ln-faint">{t(`starterSetup.role.${name}`)}</span>
            </li>
          ))}
        </ul>
        <WhereRows form={form} onNewProject={() => setCreating(true)} />
        {existing.length > 0 && (
          <Banner
            tone="awaiting"
            wrap
            title={t("starterSetup.already.title")}
            text={t("starterSetup.already.text", { count: existing.length, names: existing.join(", ") })}
          />
        )}
        {form.unreadable && <Banner tone="failed" wrap title={t("starterSetup.projectsUnreadable")} text={form.unreadable} />}
        {failure && <Banner tone="failed" wrap title={t("starterSetup.refused")} text={failure} />}
      </div>
      {creating && (
        <ProjectEditModal
          initialProject={null}
          initialName=""
          initialMemberPaths={[]}
          availableRepos={recentRepos}
          projects={form.projects ?? []}
          onClose={() => setCreating(false)}
          onSaved={(project) => void form.created(project)}
        />
      )}
    </Modal>
  );
}

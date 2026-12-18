/**
 * The *First run* tour (#824, spec #821) — pure data. The idempotent
 * preparations its first step depends on live in `firstRunPreparation.ts`.
 *
 * It fills the New Run form, field by field, with the user doing every gesture,
 * and ends on Launch. Nine steps, and each one is an idea rather than a keystroke:
 * the menu-opening beats are folded into the step that chooses in them (the target
 * re-aims from the trigger to the option), because "now open this menu" is not
 * something anyone needs a card for.
 *
 * Copy rules inherited from *First pipeline* (design round 1):
 * - Title is an imperative, body is two sentences at most.
 * - Every free input carries the exact block to paste.
 * - Name what is written on the button. The ticket says "Start"; the button says
 *   **Run**, so the tour says Run (design Q1).
 */

import type { TourDef, TourObservation, TourStep } from "../tourDef";
import {
  TUTORIAL_OUT_PORT,
  TUTORIAL_PROJECT_NAME,
  TUTORIAL_PROMPT,
  TUTORIAL_REPO_NAME,
  TUTORIAL_REPO_PARENT,
  TUTORIAL_REPO_PATH,
  TUTORIAL_RUN_PIPELINE_ID,
  firstRunName,
  prepareRepo,
  prepareTutorialPipeline,
  prepareTutorialProject,
} from "./firstRunPreparation";
import {
  AGENT_DEFAULT_CHOSEN,
  AGENT_DEFAULT_ROW,
  AGENT_POPOVER,
  AGENT_TRIGGER,
  AUTO_NAME,
  BROWSE_TRIGGER,
  EXPLORER,
  INTERACTIVE_ID,
  LAUNCH_BUTTON,
  LAUNCH_ERROR,
  NAME_INPUT,
  NEW_RUN_BUTTON,
  ORCHESTRATE_ID,
  PIPELINE_CHOSEN,
  PIPELINE_OPTION,
  PIPELINE_TRIGGER,
  PROMPT_INPUT,
  REPO_INPUT,
  REPO_VALID,
  RUNS_TAB,
  SKILLS_PDO_FOLDER,
  SKILLS_POPOVER,
  SKILLS_TRIGGER,
  TUTORIAL_ENTRY,
  filled,
  followedNode,
  hasSkill,
  nodeEnding,
  skillRow,
} from "./firstRunReading";
import { READING_STEPS } from "./firstRunReadingSteps";
import { brandName, CORE_NAME } from "../../shared/ui/brand/brand";

/**
 * This browser's Launch got an id back since the tour started. Not « the button
 * was clicked », and not « one more Run in the list » either: on a shared
 * instance a neighbour's Launch adds a Run too. A replay of the tour launches a
 * new Run, so a new id.
 */
function launched(o: TourObservation): boolean {
  return o.app.launchedRunId != null && o.app.launchedRunId !== o.baseline.launchedRunId;
}

// ---- the steps ------------------------------------------------------------

const STEPS: TourStep[] = [
  {
    id: "open-new-run",
    title: "Open New Run",
    // The button only exists on the Runs tab, so a reader who is somewhere else is
    // sent to the tab first — one step, two targets, whichever is reachable. The
    // body names the one that is lit (CORE-227, CORE-232: « Click New Run » over
    // a lit Runs tab).
    body: (o) =>
      o.present(NEW_RUN_BUTTON)
        ? "Click New Run. A Run is one execution of a pipeline on a repository; the form that opens describes it."
        : "Open the Runs tab, then click New Run. A Run is one execution of a pipeline on a repository; the form that opens describes it.",
    target: (o) => (o.present(NEW_RUN_BUTTON) ? [NEW_RUN_BUTTON] : [RUNS_TAB]),
    waitingFor: "the New Run button",
    failureHint: "It lives at the top of the Runs tab, on the left.",
    done: (o) => o.present(NAME_INPUT),
  },
  {
    id: "name-run",
    title: "Name the Run",
    body: "Untick Auto, next to the Name field, then paste the name. A name you chose is easier to find in the list; the four characters at the end are this browser's, so yours stays apart from other people's on a shared instance.",
    // Both: the field is disabled until the box is unticked, so a hole on the
    // field alone would ring a control nobody can type in.
    target: () => [NAME_INPUT, AUTO_NAME],
    waitingFor: "the Name field of the New Run form",
    failureHint: "Closing the form ends this step — reopen New Run to start again.",
    copyBlock: firstRunName,
    confirm: true,
    // Any name the user actually typed (design Q2): the block is a suggestion,
    // and the recap will show whatever they chose.
    done: (o) => filled(o, NAME_INPUT),
  },
  {
    id: "browse-repo",
    title: "Browse for the repository",
    body: "Click the magnifier. It opens a folder explorer; the tour set it to /tmp, where the training repository was created for you.",
    target: () => [BROWSE_TRIGGER],
    waitingFor: "the magnifier of the Target repository field",
    explorerStart: TUTORIAL_REPO_PARENT,
    done: (o) => o.present(EXPLORER),
  },
  {
    id: "pick-repo",
    title: `Select ${TUTORIAL_REPO_NAME}`,
    body: `Click the ${TUTORIAL_REPO_NAME} row, then Select this folder. It is a throwaway git repository with a README and a notes.txt; nothing of yours is in it.`,
    // Soft: the rest of the explorer stays live — climbing a folder or scrolling
    // is not a mistake, and "Select this folder" is in there too. A user who
    // navigated away from `/tmp` still has a target (the dialog) instead of a
    // countdown to a failure card.
    target: (o) => {
      if (!o.present(EXPLORER)) return [BROWSE_TRIGGER];
      return o.present(TUTORIAL_ENTRY) ? [TUTORIAL_ENTRY] : [EXPLORER];
    },
    soft: true,
    // The step re-aims at the magnifier after a wrong pick: a reopen must land
    // where the card's row is, not inside the folder just picked.
    explorerStart: TUTORIAL_REPO_PARENT,
    waitingFor: "the folder explorer",
    failureHint: `Reopen the magnifier if the explorer was closed; the repository is at ${TUTORIAL_REPO_PATH}.`,
    // The field holds the path AND the daemon called it a git repository. Picking
    // another folder is not a failure: the condition simply does not hold, and the
    // step re-aims at the magnifier.
    done: (o) =>
      (o.value(REPO_INPUT) ?? "").trim() === TUTORIAL_REPO_PATH && o.present(REPO_VALID),
  },
  {
    id: "pick-pipeline",
    title: `Choose ${TUTORIAL_RUN_PIPELINE_ID}`,
    body: `Pick ${TUTORIAL_RUN_PIPELINE_ID}, under Project pipelines. The menu lists the pipelines validated for the run's project first; this one has a single node that waits for you instead of running on its own.`,
    target: (o) => (o.present(PIPELINE_OPTION) ? [PIPELINE_OPTION] : [PIPELINE_TRIGGER]),
    soft: true,
    waitingFor: "the Pipeline menu",
    failureHint: "The menu only opens once a valid repository is selected.",
    done: (o) => o.present(PIPELINE_CHOSEN),
  },
  {
    id: "pick-profile",
    title: "Pick the Default profile",
    body: "Choose Default instead of Inherit. A profile is a harness, model and effort; the closest one wins: Node, then Run, then Project, then the instance.",
    target: (o) => (o.present(AGENT_POPOVER) ? [AGENT_DEFAULT_ROW] : [AGENT_TRIGGER]),
    soft: true,
    waitingFor: "the Agent control of the New Run form",
    done: (o) => o.present(AGENT_DEFAULT_CHOSEN),
  },
  {
    id: "add-skills",
    title: "Add the two built-in skills",
    body: `In the ${CORE_NAME} folder, tick both skills. A skill is text added to the agent's prompt: one teaches it to drive ${brandName()}, the other to talk with you inside a node.`,
    // The folder and its two children are lit as one rectangle; ticking the
    // folder's own box satisfies the step too, since it selects both.
    //
    // Which children are *there* is the user's business, though: collapsing the
    // folder, or filtering, removes the rows without removing the step's subject.
    // An `every` over the three selectors turned that into a five-second countdown
    // to "the PDO folder did not appear" while the folder sat in plain sight, so
    // the target keeps only the rows that exist — and falls back to the picker
    // itself when the filter hides the folder too, the way `pick-repo` falls back
    // to the explorer.
    target: (o) => {
      if (!o.present(SKILLS_POPOVER)) return [SKILLS_TRIGGER];
      if (!o.present(SKILLS_PDO_FOLDER)) return [SKILLS_POPOVER];
      const rows = [ORCHESTRATE_ID, INTERACTIVE_ID].map(skillRow).filter((s) => o.present(s));
      return [SKILLS_PDO_FOLDER, ...rows];
    },
    soft: true,
    waitingFor: `the ${CORE_NAME} folder in the Skills picker`,
    failureHint: "Type pdo in the picker's filter if the folder is out of view.",
    // The honest answer to "I ticked one and nothing happened": something did.
    checklist: (o) => [
      { label: ORCHESTRATE_ID, done: hasSkill(o, ORCHESTRATE_ID) },
      { label: INTERACTIVE_ID, done: hasSkill(o, INTERACTIVE_ID) },
    ],
    // Both boxes ticked, in the open picker (#849). A pick no longer folds the
    // picker away, so the second tick is read while the first is still on screen;
    // a reader who folds the PDO folder back up hides its boxes, and the step
    // simply keeps pointing at the folder until they are visible again.
    done: (o) => hasSkill(o, ORCHESTRATE_ID) && hasSkill(o, INTERACTIVE_ID),
  },
  {
    id: "write-prompt",
    title: "Give the agent a task",
    body: "Paste the prompt. It is what the node reads first; keep it small so you can watch the whole thing happen.",
    target: () => [PROMPT_INPUT],
    waitingFor: "the prompt field of the New Run form",
    copyBlock: TUTORIAL_PROMPT,
    confirm: true,
    done: (o) => filled(o, PROMPT_INPUT),
  },
  {
    id: "launch",
    title: "Launch the Run",
    // Replayed with `Previous` once the Run is launched (CONTEXT.md § « Rejeu
    // d'étape »), the step holds and the form is gone: the card says what the
    // click did instead of asking for a button nobody can see. Opening New Run
    // again and launching anew is allowed: the tour then follows the new Run.
    body: (o) =>
      launched(o)
        ? "Launched: a worktree of the training repository was created, the node started in its own session, and the Run is in the list on the left."
        : "Click Run. A worktree of the training repository is created, the node starts in its own session, and the Run appears in the list on the left.",
    target: () => [LAUNCH_BUTTON],
    waitingFor: "the Run button",
    // The whole tour exists for this click, so there is no Skip on it.
    // A refused launch (no harness on PATH, a missing key, no sandbox) stops the
    // tour on its own card, quoting the modal's own error line. The form is left
    // open and filled, so fixing the cause and pressing Run again is one click.
    refused: (o) => o.text(LAUNCH_ERROR),
    refusalTitle: "The Run could not be launched",
    refusalHint:
      "Your form is still open with everything filled. Fix the cause, then press Run again; the tour will not restart.",
    done: launched,
  },

  ...READING_STEPS,
];


export const FIRST_RUN_TOUR: TourDef = {
  id: "first-run",
  title: "First run",
  blurb: "Fill New Run step by step, launch on a throwaway repository.",
  minutes: 4,
  steps: STEPS,
  intro: {
    title: "Launch your first Run",
    body: "You will fill the New Run form yourself, step by step: a throwaway repository, a one-node pipeline that talks to you, a profile, two skills and a prompt. Then you press Run.",
    footnote:
      "Nothing here touches your own repositories or projects. Everything is reused on the next run of the tour.",
    prepare: [
      {
        id: "repo",
        pending: `Training repository ${TUTORIAL_REPO_PATH}…`,
        ready: `Training repository ${TUTORIAL_REPO_PATH} ready`,
        failureTitle: "The training repository could not be created",
        run: prepareRepo,
      },
      {
        id: "pipeline",
        pending: `Pipeline ${TUTORIAL_RUN_PIPELINE_ID} in the Library…`,
        ready: `Pipeline ${TUTORIAL_RUN_PIPELINE_ID} in the Library`,
        failureTitle: "The training pipeline could not be created",
        run: prepareTutorialPipeline,
      },
      {
        id: "project",
        pending: `Project ${TUTORIAL_PROJECT_NAME}, with the pipeline validated for it…`,
        ready: `Project ${TUTORIAL_PROJECT_NAME}, with the pipeline validated for it`,
        failureTitle: `The ${TUTORIAL_PROJECT_NAME} project could not be prepared`,
        run: prepareTutorialProject,
      },
    ],
  },
  recapIntro: "You ran a Run from form to output:",
  // Derived from what the tour ended up observing (#825), not from what it
  // hoped: a reader who skipped the wait is told their node is still running
  // rather than congratulated for finishing it.
  recap: (app) => {
    const node = followedNode(app);
    return [
      {
        // The Run this browser launched, never the head of the list, which on a
        // shared instance may be somebody else's.
        label: app.myRun?.name ?? "your Run",
        text: `on the training repository \`${TUTORIAL_REPO_PATH}\``,
      },
      {
        label: node?.name ?? "the node",
        text: `one interactive node, ${node?.released ? "released by you" : "guarded until a human releases it"}, ${nodeEnding(node)}`,
      },
      {
        label: TUTORIAL_OUT_PORT,
        text: "the markdown output it wrote, the only thing a next node would have received",
      },
    ];
  },
  outro: {
    // No « Open the Run » any more (#825): the tour ends inside the Run, with the
    // output open. What is left to say is that the lesson generalises — this is
    // not the tutorial's special node, it is every interactive node.
    closing:
      "The Run stays in your list. Everything you saw here — the guard, the terminal, the output — is the same on every interactive node.",
  },
};

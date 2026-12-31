/** PROTOTYPE CORE-771 (throwaway): the page. */
import "./fakeDaemon";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "../index.css";
import "./proto.css";
import { initTheme } from "../hooks/useTheme";
import { initUiScale } from "../lib/uiScale";
import { AppProviders } from "../app/providers";
import UnifiedLeftPanel from "../app/UnifiedLeftPanel";
import DaemonIndicator from "../app/DaemonIndicator";
import Toaster from "../shared/ui/Toaster";
import { resetToasts } from "../shared/ui/toast";
import { Button, Segmented, StatusIcon } from "../shared/ui/kit";
import { useSelectionStore } from "../stores/selectionStore";
import { useArchivingStore } from "../run/store/runsList/archivingRuns";
import { useArchive } from "./archive";
import { fake, idOf, PROJECTS, resetFake, useFake } from "./fakeDaemon";
import { useMode, type Variant } from "./mode";

initTheme();
initUiScale();

const SCREENS: { name: string; open: string; tick: string[]; loses?: string; today: string; proposal: string }[] = [
  {
    name: "1. Une ligne", open: "a8searc", tick: [],
    today: "Survolez « Add guest checkout » : l'action est « Retry all ». Pour archiver : « ⋯ », « Cleanup », puis confirmer. Rien ne dit la fin.",
    proposal: "Survolez « Add guest checkout » et cliquez l'icône « Archive ». Essayez ensuite deux lignes de suite, puis « Migrate payments to v3 » (grisé : deux enfants tournent encore).",
  },
  {
    name: "2. Un Projet", open: "a8searc", tick: [],
    today: "Survolez l'en-tête « STOREFRONT » : le crayon et « Select all », rien pour archiver.",
    proposal: "Survolez l'en-tête « STOREFRONT » : « Archive » est à côté du crayon. Cliquez. Restent en place : les Runs en cours avec leurs enfants, l'échec et l'arrêté.",
  },
  {
    name: "3. Une sélection mixte", open: "a8searc", tick: ["a1guest", "a2redes", "a6flaky", "b0coupo", "a8searc", "c2vatra"],
    today: "Six Runs cochés, dont deux en cours. Dans la barre du bas, la corbeille ouvre une fenêtre qui bloque l'écran, et arrêterait les deux Runs en cours.",
    proposal: "Six Runs cochés, dont deux en cours. Dans la barre du bas, cliquez « Archive », ou touche Suppr. après un clic dans la liste. Les deux Runs en cours restent cochés.",
  },
  {
    name: "4. Un travail serait perdu", open: "a8searc", tick: ["a1guest", "a6flaky", "a9image", "b0coupo", "b1empty"], loses: "b0coupo",
    today: "« Coupon codes » a deux commits que rien d'autre ne garde. Archivez la sélection par la corbeille : tout reste dans une fenêtre, et Entrée agit derrière elle.",
    proposal: "« Coupon codes » a deux commits que rien d'autre ne garde. Cliquez « Archive » dans la barre : la fenêtre s'ouvre à la fin, sur ce Run seul, le focus sur « Cancel ». Puis « Recommencer », cliquez « Archive » et écrivez aussitôt dans le champ « Reply » : la fenêtre ne s'ouvre pas, un message propose « Review ».",
  },
  {
    name: "5. Le Run affiché", open: "b1empty", tick: [],
    today: "« Empty cart message » est ouvert. Archivez-le par « ⋯ », « Cleanup » : la section « Archived » se déplie toute seule.",
    proposal: "« Empty cart message » est ouvert. Archivez-le depuis sa ligne : « Archived » reste replié, la liste ne bouge pas, le Run reste lisible à droite. « Show » déplie « Archived ».",
  },
];

function fromHash() {
  const m = location.hash.match(/ecran-(\d)/);
  return m ? Math.min(SCREENS.length, Math.max(1, Number(m[1]))) - 1 : 0;
}

function Page() {
  const [screen, setScreen] = useState(fromHash);
  const [round, setRound] = useState(0);
  const [slow, setSlow] = useState(false);
  const [fails, setFails] = useState(false);
  const { variant, count } = useMode();
  const [open, setOpen] = useState<string | null>(null);
  const { runs, archived } = useFake();
  const def = SCREENS[screen];

  useEffect(() => {
    const on = () => setScreen(fromHash());
    window.addEventListener("hashchange", on);
    return () => window.removeEventListener("hashchange", on);
  }, []);
  // A screen, a variant or « Recommencer » starts from the same list.
  useEffect(() => {
    fake.loses = def.loses ?? null;
    resetFake();
    resetToasts();
    useArchive.setState({ batches: [], review: null, show: 0 });
    useArchivingStore.setState({ ids: new Set() });
    useSelectionStore.getState().clearAll();
    if (def.tick.length) useSelectionStore.getState().selectVisible("runs", def.tick.map(idOf));
    setOpen(idOf(def.open));
  }, [def, round, variant]);
  useEffect(() => void (fake.slow = slow), [slow]);
  useEffect(() => void (fake.fails = fails && screen === 3 ? "a9image" : null), [fails, screen]);
  useEffect(() => void (document.documentElement.dataset.proto = variant), [variant]);

  const shown = [...runs, ...archived].find((r) => r.run_id === open);
  const gone = shown?.status === "archived";
  return (
    <div className="px">
      <header className="px-strip">
        <div className="px-line">
          <Segmented label="Écran" value={String(screen)} onChange={(v) => { history.replaceState(null, "", `#ecran-${Number(v) + 1}`); setScreen(Number(v)); }}
            items={SCREENS.map((s, i) => ({ value: String(i), label: s.name }))} />
          <Segmented<Variant> label="Version" value={variant} onChange={(v) => useMode.setState({ variant: v })}
            items={[{ value: "today", label: "Aujourd'hui" }, { value: "proposal", label: "Proposition" }]} />
        </div>
        <p className="px-try"><b>À essayer.</b> {variant === "today" ? def.today : def.proposal}</p>
        <div className="px-line">
          <span className="px-opt">Archivage <Segmented size="sm" label="Durée" value={slow ? "slow" : "fast"} onChange={(v) => setSlow(v === "slow")}
            items={[{ value: "fast", label: "rapide" }, { value: "slow", label: "lent (10 s)" }]} /></span>
          {variant === "proposal" && screen > 0 && screen < 4 && (
            <span className="px-opt">Bouton groupé <Segmented size="sm" label="Bouton groupé" value={count ? "n" : "i"} onChange={(v) => useMode.setState({ count: v === "n" })}
              items={[{ value: "n", label: "icône et nombre" }, { value: "i", label: "icône seule" }]} /></span>
          )}
          {screen === 3 && (
            <label><input type="checkbox" checked={fails} onChange={(e) => { setFails(e.target.checked); setRound(round + 1); }} /> ajouter un échec (« Compress the images »)</label>
          )}
          <Button size="sm" onClick={() => setRound(round + 1)}>Recommencer</Button>
        </div>
      </header>
      <div className="px-app">
        <div className="px-left">
          <UnifiedLeftPanel key={`${screen}-${variant}-${round}`} runs={runs} selectedRunId={open} selectedRunArchived={gone}
            onSelectRun={setOpen} onNewRun={() => {}} projects={PROJECTS} onOpenProjectSettings={() => {}} />
        </div>
        <main className="px-main">
          {shown && (
            <>
              <div className="px-tab"><StatusIcon kind="run" status={gone ? "archived" : shown.status} /> {shown.name}</div>
              <div className="px-body">
                <h3>{shown.name}</h3>
                <p>{gone ? "Archived, read only. Its outputs and its transcript are kept." : `Pipeline ${shown.pipeline_name}`}</p>
                <pre>{`# Summary\n\n${shown.name}: done as planned, 4 files changed, tests green.`}</pre>
                <p className="px-note">Cette partie est un décor. La liste, la barre, la fenêtre et les messages sont les vrais composants, sur un faux démon.</p>
              </div>
              {!gone && <div className="px-reply"><textarea aria-label="Reply" placeholder="Reply to the agent…" /></div>}
            </>
          )}
        </main>
      </div>
      <footer className="sh-sb"><DaemonIndicator status="connected" /><span className="d-grow" /></footer>
      <Toaster />
    </div>
  );
}

createRoot(document.getElementById("root")!).render(<AppProviders><Page /></AppProviders>);

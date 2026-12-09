# Le raccourci Agrandir est Ctrl/⌘+Maj+Entrée et vise la surface au premier plan

Status: proposed (CORE-272)

Agrandir une surface (terminal ou Conversation de nœud, modale d'artefact, schéma, modale du kit) se fait au clavier par **Ctrl/⌘+Maj+Entrée**, le même accord pour entrer et sortir. Il vise la **surface au premier plan**, jamais celle qui a le focus ou le survol, et vaut partout, champ et terminal compris. Il est le premier raccourci du **Registre des raccourcis**, d'où les tooltips tirent leur indication de touche.

## Considered Options

- **F seule** (la proposition de l'issue) : quand on agrandit le terminal, le focus passe dans xterm. F y tape « f » et Échap appartient à l'agent, donc on ne pourrait plus sortir au clavier. Écartée.
- **Maj+F** : même défaut, puisque c'est un F majuscule dans un champ ou pour l'agent.
- **Ctrl/⌘+Maj+F** : déjà pris par la recherche dans les transcripts d'un Run, active là où se trouve le terminal. Partager la touche selon le contexte aurait rendu la recherche introuvable dès qu'un nœud est sélectionné.
- **Ctrl/⌘+Maj+M** : retenu au grilling, écarté au design. Chrome le lie au changement de profil (Windows, Linux et Mac) et la page ne peut pas compter dessus.
- **Ctrl/⌘+Maj+Q** : proposé au design, écarté. Sur Mac, ⌘⇧Q déconnecte la session macOS (le système le prend avant la page) ; sous Windows et Linux, Chrome quitte le navigateur sur Ctrl+Maj+Q maintenu (non vérifié dans l'aide officielle).
- **Ctrl/⌘+Maj+Entrée** (retenu) : aucun handler de l'app ne l'utilise, Chrome ne s'en sert que dans la barre d'adresse, jamais dans la page. Il garde Ctrl ou ⌘ + Maj, sans Alt (AltGr des claviers français), et « Entrée » se retient pour entrer dans l'agrandi. À vérifier au FP : qu'aucun agent ne compte sur Ctrl+Maj+Entrée dans xterm, et le comportement dans Firefox et Safari.
- **Élément qui a le focus ou le survol** : un clic ailleurs fait perdre la cible, et le survol ne suit pas le clavier. Le premier plan donne la même cible, quel que soit l'endroit du focus ou de la souris.

## Consequences

- Sans cible, l'app ne consomme pas l'accord : il reste au navigateur.
- Une modale faite à la main au premier plan, sans état agrandi, bloque le raccourci au lieu d'agrandir ce qui est dessous.
- La personnalisation des touches (CORE-278) part de ce registre.
- Le listener unique écoute en phase de capture sur `document`, et non sur `window` : il passe ainsi après le verrou lecture seule des tours guidés (capture sur `window`), qui refuse l'accord comme toute autre frappe, et avant xterm, les champs et la racine React.
- Une surface montée mais cachée (l'onglet Run de l'inspecteur sous l'onglet Edit, un ancêtre `hidden` ou `inert`) ne vise ni ne masque rien.
- Tant qu'elles n'ont pas d'état agrandi, `Modal`, `OverlayDialog`, `FullWindowShell` (Settings, Stats, pages d'extension) et l'overlay de l'Agent de support s'inscrivent en écrans ; Ctrl/⌘+Maj+Entrée ne soumet plus une modale du kit (Ctrl/⌘+Entrée sans Maj, oui).
- `Modal` et `OverlayDialog` sont des cibles de la couche modale (CORE-428) ; `ConfirmDialog` (`Modal` avec `enlargeable={false}`) et chaque modale faite à la main s'inscrivent en écrans. Une nouvelle modale faite à la main doit s'inscrire elle aussi (`useModalScreen`), sinon le raccourci agrandit ce qui est dessous.

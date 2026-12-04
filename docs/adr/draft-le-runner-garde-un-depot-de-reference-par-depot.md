# Le Runner garde un Dépôt de référence par dépôt, servi après un contrôle d'accès

> Statut : draft (CORE-443). Vocabulaire : CONTEXT.md § « Contrat runner », termes *Dépôt de
> référence*, *Runner fourni*, *Espace de travail cloné*. Prolonge ADR-0114 (le contrat runner) ;
> ne change pas sa version de protocole.

## Contexte

Un Runner fourni clonait chaque Run depuis l'`origin` de son dépôt, en entier : ~14 s pour le
dépôt primaire d'un Run ordinaire, 37 s quand un pipeline lit cinq dépôts secondaires. Le
deuxième Run d'un même dépôt sur le même Runner retéléchargeait tout ce que le premier avait
déjà. Le mot « miroir » désigne déjà le worktree du Run chez le daemon : le cache du Runner
prend un autre nom, **Dépôt de référence**.

## Décisions

**1. Un dépôt nu par `origin`, sous la racine du Runner.** `<racine>/.reference/<nom>.git`, le
nom lisible tiré de l'URL sans ses identifiants, plus un hachage qui sépare deux `origin`. Il est
créé au premier Run (`git init --bare` puis `fetch` des branches et des tags : le
téléchargement complet) et mis à jour à chaque Run suivant par un `fetch` incrémental. Le clone
du Run en est un **clone local** : ses objets sont des liens durs, il ne doit plus rien au Dépôt
de référence une fois fait, et son `origin` redevient l'URL réelle (il pousse là, jamais dans le
Dépôt de référence). Les dépôts secondaires passent par le même chemin.

**2. L'accès se vérifie avec les identifiants du Run, à chaque service.** Avant de servir ou de
mettre à jour un Dépôt de référence, le Runner interroge l'`origin` (`git ls-remote`) avec les
identifiants que la Commande de préparation porte, ceux de la personne qui lance le Run. Refusé,
rien n'est servi, même si un autre Run a rempli le Dépôt de référence : le clone échoue comme
tout clone que l'`origin` refuse, avec la cause de git, et la création du Run est refusée comme
avant. Le `fetch` se fait avec ces mêmes identifiants ; le Dépôt de référence n'en garde aucun
(l'URL n'est jamais enregistrée comme remote).

**3. Un verrou par Dépôt de référence.** Un verrou de fichier (`<nom>.lock`, `flock`) sérialise
le contrôle d'accès, le `fetch` et le clone local : deux Runs simultanés d'un même dépôt se
suivent, le second ne télécharge que ce que le premier n'a pas. Le balayage ne supprime jamais
un Dépôt de référence verrouillé.

**4. Un Dépôt de référence abîmé est recréé, un sain est gardé.** Si le `fetch` ou le clone local
échoue, le Runner vérifie le Dépôt de référence (`git fsck --connectivity-only`) : abîmé, il est
supprimé avec le clone partiel et tout est refait une fois depuis rien ; sain (le réseau, l'`origin`
en cause), il est gardé et l'échec est celui du clone. De même, si l'extraction de la branche ou du
commit échoue sur un clone entier (une branche ou une épingle que l'`origin` n'a pas), le Dépôt de
référence reste ; seul un clone à qui manquent des objets le fait recréer. Le verrou est rendu
avant l'extraction, qui ne doit plus rien au Dépôt de référence.

**5. Bornes : une taille et un âge, appliqués par le Runner lui-même.** Après chaque service,
et périodiquement (la moitié de l'âge, entre une seconde et une heure), le Runner supprime les
Dépôts de référence inutilisés depuis plus de `--reference-max-age` (7 jours par défaut), puis
les moins récemment servis tant que leur total dépasse `--reference-max-size` (10 Gio par
défaut). Le Run en cours garde ses objets (liens durs) : il ne perd rien. Le répertoire porte un
`CACHEDIR.TAG`, pour les outils qui reconnaissent un cache ; la purge des caches par le contrat
runner viendra s'y ajouter, cette décision n'en dépend pas.

**6. Un réglage par Runner, « sans partage ».** `pdo runner --reference off` : chaque Run se
clone depuis son `origin` comme avant, et le Runner supprime au démarrage tout Dépôt de référence
qu'il avait gardé. Le réglage se lit sur la ligne de commande du Runner par une fonction de l'API
d'extension (`RunnerModeArgs::reference_repos`, API 0.47) : le Runner et l'extension qui porte
son lien le lisent avec les mêmes valeurs par défaut, et l'extension peut l'afficher dans la fiche
du Runner.

**7. Aucun changement de protocole.** Le Dépôt de référence vit entièrement chez le Runner. La
réponse à la préparation d'un Run gagne deux champs facultatifs (`took_ms`, `reference`), que le
journal du daemon cite ; un Runner plus ancien ne les envoie pas et clone comme avant.

## Options écartées

- **`git clone --reference` (objets empruntés par `alternates`)** : le clone du Run dépendrait du
  Dépôt de référence ; le supprimer (borne, âge, purge) casserait un Run en cours.
  `--dissociate` recopie tous les objets, ce qui annule une partie du gain.
- **Servir sans contrôle d'accès** : un Dépôt de référence rempli par une personne livrerait le
  code à une autre que l'`origin` refuse.
- **Garder les identifiants dans le Dépôt de référence** : il servirait ensuite avec les droits
  du premier venu.
- **Expiration confiée au daemon** : le daemon ne lit pas le disque du Runner ; le Runner applique
  lui-même ses bornes.

## Conséquences

- Limite assumée : un Dépôt de référence est lisible par l'utilisateur système du Runner, comme
  les clones des Runs qu'il garde déjà. Le contrôle d'accès protège ce que le Runner **sert** à un
  Run, pas ce qu'un processus de cet utilisateur peut lire sur son disque.
- Le disque du Runner porte jusqu'à `--reference-max-size` de plus que ses Runs.
- Le premier Run d'un dépôt coûte un peu plus qu'avant (le clone local s'ajoute au
  téléchargement) ; les suivants ne paient que le `fetch` incrémental et le clone local.

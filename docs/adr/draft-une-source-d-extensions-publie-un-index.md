# Une Source d'extensions publie un Index, le core ne balaie plus les Releases

> Statut : accepted (grilling du 2026-12-07, story CORE-451, retour de recette).
> Amende le draft « Une extension installée tourne dans son propre process » : ses sections
> « La forme d'une Release » et « Les Sources et l'installation » décrivent le balayage des
> Releases, que cette décision remplace.

Une Source d'extensions porte un **Index de Source** : un fichier à chemin fixe qui liste chaque
Extension, chacune de ses versions, sa Version de contrat, ses Hooks déclarés, et l'adresse et
l'empreinte de chaque fichier à télécharger. Le core ne lit que lui. Une Source est un dépôt GitHub
(`owner/repo`) ou l'adresse https d'un Index hébergé ailleurs.

La première forme balayait les 30 dernières Releases GitHub d'un dépôt et lisait un manifeste par
Extension et par Release. L'unité publiée (la Release) n'était pas l'unité installée (une version
d'une Extension), et le premier dépôt à plusieurs Extensions l'a montré :

- un tag par Extension faisait disparaître du Marketplace une Extension qui n'avait pas publié
  depuis 30 Releases des autres ;
- un tag pour tout le dépôt obligeait à republier les Extensions inchangées, donc à faire désigner
  par un même numéro de version des binaires différents ;
- une Extension du dépôt qu'on ne veut pas publier demandait une exception dans l'outillage ;
- la lecture dépendait de l'API de GitHub (60 appels par heure et par adresse sans jeton) et
  excluait tout autre hébergeur, donc tout miroir pour une instance fermée.

Avec l'Index, une version figure une fois, la stratégie de tags est libre (nos dépôts prennent un
tag par Extension), et une Extension absente de l'Index n'est pas publiée. C'est le modèle des
dépôts de charts Helm (`index.yaml`), des buckets Scoop et des marketplaces de plugins de Claude
Code (`marketplace.json`). Le balayage de Releases est celui de HACS, qui n'admet qu'un élément par
dépôt.

Il n'y a pas de double chemin : le core ne lit plus les Releases. Rien n'était publié sur `main`,
et seuls nos deux dépôts publiaient.

## Considered Options

- **Garder le balayage, un tag pour tout, fichiers recopiés pour une Extension inchangée** : aucun
  changement du core, mais GitHub seul, fenêtre de 30 Releases, et une règle de publication fragile.
- **Index s'il existe, sinon Releases** : deux lectures à maintenir pour toujours.
- **Registre central** : hors du périmètre de la story (une instance compose ses propres Sources).

## Consequences

- Le workflow de publication d'une Source écrit dans son dépôt à chaque version : les publications
  se mettent en file. L'Index peut diverger des fichiers réellement publiés ; l'empreinte de chaque
  fichier, vérifiée avant d'exécuter, borne l'effet d'une divergence.
- L'Index donne des adresses complètes : les fichiers peuvent vivre ailleurs que l'Index. Le jeton
  d'une Source privée n'est présenté qu'à l'hôte de l'Index, jamais à un autre hôte qu'il nomme.
- **Rien ne prouve qui a publié.** L'empreinte vient de l'Index lui-même : elle garantit le
  téléchargement, pas l'auteur. Nos dépôts activent les Releases immuables de GitHub (une Release
  publiée ne change plus). Signer l'Index a été écarté pour l'instant : la clé vivrait dans les
  secrets du même dépôt.
- **Les Pouvoirs déclarés ne sont plus un texte de l'auteur.** Le core les écrit à partir des Hooks
  déclarés et de ce que l'Extension ajoute, et l'écran dit que l'Extension s'exécute avec les droits
  de PDO, sans confinement. L'Index annonce les Hooks et ce que l'Extension ajoute, l'Administrateur
  confirme sur cette base : le handshake doit annoncer les mêmes Hooks et les mêmes types d'ajout,
  sinon l'installation (ou la mise à jour) est refusée. Faire contrôler par le daemon les appels à
  l'Hôte a été écarté : sans bac à sable, une Extension lit la base et les secrets des autres sur le
  disque, donc ce contrôle arrêterait une erreur et laisserait croire à une garantie.
- **Une Distribution déclare ses Sources par défaut.** L'instance les liste d'office et n'installe
  rien. Un retrait tient, ce qui oblige l'instance à se souvenir des Sources par défaut qu'elle a
  déjà proposées, et pas seulement de sa liste courante.

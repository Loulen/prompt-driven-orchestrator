# L'interface d'un nœud interactif est une page montée, écrite par son agent

> Statut : proposé (grilling CORE-625). Vocabulaire : CONTEXT.md, termes *Modèle d'interface*, *Consigne du modèle*, *Page mount*, *Réponse*. Dans la lignée d'ADR-0066 (un mount est un geste délibéré) ; borne la portée d'ADR-0028 et d'ADR-0135.

Un échange structuré avec un nœud interactif (une interview de conception, question par question, avec des options, des explications à la demande et un tableau de décisions) se lit mal dans un terminal. Nous décidons que **PDO n'a pas de notion d'interface** : l'auteur d'un Pipeline joint à un nœud interactif un **Modèle d'interface** (un seul fichier HTML, qui n'est qu'un exemple) et une **Consigne du modèle** ; l'agent en part, écrit sa propre page statique et la montre par un **Page mount** de répertoire. Le script de la page appelle lui-même PDO avec la session de la personne : il envoie une **Réponse** au nœud, et peut libérer sa complétion si le modèle le prévoit. Le terminal et la page cohabitent : tout ce que la page envoie est une Réponse ordinaire, et rien n'oblige à passer par elle.

Ce que PDO apporte se limite à ce qui manquait à un mount : livrer le fichier et la consigne à l'agent, montrer dans le panneau d'un nœud les pages qu'il a montées, republier une page en un appel et dire à un navigateur si un fichier monté a changé. Ce que la page affiche, envoie et garde relève du modèle.

## Risque accepté

Une page montée s'exécute à l'origine de PDO : écrite par un agent, elle agit avec les **Droits de la personne qui l'ouvre**, sur tout ce que cette personne peut atteindre, libération d'un nœud comprise. C'est le modèle qu'ADR-0066 accepte déjà pour tout mount ; il devient ici le chemin normal d'un nœud interactif, et plus seulement celui d'un prototype occasionnel. ADR-0028 (un artefact `html` ne s'exécute jamais) et ADR-0135 (l'agent n'écrit ni HTML ni JS dans le fil) restent vrais pour les artefacts et les Composants injectés : ils ne couvrent pas une page qu'un agent monte par un geste explicite.

Les routes qu'une page appelle (Réponse, libération, liste des pages) ne deviennent pas un contrat public : un modèle peut casser lors d'une montée de version, et c'est à son auteur de le suivre.

## Mesures

Prototype jetable sur une instance réelle, nœud sur un Runner distant, sans aucun changement de PDO : une page unique, montée, a trouvé seule son Run et son nœud ; six publications successives sont apparues dans le navigateur ouvert après 0,87 à 1,9 s, et la personne a gardé sa place six fois sur six (question courante, cases cochées, texte en cours de frappe, explications ouvertes, curseur) ; l'envoi d'une demande d'explication et d'un lot de réponses depuis la page est arrivé dans la session du nœud. Republier coûtait un démontage puis un montage (72 à 91 ms), deux événements de Run et un 404 pendant un instant.

## Options écartées

- **Une iframe sans origine et un pont `postMessage`** tenus par PDO : la page ne voit ni la session ni l'API. Prototypée et fonctionnelle, mais elle fait de PDO le gardien d'un contrat (messages, brouillon, libération) et borne ce qu'un modèle peut faire ; un lien cliqué dans le cadre sortait d'ailleurs du bac à sable tant que le document hôte n'interdisait pas `frame-src`.
- **L'Artefact live comme support de la page** : un simple fichier écrit, sans commande, mais relayé depuis un Runner distant en 1,3 à 6,9 s, contre 1 à 2 s pour un mount.
- **Les Composants injectés** (ADR-0135) : un catalogue fermé, où chaque nouvelle interface demanderait un composant livré par PDO.
- **Une bibliothèque de modèles** (d'instance, ou dans la Banque de skills) : une Ressource et ses Droits de plus, alors qu'un fichier rangé avec le Pipeline suit déjà son export et sa copie.
- **Un script d'aide servi par PDO** (`reply`, `release`) : un comportement d'interface cuit dans PDO, pour une chose qu'une page montée fait déjà.

## Conséquences

- Un modèle livré avec une Pipeline exécute son script chez toute personne qui ouvre la page : importer une Pipeline, c'est aussi faire confiance à son Modèle d'interface.
- La page ne voit pas ce qui se dit dans le terminal : une réponse donnée là-bas reste « à envoyer » dans la page tant que l'agent ne la republie pas.

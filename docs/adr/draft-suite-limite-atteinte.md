# « Limite atteinte » est un type d'arête, pas une condition sur le tour

> Statut : accepted (grilling CORE-749, sur CORE-289). Vocabulaire : CONTEXT.md « Suite « limite atteinte » ». Amende ADR-0011 (sortie d'épuisement). ADR-0102 tient : un plafond de coût atteint ne suit pas cette arête.

**Une arête peut porter `limit: true`. Elle part d'un membre d'une boucle `bounded` vers un nœud hors de la boucle, ou vers `End`, et elle est suivie quand ce membre demande encore un tour et que la boucle n'en a plus. Elle n'a ni `when:` ni `else:`, et une boucle en porte une au plus.** La variable `$max`, promise par le glossaire et jamais écrite, est abandonnée.

- **Un succès au dernier tour est un succès** : avec `iter: { gte: 5 }`, un PASS au tour 5 lance la livraison **et** la suite d'épuisement (rejoué sur 2.145.3). Le même verdict n'a pas à changer d'effet selon le tour.
- **Elle suit le plafond en vigueur** : une condition qui recopie le nombre part au tour 5 alors que la personne vient de donner deux tours.
- **Elle reste une arête**, et non un champ de la boucle : la cible reçoit la sortie du membre qui demandait un tour, et la sélection, la suppression, Undo et le panneau de l'arête marchent sans rien ajouter. Le menu du panneau de la boucle et la poignée de son cadre écrivent tous deux cette arête.
- **Les conditions sur `iter` ne changent pas** : elles restent des conditions ordinaires.

Un second `limit: true` dans une même boucle, ou un `limit: true` hors d'une boucle `bounded`, est une erreur de pipeline dite à l'éditeur et refusée au lancement.

## Considered Options

- **Prendre en charge `$max` dans les conditions** : rejeté. La personne devrait penser à y ajouter le verdict pour éviter le double départ.
- **Un champ `on_limit` sur la boucle** : rejeté, une seconde façon de router à côté des arêtes, à dessiner et à résoudre à part.
- **Un verdict `escalate` connu du core** : rejeté, une condition ordinaire suffit et des pipelines l'emploient déjà.

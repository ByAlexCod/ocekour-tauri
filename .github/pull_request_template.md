<!--
Merci pour votre contribution ! Les trois sections ci-dessous sont obligatoires : la
vérification « Description de la PR » bloque la PR tant qu'elles sont vides.
Voir CONTRIBUTING.md.
-->

## Description de la fonctionnalité

<!-- Quoi et pourquoi : le besoin, le comportement avant / après, les choix faits.
     Lien vers l'issue s'il y en a une (Closes #123). -->

## Captures d'écran

<!-- Au moins une capture (ou une vidéo / un GIF) de la fonctionnalité dans l'application :
     glissez l'image ici. Changement sans effet visible (CI, cœur, documentation) : écrivez
     « Sans objet : » suivi de la raison. -->

## Preuves de non-régression

<!-- Ce qui montre que rien d'autre n'est cassé : commandes lancées et leurs résultats
     (cargo test --workspace, npm test, npm run check), tests ajoutés ou modifiés, scénarios
     vérifiés à la main (plateforme, source : Rancher, Kafka, S3, fichiers, sonde…). -->

## Vérifications

- [ ] Tests ajoutés ou mis à jour pour le changement
- [ ] `cargo test --workspace`, `npm test` et `npm run check` passent en local
- [ ] Guide utilisateur (`docs/guide/`) et `CHANGELOG.md` mis à jour si le comportement change

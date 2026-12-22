# Sécurité

## Signaler une vulnérabilité

**Ne publiez pas de vulnérabilité dans une issue publique.** Utilisez le signalement privé de
GitHub : onglet **Security** du dépôt → **Report a vulnerability**. Seuls les mainteneurs le
voient.

Indiquez si possible : la version d'Ocekour, le composant (application, `ocekour-headless`,
sonde, serveur MCP), les étapes pour reproduire et l'impact. Nous accusons réception sous
quelques jours, puis vous tenons informé jusqu'à la correction et sa publication.

## Versions suivies

Seule la dernière version publiée reçoit des correctifs de sécurité.

## Périmètre

Sont particulièrement concernés : la sonde (HTTPS, jeton, épinglage du certificat), le serveur
MCP HTTP (jeton, écoute locale), le stockage des secrets (`secrets.json`, `secret.key`) et la
lecture seule des bases de données exposées aux agents.

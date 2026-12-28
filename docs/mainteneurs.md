# Guide des mainteneurs

## Réglages du dépôt GitHub

À faire une fois, dans **Settings** (ils ne sont pas versionnés) :

**General**

- *Default branch* : `main`.
- *Description* : « Visionneuse de logs locale (Rancher, Kafka, S3, fichiers, sonde) avec serveur
  MCP pour les agents IA — Rust, Tauri 2, Svelte 5 ».
- *Topics* : `logs`, `log-viewer`, `kafka`, `rancher`, `kubernetes`, `s3`, `mcp`, `tauri`,
  `svelte`, `rust`, `windows`.
- *Pull Requests* : autoriser **Squash merging** (message = titre et description de la PR),
  décocher *Merge commits* et *Rebase merging* ; cocher *Always suggest updating pull request
  branches* et *Automatically delete head branches*.

**Rules → Rulesets → New branch ruleset** (cible : `main`, *Enforcement* : Active) :

- *Restrict deletions* et *Block force pushes*.
- *Require a pull request before merging* : 1 approbation, *Dismiss stale approvals*,
  *Require review from Code Owners*, *Require conversation resolution*.
- *Require status checks to pass* : `tests`, `paquet` (workflow ci) et `description`
  (workflow « description de la PR »), *Require branches to be up to date*.
- *Bypass list* : le rôle *Repository admin* (pour un correctif urgent).

**Code security** : activer *Private vulnerability reporting* (SECURITY.md y renvoie),
*Dependabot alerts* et *Dependabot security updates*.

**Actions → General** : *Fork pull request workflows* : exiger l'approbation pour les
contributeurs externes la première fois (*Require approval for first-time contributors*).

**Secrets and variables → Actions** : secret `LICENCE_OBFUSCATION` (clés d'activation de
production, voir [cles-activation.md](cles-activation.md)). Il n'est jamais transmis aux PR de
forks : leur paquet est un build de développement.

## Publier une version

1. Une PR passe la version dans `Cargo.toml`, `ui/package.json` (et son lockfile), l'en-tête de
   `docs/guide/README.md`, et ajoute sa section au `docs/guide/CHANGELOG.md`.
2. Une fois fusionnée, poser et pousser le tag sur `main` :

   ```bash
   git switch main && git pull
   git tag -a v2.5.0 -m "Ocekour 2.5.0"
   git push origin v2.5.0
   ```

3. Le workflow **release** construit `Ocekour-<version>.zip` (clés de production) et publie la
   Release GitHub, avec la section de la version du CHANGELOG en notes.

Une release créée depuis l'interface de GitHub (*Draft a new release* avec un nouveau tag)
déclenche le même workflow. Si le code n'a pas été passé à la version du tag, le paquet est
quand même construit à la version du tag, avec un avertissement dans le run : faites ensuite
la PR de version. Si un run de release a échoué, relancez-le depuis l'onglet **Actions**
(*Re-run jobs*) ou lancez **release** à la main sur `main` (*Run workflow*) : le zip est ajouté
à la release existante.

## Labels

Thèmes : `kafka`, `s3`, `rancher`, `sonde`, `fichiers`, `bdd`, `mcp`, `interface`, `windows`,
`ci`, `dependencies` ; plus les labels GitHub par défaut (`bug`, `enhancement`,
`good first issue`, `help wanted`, `documentation`…).

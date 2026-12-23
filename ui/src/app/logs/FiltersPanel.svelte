<script lang="ts">
  import { untrack } from 'svelte';
  import type { FilterPreset } from '../../../shared/api';
  import { configService } from '../core/config.svelte';
  import type { AssemblySession } from './assembly-session';
  import { compileRules, describeRule, type LogFilterRule, newRule, ruleError, type RulesJoin } from './log-filters';
  import type { LogSession } from './log-session';
  import { tabsService } from './tabs.service';

  /**
   * Filtres de l'onglet, dans un panneau rétractable à droite des logs : une case par filtre
   * enregistré. Les filtres cochés s'appliquent chacun de leur côté (une ligne doit passer tous
   * les filtres) ; aucun coché : toutes les lignes s'affichent.
   */
  let {
    session,
    columns,
    shown,
    loaded,
  }: {
    session: LogSession | AssemblySession;
    /** Champs proposés à la saisie (colonnes du profil). */
    columns: string[];
    /** Lignes affichées / chargées dans l'onglet. */
    shown: number;
    loaded: number;
  } = $props();

  // Session figée pour la vie du composant, comme dans LogView.
  const s = untrack(() => session);

  const OPEN_KEY = 'ocekour.filtres.ouverts';
  let open = $state(readOpen());
  function readOpen() {
    try {
      return localStorage.getItem(OPEN_KEY) === '1';
    } catch {
      return false;
    }
  }
  function setOpen(value: boolean) {
    open = value;
    try {
      localStorage.setItem(OPEN_KEY, value ? '1' : '0');
    } catch {
      // préférence non mémorisée
    }
  }

  const presets = $derived(configService.filterPresets);
  const isActive = (name: string) => s.activeFilters().includes(name);
  /** Règles sans nom, propres à l'onglet. */
  const tabRules = $derived(s.rules().filter((r) => r.value));
  const tabRulesOn = $derived(tabRules.some((r) => r.enabled));
  const activeNames = $derived([...presets.filter((p) => isActive(p.name)).map((p) => p.name), ...(tabRulesOn ? ['Sans nom'] : [])]);

  const toggle = (name: string) => s.activeFilters.update((names) => (names.includes(name) ? names.filter((n) => n !== name) : [...names, name]));
  const setTabRules = (enabled: boolean) => s.rules.update((list) => list.map((r) => ({ ...r, enabled })));
  function only(name: string | null) {
    s.activeFilters.set(name === null ? [] : [name]);
    setTabRules(name === null);
  }
  function showAll() {
    s.activeFilters.set([]);
    setTabRules(false);
  }

  // --- Éditeur ------------------------------------------------------------------------------------
  /** `original` : filtre enregistré modifié ; `null` : nouveau filtre ou règles sans nom. */
  interface Draft {
    original: string | null;
    name: string;
    join: RulesJoin;
    rules: LogFilterRule[];
  }
  let draft = $state<Draft | null>(null);
  let busy = $state(false);
  const draftName = $derived(draft?.name.trim() ?? '');
  const nameTaken = $derived(!!draft && draftName !== draft.original && presets.some((p) => p.name === draftName));
  const draftValid = $derived(!!draft && compileRules(draft.rules.map((r) => ({ ...r, enabled: true }))).length > 0 && !draft.rules.some(ruleError));

  const editPreset = (p: FilterPreset) => (draft = { original: p.name, name: p.name, join: p.join ?? 'any', rules: p.rules.map((r) => newRule(r)) });
  /** Règles sans nom de l'onglet, ou une première règle à remplir. */
  const editTabRules = () => (draft = { original: null, name: '', join: s.rulesJoin(), rules: tabRules.length ? tabRules.map((r) => ({ ...r })) : [newRule()] });

  /** Avec un nom : enregistré pour tous les onglets, et activé ici. Sans nom : pour cet onglet. */
  async function save() {
    if (!draft || !draftValid || nameTaken || busy) return;
    const { original, join } = draft;
    const name = draftName;
    const rules = draft.rules.filter((r) => r.value).map((r) => ({ ...r }));
    if (!name) {
      if (original !== null) return;
      s.rules.set(rules);
      s.rulesJoin.set(join);
      draft = null;
      return;
    }
    busy = true;
    try {
      if (original !== null && original !== name) {
        await configService.renameFilterPreset(original, name);
        // Échec : déjà signalé par le service, l'éditeur reste ouvert.
        if (!presets.some((p) => p.name === name)) return;
        tabsService.replaceFilter(original, name);
      }
      await configService.saveFilterPreset(name, rules.map(({ id: _id, ...rule }) => rule), join);
      if (!presets.some((p) => p.name === name)) return;
      if (original === null) {
        s.rules.set([]);
        s.rulesJoin.set('any');
        if (!isActive(name)) toggle(name);
      }
      draft = null;
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!draft || busy) return;
    const { original } = draft;
    if (original === null) {
      s.rules.set([]);
      draft = null;
      return;
    }
    if (!confirm(`Supprimer le filtre « ${original} » ? Il disparaîtra de tous les onglets.`)) return;
    await configService.deleteFilterPreset(original);
    if (presets.some((p) => p.name === original)) return;
    tabsService.replaceFilter(original);
    draft = null;
  }
</script>

{#snippet filterRow(name: string, label: string, checked: boolean, rules: readonly Omit<LogFilterRule, 'id'>[], join: RulesJoin, ontoggle: () => void, ononly: () => void, onedit: () => void)}
  {@const used = rules.filter((r) => r.value && (r.enabled || name === ''))}
  <li class="group relative rounded-md px-2 py-1.5 {checked ? 'bg-sky-50 dark:bg-sky-950/60' : 'hover:bg-slate-50 dark:hover:bg-slate-900'}">
    <label class="flex cursor-pointer items-start gap-2">
      <input type="checkbox" class="mt-0.5" {checked} aria-label={'Activer le filtre ' + label} onchange={ontoggle} />
      <span class="min-w-0 flex-1">
        <span class="block truncate text-sm {checked ? 'font-medium' : ''} {name ? '' : 'italic'}" title={label}>{label}</span>
        {#each used as rule, i (i)}
          <span class="block break-words text-slate-500 dark:text-slate-400" title={describeRule(rule)}>{i ? (join === 'all' ? 'et ' : 'ou ') : ''}{describeRule(rule)}</span>
        {/each}
      </span>
    </label>
    <!-- Par-dessus le nom, au survol ou au clavier : le nom garde toute la largeur. -->
    <span class="absolute top-1.5 right-1.5 flex gap-1 rounded-md bg-white opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 dark:bg-slate-900">
      <button type="button" class="btn px-1.5 py-0 text-xs" title="Activer ce filtre et désactiver les autres" onclick={ononly}>Seul</button>
      <button type="button" class="btn px-1.5 py-0 text-xs" aria-label={'Modifier le filtre ' + label} onclick={onedit}>Modifier</button>
    </span>
  </li>
{/snippet}

{#if !open}
  <button
    type="button"
    class="flex w-8 shrink-0 flex-col items-center gap-2 overflow-hidden border-l border-slate-200 bg-slate-50 py-2 text-xs text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:bg-slate-800"
    aria-expanded="false"
    aria-label="Ouvrir les filtres"
    title={activeNames.length ? 'Filtres actifs : ' + activeNames.join(', ') : 'Ouvrir les filtres'}
    onclick={() => setOpen(true)}
  >
    <span aria-hidden="true">«</span>
    <span class="font-medium [writing-mode:vertical-rl]">Filtres</span>
    {#if activeNames.length}
      <span class="rounded-full bg-sky-600 px-1.5 text-[10px] font-semibold text-white">{activeNames.length}</span>
      {#each activeNames as name (name)}
        <span class="max-h-36 truncate rounded bg-sky-100 px-0.5 py-1.5 text-sky-800 [writing-mode:vertical-rl] dark:bg-sky-900 dark:text-sky-200">{name}</span>
      {/each}
    {/if}
  </button>
{:else}
  <aside class="flex w-72 shrink-0 flex-col border-l border-slate-200 text-xs dark:border-slate-800" aria-label="Filtres">
    <div class="flex h-6 shrink-0 items-center gap-2 border-b border-slate-200 bg-slate-50 px-2 dark:border-slate-800 dark:bg-slate-900">
      <span class="font-medium">{draft ? (draft.original !== null ? 'Modifier le filtre' : 'Nouveau filtre') : 'Filtres'}</span>
      <button type="button" class="ml-auto rounded px-1 text-slate-500 hover:bg-slate-200 dark:hover:bg-slate-800" aria-expanded="true" title="Replier (les filtres restent appliqués)" onclick={() => setOpen(false)}>Replier »</button>
    </div>

    {#if draft}
      {@const d = draft}
      <form
        class="flex min-h-0 flex-1 flex-col"
        onsubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3">
          <label class="flex flex-col gap-1">
            <span class="text-slate-500">Nom</span>
            <input class="input" placeholder="ex. Erreurs" maxlength="100" bind:value={d.name} />
            {#if nameTaken}
              <span class="text-red-600 dark:text-red-400" role="alert">Un filtre porte déjà ce nom.</span>
            {:else if d.original === null && !draftName}
              <span class="text-slate-500">Sans nom, le filtre reste dans cet onglet.</span>
            {/if}
          </label>
          {#each d.rules as rule, i (rule.id)}
            {#if i === 1}
              <div class="flex items-center gap-2" role="radiogroup" aria-label="Combinaison des règles">
                <button type="button" role="radio" class="seg border border-slate-300 dark:border-slate-700" aria-checked={d.join === 'any'} onclick={() => (d.join = 'any')}>OU</button>
                <button type="button" role="radio" class="seg border border-slate-300 dark:border-slate-700" aria-checked={d.join === 'all'} onclick={() => (d.join = 'all')}>ET</button>
                <span class="text-slate-500">{d.join === 'any' ? 'une règle suffit' : 'toutes les règles'}</span>
              </div>
            {:else if i > 1}
              <span class="text-slate-500">{d.join === 'any' ? 'ou' : 'et'}</span>
            {/if}
            <div class="flex flex-col gap-1.5 rounded-md border border-slate-200 p-2 dark:border-slate-800">
              <div class="flex items-center gap-1.5">
                <select class="input min-w-0 flex-1 py-0.5" aria-label="Action" bind:value={rule.action}>
                  <option value="hide">Masquer</option>
                  <option value="only">Garder seulement</option>
                </select>
                <button type="button" class="btn px-1.5 py-0.5" aria-label="Supprimer la règle" title="Supprimer la règle" disabled={d.rules.length === 1} onclick={() => (d.rules = d.rules.filter((r) => r.id !== rule.id))}>✕</button>
              </div>
              <div class="flex gap-1.5">
                <input class="input min-w-0 flex-1 py-0.5 font-mono" list="filtre-champs" placeholder="champ" aria-label="Champ" bind:value={rule.field} />
                <select class="input py-0.5" aria-label="Comparaison" bind:value={rule.mode}>
                  <option value="contains">contient</option>
                  <option value="exact">exact</option>
                  <option value="regex">regex</option>
                </select>
              </div>
              <div class="flex gap-1">
                <input class="input min-w-0 flex-1 py-0.5 font-mono" class:border-red-500!={!!ruleError(rule)} placeholder="valeur" aria-label="Valeur" bind:value={rule.value} />
                <button type="button" class="seg" role="switch" title="Respecter la casse" aria-checked={rule.caseSensitive} onclick={() => (rule.caseSensitive = !rule.caseSensitive)}>Aa</button>
              </div>
              {#if ruleError(rule)}<span class="text-red-600 dark:text-red-400" role="alert">{ruleError(rule)}</span>{/if}
              {#if !rule.enabled}
                <label class="flex items-center gap-1.5 text-slate-500"><input type="checkbox" bind:checked={rule.enabled} /> Règle désactivée : cocher pour l'activer</label>
              {/if}
            </div>
          {/each}
          <button type="button" class="btn self-start py-0.5 text-xs" onclick={() => d.rules.push(newRule())}>+ Ajouter une règle</button>
          <datalist id="filtre-champs">
            <option value="level"></option>
            <option value="@message">message analysé</option>
            <option value="@line">ligne brute</option>
            {#each columns as col (col)}<option value={col}></option>{/each}
          </datalist>
        </div>
        <div class="flex items-center gap-1.5 border-t border-slate-200 p-2 dark:border-slate-800">
          <button type="submit" class="btn-primary py-0.5 text-xs" disabled={!draftValid || nameTaken || busy || (d.original !== null && !draftName)}>{draftName ? 'Enregistrer' : 'Appliquer'}</button>
          <button type="button" class="btn py-0.5 text-xs" onclick={() => (draft = null)}>Annuler</button>
          {#if d.original !== null || tabRules.length}<button type="button" class="btn ml-auto py-0.5 text-xs text-red-600 dark:text-red-400" onclick={remove}>Supprimer</button>{/if}
        </div>
      </form>
    {:else}
      <div class="flex items-center gap-2 px-3 py-2 text-slate-500">
        <span class="tabular-nums">{shown.toLocaleString('fr-FR')} lignes sur {loaded.toLocaleString('fr-FR')}</span>
        <button type="button" class="btn ml-auto py-0 text-xs" title="Désactiver tous les filtres" disabled={!activeNames.length} onclick={showAll}>Tout décocher</button>
      </div>
      <ul class="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-1">
        {#each presets as p (p.name)}
          {@render filterRow(p.name, p.name, isActive(p.name), p.rules, p.join ?? 'any', () => toggle(p.name), () => only(p.name), () => editPreset(p))}
        {/each}
        {#if tabRules.length}
          {@render filterRow('', 'Sans nom (cet onglet)', tabRulesOn, tabRules, s.rulesJoin(), () => setTabRules(!tabRulesOn), () => only(null), editTabRules)}
        {/if}
        {#if !presets.length && !tabRules.length}<li class="px-2 py-1 text-slate-500">Aucun filtre. Créez-en un pour masquer ou garder des lignes selon un champ.</li>{/if}
      </ul>
      <div class="border-t border-slate-200 p-2 dark:border-slate-800">
        {#if !tabRules.length}<button type="button" class="btn py-0.5 text-xs" onclick={editTabRules}>+ Nouveau filtre</button>{:else}<span class="text-slate-500">Nommez le filtre sans nom pour en créer un autre.</span>{/if}
      </div>
    {/if}
  </aside>
{/if}

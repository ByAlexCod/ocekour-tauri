<script lang="ts">
  import type { FileEncoding, PartitionOffsets } from '../../../shared/api';
  import { loadedOffsets, partitionRows } from './kafka-offsets';
  import { localFiles } from '../files/local-files.svelte';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import type { LogDownloadSource } from '../../../shared/api';
  import { analytics } from '../core/analytics';
  import { configService } from '../core/config.svelte';
  import { notifications } from '../core/notification.svelte';
  import { shareService as share } from '../share/share.service';
  import { AssemblySession } from './assembly-session';
  import LogDetail from './detail/LogDetail.svelte';
  import { COPY_LIMIT, copyContent, type ExportFormat, exportContent, exportFileName } from './export';
  import { copy } from '../core/clipboard';
  import { FieldActions, provideFieldActions } from './field-actions';
  import { buildMatcher, type Matcher, type SearchOptions, segments } from './filter';
  import { COLUMN_LABELS, columnLabel, moveColumn, orderColumns } from './columns';
  import { MESSAGE_COLUMN, wrappedCell } from './json-cell';
  import type { LogEntry } from './log-buffer';
  import { compileRules, describeRule, type LogFilterRule, newRule, ruleError } from './log-filters';
  import { ROW_HEIGHT, type LogSession } from './log-session';
  import { type Level, LEVELS } from './parser';
  import { resolveProfile } from './profiles';
  import { LEVEL_CLASS, baseClass, clip, columnText, esc, formatTime, fullDate, noticeTime, visibleRange } from './render';
  import { profileKey, type StreamTarget, streamLabel, streamPath, targetPath, type TopicTarget } from './target';

  /** Affichage d'un flux : barre d'options, état, liste virtualisée à défilement automatique. */
  let {
    session,
    onswitchpod,
    oneditconfig,
  }: {
    session: LogSession | AssemblySession;
    /** Pod supprimé : l'utilisateur choisit un pod de remplacement. */
    onswitchpod: (pod: string) => void;
    /** Ouvrir config.yaml (profil du workload). */
    oneditconfig: () => void;
  } = $props();

  /** Délai avant d'appliquer une recherche tapée (évite un filtrage complet par touche). */
  const SEARCH_DEBOUNCE_MS = 150;
  /** Ligne de texte d'une cellule JSON indentée (text-xs), et marge verticale de la ligne. */
  const LINE_HEIGHT = 16;
  const WRAP_PADDING = 4;
  const TAIL_CHOICES = [100, 1_000, 10_000];
  const SINCE_CHOICES = [
    { label: 'Tout', seconds: undefined },
    { label: '5 min', seconds: 300 },
    { label: '1 h', seconds: 3_600 },
    { label: '24 h', seconds: 86_400 },
  ];
  const allLevels: Level[] = [...LEVELS, 'unknown'];
  const WIDTH_KEY = 'ocekour.detail.width';

  const actions = new FieldActions();
  provideFieldActions(actions);

  // Session figée pour la vie du composant (l'application recrée la vue à chaque onglet).
  const s = untrack(() => session);
  const asm = s instanceof AssemblySession ? s : null;
  const isAssembly = !!asm;
  const rows = s.rows;

  const status = $derived(s.status());
  const search = $derived(s.search());
  const mode = $derived(s.searchMode());
  const options = $derived(s.options());
  const frame = $derived(s.version());
  /** Lit `frame` (dépendance de rafraîchissement) puis renvoie la valeur. */
  const at = <T,>(_frame: number, value: T): T => value;
  const members = $derived(asm?.members() ?? []);
  const hidden = $derived(asm?.hiddenSources() ?? new Set<string>());
  const reorderMs = $derived(asm?.reorderMs() ?? 0);

  /** Réglages du workload affiché, issus des profils de config.yaml (neutres pour un assemblage). */
  const profile = $derived(s.target.kind === 'assembly' ? resolveProfile([], '') : resolveProfile(configService.config?.profiles ?? [], profileKey(s.target)));
  const fieldsKey = $derived(JSON.stringify(profile.fields));
  /** Logs de l'instance précédente disponibles (conteneur redémarré). */
  const hasPrevious = $derived(s.target.kind === 'container' && !!s.target.node.hasPrevious);
  /** Topic Kafka : colonnes partition / offset / clé, pas de « Précédent ». */
  const isTopic = s.target.kind === 'topic';
  /** Fichier (du poste ou d'une sonde) : pas de « Précédent » ; encodage au choix (poste). */
  const fileTarget = s.target.kind === 'file' ? s.target : undefined;
  const localFile = !!fileTarget && !fileTarget.connectionId;
  const ENCODINGS: { value: FileEncoding | ''; label: string }[] = [
    { value: '', label: 'Auto (UTF-8 / BOM)' },
    { value: 'utf-8', label: 'UTF-8' },
    { value: 'utf-16le', label: 'UTF-16 LE' },
    { value: 'utf-16be', label: 'UTF-16 BE' },
    { value: 'latin-1', label: 'Latin-1' },
    { value: 'windows-1252', label: 'Windows-1252' },
  ];
  const tailChoices = $derived([...new Set([...TAIL_CHOICES, configService.config?.defaultTailLines ?? 1_000])].sort((a, b) => a - b));
  const path = targetPath(s.target);

  const rowCount = $derived(at(frame, rows.length));
  const compiled = $derived.by((): { matcher?: Matcher; error?: string } => {
    try {
      return { matcher: buildMatcher(s.search()) };
    } catch (e) {
      return { error: (e as Error).message };
    }
  });
  const matcher = $derived(compiled.matcher);
  const searchError = $derived(compiled.error);
  /** Lignes par niveau : tenues à jour par le tampon, lues une fois par image. */
  const levelCounts = $derived(at(frame, { ...s.buffer.levelCounts } as Record<Level, number>));

  // --- Largeur des colonnes (profil : `widths`) ------------------------------------------------
  /** Colonnes fixes de la liste, dans l'ordre ; le message prend la place restante. */
  const DEFAULT_WIDTHS: Record<string, number> = { '@time': 96, '@source': 112, '@level': 44, '@part': 32, '@offset': 64, '@key': 112 };
  const MIN_WIDTH = 24;
  const MAX_WIDTH = 4000;
  /** Marge horizontale d'une ligne (px-3) et écart entre colonnes (gap-3). */
  const ROW_PADDING = 24;
  const COLUMN_GAP = 12;
  /** Colonnes possibles, dans l'ordre par défaut. */
  const defaultColumns = $derived(['@time', ...(isAssembly ? ['@source'] : []), '@level', ...(isTopic ? ['@part', '@offset', '@key'] : []), ...profile.columns]);
  /** Ordre et colonnes masquées posés dans cette vue (seuls, pour un assemblage, sans profil). */
  let localLayout = $state<{ order: string[]; hidden: string[] } | null>(null);
  const layout = $derived(localLayout ?? { order: profile.order, hidden: profile.hidden });
  /** Toutes les colonnes, dans l'ordre choisi (masquées comprises : menu Colonnes). */
  const allColumns = $derived(orderColumns(defaultColumns, layout.order));
  /** Colonnes affichées, dans l'ordre ; le message suit toujours. */
  const fixedColumns = $derived(allColumns.filter((c) => !layout.hidden.includes(c)));

  /** Nouvelle disposition : tout de suite dans la vue, et enregistrée dans le profil du workload. */
  function setLayout(order: string[], hidden: string[]) {
    localLayout = { order, hidden };
    if (!isAssembly && profile.key) void actions.setLayout(order, hidden);
  }
  const toggleHidden = (col: string) =>
    setLayout(allColumns, layout.hidden.includes(col) ? layout.hidden.filter((c) => c !== col) : [...layout.hidden, col]);
  const placeColumn = (col: string, target: string) => setLayout(moveColumn(allColumns, col, target), layout.hidden);
  const resetLayout = () => setLayout([], []);
  /** Déplacer d'un cran (menu Colonnes) : `delta` -1 vers la gauche, +1 vers la droite. */
  function shiftColumn(col: string, delta: number) {
    const target = allColumns[allColumns.indexOf(col) + delta];
    if (target) placeColumn(col, target);
  }
  let columnsMenu = $state(false);
  /** Glisser-déposer d'un en-tête pour réordonner. */
  let draggedColumn = $state<string | null>(null);
  let dropTarget = $state<string | null>(null);
  /** Colonne en cours de redimensionnement (aperçu pendant le glissement). */
  let drag = $state<{ col: string; px: number } | null>(null);
  /** Largeurs posées dans cette vue : appliquées tout de suite (et seules, pour un assemblage, sans profil). */
  let localWidths = $state<Record<string, number>>({});
  const savedWidth = (col: string) => localWidths[col] ?? profile.widths[col] ?? DEFAULT_WIDTHS[col] ?? (isWrapColumn(col) ? 384 : 144);
  const widthOf = (col: string) => (drag?.col === col ? drag.px : savedWidth(col));
  const clampWidth = (px: number) => Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, px)));

  /** Largeur utile de la liste et d'un caractère (police à chasse fixe) : découpe des cellules. */
  let viewportWidth = $state(0);
  let charWidth = $state(7.2);
  const messageWidth = $derived(viewportWidth - ROW_PADDING - fixedColumns.reduce((sum, col) => sum + savedWidth(col) + COLUMN_GAP, 0));
  /** Caractères par ligne d'une colonne « à la ligne ». */
  const charsOf = (col: string) => Math.max(8, Math.floor((col === MESSAGE_COLUMN ? messageWidth : savedWidth(col)) / charWidth));

  function startColumnResize(event: PointerEvent, col: string) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const handle = event.currentTarget as HTMLElement;
    const startX = event.clientX;
    const start = savedWidth(col);
    handle.setPointerCapture(event.pointerId);
    drag = { col, px: start };
    const move = (e: PointerEvent) => (drag = { col, px: clampWidth(start + e.clientX - startX) });
    const end = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', end);
      handle.removeEventListener('pointercancel', end);
      const px = drag?.px ?? start;
      if (px !== start) commitWidth(col, px);
      drag = null;
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', end);
    handle.addEventListener('pointercancel', end);
  }

  /** Largeur retenue : tout de suite dans la vue, et enregistrée dans le profil du workload. */
  function commitWidth(col: string, px: number | null) {
    const next = { ...localWidths };
    if (px === null) delete next[col];
    else next[col] = px;
    localWidths = next;
    if (!isAssembly && profile.key) void actions.setWidth(col, px);
  }

  function resetWidth(col: string) {
    if (!isAssembly && profile.key) {
      // Largeur par défaut du profil : on oublie aussi celle de la vue.
      const next = { ...localWidths };
      delete next[col];
      localWidths = next;
      void actions.setWidth(col, null);
    } else {
      commitWidth(col, null);
    }
  }

  // --- Colonnes « à la ligne » (profil : `wrap`) : JSON indenté, texte coupé à la largeur ----
  const wrapColumns = $derived.by(() => {
    const shown = new Set([...profile.columns, MESSAGE_COLUMN]);
    return profile.wrap.filter((column) => shown.has(column));
  });
  const wrapKey = $derived(JSON.stringify([wrapColumns, profile.fields, wrapColumns.map(charsOf)]));
  let cellCache = new WeakMap<LogEntry, { key: string; cells: Map<string, string | undefined>; lines: number }>();

  function cells(entry: LogEntry) {
    const key = wrapKey;
    let cached = cellCache.get(entry);
    if (!cached || cached.key !== key) {
      const fields = profile.fields;
      const map = new Map(wrapColumns.map((c) => [c, wrappedCell(entry, c, fields, charsOf(c))] as const));
      let lines = 1;
      for (const text of map.values()) if (text) lines = Math.max(lines, text.split('\n').length);
      cached = { key, cells: map, lines };
      cellCache.set(entry, cached);
    }
    return cached;
  }

  /** Cellule « à la ligne » (JSON indenté ou texte coupé), ou `undefined` (colonne non concernée, vide). */
  const wrapped = (entry: LogEntry, column: string) => (wrapColumns.includes(column) ? cells(entry).cells.get(column) : undefined);
  const isWrapColumn = (column: string) => profile.wrap.includes(column);

  /** Notices regroupées dépliées (par numéro de ligne) : « afficher toutes les occurrences ». */
  let expandedNotices = $state.raw<ReadonlySet<number>>(new Set());

  function noticeLines(entry: LogEntry): number {
    const repeat = entry.repeat ?? 1;
    if (repeat <= 1 || !expandedNotices.has(entry.seq)) return 1;
    const shown = entry.times?.length ?? 0;
    return 1 + shown + (repeat > shown ? 1 : 0);
  }

  /** Hauteur d'une ligne : fixe, sauf cellules JSON indentées ou notice dépliée. */
  const rowHeightOf = (entry: LogEntry) => {
    const lines = entry.notice ? noticeLines(entry) : cells(entry).lines;
    return lines > 1 ? lines * LINE_HEIGHT + WRAP_PADDING : ROW_HEIGHT;
  };

  const matchCount = $derived(at(frame, rows.matchCount));
  const newLines = $derived(at(frame, s.stickToBottom() ? 0 : s.buffer.total - s.seqWhenUnstuck()));

  // --- Effets ---------------------------------------------------------------------------------
  let filterTimer: ReturnType<typeof setTimeout> | undefined;
  let wasPaused = false;

  $effect(() => {
    actions.profile.set(profile);
  });
  // Champs clés modifiés : les lignes déjà reçues sont ré-analysées (seulement s'ils ont changé).
  $effect(() => {
    const fields = JSON.parse(fieldsKey);
    untrack(() => {
      // Assemblage : chaque membre garde son profil (parsé à l'insertion).
      if (s instanceof AssemblySession) return;
      if (s.buffer.setFields(fields)) s.refresh();
    });
  });
  // Hauteurs variables : colonnes JSON indentées, ou notices dépliées.
  $effect(() => {
    const key = wrapKey;
    const expanded = expandedNotices;
    const needHeights = wrapColumns.length > 0 || expanded.size > 0;
    const fullKey = `${key}|${[...expanded].sort((a, b) => a - b).join(',')}`;
    untrack(() => {
      if (s.heightsKey === fullKey) return;
      s.heightsKey = fullKey;
      rows.setHeights(needHeights ? rowHeightOf : undefined, s.buffer);
      if (needHeights) rows.reset(s.buffer);
      s.invalidate();
    });
  });
  // Filtres : appliqués tout de suite, sauf le texte tapé (après une courte pause).
  $effect(() => {
    const levels = s.levels();
    const mode = s.searchMode();
    const search = s.search();
    const m = matcher;
    const rules = s.rules();
    const rulesJoin = s.rulesJoin();
    const key = JSON.stringify([[...levels].sort(), mode, search, rules, rulesJoin]);
    untrack(() => {
      if (key === s.filterKey) return;
      const textChanged = s.filterKey !== undefined && search.text !== s.filterText;
      s.filterKey = key;
      s.filterText = search.text;
      const apply = () =>
        s.setFilter({
          levels: levels.size === allLevels.length ? undefined : levels,
          matcher: mode === 'filter' ? m : undefined,
          highlight: mode === 'highlight' ? m : undefined,
          rules: compileRules(rules),
          rulesJoin,
        });
      clearTimeout(filterTimer);
      if (textChanged) filterTimer = setTimeout(apply, SEARCH_DEBOUNCE_MS);
      else apply();
    });
  });
  // Reprise après une pause : l'affichage rattrape les lignes reçues.
  $effect(() => {
    const paused = s.paused();
    untrack(() => {
      if (!paused && wasPaused) s.refresh();
      wasPaused = paused;
    });
  });
  // « Filtrer sur cette valeur » demandé depuis le détail.
  $effect(() => {
    const request = actions.filterRequest();
    if (!request) return;
    untrack(() => {
      setSearch({ text: request.text, regex: false });
      s.searchMode.set('filter');
      actions.filterRequest.set(null);
    });
  });

  // --- Liste virtuelle --------------------------------------------------------------------------
  let viewport = $state<HTMLDivElement>();
  let searchInput = $state<HTMLInputElement>();
  let scrollTop = $state(0);
  let viewportHeight = $state(600);
  const total = $derived(at(frame, rows.total));
  const range = $derived(at(frame + total, visibleRange(rows, scrollTop, viewportHeight)));
  const visible = $derived.by(() => {
    void frame;
    const out: { entry: LogEntry; index: number; height: number }[] = [];
    for (let i = range.start; i < range.end; i++) {
      const entry = rows.at(i);
      if (entry) out.push({ entry, index: i, height: rows.heightOf(i) });
    }
    return out;
  });
  const offset = $derived(at(frame, rows.offsetOf(range.start)));

  onMount(() => {
    const el = viewport!;
    const observer = new ResizeObserver(() => (viewportHeight = el.clientHeight));
    observer.observe(el);
    viewportHeight = el.clientHeight;
    // Largeur d'un caractère de la liste (police à chasse fixe) : découpe des cellules.
    const probe = document.createElement('span');
    probe.textContent = 'x'.repeat(100);
    probe.style.cssText = 'position:absolute;visibility:hidden;white-space:pre';
    el.appendChild(probe);
    charWidth = probe.getBoundingClientRect().width / 100 || 7.2;
    probe.remove();
    // Retour sur un onglet : on retrouve la position de lecture.
    if (!s.stickToBottom()) void tick().then(() => (el.scrollTop = s.scrollTop));
    return () => observer.disconnect();
  });
  onDestroy(() => clearTimeout(filterTimer));

  // Colle en bas tant que l'utilisateur ne remonte pas.
  $effect(() => {
    void frame;
    void total;
    if (s.stickToBottom() && rows.length && viewport) {
      viewport.scrollTop = viewport.scrollHeight;
    }
  });

  function onScroll() {
    const el = viewport;
    if (!el) return;
    scrollTop = el.scrollTop;
    s.scrollTop = el.scrollTop;
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < ROW_HEIGHT * 2;
    if (atBottom !== s.stickToBottom()) {
      s.stickToBottom.set(atBottom);
      if (!atBottom) s.seqWhenUnstuck.set(s.buffer.total);
    }
  }

  function scrollToOffset(y: number) {
    if (viewport) viewport.scrollTop = y;
  }

  // --- Commandes --------------------------------------------------------------------------------
  function scrollToBottom() {
    s.stickToBottom.set(true);
    s.paused.set(false);
  }

  function setMode(follow: boolean) {
    if (follow !== s.options().follow) void s.restart({ follow });
  }

  const setTail = (value: string) => s.restart({ tailLines: value === 'all' ? undefined : Number(value) });
  const setSince = (value: string) => s.restart({ sinceSeconds: value ? Number(value) : undefined });
  const setPrevious = (previous: boolean) => s.restart({ previous });

  function clear() {
    s.buffer.clear();
    s.refresh();
  }

  function setSearch(patch: Partial<SearchOptions>) {
    s.search.update((v) => ({ ...v, ...patch }));
  }

  /** Clic : bascule le niveau ; Ctrl/Alt+clic : ce niveau seulement (ou tous). */
  function toggleLevel(level: Level, event: MouseEvent) {
    s.levels.update((current) => {
      if (event.ctrlKey || event.altKey || event.metaKey) {
        return current.size === 1 && current.has(level) ? new Set(allLevels) : new Set([level]);
      }
      const next = new Set(current);
      if (next.has(level)) next.delete(level);
      else next.add(level);
      return next;
    });
  }

  /** Exporte les lignes affichées (filtres compris) en NDJSON ou en texte. */
  async function exportLines() {
    const api = window.ocekour?.export;
    const list = rows.toArray();
    if (!api || !list.length) return;
    const target = s.target;
    const name = target.kind === 'container' ? `${target.pod}-${target.container}` : target.kind === 'topic' ? target.topic : target.kind === 'assembly' ? target.name || 'assemblage' : target.kind === 'file' ? streamLabel(target) : 'export';
    try {
      const pick = await api.pick(exportFileName(name));
      if (!pick) return;
      await api.write(pick.token, exportContent(list, pick.format));
      const count = list.filter((e) => !e.notice).length;
      notifications.info(`${count.toLocaleString('fr-FR')} ligne(s) exportée(s)`);
      analytics.event({ category: 'Export', action: pick.format, name: target.kind === 'container' ? 'rancher' : target.kind === 'file' ? 'fichier' : 'kafka', value: count });
    } catch (e) {
      notifications.error(e);
    }
  }

  // --- Offsets Kafka par partition (côté broker), un clic sur « Offsets » -----------------------
  const OFFSETS_OPEN_KEY = 'ocekour.kafka.offsets';
  let offsetsOpen = $state(isTopic && readFlag(OFFSETS_OPEN_KEY));
  let brokerOffsets = $state.raw<PartitionOffsets[] | null>(null);
  let offsetsError = $state<string>();
  let offsetsAt = $state(0);
  let offsetsBusy = false;

  function readFlag(key: string) {
    try {
      return localStorage.getItem(key) === '1';
    } catch {
      return false;
    }
  }

  function toggleOffsets() {
    offsetsOpen = !offsetsOpen;
    try {
      localStorage.setItem(OFFSETS_OPEN_KEY, offsetsOpen ? '1' : '0');
    } catch {
      // préférence non mémorisée
    }
  }

  async function refreshOffsets() {
    const api = window.ocekour?.kafka;
    if (!isTopic || !api || offsetsBusy) return;
    offsetsBusy = true;
    const t = s.target as TopicTarget;
    try {
      const r = await api.offsets(t.connectionId, t.topic);
      if (r.ok) {
        brokerOffsets = r.value;
        offsetsError = undefined;
      } else {
        offsetsError = r.error.message;
      }
    } catch (e) {
      offsetsError = (e as Error).message ?? String(e);
    } finally {
      offsetsAt = Date.now();
      offsetsBusy = false;
    }
  }

  // Encart ouvert : offsets relus toutes les 5 s.
  $effect(() => {
    if (!offsetsOpen) return;
    void refreshOffsets();
    const timer = setInterval(() => void refreshOffsets(), 5_000);
    return () => clearInterval(timer);
  });
  const offsetRows = $derived.by(() => {
    void frame;
    return brokerOffsets ? partitionRows(brokerOffsets, loadedOffsets(s.buffer.entries)) : [];
  });
  const offsetTotals = $derived(offsetRows.reduce((sum, r) => ({ messages: sum.messages + r.messages, behind: sum.behind + (r.behind ?? 0) }), { messages: 0, behind: 0 }));
  const fmt = (n: number | undefined) => (n === undefined ? '—' : n.toLocaleString('fr-FR'));

  // --- Copie dans le presse-papiers ---------------------------------------------------------------
  let copyOpen = $state(false);

  /** Lignes de la sélection (plage Maj+clic / Maj+flèches, ou la ligne sélectionnée). */
  function selectedEntries(): LogEntry[] {
    const range = selection;
    if (!range) return [];
    const out: LogEntry[] = [];
    for (let i = range.from; i <= range.to; i++) {
      const entry = rows.at(i);
      if (entry) out.push(entry);
    }
    return out;
  }

  /** Lignes chargées dans l'onglet (tampon), filtres ignorés. */
  const loadedCount = $derived(at(frame, s.buffer.length));

  /**
   * Copie : `all` = tout ce qui est chargé dans l'onglet (filtres ignorés), `shown` = lignes
   * affichées (filtres compris), `selection` = sélection ; en texte ou en NDJSON.
   */
  async function copyLines(which: 'all' | 'selection' | 'shown', format: ExportFormat) {
    copyOpen = false;
    const source = which === 'all' ? s.buffer.entries : which === 'selection' ? selectedEntries() : rows.toArray();
    const { text, lines } = copyContent(source, format);
    if (!lines) {
      notifications.error(which === 'selection' ? 'Aucune ligne sélectionnée : cliquez une ligne (Maj+clic pour une plage).' : 'Aucune ligne à copier.');
      return;
    }
    if (text.length > COPY_LIMIT) {
      notifications.error(`${lines.toLocaleString('fr-FR')} lignes : trop volumineux pour le presse-papiers. Utilisez « Exporter… » ou réduisez la sélection.`);
      return;
    }
    await copy(text, `${lines.toLocaleString('fr-FR')} ligne(s) copiée(s)${format === 'ndjson' ? ' (NDJSON)' : ''}`);
    analytics.event({ category: 'Copie', action: format, name: which, value: lines });
  }

  /** F3 / Maj+F3 : correspondance suivante / précédente (mode « surligner »). */
  function nextMatch(direction: 1 | -1) {
    const m = matcher;
    if (!m || !rows.length) return;
    const current = rows.indexOfSeq(s.selectedSeq());
    const from = current >= 0 ? current : direction === 1 ? -1 : 0;
    const next = rows.find(from, direction, (e) => !e.notice && m.test(e.haystack));
    if (next >= 0) select(next);
  }

  /** Revoir la ligne sélectionnée au milieu du flux complet. */
  function showContext() {
    s.searchMode.set('highlight');
    s.levels.set(new Set(allLevels));
    requestAnimationFrame(() => {
      const index = rows.indexOfSeq(s.selectedSeq());
      if (index >= 0) select(index, true);
    });
  }

  function onGlobalKey(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      searchInput?.focus();
      searchInput?.select();
    } else if (event.key === 'F3') {
      event.preventDefault();
      nextMatch(event.shiftKey ? -1 : 1);
    }
  }

  // --- Sélection --------------------------------------------------------------------------------
  const selected = $derived.by(() => {
    void frame;
    const seq = s.selectedSeq();
    return seq === null ? undefined : rows.at(rows.indexOfSeq(seq));
  });

  /** Début de la plage sélectionnée (Maj+clic, Maj+flèches) ; la fin est la ligne sélectionnée. */
  let anchorSeq = $state<number | null>(null);
  const selection = $derived.by(() => {
    void frame;
    const end = rows.indexOfSeq(s.selectedSeq());
    if (end < 0) return null;
    const start = rows.indexOfSeq(anchorSeq);
    return start < 0 ? { from: end, to: end } : { from: Math.min(start, end), to: Math.max(start, end) };
  });
  const selectedCount = $derived(selection ? selection.to - selection.from + 1 : 0);

  /** `extend` : étend la plage depuis l'ancre (Maj) au lieu de la recommencer. */
  function select(index: number, center = false, extend = false) {
    const entry = rows.at(index);
    if (!entry) return;
    if (!extend || anchorSeq === null || rows.indexOfSeq(anchorSeq) < 0) anchorSeq = extend ? (s.selectedSeq() ?? entry.seq) : entry.seq;
    s.selectedSeq.set(entry.seq);
    s.stickToBottom.set(false);
    s.seqWhenUnstuck.set(s.buffer.total);
    ensureVisible(index, center);
  }

  /** Clic sur une ligne : déplie une notice regroupée si le compteur est cliqué, sinon sélection. */
  function onRowClick(index: number, event: MouseEvent) {
    const toggle = (event.target as HTMLElement | null)?.closest('[data-notice-toggle]');
    if (toggle) {
      event.stopPropagation();
      const seq = Number(toggle.getAttribute('data-notice-toggle'));
      if (Number.isInteger(seq)) {
        const next = new Set(expandedNotices);
        if (next.has(seq)) next.delete(seq);
        else next.add(seq);
        expandedNotices = next;
      }
      return;
    }
    if (event.shiftKey) window.getSelection()?.removeAllRanges();
    select(index, false, event.shiftKey);
  }

  function onKey(event: KeyboardEvent) {
    if (!rows.length) return;
    const page = Math.max(1, Math.floor((viewport?.clientHeight ?? 0) / ROW_HEIGHT) - 1);
    const current = rows.indexOfSeq(s.selectedSeq());
    const moves: Record<string, number> = {
      ArrowDown: current + 1,
      ArrowUp: current < 0 ? rows.length - 1 : current - 1,
      PageDown: current + page,
      PageUp: current - page,
      Home: 0,
      End: rows.length - 1,
    };
    if (event.key === 'Escape') {
      s.selectedSeq.set(null);
      anchorSeq = null;
      return;
    }
    // Ctrl+A : toutes les lignes affichées (puis Ctrl+C pour les copier).
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'a' && !event.shiftKey && !event.altKey) {
      event.preventDefault();
      window.getSelection()?.removeAllRanges();
      const first = rows.at(0);
      const last = rows.at(rows.length - 1);
      if (first && last) {
        anchorSeq = first.seq;
        s.selectedSeq.set(last.seq);
        s.stickToBottom.set(false);
        s.seqWhenUnstuck.set(s.buffer.total);
      }
      return;
    }
    // Ctrl+C : lignes sélectionnées (un texte surligné à la souris garde la copie native).
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'c' && !event.shiftKey && !event.altKey) {
      if (window.getSelection()?.toString()) return;
      if (!selection) return;
      event.preventDefault();
      void copyLines('selection', 'text');
      return;
    }
    if (!(event.key in moves)) return;
    event.preventDefault();
    select(Math.min(Math.max(moves[event.key], 0), rows.length - 1), false, event.shiftKey);
  }

  function ensureVisible(index: number, center = false) {
    if (!viewport) return;
    if (center) {
      const middle = rows.offsetOf(index) + rows.heightOf(index) / 2;
      scrollToOffset(Math.max(0, middle - viewport.clientHeight / 2));
      return;
    }
    const top = viewport.scrollTop;
    const height = viewport.clientHeight;
    const y = rows.offsetOf(index);
    const h = rows.heightOf(index);
    if (y < top || h > height) scrollToOffset(y);
    else if (y + h > top + height) scrollToOffset(y + h - height);
  }

  // --- Panneau de détail ------------------------------------------------------------------------
  let detailWidth = $state(readWidth());

  function readWidth(): number {
    try {
      return Number(localStorage.getItem(WIDTH_KEY)) || 560;
    } catch {
      return 560;
    }
  }

  function startResize(start: PointerEvent) {
    const handle = start.target as HTMLElement;
    handle.setPointerCapture(start.pointerId);
    const initial = detailWidth;
    const move = (e: PointerEvent) => (detailWidth = Math.min(Math.max(initial + start.clientX - e.clientX, 280), window.innerWidth * 0.8));
    const up = () => {
      handle.removeEventListener('pointermove', move);
      try {
        localStorage.setItem(WIDTH_KEY, String(detailWidth));
      } catch {
        // stockage indisponible : largeur non mémorisée
      }
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up, { once: true });
  }

  // --- Rendu d'une ligne (mis en cache) -----------------------------------------------------------
  interface RowView {
    key: string;
    cls: string;
    match: boolean;
    html: string;
    repeat?: number;
    expanded?: boolean;
  }
  const viewCache = new WeakMap<LogEntry, RowView>();
  const viewKey = $derived(JSON.stringify([s.search(), s.searchMode(), wrapKey, fixedColumns, fixedColumns.map(widthOf)]));

  function row(entry: LogEntry): RowView {
    const key = viewKey;
    const expanded = !!entry.notice && expandedNotices.has(entry.seq);
    let view = viewCache.get(entry);
    if (view?.key === key && view.repeat === entry.repeat && view.expanded === expanded) return view;
    const m = matcher;
    const highlight = s.searchMode() === 'highlight';
    const messageCell = entry.notice ? undefined : wrapped(entry, MESSAGE_COLUMN);
    const message = messageCell ?? clip(entry.parsed.message);
    const w = (col: string) => `style="width:${widthOf(col)}px"`;
    // Contenu de la ligne en un seul fragment HTML (textes échappés) : bien plus rapide à
    // afficher que de nombreux petits éléments par ligne pendant le défilement.
    // Cellule d'une colonne fixe ou d'un champ du profil, à sa largeur.
    const cell = (col: string): string => {
      switch (col) {
        case '@time':
          return `<span class="shrink-0 truncate text-slate-400 tabular-nums" ${w(col)} title="${esc(fullDate(entry))}">${esc(formatTime(entry))}</span>`;
        case '@source': {
          const src = entry.source;
          return src
            ? `<span class="shrink-0 truncate font-semibold" style="width:${widthOf(col)}px;color:${esc(src.color)}" title="${esc(src.label)}">${esc(src.label)}</span>`
            : `<span class="shrink-0" ${w(col)}></span>`;
        }
        case '@level': {
          const level = entry.parsed.level;
          return `<span class="shrink-0 truncate font-semibold ${LEVEL_CLASS[level]}" ${w(col)}>${level === 'unknown' ? '' : level.toUpperCase()}</span>`;
        }
        case '@part':
        case '@offset':
        case '@key': {
          const meta = isAssembly ? undefined : entry.meta;
          if (!meta) return `<span class="shrink-0" ${w(col)}></span>`;
          if (col === '@part') return `<span class="shrink-0 truncate text-right text-slate-400 tabular-nums" ${w(col)}>${esc(String(meta.partition))}</span>`;
          if (col === '@offset')
            return `<span class="shrink-0 truncate text-right text-slate-400 tabular-nums" ${w(col)} title="${esc(String(meta.offset))}">${esc(String(meta.offset))}</span>`;
          return `<span class="shrink-0 truncate text-violet-700 dark:text-violet-300" ${w(col)} title="${esc(meta.key ?? '')}">${esc(meta.key ?? '')}</span>`;
        }
        default: {
          const text = wrapped(entry, col);
          return text !== undefined
            ? `<span class="shrink-0 overflow-hidden leading-4 text-slate-600 dark:text-slate-300" ${w(col)} title="${esc(col)}">${esc(text)}</span>`
            : `<span class="shrink-0 truncate text-slate-600 dark:text-slate-300" ${w(col)} title="${esc(col)}">${esc(clip(columnText(entry, col)))}</span>`;
        }
      }
    };
    let html = '';
    if (entry.notice) {
      // Notice : heure (et source) seulement, puis son texte.
      for (const col of fixedColumns) if (col === '@time' || col === '@source') html += cell(col);
      const repeat = entry.repeat ?? 1;
      const badge =
        repeat > 1
          ? ` <button type="button" data-notice-toggle="${entry.seq}" title="${expanded ? 'Replier' : 'Afficher toutes les occurrences'}" class="not-italic cursor-pointer rounded bg-sky-200 px-1 text-[10px] font-semibold text-sky-800 dark:bg-sky-800 dark:text-sky-100">×${repeat} ${expanded ? '▲' : '▼'}</button>`
          : '';
      if (expanded && repeat > 1) {
        html += `<span class="min-w-0 flex-1 italic leading-4">— ${esc(entry.text)} —${badge}`;
        for (const t of entry.times ?? []) html += `<br>${esc(noticeTime(t))}`;
        const shown = entry.times?.length ?? 0;
        if (repeat > shown) html += `<br>… (+${(repeat - shown).toLocaleString('fr-FR')})`;
        html += `</span>`;
      } else {
        html += `<span class="min-w-0 flex-1 truncate italic">— ${esc(entry.text)} —${badge}</span>`;
      }
    } else {
      for (const col of fixedColumns) html += cell(col);
      html += `<span class="min-w-0 flex-1 ${messageCell !== undefined ? 'overflow-hidden leading-4' : 'truncate'}">`;
      for (const seg of segments(message, m)) html += seg.match ? `<span class="hl">${esc(seg.text)}</span>` : esc(seg.text);
      html += '</span>';
    }
    view = { key, cls: baseClass(entry), match: highlight && !entry.notice && !!m?.test(entry.haystack), repeat: entry.repeat, expanded, html };
    viewCache.set(entry, view);
    return view;
  }

  // --- Filtres (encart de règles) -------------------------------------------------------------------
  // Encart replié : une seule ligne résume les règles (cliquer une règle l'active / la désactive),
  // les logs gardent la place. Ouvert ou replié : mémorisé pour les autres onglets et le lancement suivant.
  const FILTERS_OPEN_KEY = 'ocekour.filtres.ouverts';
  let filtersOpen = $state(readFiltersOpen());
  function readFiltersOpen() {
    try {
      return localStorage.getItem(FILTERS_OPEN_KEY) === '1';
    } catch {
      return false;
    }
  }
  function setFiltersOpen(open: boolean) {
    filtersOpen = open;
    try {
      localStorage.setItem(FILTERS_OPEN_KEY, open ? '1' : '0');
    } catch {
      // préférence non mémorisée
    }
  }
  const rules = $derived(s.rules());
  const rulesJoin = $derived(s.rulesJoin());
  const activeRuleCount = $derived(rules.filter((r) => r.enabled && r.value).length);
  const filledRules = $derived(rules.filter((r) => r.value));

  function addRule() {
    s.rules.update((list) => [...list, newRule()]);
    setFiltersOpen(true);
  }
  const removeRule = (id: string) => s.rules.update((list) => list.filter((r) => r.id !== id));
  const updateRule = (id: string, patch: Partial<LogFilterRule>) => s.rules.update((list) => list.map((r) => (r.id === id ? { ...r, ...patch } : r)));

  // --- Filtres enregistrés -----------------------------------------------------------------------
  const presets = $derived(configService.filterPresets);
  let presetName = $state('');
  const canSavePreset = $derived(!!presetName.trim() && rules.some((r) => r.value));

  /** Charge un filtre enregistré : remplace les règles, ou (`combine`) les ajoute aux règles actuelles. */
  function applyPreset(name: string, combine = false) {
    const preset = presets.find((p) => p.name === name);
    if (!preset) return;
    const added = preset.rules.map((r) => newRule(r));
    if (combine) {
      s.rules.update((list) => [...list, ...added]);
    } else {
      s.rules.set(added);
      s.rulesJoin.set(preset.join ?? 'any');
      presetName = preset.name;
    }
  }

  function saveCurrentPreset() {
    const name = presetName.trim();
    if (!name) return;
    void configService.saveFilterPreset(name, s.rules().map(({ id: _id, ...rule }) => rule), s.rulesJoin());
  }

  function deletePreset(name: string) {
    if (!name) return;
    void configService.deleteFilterPreset(name);
    if (presetName === name) presetName = '';
  }

  // --- Téléchargement de l'historique complet ---------------------------------------------------
  let dlOpen = $state(false);

  function sourceOf(target: StreamTarget, label?: string): LogDownloadSource {
    const p = streamPath(target);
    return {
      connectionId: p.connectionId,
      path: p.path,
      label,
      includePrevious: target.kind === 'container' && !!target.node.hasPrevious,
      encoding: target.kind === 'file' ? target.encoding : undefined,
    };
  }

  /** Historique complet : `filtered` applique les filtres courants, sinon tout. */
  async function download(filtered: boolean) {
    dlOpen = false;
    const api = window.ocekour?.export;
    if (!api) return;
    const search = filtered && s.search().text ? s.search() : undefined;
    const levels = filtered && s.levels().size < allLevels.length ? [...s.levels()] : undefined;
    let sources: LogDownloadSource[];
    let name: string;
    if (asm) {
      const list = asm.members().filter((m) => !filtered || !hidden.has(m.id));
      if (!list.length) {
        notifications.error('Aucune source à télécharger (toutes masquées).');
        return;
      }
      sources = list.map((m) => sourceOf(m.target, m.label));
      name = asm.target.name || 'assemblage';
    } else {
      const t = s.target as StreamTarget;
      sources = [sourceOf(t)];
      name = t.kind === 'container' ? `${t.pod}-${t.container}` : t.kind === 'topic' ? t.topic : streamLabel(t);
    }
    try {
      const result = await api.downloadLogs({ defaultName: name, filtered, search, levels, sources });
      if (!result) return;
      const lines = `${result.lines.toLocaleString('fr-FR')} ligne(s) téléchargée(s)`;
      if (result.incomplete?.length) {
        notifications.error(`${lines}, mais l'historique est incomplet (la source ne répondait plus) : ${result.incomplete.join(', ')}. Réessayez.`);
      } else {
        notifications.info(lines + (result.truncated ? ' (historique tronqué : limite de 2 000 000 lignes atteinte, les plus récentes sont gardées)' : ''));
      }
      analytics.event({ category: 'Export', action: filtered ? 'historique filtré' : 'historique complet', name: asm ? 'assemblage' : s.target.kind, value: result.lines });
    } catch (e) {
      notifications.error(e as Error);
    }
  }

  function setReorder(value: string) {
    const ms = Number(value);
    if (Number.isFinite(ms) && ms >= 0) asm?.reorderMs.set(Math.min(ms, 30_000));
  }

  const statusClass = (state: string) =>
    state === 'live'
      ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-900/50 dark:text-emerald-300'
      : state === 'error'
        ? 'bg-red-100 text-red-700 dark:bg-red-900/50 dark:text-red-300'
        : state === 'ended'
          ? 'bg-slate-200 text-slate-700 dark:bg-slate-800 dark:text-slate-300'
          : 'bg-amber-100 text-amber-700 dark:bg-amber-900/50 dark:text-amber-300';
  const statusLabel = (state: string) =>
    state === 'connecting' ? 'Connexion…' : state === 'live' ? (options.follow && !options.previous ? '● En direct' : 'Chargement…') : state === 'reconnecting' ? 'Reconnexion…' : state === 'ended' ? 'Terminé' : 'Erreur';
</script>

<svelte:window onkeydown={onGlobalKey} />

{#snippet wrapToggle(col: string, label: string)}
  <button
    type="button"
    class="rounded px-0.5 font-semibold {isWrapColumn(col)
      ? 'bg-sky-100 text-sky-700 dark:bg-sky-900 dark:text-sky-300'
      : 'text-slate-300 hover:text-sky-600 dark:text-slate-600 dark:hover:text-sky-400'}"
    aria-pressed={isWrapColumn(col)}
    aria-label={'À la ligne dans la colonne ' + label}
    title={isWrapColumn(col)
      ? 'À la ligne : cliquer pour revenir à une ligne par log'
      : 'Afficher la colonne sur plusieurs lignes : texte coupé à la largeur de la colonne, JSON indenté (enregistré dans le profil)'}
    onclick={() => actions.toggleWrap(col)}>↵</button
  >
{/snippet}

{#snippet resizer(col: string, label: string)}
  <!-- Poignée de largeur, dans l'écart à droite de la colonne. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <span
    class="absolute top-0 -right-[9px] z-10 h-full w-[6px] cursor-col-resize rounded hover:bg-sky-400/60 {drag?.col === col ? 'bg-sky-500/70' : ''}"
    title={'Largeur de « ' + label + ' » : glisser ; double-clic : largeur par défaut'}
    onpointerdown={(e) => startColumnResize(e, col)}
    ondblclick={() => resetWidth(col)}
  ></span>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col">
  <div class="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-slate-200 px-3 py-2 text-sm dark:border-slate-800">
    <div class="min-w-0 truncate">
      <span class="text-slate-500">{path.slice(0, -1).join(' / ')} /</span>
      <strong> {path[path.length - 1]}</strong>
    </div>

    <div class="flex rounded-md border border-slate-300 p-0.5 dark:border-slate-700" role="radiogroup" aria-label="Mode">
      <button type="button" role="radio" class="seg" aria-checked={options.follow} onclick={() => setMode(true)}>Suivi</button>
      <button type="button" role="radio" class="seg" aria-checked={!options.follow} onclick={() => setMode(false)}>Historique</button>
    </div>

    <label class="flex items-center gap-1.5">
      Lignes
      <select class="input py-0.5" aria-label="Nombre de lignes" onchange={(e) => setTail(e.currentTarget.value)}>
        {#each tailChoices as n (n)}<option value={n} selected={options.tailLines === n}>{n.toLocaleString('fr-FR')}</option>{/each}
        <option value="all" selected={options.tailLines === undefined}>{isTopic ? 'Tout (depuis le début)' : 'Tout'}</option>
      </select>
    </label>

    <label class="flex items-center gap-1.5">
      Depuis
      <select class="input py-0.5" aria-label="Depuis" onchange={(e) => setSince(e.currentTarget.value)}>
        {#each SINCE_CHOICES as c (c.label)}<option value={c.seconds ?? ''} selected={options.sinceSeconds === c.seconds}>{c.label}</option>{/each}
      </select>
    </label>

    {#if localFile && fileTarget}
      <label class="flex items-center gap-1.5" title="Encodage du fichier (mémorisé pour ce fichier)">
        Encodage
        <select class="input py-0.5" aria-label="Encodage" onchange={(e) => localFiles.setEncoding(fileTarget, (e.currentTarget.value || undefined) as FileEncoding | undefined)}>
          {#each ENCODINGS as enc (enc.value)}<option value={enc.value} selected={(fileTarget.encoding ?? '') === enc.value}>{enc.label}</option>{/each}
        </select>
      </label>
    {/if}

    {#if !isTopic && !fileTarget}
      <label class="flex items-center gap-1.5" class:opacity-50={!hasPrevious} title={hasPrevious ? 'Logs de l’instance précédente du conteneur' : 'Aucun redémarrage : pas de logs précédents'}>
        <input type="checkbox" checked={!!options.previous} disabled={!hasPrevious && !options.previous} onchange={(e) => setPrevious(e.currentTarget.checked)} />
        Précédent
      </label>
    {/if}

    {#if options.follow && !options.previous}
      <button type="button" class="btn" onclick={() => s.paused.set(!s.paused())}>{s.paused() ? '▶ Reprendre' : '⏸ Pause'}</button>
    {/if}
    <button type="button" class="btn" onclick={clear}>Effacer</button>
    <button type="button" class="btn" title="Relancer le flux" onclick={() => s.start()}>⟳</button>
    {#if isTopic}
      <button
        type="button"
        class="btn"
        role="switch"
        aria-checked={offsetsOpen}
        title="Offsets de chaque partition sur le broker (début, dernier message, retard de l'onglet)"
        onclick={toggleOffsets}>{offsetsOpen ? '▾' : '▸'} Offsets</button
      >
    {/if}
    <div class="relative">
      <div class="flex">
        <button
          type="button"
          class="btn rounded-r-none"
          title="Copier dans le presse-papiers toutes les lignes chargées dans l'onglet (filtres ignorés)"
          disabled={!loadedCount}
          onclick={() => copyLines('all', 'text')}>Copier tout</button
        >
        <button
          type="button"
          class="btn rounded-l-none border-l-0 px-1.5"
          aria-haspopup="true"
          aria-expanded={copyOpen}
          aria-label="Autres copies"
          title="Autres copies : NDJSON, lignes affichées (filtres compris), sélection (Ctrl+C ; Maj+clic pour une plage, Ctrl+A pour tout)"
          disabled={!loadedCount}
          onclick={() => (copyOpen = !copyOpen)}>▾</button
        >
      </div>
      {#if copyOpen}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="fixed inset-0 z-10" onclick={() => (copyOpen = false)}></div>
        <div class="absolute z-20 mt-1 flex min-w-72 flex-col rounded-md border border-slate-200 bg-white py-1 text-sm shadow-lg dark:border-slate-700 dark:bg-slate-900">
          <span class="px-3 pt-1 text-xs text-slate-500">Tout l'onglet (filtres ignorés) : {loadedCount.toLocaleString('fr-FR')} ligne(s) chargée(s)</span>
          <button type="button" class="px-3 py-1.5 text-left hover:bg-slate-100 dark:hover:bg-slate-800" onclick={() => copyLines('all', 'text')}>Tout, texte</button>
          <button type="button" class="px-3 py-1.5 text-left hover:bg-slate-100 dark:hover:bg-slate-800" onclick={() => copyLines('all', 'ndjson')}>Tout, NDJSON</button>
          <span class="mt-1 border-t border-slate-100 px-3 pt-1.5 text-xs text-slate-500 dark:border-slate-800">Sélection : {selectedCount ? `${selectedCount.toLocaleString('fr-FR')} ligne(s)` : 'aucune (cliquer une ligne, Maj+clic pour une plage)'}</span>
          <button type="button" class="px-3 py-1.5 text-left hover:bg-slate-100 disabled:opacity-50 dark:hover:bg-slate-800" disabled={!selectedCount} onclick={() => copyLines('selection', 'text')}
            >Sélection, texte <span class="float-right text-xs text-slate-400">Ctrl+C</span></button
          >
          <button type="button" class="px-3 py-1.5 text-left hover:bg-slate-100 disabled:opacity-50 dark:hover:bg-slate-800" disabled={!selectedCount} onclick={() => copyLines('selection', 'ndjson')}>Sélection, NDJSON</button>
          <span class="mt-1 border-t border-slate-100 px-3 pt-1.5 text-xs text-slate-500 dark:border-slate-800">Lignes affichées (filtres compris) : {rowCount.toLocaleString('fr-FR')}</span>
          <button type="button" class="px-3 py-1.5 text-left hover:bg-slate-100 dark:hover:bg-slate-800" onclick={() => copyLines('shown', 'text')}>Lignes affichées, texte</button>
          <button type="button" class="px-3 py-1.5 text-left hover:bg-slate-100 dark:hover:bg-slate-800" onclick={() => copyLines('shown', 'ndjson')}>Lignes affichées, NDJSON</button>
        </div>
      {/if}
    </div>
    <button type="button" class="btn" title="Enregistrer les lignes affichées (filtres compris) en NDJSON ou en texte" disabled={!rowCount} onclick={exportLines}>Exporter…</button>
    <div class="relative">
      <button type="button" class="btn" title="Télécharger l'historique complet depuis la création du/des pod(s)" onclick={() => (dlOpen = !dlOpen)}>Télécharger…</button>
      {#if dlOpen}
        <div class="absolute z-20 mt-1 flex min-w-48 flex-col rounded-md border border-slate-200 bg-white text-sm shadow-lg dark:border-slate-700 dark:bg-slate-900">
          <button type="button" class="px-3 py-1.5 text-left hover:bg-slate-100 dark:hover:bg-slate-800" onclick={() => download(false)}>Tout l'historique</button>
          <button type="button" class="px-3 py-1.5 text-left hover:bg-slate-100 dark:hover:bg-slate-800" title="Historique complet, filtres actuels appliqués (recherche, niveaux, sources)" onclick={() => download(true)}
            >Historique filtré</button
          >
        </div>
      {/if}
    </div>
    <button
      type="button"
      class="btn"
      disabled={localFile}
      title={localFile ? 'Fichier local : pas de lien (chemin propre à ce poste). Utilisez « Exporter ».' : 'Copier un lien vers cette vue (sans secret), à coller dans Ocekour'}
      onclick={() => share.copyLink(s)}>🔗 Lien</button
    >
    <button
      type="button"
      class="btn py-0.5 text-xs"
      title={'Workload ' + profile.key + '\nProfils appliqués : ' + (profile.matches.join(', ') || 'aucun')}
      onclick={oneditconfig}>Profil : {profile.matches[0] ?? 'aucun'}</button
    >

    <div class="ml-auto flex items-center gap-2 text-xs text-slate-500">
      <span class="inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 font-medium {statusClass(status.state)}">{statusLabel(status.state)}</span>
      <span>{rowCount.toLocaleString('fr-FR')} lignes</span>
      {#if options.follow && status.state === 'live'}<span title="Lignes reçues par seconde">· {s.rate()}/s</span>{/if}
      {#if at(frame, s.buffer.dropped)}<span title="Retirées de la mémoire (taille du tampon)">· {s.buffer.dropped.toLocaleString('fr-FR')} retirées</span>{/if}
      {#if s.paused()}<span class="font-medium text-amber-600">· en pause</span>{/if}
    </div>
  </div>

  {#if status.message && status.state !== 'live'}
    <div
      role="status"
      class="flex flex-wrap items-center gap-2 border-b px-3 py-1.5 text-sm {status.state === 'error'
        ? 'border-red-200 bg-red-50 text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300'
        : 'border-slate-200 bg-slate-50 text-slate-600 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'}"
    >
      <span>{status.message}</span>
      {#each status.replacements ?? [] as pod (pod)}
        <button type="button" class="btn py-0" onclick={() => onswitchpod(pod)}>Ouvrir {pod}</button>
      {/each}
    </div>
  {/if}

  <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 border-b border-slate-200 px-3 py-1.5 text-sm dark:border-slate-800">
    <div class="flex min-w-64 flex-1 items-center gap-1">
      <input
        bind:this={searchInput}
        type="search"
        class="input min-w-0 flex-1 font-mono"
        class:border-red-500!={!!searchError}
        placeholder="Rechercher (Ctrl+F)…"
        aria-label="Rechercher dans les logs"
        title={searchError ?? ''}
        value={search.text}
        oninput={(e) => setSearch({ text: e.currentTarget.value })}
        onkeydown={(e) => {
          if (e.key === 'Enter' && mode === 'highlight') nextMatch(e.shiftKey ? -1 : 1);
          else if (e.key === 'Escape') setSearch({ text: '' });
        }}
      />
      <button type="button" class="seg" title="Respecter la casse" aria-checked={search.caseSensitive} role="switch" onclick={() => setSearch({ caseSensitive: !search.caseSensitive })}>Aa</button>
      <button type="button" class="seg font-mono" title="Expression régulière" aria-checked={search.regex} role="switch" onclick={() => setSearch({ regex: !search.regex })}>.*</button>
    </div>

    <div class="flex rounded-md border border-slate-300 p-0.5 dark:border-slate-700" role="radiogroup" aria-label="Mode de recherche">
      <button type="button" role="radio" class="seg" aria-checked={mode === 'filter'} onclick={() => s.searchMode.set('filter')} title="Masquer les lignes qui ne correspondent pas">Filtrer</button>
      <button type="button" role="radio" class="seg" aria-checked={mode === 'highlight'} onclick={() => s.searchMode.set('highlight')} title="Tout afficher, surligner les correspondances">Surligner</button>
    </div>

    {#if mode === 'highlight' && matcher}
      <span class="flex items-center gap-1 text-xs text-slate-500">
        {matchCount.toLocaleString('fr-FR')} résultat(s)
        <button type="button" class="btn px-1.5 py-0" title="Précédent (Maj+F3)" onclick={() => nextMatch(-1)}>↑</button>
        <button type="button" class="btn px-1.5 py-0" title="Suivant (F3)" onclick={() => nextMatch(1)}>↓</button>
      </span>
    {/if}
    {#if mode === 'filter' && selected && (matcher || s.levels().size < allLevels.length)}
      <button type="button" class="btn py-0.5 text-xs" title="Revoir cette ligne dans le flux complet" onclick={showContext}>Afficher le contexte</button>
    {/if}

    <div class="flex flex-wrap items-center gap-1 text-xs" role="group" aria-label="Niveaux (Ctrl+clic : celui-ci seulement)">
      {#each allLevels as level (level)}
        {#if levelCounts[level] || !s.levels().has(level)}
          <button
            type="button"
            class="rounded-full border px-2 py-0.5 tabular-nums {s.levels().has(level)
              ? 'border-slate-300 dark:border-slate-600 ' + LEVEL_CLASS[level]
              : 'border-dashed border-slate-300 text-slate-400 line-through dark:border-slate-700'}"
            aria-pressed={s.levels().has(level)}
            title="Clic : afficher / masquer · Ctrl+clic : ce niveau seulement"
            onclick={(e) => toggleLevel(level, e)}
          >
            {level === 'unknown' ? 'autre' : level.toUpperCase()}
            {(levelCounts[level] ?? 0).toLocaleString('fr-FR')}
          </button>
        {/if}
      {/each}
    </div>

    <button
      type="button"
      class="seg text-xs"
      role="switch"
      aria-checked={filtersOpen}
      title={filtersOpen ? 'Replier les filtres' : 'Masquer / garder des lignes par champ (exact ou regex)'}
      onclick={() => setFiltersOpen(!filtersOpen)}
    >
      <span class="mr-0.5 inline-block text-[10px]">{filtersOpen ? '▾' : '▸'}</span>
      Filtres
      {#if activeRuleCount}<span class="ml-1 rounded-full bg-sky-600 px-1.5 text-[10px] font-semibold text-white">{activeRuleCount}</span>{/if}
    </button>
  </div>

  {#snippet joinSwitch()}
    <span class="text-slate-500">Combiner :</span>
    <div class="flex rounded border border-slate-300 dark:border-slate-700" role="radiogroup" aria-label="Combinaison des règles">
      <button type="button" role="radio" class="seg" aria-checked={rulesJoin === 'any'} title="Une ligne est gardée (ou masquée) si au moins une règle correspond" onclick={() => s.rulesJoin.set('any')}>OU</button>
      <button type="button" role="radio" class="seg" aria-checked={rulesJoin === 'all'} title="Une ligne est gardée (ou masquée) seulement si toutes les règles correspondent" onclick={() => s.rulesJoin.set('all')}>ET</button>
    </div>
  {/snippet}

  {#if isTopic && offsetsOpen}
    <div class="max-h-[30vh] overflow-y-auto border-b border-slate-200 px-3 py-2 text-xs dark:border-slate-800" aria-label="Offsets par partition">
      <div class="mb-1 flex items-center gap-2 text-slate-500">
        <span class="font-medium text-slate-700 dark:text-slate-200">Offsets par partition</span>
        <span>· sur le broker, relus toutes les 5 s{offsetsAt ? ` (${new Date(offsetsAt).toLocaleTimeString('fr-FR')})` : ''}</span>
        <button type="button" class="btn px-1.5 py-0" title="Relire maintenant" onclick={() => refreshOffsets()}>⟳</button>
        <span class="flex-1"></span>
        <button type="button" class="btn px-1.5 py-0" title="Fermer" onclick={toggleOffsets}>✕</button>
      </div>
      {#if offsetsError}
        <p class="text-red-600 dark:text-red-400" role="alert">{offsetsError}</p>
      {:else if !brokerOffsets}
        <p class="text-slate-500">Lecture des offsets…</p>
      {:else}
        <table class="w-auto font-mono tabular-nums">
          <thead class="text-left text-slate-500">
            <tr>
              <th class="pr-6 font-normal">partition</th>
              <th class="pr-6 text-right font-normal" title="Plus ancien offset encore présent (rétention)">début</th>
              <th class="pr-6 text-right font-normal" title="Offset du dernier message écrit">dernier</th>
              <th class="pr-6 text-right font-normal" title="Messages présents sur le broker">messages</th>
              <th class="pr-6 text-right font-normal" title="Dernier offset de cette partition chargé dans l'onglet">chargé</th>
              <th class="pr-6 text-right font-normal" title="Messages écrits après le dernier chargé">retard</th>
              <th class="text-right font-normal">leader</th>
            </tr>
          </thead>
          <tbody>
            {#each offsetRows as r (r.partition)}
              <tr>
                <td class="pr-6">{r.partition}</td>
                <td class="pr-6 text-right">{fmt(r.start)}</td>
                <td class="pr-6 text-right font-semibold">{fmt(r.last)}</td>
                <td class="pr-6 text-right">{fmt(r.messages)}</td>
                <td class="pr-6 text-right">{fmt(r.loaded)}</td>
                <td class="pr-6 text-right {r.behind ? 'text-amber-600 dark:text-amber-400' : 'text-slate-400'}">{fmt(r.behind)}</td>
                <td class="text-right text-slate-400">{r.leader}</td>
              </tr>
            {/each}
          </tbody>
          {#if offsetRows.length > 1}
            <tfoot class="border-t border-slate-200 text-slate-500 dark:border-slate-700">
              <tr>
                <td class="pr-6">total</td>
                <td></td>
                <td></td>
                <td class="pr-6 text-right">{fmt(offsetTotals.messages)}</td>
                <td></td>
                <td class="pr-6 text-right">{fmt(offsetTotals.behind)}</td>
                <td></td>
              </tr>
            </tfoot>
          {/if}
        </table>
      {/if}
    </div>
  {/if}

  {#if filtersOpen}
    <div class="flex max-h-[30vh] flex-col gap-1.5 overflow-y-auto border-b border-slate-200 px-3 py-2 text-xs dark:border-slate-800">
      <div class="flex flex-wrap items-center gap-1.5 border-b border-slate-100 pb-1.5 dark:border-slate-800/60">
        <button type="button" class="btn px-1.5 py-0.5" title="Replier les filtres (les règles restent appliquées)" aria-expanded="true" onclick={() => setFiltersOpen(false)}>▴ Replier</button>
        {@render joinSwitch()}
        <span class="mx-1 text-slate-300 dark:text-slate-700">|</span>
        <span class="text-slate-500">Filtre enregistré :</span>
        <select class="input w-40 py-0.5" aria-label="Charger un filtre enregistré (remplace les règles)" title="Remplace les règles actuelles" value={presetName} onchange={(e) => applyPreset(e.currentTarget.value)}>
          <option value="">— aucun —</option>
          {#each presets as preset (preset.name)}<option value={preset.name}>{preset.name}</option>{/each}
        </select>
        {#if presets.length}
          <select class="input w-36 py-0.5" aria-label="Ajouter un filtre enregistré aux règles actuelles" title="Ajoute ses règles à celles déjà là (filtres combinés)" value="" onchange={(e) => { applyPreset(e.currentTarget.value, true); e.currentTarget.value = ''; }}>
            <option value="">+ Combiner avec…</option>
            {#each presets as preset (preset.name)}<option value={preset.name}>{preset.name}</option>{/each}
          </select>
        {/if}
        {#if presetName && presets.length}
          <button type="button" class="btn px-1.5 py-0.5 text-slate-400 hover:text-red-500" title="Supprimer ce filtre enregistré" onclick={() => deletePreset(presetName)}>Supprimer</button>
        {/if}
        <span class="mx-1 text-slate-300 dark:text-slate-700">|</span>
        <input class="input w-36 py-0.5" placeholder="nom du filtre" aria-label="Nom du filtre à enregistrer" bind:value={presetName} onkeydown={(e) => e.key === 'Enter' && saveCurrentPreset()} />
        <button type="button" class="btn py-0.5" title="Enregistrer les règles actuelles et leur combinaison sous ce nom (réutilisable dans tous les onglets)" disabled={!canSavePreset} onclick={saveCurrentPreset}>Enregistrer</button>
      </div>
      {#each rules as rule (rule.id)}
        <div class="flex flex-wrap items-center gap-1.5">
          <input type="checkbox" checked={rule.enabled} aria-label="Règle active" onchange={(e) => updateRule(rule.id, { enabled: e.currentTarget.checked })} />
          <select class="input py-0.5" value={rule.action} aria-label="Action" onchange={(e) => updateRule(rule.id, { action: e.currentTarget.value as LogFilterRule['action'] })}>
            <option value="hide">Masquer</option>
            <option value="only">Garder seul</option>
          </select>
          <input class="input w-40 py-0.5 font-mono" list="filtre-champs" placeholder="champ (ex. path)" value={rule.field} aria-label="Champ" onchange={(e) => updateRule(rule.id, { field: e.currentTarget.value })} />
          <select class="input py-0.5" value={rule.mode} aria-label="Comparaison" onchange={(e) => updateRule(rule.id, { mode: e.currentTarget.value as LogFilterRule['mode'] })}>
            <option value="contains">contient</option>
            <option value="exact">exact</option>
            <option value="regex">regex</option>
          </select>
          <input
            class="input min-w-0 flex-1 py-0.5 font-mono"
            class:border-red-500!={!!ruleError(rule)}
            placeholder="valeur"
            title={ruleError(rule) ?? ''}
            value={rule.value}
            aria-label="Valeur"
            oninput={(e) => updateRule(rule.id, { value: e.currentTarget.value })}
          />
          <button type="button" class="seg" role="switch" title="Respecter la casse" aria-checked={rule.caseSensitive} onclick={() => updateRule(rule.id, { caseSensitive: !rule.caseSensitive })}>Aa</button>
          <button type="button" class="btn px-1.5 py-0.5 text-slate-400 hover:text-red-500" title="Supprimer la règle" onclick={() => removeRule(rule.id)}>✕</button>
        </div>
      {/each}
      <datalist id="filtre-champs">
        <option value="@message"></option>
        <option value="@line"></option>
        {#each profile.columns as col (col)}<option value={col}></option>{/each}
      </datalist>
      <div class="flex items-center gap-2">
        <button type="button" class="btn py-0.5" onclick={addRule}>+ Ajouter une règle</button>
        {#if rules.length}<button type="button" class="btn py-0.5" onclick={() => s.rules.set([])}>Tout effacer</button>{/if}
        <span class="text-slate-500">Masquer = liste noire · Garder seul = liste blanche · OU : une règle suffit, ET : toutes · champ <code>path</code>, <code>@message</code> ou <code>@line</code>.</span>
      </div>
    </div>
  {:else if filledRules.length}
    <!-- Encart replié : une ligne, les logs gardent la place. -->
    <div class="flex items-center gap-1.5 overflow-hidden border-b border-slate-200 px-3 py-1 text-xs dark:border-slate-800">
      <button type="button" class="btn shrink-0 px-1.5 py-0.5" title="Déplier les filtres" aria-expanded="false" onclick={() => setFiltersOpen(true)}>▸ Filtres</button>
      {#if activeRuleCount > 1}<span class="shrink-0 text-slate-500" title="Combinaison des règles actives">{rulesJoin === 'all' ? 'ET' : 'OU'}</span>{/if}
      <div class="flex min-w-0 flex-1 gap-1 overflow-x-auto">
        {#each filledRules as rule (rule.id)}
          <button
            type="button"
            role="switch"
            aria-checked={rule.enabled}
            class="shrink-0 rounded border px-1.5 py-0.5 font-mono whitespace-nowrap {rule.enabled
              ? rule.action === 'hide'
                ? 'border-red-300 text-red-700 dark:border-red-800 dark:text-red-300'
                : 'border-sky-300 text-sky-700 dark:border-sky-800 dark:text-sky-300'
              : 'border-slate-200 text-slate-400 line-through dark:border-slate-800'}"
            title={(rule.enabled ? 'Désactiver' : 'Activer') + ' : ' + describeRule(rule)}
            onclick={() => updateRule(rule.id, { enabled: !rule.enabled })}>{describeRule(rule)}</button
          >
        {/each}
      </div>
    </div>
  {/if}

  {#if asm}
    <div class="flex flex-wrap items-center gap-2 border-b border-slate-200 px-3 py-1.5 text-xs dark:border-slate-800">
      <input class="input w-40 py-0.5" placeholder="Assemblage" value={asm.target.name ?? ''} aria-label="Nom de l'assemblage" onchange={(e) => asm.rename(e.currentTarget.value)} />
      <span class="text-slate-500">Sources :</span>
      {#each members as m (m.id)}
        <span class="inline-flex items-center gap-1 rounded border px-1.5 py-0.5" style:border-color={m.color}>
          <input type="checkbox" checked={!hidden.has(m.id)} aria-label={'Afficher ' + m.label} onchange={() => asm.toggleSource(m.id)} />
          <span class="inline-block h-2 w-2 shrink-0 rounded-full" style:background={m.color}></span>
          <span class="max-w-40 truncate" title={m.label}>{m.label}</span>
          <button type="button" class="text-slate-400 hover:text-red-500" title={'Retirer ' + m.label} onclick={() => asm.removeMember(m.id)}>✕</button>
        </span>
      {/each}
      {#if !members.length}<span class="text-slate-500 italic">Cliquez un conteneur ou un topic dans la liste de gauche pour l'ajouter.</span>{/if}
      <label class="ml-auto flex items-center gap-1.5 text-slate-500" title="0 = ordre d'arrivée">
        Réordonner (ms)
        <input type="number" class="input w-20 py-0.5" min="0" max="30000" step="500" value={reorderMs} onchange={(e) => setReorder(e.currentTarget.value)} />
      </label>
    </div>
  {/if}

  <div class="flex min-h-0 flex-1">
    <div class="relative flex min-w-0 flex-1 flex-col">
      <div class="flex h-6 shrink-0 items-center gap-3 overflow-hidden border-b border-slate-200 bg-slate-50 px-3 font-mono text-xs text-slate-500 dark:border-slate-800 dark:bg-slate-900">
        {#each fixedColumns as col (col)}
          <!-- Glisser l'en-tête sur un autre pour réordonner les colonnes. -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span
            class="group/col relative flex shrink-0 items-center gap-1 rounded-sm {col === '@part' || col === '@offset' ? 'justify-end' : ''} {dropTarget === col && draggedColumn !== col
              ? 'outline-2 outline-sky-500'
              : ''} {draggedColumn === col ? 'opacity-40' : ''}"
            style:width="{widthOf(col)}px"
            draggable="true"
            ondragstart={(e) => {
              // Redimensionnement en cours (poignée) : pas de déplacement.
              if (drag) return e.preventDefault();
              draggedColumn = col;
              e.dataTransfer?.setData('text/plain', col);
              if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
            }}
            ondragover={(e) => {
              if (!draggedColumn) return;
              e.preventDefault();
              dropTarget = col;
            }}
            ondragleave={() => dropTarget === col && (dropTarget = null)}
            ondrop={(e) => {
              e.preventDefault();
              if (draggedColumn && draggedColumn !== col) placeColumn(draggedColumn, col);
              draggedColumn = dropTarget = null;
            }}
            ondragend={() => (draggedColumn = dropTarget = null)}
          >
            <span class="cursor-grab truncate" title={(col in COLUMN_LABELS ? columnLabel(col) : col) + ' — glisser pour déplacer la colonne'}>{col === '@part' ? 'part.' : columnLabel(col)}</span>
            {#if !(col in COLUMN_LABELS)}
              {@render wrapToggle(col, col)}
              <button type="button" class="hidden text-slate-400 group-hover/col:inline hover:text-red-500" title={'Retirer la colonne ' + col + ' du profil'} onclick={() => actions.toggleColumn(col)}>✕</button>
            {/if}
            {@render resizer(col, columnLabel(col))}
          </span>
        {/each}
        <span class="group/col flex min-w-0 flex-1 items-center gap-1">message {@render wrapToggle(MESSAGE_COLUMN, 'message')}</span>
        <button
          type="button"
          class="shrink-0 rounded px-1 text-slate-400 hover:bg-slate-200 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
          aria-haspopup="true"
          aria-expanded={columnsMenu}
          title="Colonnes : afficher, masquer, réordonner"
          onclick={() => (columnsMenu = !columnsMenu)}>Colonnes ▾</button
        >
      </div>

      {#if columnsMenu}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="fixed inset-0 z-20" onclick={() => (columnsMenu = false)}></div>
        <div
          class="absolute top-6 right-2 z-30 w-72 rounded border border-slate-200 bg-white p-2 text-xs shadow-lg dark:border-slate-700 dark:bg-slate-900"
          role="dialog"
          aria-label="Colonnes"
          tabindex="-1"
          onkeydown={(e) => e.key === 'Escape' && (columnsMenu = false)}
        >
          <p class="mb-1.5 text-slate-500">Cocher pour afficher ; flèches ou glisser l'en-tête pour l'ordre (de gauche à droite).</p>
          <ul class="flex flex-col gap-0.5">
            {#each allColumns as col, i (col)}
              <li class="flex items-center gap-1.5 rounded px-1 py-0.5 hover:bg-slate-50 dark:hover:bg-slate-800">
                <input type="checkbox" checked={!layout.hidden.includes(col)} aria-label={'Afficher ' + columnLabel(col)} onchange={() => toggleHidden(col)} />
                <span class="min-w-0 flex-1 truncate {col in COLUMN_LABELS ? '' : 'font-mono'}" title={col}>{columnLabel(col)}</span>
                <button type="button" class="btn px-1 py-0" title="Vers la gauche" aria-label={'Déplacer ' + columnLabel(col) + ' vers la gauche'} disabled={i === 0} onclick={() => shiftColumn(col, -1)}>↑</button>
                <button type="button" class="btn px-1 py-0" title="Vers la droite" aria-label={'Déplacer ' + columnLabel(col) + ' vers la droite'} disabled={i === allColumns.length - 1} onclick={() => shiftColumn(col, 1)}
                  >↓</button
                >
              </li>
            {/each}
            <li class="flex items-center gap-1.5 px-1 py-0.5 text-slate-400"><input type="checkbox" checked disabled aria-label="message" /> message <span class="ml-auto">toujours en dernier</span></li>
          </ul>
          <div class="mt-2 flex items-center gap-2 border-t border-slate-100 pt-2 dark:border-slate-800">
            <button type="button" class="btn py-0.5" disabled={!layout.order.length && !layout.hidden.length} onclick={resetLayout}>Réinitialiser</button>
            <span class="flex-1 text-slate-400">{isAssembly ? 'Pour cet onglet.' : 'Enregistré dans le profil.'}</span>
            <button type="button" class="btn py-0.5" onclick={() => (columnsMenu = false)}>Fermer</button>
          </div>
        </div>
      {/if}

      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        bind:this={viewport}
        bind:clientWidth={viewportWidth}
        tabindex="0"
        role="log"
        aria-label="Lignes de log"
        class="min-h-0 flex-1 overflow-x-hidden overflow-y-auto font-mono text-xs [scrollbar-gutter:stable] focus-visible:outline-none"
        onscroll={onScroll}
        onkeydown={onKey}
      >
        <div class="relative w-full" style:height="{total}px">
          <div class="absolute inset-x-0 top-0" style:transform="translateY({offset}px)">
            {#each visible as item (item.entry.seq)}
              {@const v = row(item.entry)}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div
                class="flex cursor-default gap-3 px-3 whitespace-pre [contain:strict] {item.entry.seq === s.selectedSeq()
                  ? 'bg-sky-100 dark:bg-sky-900/60'
                  : selection && item.index >= selection.from && item.index <= selection.to
                    ? 'bg-sky-50 dark:bg-sky-950/70'
                    : v.cls}"
                class:items-center={item.height === ROW_HEIGHT}
                class:items-start={item.height !== ROW_HEIGHT}
                class:match-row={v.match}
                style:height="{item.height}px"
                style:padding-block={item.height !== ROW_HEIGHT ? '2px' : null}
                onclick={(e) => onRowClick(item.index, e)}
              >
                {@html v.html}
              </div>
            {/each}
          </div>
        </div>
      </div>

      {#if newLines > 0}
        <button type="button" class="btn-primary absolute right-6 bottom-4 shadow-lg" onclick={scrollToBottom}>↓ {newLines.toLocaleString('fr-FR')} nouvelle(s) ligne(s)</button>
      {/if}
    </div>
    {#if selected}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="w-1 shrink-0 cursor-col-resize bg-slate-200 hover:bg-sky-400 dark:bg-slate-800" role="separator" aria-orientation="vertical" aria-label="Redimensionner le détail" onpointerdown={startResize}></div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="flex min-h-0 shrink-0 flex-col bg-white dark:bg-slate-950" style:width="{detailWidth}px" onkeydown={(e) => e.key === 'Escape' && s.selectedSeq.set(null)}>
        <LogDetail entry={selected} highlight={matcher} expand={profile.expand} parseNestedDefault={profile.parseNested} onclose={() => s.selectedSeq.set(null)} />
      </div>
    {/if}
  </div>
</div>

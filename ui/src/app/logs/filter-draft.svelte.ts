import type { FilterPreset } from '../../../shared/api';
import { addValueRule, type LogFilterRule, newRule, type RuleAction, type RulesJoin } from './log-filters';

/** Filtre en cours de création ou de modification. */
export interface FilterDraft {
  /** Filtre enregistré modifié ; `null` : nouveau filtre, ou filtre sans nom de l'onglet. */
  original: string | null;
  name: string;
  join: RulesJoin;
  rules: LogFilterRule[];
}

/**
 * Saisie de l'éditeur de filtres, portée par la session de l'onglet : elle survit au passage
 * d'un onglet à l'autre, et la vue l'applique en direct aux lignes.
 */
export class FilterDraftState {
  current = $state<FilterDraft | null>(null);

  editPreset(p: FilterPreset) {
    this.current = { original: p.name, name: p.name, join: p.join ?? 'any', rules: p.rules.map((r) => newRule(r)) };
  }

  /** Filtre sans nom de l'onglet, ou une première règle à remplir. */
  editTabRules(rules: readonly LogFilterRule[], join: RulesJoin) {
    const filled = rules.filter((r) => r.value).map((r) => ({ ...r }));
    this.current = { original: null, name: '', join, rules: filled.length ? filled : [newRule()] };
  }

  /** « Masquer / Garder cette valeur » : ajoutée au filtre ouvert, sinon au filtre sans nom. */
  addValue(field: string, value: string, action: RuleAction, tabRules: readonly LogFilterRule[], tabJoin: RulesJoin) {
    if (!this.current) this.editTabRules(tabRules, tabJoin);
    const draft = this.current!;
    Object.assign(draft, addValueRule(draft, field, value, action));
  }

  close() {
    this.current = null;
  }
}

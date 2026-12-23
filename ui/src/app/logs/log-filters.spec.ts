import { addValueRule, appliedFilters, compileFilters, compileRules, describeRule, fieldValue, filtersAccept, newRule, ruleError, rulesAccept, usableFilters } from './log-filters';
import { LogBuffer } from './log-buffer';

const buffer = new LogBuffer(50);
buffer.push([
  { text: '{"level":"info","msg":"ok","path":"/health"}' },
  { text: '{"level":"error","msg":"boom","path":"/api/pay"}' },
  { text: 'texte simple sans json' },
]);
const [health, pay, plain] = buffer.entries;

describe('log-filters', () => {
  it('résout la valeur d’un champ, du message et de la ligne brute', () => {
    expect(fieldValue(health, 'path')).toBe('/health');
    expect(fieldValue(pay, 'path')).toBe('/api/pay');
    expect(fieldValue(plain, 'path')).toBeUndefined();
    expect(fieldValue(health, '@message')).toBe('ok');
    expect(fieldValue(plain, '@line')).toBe('texte simple sans json');
  });

  it('masque (liste noire) les lignes dont le champ correspond', () => {
    const rules = compileRules([newRule({ field: 'path', mode: 'exact', value: '/health' })]);
    expect(rulesAccept(health, rules)).toBe(false); // masquée
    expect(rulesAccept(pay, rules)).toBe(true);
    expect(rulesAccept(plain, rules)).toBe(true); // champ absent : pas masquée
  });

  it('regex sur un champ', () => {
    const rules = compileRules([newRule({ field: 'path', mode: 'regex', value: '^/api/' })]);
    expect(rulesAccept(pay, rules)).toBe(false);
    expect(rulesAccept(health, rules)).toBe(true);
  });

  it('garde seul (liste blanche) : ne garde que les correspondances', () => {
    const rules = compileRules([
      newRule({ field: 'path', mode: 'contains', value: 'api', action: 'only' }),
    ]);
    expect(rulesAccept(pay, rules)).toBe(true);
    expect(rulesAccept(health, rules)).toBe(false);
    expect(rulesAccept(plain, rules)).toBe(false); // champ absent : exclue par la liste blanche
  });

  it('la liste noire l’emporte sur la liste blanche', () => {
    const rules = compileRules([
      newRule({ field: '@line', mode: 'contains', value: 'level', action: 'only' }),
      newRule({ field: 'level', mode: 'exact', value: 'error', action: 'hide' }),
    ]);
    expect(rulesAccept(health, rules)).toBe(true);
    expect(rulesAccept(pay, rules)).toBe(false); // gardée par only, puis masquée par hide
  });

  it('garde seul combiné : OU (une règle suffit) ou ET (toutes)', () => {
    const rules = compileRules([
      newRule({ field: 'level', mode: 'exact', value: 'error', action: 'only' }),
      newRule({ field: 'path', mode: 'contains', value: 'health', action: 'only' }),
    ]);
    expect([health, pay, plain].map((e) => rulesAccept(e, rules, 'any'))).toEqual([true, true, false]);
    expect([health, pay, plain].map((e) => rulesAccept(e, rules))).toEqual([true, true, false]); // OU par défaut
    expect([health, pay, plain].map((e) => rulesAccept(e, rules, 'all'))).toEqual([false, false, false]);
    const both = compileRules([
      newRule({ field: 'level', mode: 'exact', value: 'error', action: 'only' }),
      newRule({ field: 'path', mode: 'contains', value: 'api', action: 'only' }),
    ]);
    expect([health, pay, plain].map((e) => rulesAccept(e, both, 'all'))).toEqual([false, true, false]);
  });

  it('masquer combiné : OU masque dès qu’une règle correspond, ET seulement si toutes', () => {
    const rules = compileRules([
      newRule({ field: 'level', mode: 'exact', value: 'info' }),
      newRule({ field: 'path', mode: 'exact', value: '/health' }),
    ]);
    const other = compileRules([
      newRule({ field: 'level', mode: 'exact', value: 'info' }),
      newRule({ field: 'path', mode: 'exact', value: '/api/pay' }),
    ]);
    expect(rulesAccept(health, rules, 'all')).toBe(false); // info ET /health : masquée
    expect(rulesAccept(health, other, 'all')).toBe(true); // info mais pas /api/pay : gardée
    expect(rulesAccept(health, other, 'any')).toBe(false); // info suffit en OU
    expect(rulesAccept(plain, rules, 'all')).toBe(true);
  });

  it('ET : garder seul puis masquer, chacun combiné', () => {
    const rules = compileRules([
      newRule({ field: '@line', mode: 'contains', value: 'level', action: 'only' }),
      newRule({ field: '@line', mode: 'contains', value: 'path', action: 'only' }),
      newRule({ field: 'level', mode: 'exact', value: 'error' }),
    ]);
    expect([health, pay, plain].map((e) => rulesAccept(e, rules, 'all'))).toEqual([true, false, false]);
  });

  it('filtres combinés : chacun garde ses règles, une ligne doit passer tous les filtres', () => {
    const errors = { rules: [newRule({ field: 'level', mode: 'exact', value: 'error', action: 'only' })] };
    const api = { rules: [newRule({ field: 'path', value: '/api', action: 'only' }), newRule({ field: 'path', value: '/health', action: 'only' })] };
    const noHealth = { rules: [newRule({ field: 'path', value: '/health' })] };
    const shown = (...filters: Parameters<typeof compileFilters>[0]) => [health, pay, plain].map((e) => filtersAccept(e, compileFilters(filters)));
    expect(shown(api)).toEqual([true, true, false]);
    // Les règles de `errors` ne s'ajoutent pas (OU) à celles de `api` : les deux filtres s'appliquent.
    expect(shown(api, errors)).toEqual([false, true, false]);
    expect(shown(api, noHealth)).toEqual([false, true, false]);
  });

  it('aucun filtre actif (ou filtre vide) : toutes les lignes', () => {
    expect([health, pay, plain].every((e) => filtersAccept(e, compileFilters([])))).toBe(true);
    expect(compileFilters([{ rules: [] }, { rules: [newRule()] }])).toHaveLength(0);
  });

  it('téléchargement filtré : transmet seulement les règles appliquées à l’affichage', () => {
    const rule = newRule({ field: 'level', mode: 'exact', value: 'error', action: 'only' });
    const { id: _id, ...stored } = rule;
    const ignored = [newRule(), newRule({ value: 'x', enabled: false }), newRule({ value: '(', mode: 'regex' })];
    expect(usableFilters([{ rules: [rule, ...ignored], join: 'all' }, { rules: ignored }])).toEqual([{ rules: [stored], join: 'all' }]);
  });

  it('filtre ouvert dans l’éditeur : remplace sa version enregistrée, coché ou non', () => {
    const [a, b, tab, edited] = ['a', 'b', 'tab', 'edited'].map((value) => [newRule({ value })]);
    const presets = [{ name: 'A', rules: a }, { name: 'B', rules: b }];
    const values = (...args: Parameters<typeof appliedFilters>) => appliedFilters(...args).map((f) => f.rules[0].value);
    expect(values(presets, ['A'], { rules: tab })).toEqual(['a', 'tab']);
    expect(values(presets, ['A'], { rules: tab }, { original: 'A', rules: edited })).toEqual(['tab', 'edited']);
    expect(values(presets, ['A'], { rules: tab }, { original: 'B', rules: edited })).toEqual(['a', 'tab', 'edited']);
    expect(values(presets, ['A'], { rules: tab }, { original: null, rules: edited })).toEqual(['a', 'edited']);
    expect(values(presets, [], { rules: [] })).toEqual([]);
  });

  it('masquer / garder une valeur : remplace la règle vide, sans doublon', () => {
    const first = addValueRule({ rules: [newRule()], join: 'any' }, 'path', '/health', 'hide');
    expect(first.rules.map(describeRule)).toEqual(['Masquer path = /health']);
    expect(addValueRule(first, 'path', '/health', 'hide').rules).toHaveLength(1);
    // Masquer s'accumule en OU ; garder deux champs différents les exige tous les deux.
    expect(addValueRule(first, 'path', '/metrics', 'hide').join).toBe('any');
    const kept = addValueRule({ rules: [], join: 'any' }, 'level', 'error', 'only');
    expect(addValueRule(kept, 'level', 'warn', 'only').join).toBe('any');
    expect(addValueRule(kept, 'path', '/api/pay', 'only').join).toBe('all');
  });

  it('résume une règle sur une ligne', () => {
    expect(describeRule(newRule({ field: 'path', value: '/health' }))).toBe('Masquer path contient /health');
    expect(describeRule(newRule({ field: 'level', mode: 'exact', value: 'error', action: 'only' }))).toBe('Garder level = error');
    expect(describeRule(newRule({ field: '@line', mode: 'regex', value: '^a' }))).toBe('Masquer @line ~ ^a');
  });

  it('ignore les règles désactivées, vides ou à regex invalide', () => {
    expect(compileRules([newRule({ enabled: false, value: 'x' })])).toHaveLength(0);
    expect(compileRules([newRule({ value: '' })])).toHaveLength(0);
    expect(compileRules([newRule({ mode: 'regex', value: '(' })])).toHaveLength(0);
    expect(ruleError(newRule({ mode: 'regex', value: '(' }))).toMatch(/invalide/);
    expect(ruleError(newRule({ mode: 'regex', value: '^ok$' }))).toBeUndefined();
  });
});

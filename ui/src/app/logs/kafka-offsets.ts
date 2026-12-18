import type { PartitionOffsets } from '../../../shared/api';
import type { LogEntry } from './log-buffer';

/** Une partition dans l'encart Offsets : côté broker, et ce que l'onglet en a chargé. */
export interface PartitionRow {
  partition: number;
  leader: number;
  /** Plus ancien offset encore présent sur le broker. */
  start: number;
  /** Offset du dernier message écrit (`end - 1`), ou `undefined` si la partition est vide. */
  last?: number;
  /** Messages présents sur le broker. */
  messages: number;
  /** Dernier offset de cette partition chargé dans l'onglet. */
  loaded?: number;
  /** Messages écrits après le dernier chargé (0 : l'onglet est à jour). */
  behind?: number;
}

/** Plus grand offset chargé, par partition. */
export function loadedOffsets(entries: readonly LogEntry[]): Map<number, number> {
  const out = new Map<number, number>();
  for (const e of entries) {
    const m = e.meta;
    if (!m) continue;
    const offset = Number(m.offset);
    if (!Number.isFinite(offset)) continue;
    const seen = out.get(m.partition);
    if (seen === undefined || offset > seen) out.set(m.partition, offset);
  }
  return out;
}

export function partitionRows(broker: readonly PartitionOffsets[], loaded: ReadonlyMap<number, number>): PartitionRow[] {
  return broker.map((p) => {
    const last = p.end > p.start ? p.end - 1 : undefined;
    const read = loaded.get(p.partition);
    return {
      partition: p.partition,
      leader: p.leader,
      start: p.start,
      last,
      messages: p.messages,
      loaded: read,
      behind: last === undefined ? 0 : read === undefined ? undefined : Math.max(0, last - read),
    };
  });
}

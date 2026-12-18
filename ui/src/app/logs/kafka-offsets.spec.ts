import { loadedOffsets, partitionRows } from './kafka-offsets';
import type { LogEntry } from './log-buffer';

const entry = (partition: number, offset: number) => ({ meta: { partition, offset } }) as unknown as LogEntry;

describe('offsets Kafka par partition', () => {
  it('dernier offset chargé par partition', () => {
    const loaded = loadedOffsets([entry(0, 4), entry(1, 7), entry(0, 9), entry(0, 2), { text: 'notice' } as unknown as LogEntry]);
    expect([...loaded.entries()].sort()).toEqual([
      [0, 9],
      [1, 7],
    ]);
  });

  it('broker + chargé : dernier offset, messages, retard', () => {
    const rows = partitionRows(
      [
        { partition: 0, leader: 1, start: 0, end: 10, messages: 10 },
        { partition: 1, leader: 1, start: 5, end: 12, messages: 7 },
        { partition: 2, leader: 2, start: 3, end: 3, messages: 0 },
      ],
      new Map([
        [0, 9],
        [1, 8],
      ]),
    );
    expect(rows.map((r) => [r.partition, r.start, r.last, r.messages, r.loaded, r.behind])).toEqual([
      [0, 0, 9, 10, 9, 0],
      [1, 5, 11, 7, 8, 3],
      [2, 3, undefined, 0, undefined, 0],
    ]);
  });
});

import assert from 'node:assert/strict';
import test from 'node:test';
import { activityLevel, activityWeeks, outputMetrics } from '../src/utils/homeStats.ts';

test('calendar is date-only, aligned to weeks and pages without overlap', () => {
  const weeks = activityWeeks('2026-03-29', 0);
  assert.equal(weeks.length, 26);
  assert.equal(weeks.flat().length, 182);
  assert.equal(weeks[25][0], '2026-03-29');
  assert.equal(weeks[25][1], '2026-03-30');
  assert.equal(new Set(weeks.flat()).size, 182);
  const older = activityWeeks('2026-03-29', 1);
  assert.equal(older.flat().some(day => weeks.flat().includes(day)), false);
  assert.equal(older[25][6], '2025-10-04');
  assert.equal(weeks[0][0], '2025-10-05');
});

test('calendar intensity uses fixed, interpretable entry-count thresholds', () => {
  assert.deepEqual([0, 1, 2, 4, 5, 9, 10, 100].map(activityLevel), [0, 1, 2, 2, 3, 3, 4, 4]);
});

test('output metrics do not divide by zero or report negative savings', () => {
  assert.deepEqual(outputMetrics(0, 0), { rate: null, savedSeconds: 0 });
  assert.deepEqual(outputMetrics(10, 0), { rate: null, savedSeconds: null });
  assert.deepEqual(outputMetrics(160, 60), { rate: 160, savedSeconds: 180 });
  assert.deepEqual(outputMetrics(20, 60), { rate: 20, savedSeconds: 0 });
});

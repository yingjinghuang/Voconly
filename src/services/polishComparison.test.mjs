import test from 'node:test';
import assert from 'node:assert/strict';
import { compareReport, defaultModels, planTrials, runTrials, samples } from './polishComparison.ts';

test('same three fixed samples for each route with a rotating first provider', () => {
  const codex = ['gpt-6.1-sol', 'gpt-6.2-sol'];
  assert.deepEqual(defaultModels(['other', ...codex, codex[1]]), codex);
  assert.deepEqual(defaultModels(['available']), ['available']);
  assert.deepEqual(planTrials('saved', []), []);
  const plan = planTrials('saved', [...codex, ...codex, 'third']);
  assert.equal(plan.length, 9);
  assert.deepEqual([0, 3, 6].map(i => plan[i].model), ['saved', ...codex]);
  for (const model of ['saved', ...codex]) {
    assert.deepEqual(plan.filter(t => t.model === model).map(t => t.sample), [0, 1, 2]);
  }
});

test('missing terms flag review separately from transport failures, and raw errors stay private', async () => {
  const results = [];
  await runTrials(planTrials('saved', ['sol']), async trial => {
    assert.deepEqual(Object.keys(trial).sort(), ['model', 'provider', 'sample']);
    if (trial.provider === 'codex') throw 'private detail last_retry=server';
    if (trial.sample === 0) return ['API 今天只测了12次，还没看日志。', trial.model];
    return [samples[trial.sample].anchors.join(' '), trial.model];
  }, new AbortController().signal, r => results.push(r));
  assert.deepEqual(results[0].missing, ['Codex']);
  assert.equal(results[0].problem, undefined);
  assert.equal(results[1].problem, 'serverRetry');
  assert.equal(results[1].output, undefined);
  assert.equal(results.length, 6);
  assert.doesNotMatch(compareReport(results), /private detail/);
  assert.match(compareReport(results), /review=Codex/);
});

test('stop, busy, quota and invalid credentials prevent extra requests', async () => {
  for (const failure of ['uai_limit', 'uai_auth', 'uai_missing', 'cancel', 'busy']) {
    const controller = new AbortController();
    const results = [];
    await runTrials(planTrials('saved', ['sol']), async trial => {
      if (failure === 'cancel') controller.abort();
      else if (failure === 'busy') {
        if (trial.provider === 'codex') throw 'busy with another request';
      } else throw failure;
      return ['reply', trial.model];
    }, controller.signal, r => results.push(r));
    assert.equal(results.length, failure === 'busy' ? 2 : 1);
  }
});

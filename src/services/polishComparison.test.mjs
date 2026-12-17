import test from 'node:test';
import assert from 'node:assert/strict';
import { compareReport, defaultModels, planTrials, runTrials, samples, reviewEdit, uaiTrials } from './polishComparison.ts';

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
    if (trial.sample === 0) return { output: 'API 今天只测了12次，还没看日志。', resolved: trial.model };
    return { output: samples[trial.sample].anchors.join(' '), resolved: trial.model };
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
      return { output: 'reply', resolved: trial.model };
    }, controller.signal, r => results.push(r));
    assert.equal(results.length, failure === 'busy' ? 2 : 1);
  }
});

test('the three fixed trials can run without starting Codex, with honest model and repair reporting', async () => {
  const plan = uaiTrials('gpt-6.1-sol');
  assert.equal(plan.length, 3);
  assert.ok(plan.every(r => r.provider === 'uai'));
  const results = [];
  await runTrials(plan, async trial => {
    const output = samples[trial.sample].anchors.join(' ');
    const raw = output.replace('周二', '周2').replace('周五', '周5');
    return { output, raw: raw === output ? null : raw, fixed: raw === output ? 0 : 2,
      resolved: null, timing: { headers_ms: 1234, total_tokens: 80, debug: 'private' } };
  }, new AbortController().signal, r => results.push(r));
  const report = compareReport(results);
  assert.match(report, /zh-light · v2/);
  assert.match(report, /gpt-6.1-sol \| —/);
  assert.match(report, /headers_ms=1234 total_tokens=80/);
  assert.match(report, /weekday_fixes=2 .*raw=.*周2.*周5.*周二.*周五/);
  assert.doesNotMatch(report, /private|review=/);
});

test('wrong order and lookalike quantities are flagged even when substrings match', () => {
  const source = '先别把 GeoData 的作业发给学生啊，周二交的是 proposal，周五才交 final，每组3个人。';
  assert.deepEqual(reviewEdit(1, source), { missing: [], reordered: false });
  assert.equal(reviewEdit(1, source.replace('周二', '周X').replace('周五', '周二').replace('周X', '周五')).reordered, true);
  for (const n of ['13', '3.5', '30']) assert.deepEqual(reviewEdit(1, source.replace('3', n)).missing, ['3']);
  assert.deepEqual(reviewEdit(1, source.replace('GeoData', 'GeoDataLab')).missing, ['GeoData']);
  assert.deepEqual(reviewEdit(1, source.replace('周二', '周2').replace('周五', '周5')).missing, ['周二', '周五']);
});

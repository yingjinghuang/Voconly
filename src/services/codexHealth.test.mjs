import test from 'node:test';
import assert from 'node:assert/strict';
import { checkCodex, codexProblem, recordCodexResult, shortPolishStats, useCodexHealth } from './codexHealth.ts';

test('Codex reports actionable causes without saving the backend message', async () => {
  for (const [message, cause] of [
    ['Codex app-server closed its output stream', 'runtime'],
    ['Codex is ready but no ChatGPT account is signed in', 'login'],
    ['Codex is currently authenticated with an API key', 'login'],
    ['Your ChatGPT usage limit has been reached', 'limit'],
    ['429 Too Many Requests', 'limit'],
    ["Model 'x' is not supported", 'model'],
    ['Codex is busy with another request', 'busy'],
    ['Codex polishing test timed out', 'timeout'],
    ['Codex timed out after 45 seconds (stage=awaiting_text, retries=1)', 'waitingForText'],
    ['Codex timed out after 45 seconds (stage=awaiting_completion, retries=0)', 'waitingForCompletion'],
    ['Codex timed out (stage=awaiting_text, retries=2, last_retry=stream_disconnected)', 'connectionRetry'],
    ['Codex timed out (stage=awaiting_text, retries=2, last_retry=server)', 'serverRetry'],
    ['Codex timed out (stage=awaiting_text, retries=2, last_retry=rate_limit)', 'limit'],
    ['Codex timed out (stage=awaiting_completion, retries=0, last_retry=none)', 'waitingForCompletion'],
    ['TLS certificate error', 'network'],
    ['Codex returned an unexpected polishing result', 'output'],
    ['Codex completed without returning text', 'output'],
    ['Unrecognized issue', 'unknown'],
  ]) {
    assert.equal(codexProblem(message), cause);
    const result = await checkCodex('example', async () => { throw new Error(message); });
    assert.deepEqual(result, { model: 'example', problem: cause });
    assert.equal(useCodexHealth.getState().checking, null);
  }
});

test('one in-flight sample across settings and home, with status scoped by model', async () => {
  const started = Promise.withResolvers();
  let requests = 0;
  const probe = (model) => {
    assert.equal(model, 'first');
    requests += 1;
    return started.promise;
  };
  assert.equal(await checkCodex(' ', probe), null);
  const pending = checkCodex('first', probe);
  assert.equal(await checkCodex('first', probe), null);
  assert.equal(await checkCodex('second', probe), null);
  started.resolve(125);
  const passed = await pending;
  assert.equal(requests, 1);
  assert.deepEqual(passed, { model: 'first', elapsedMs: 125, problem: null });
  assert.equal(useCodexHealth.getState().results.get('second'), undefined);
  const failure = recordCodexResult({ model: 'first', problem: 'timeout' });
  assert.equal(useCodexHealth.getState().results.get('first'), failure);
  const recovered = await checkCodex('first', async () => 87);
  assert.equal(useCodexHealth.getState().results.get('first'), recovered);
  assert.equal(recovered.problem, null);
});

test('short dictation medians exclude failed turns, probes and other models', async () => {
  const model = 'stats-test';
  const stats = () => shortPolishStats(useCodexHealth.getState().samples.get(model));
  assert.equal(stats(), null);
  recordCodexResult({ model, problem: 'timeout' }, 12000);
  assert.deepEqual(stats(), { runs: 1, failed: 1, medianMs: null });
  recordCodexResult({ model, problem: null }, 5137);
  recordCodexResult({ model, problem: null }, 4947);
  await checkCodex(model, async () => 410);
  recordCodexResult({ model, problem: null }); // long or custom request
  recordCodexResult({ model: 'other', problem: null }, 42);
  assert.deepEqual(stats(), { runs: 3, failed: 1, medianMs: 5042 });
  recordCodexResult({ model, problem: null }, 7696);
  assert.equal(stats().medianMs, 5137);
  for (let i = 1; i <= 20; i++) recordCodexResult({ model, problem: null }, i * 100);
  assert.deepEqual(stats(), { runs: 20, failed: 0, medianMs: 1050 });
});

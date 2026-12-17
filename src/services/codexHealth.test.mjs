import test from 'node:test';
import assert from 'node:assert/strict';
import { checkCodex, codexProblem, recordCodexResult, useCodexHealth } from './codexHealth.ts';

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

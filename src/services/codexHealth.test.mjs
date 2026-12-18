import test from 'node:test';
import assert from 'node:assert/strict';
import { codexProblem } from './codexHealth.ts';

test('Codex reports actionable causes without saving the backend message', () => {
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
    ['Codex completed without returning text', 'output'],
    ['Unrecognized issue', 'unknown'],
  ]) {
    assert.equal(codexProblem(message), cause);
  }
});

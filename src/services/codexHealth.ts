// Map native errors to localized messages without persisting server details.
export function codexProblem(error: unknown) {
  const message = String(error);
  if (/busy with another request/i.test(message)) return 'busy';
  if (/last_retry=(stream_disconnected|stream_connection|connection)\b/.test(message)) return 'connectionRetry';
  if (message.includes('last_retry=server')) return 'serverRetry';
  if (message.includes('last_retry=rate_limit')) return 'limit';
  if (message.includes('last_retry=login')) return 'login';
  if (message.includes('last_retry=model')) return 'model';
  if (message.includes('stage=awaiting_text')) return 'waitingForText';
  if (message.includes('stage=awaiting_completion')) return 'waitingForCompletion';
  if (/timed? ?out|etimedout|超时/i.test(message)) return 'timeout';
  if (/usage limit|rate.?limit|quota|too many requests|\b429\b/i.test(message)) return 'limit';
  if (/sign[ -]?in|signed in|unauthori[sz]ed|authenticat|api key|token expired|\b401\b/i.test(message)) return 'login';
  if (/model.*(not found|not supported|unsupported|unavailable|does not exist|not available)|no available models/i.test(message)) return 'model';
  if (/network|connect|disconnected|dns|tls|certificate|offline/i.test(message)) return 'network';
  if (/app-server|could not be started|runtime directory/i.test(message)) return 'runtime';
  if (/without returning text/i.test(message)) return 'output';
  return 'unknown';
}

import { createLogger } from './log';

const log = createLogger('RecordingCues');

export type RecordingCue = 'start' | 'stop' | 'error';

let cueContext: AudioContext | null = null;

function getContext(): AudioContext {
  if (!cueContext || cueContext.state === 'closed') {
    cueContext = new AudioContext();
  }
  return cueContext;
}

function envelope(
  gain: GainNode,
  startAt: number,
  durationMs: number,
  peak: number,
) {
  const endAt = startAt + durationMs / 1000;
  gain.gain.cancelScheduledValues(startAt);
  gain.gain.setValueAtTime(0.0001, startAt);
  gain.gain.exponentialRampToValueAtTime(peak, startAt + 0.012);
  gain.gain.exponentialRampToValueAtTime(0.0001, Math.max(startAt + 0.02, endAt));
}

function tone(
  ctx: AudioContext,
  startAt: number,
  durationMs: number,
  fromHz: number,
  toHz: number,
  peak = 0.035,
) {
  const oscillator = ctx.createOscillator();
  const gain = ctx.createGain();

  oscillator.type = 'sine';
  oscillator.frequency.setValueAtTime(fromHz, startAt);
  oscillator.frequency.exponentialRampToValueAtTime(toHz, startAt + durationMs / 1000);

  envelope(gain, startAt, durationMs, peak);
  oscillator.connect(gain);
  gain.connect(ctx.destination);

  oscillator.start(startAt);
  oscillator.stop(startAt + durationMs / 1000 + 0.01);
}

// Do not queue a delayed tone if Windows wakes the audio output too late.
// Native recording waits 155 ms from dispatch (30 + 5 + 82 + 35 ms).
export async function scheduleStartCue(): Promise<void> {
  const started = performance.now();
  try {
    const ctx = getContext();
    if (ctx.state === 'suspended') await ctx.resume();
    if (ctx.state === 'running' && performance.now() - started <= 30) {
      tone(ctx, ctx.currentTime + 0.005, 82, 520, 760);
    }
  } catch (error) {
    log.warn(`Failed to schedule start cue: ${String(error)}`);
  }
}

/**
 * Play a deliberately subtle recording-state cue.
 *
 * The promise resolves after the audible part has completed so callers can
 * safely wait before opening the microphone for the start cue.
 */
export async function playRecordingCue(cue: RecordingCue): Promise<void> {
  try {
    const ctx = getContext();
    if (ctx.state === 'suspended') {
      await ctx.resume();
    }

    const now = ctx.currentTime + 0.005;

    if (cue === 'start') {
      tone(ctx, now, 82, 520, 760);
      await new Promise(resolve => window.setTimeout(resolve, 105));
      return;
    }

    if (cue === 'stop') {
      tone(ctx, now, 90, 720, 470);
      await new Promise(resolve => window.setTimeout(resolve, 110));
      return;
    }

    // Error: two quiet, short pips. It should be noticeable without sounding
    // like a system alert.
    tone(ctx, now, 55, 360, 330, 0.03);
    tone(ctx, now + 0.075, 55, 330, 300, 0.03);
    await new Promise(resolve => window.setTimeout(resolve, 150));
  } catch (error) {
    // Sound feedback must never break recording.
    log.warn(`Failed to play ${cue} cue: ${String(error)}`);
  }
}

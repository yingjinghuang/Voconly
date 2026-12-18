import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Scene } from '../types';

const order = { starting: 1, stopping: 2, ready: 3, cancelled: 4, failed: 4 };
export type VoiceNotice = {
  id: number;
  phase: keyof typeof order;
  sceneId: string;
  cueAt: number | null;
  elapsedMs: number;
  error: string | null;
};

// A document reload can interrupt a delivery. Reattaching must release its
// old claim without replaying text that may already have reached the editor.
const client = crypto.getRandomValues(new Uint32Array(4)).join('-');

export function useNativeVoice(
  scenes: Scene[] | undefined,
  onNotice: (notice: VoiceNotice) => Promise<void>,
  onError: (error: unknown) => void,
) {
  const [mode, setMode] = useState<'pending' | 'legacy' | 'native'>('pending');
  const [isRecording, setRecording] = useState(false);
  const [paused, pause] = useState(false);
  const resume = useRef<number | undefined>(undefined);
  const queue = useRef(Promise.resolve());
  const callbacks = useRef({ onNotice, onError, scenes });
  callbacks.current = { onNotice, onError, scenes };
  const last = useRef({ id: 0, rank: 0 });
  const loaded = scenes !== undefined;
  const bindings = JSON.stringify((scenes ?? [])
    .filter(scene => scene.enabled && scene.shortcut)
    .map(scene => [scene.id, scene.shortcut]));

  useEffect(() => {
    if (!loaded) return;
    let disposed = false;
    let detach: (() => void) | undefined;

    async function receive(notice: VoiceNotice) {
      const { id, phase } = notice;
      const rank = order[phase];
      if (disposed || id < last.current.id || (id === last.current.id && rank <= last.current.rank)) return;
      last.current = { id, rank };
      setRecording(phase === 'starting' || phase === 'stopping');
      const received = performance.now();
      try {
        if (phase !== 'ready') {
          await callbacks.current.onNotice(notice);
          return;
        }
        // The snapshot and the live event may arrive together. Only Rust can
        // grant a claim, and Esc may have already cancelled it.
        if (!await invoke<boolean>('claim_voice_session', { id, client })) return;
        try {
          if (!disposed) await callbacks.current.onNotice({
            ...notice, elapsedMs: notice.elapsedMs + performance.now() - received,
          });
        } finally {
          await invoke('finish_voice_session', { id, client });
        }
      } catch (error) {
        if (!disposed) callbacks.current.onError(error);
      }
    }

    async function attach() {
      const native = await invoke<boolean>('native_voice_enabled');
      if (disposed) return;
      if (!native) {
        setMode('legacy');
        return;
      }
      // A completion can race the initial snapshot. Defer handling until
      // the backend recognises this document as the active consumer.
      const buffered: VoiceNotice[] = [];
      let attached = false;
      const unlisten = await listen<VoiceNotice>('voice-session', ({ payload }) => {
        if (attached) void receive(payload);
        else buffered.push(payload);
      });
      if (disposed) return unlisten();
      detach = unlisten;
      const snapshot = await invoke<VoiceNotice | null>('voice_snapshot', { client });
      if (disposed) return;
      attached = true;
      if (snapshot) void receive(snapshot);
      for (const notice of buffered) void receive(notice);
      setMode('native');
    }
    void attach().catch(error => {
      detach?.();
      detach = undefined;
      if (!disposed) callbacks.current.onError(error);
    });
    return () => {
      disposed = true;
      detach?.();
      window.clearTimeout(resume.current);
    };
  }, [loaded]);

  // Send complete replacements in order, even during rapid edits. No per-key
  // or per-scene event listener is installed in the native UI.
  useEffect(() => {
    if (mode !== 'native') return;
    let stale = false;
    queue.current = queue.current.then(async () => {
      if (stale) return;
      await invoke('configure_voice_shortcuts', { bindings: paused ? [] : JSON.parse(bindings) });
      const { commands } = await import('@tauri-keyhook');
      if (!stale && !await commands.isListening()) await commands.startListen();
    }).catch(error => { if (!stale) callbacks.current.onError(error); });
    return () => { stale = true; };
  }, [mode, bindings, paused]);

  const setPaused = useCallback((value: boolean) => {
    window.clearTimeout(resume.current);
    if (value) pause(true);
    else resume.current = window.setTimeout(() => pause(false), 300);
  }, []);

  const registerShortcutWithResult = useCallback(async (shortcut: string, sceneId: string) => {
    const conflict = callbacks.current.scenes?.some(s => s.enabled && s.id !== sceneId && s.shortcut === shortcut);
    return conflict ? { success: false, errorType: 'occupied' as const } : { success: true };
  }, []);

  return { mode, isRecording, setPaused, registerShortcutWithResult };
}

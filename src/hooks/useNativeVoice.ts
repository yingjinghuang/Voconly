import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Scene, UserPromptPresets } from '../types';

const order = { busy: 0, starting: 1, stopping: 2, processing: 3, polishing: 4, inserting: 5, completed: 6, cancelled: 6, failed: 6 };
export type VoiceNotice = {
  id: number;
  phase: keyof typeof order;
  sceneId: string;
  cueAt: number | null;
  elapsedMs: number;
  textLen: number;
  canUseOriginal: boolean;
  error: string | null;
};

export function useNativeVoice(
  scenes: Scene[] | undefined,
  defaultPrompts: UserPromptPresets,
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
  const defaults = JSON.stringify(defaultPrompts);
  const bindings = JSON.stringify((scenes ?? [])
    .filter(scene => scene.enabled && scene.shortcut)
    .map(scene => [scene.id, scene.shortcut]));

  useEffect(() => {
    if (!loaded) return;
    let disposed = false;
    let detach: (() => void) | undefined;

    async function receive(notice: VoiceNotice) {
      const { id, phase } = notice;
      if (disposed) return;
      const rank = order[phase];
      const older = id < last.current.id;
      // A newer recording owns the overlay, but older receipts still need
      // acknowledgement, including manual recovery and unsaved content.
      if (phase !== 'busy') {
        if (older && phase !== 'completed' && phase !== 'failed') return;
        if (id === last.current.id && rank <= last.current.rank) return;
        if (!older) {
          last.current = { id, rank };
          setRecording(phase === 'starting' || phase === 'stopping');
        }
      }
      try {
        await callbacks.current.onNotice(notice);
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
      // Snapshot and live events may overlap during a reload. They report
      // progress only. The native worker owns insertion and history.
      const buffered: VoiceNotice[] = [];
      let attached = false;
      const unlisten = await listen<VoiceNotice>('voice-session', ({ payload }) => {
        if (attached) void receive(payload);
        else buffered.push(payload);
      });
      if (disposed) return unlisten();
      detach = unlisten;
      const snapshot = await invoke<VoiceNotice[]>('voice_snapshot');
      if (disposed) return;
      attached = true;
      for (const notice of snapshot) void receive(notice);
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
      await invoke('configure_voice_shortcuts', {
        bindings: paused ? [] : JSON.parse(bindings), defaults: JSON.parse(defaults),
      });
      const { commands } = await import('@tauri-keyhook');
      if (!stale && !await commands.isListening()) await commands.startListen();
    }).catch(error => { if (!stale) callbacks.current.onError(error); });
    return () => { stale = true; };
  }, [mode, bindings, paused, defaults]);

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

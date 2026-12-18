import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';

export interface BuildInfo {
  version: string;
  channel: string;
  commit: string;
}

export const getBuildInfo = () => invoke<BuildInfo>('get_build_info');

export async function restartApp(): Promise<void> {
  const { relaunch } = await import('@tauri-apps/plugin-process');
  await relaunch();
}

// One check shared by Home and About. A network error must not be reported
// as "up to date" or erase an update that was already found.
export function useReleaseCheck(automatic: boolean) {
  const [version, setVersion] = useState<string | null>(null);
  const [status, setStatus] = useState<'idle' | 'checking' | 'complete' | 'failed'>('idle');
  const pending = useRef(false);

  const check = useCallback(async () => {
    if (pending.current) return;
    pending.current = true;
    setStatus('checking');
    try {
      const latest = await invoke<string | null>('check_for_updates');
      setVersion(latest);
      setStatus('complete');
    } catch {
      setStatus('failed');
    } finally {
      pending.current = false;
    }
  }, []);

  useEffect(() => {
    if (!automatic) return;
    const initial = window.setTimeout(check, 3000);
    const periodic = window.setInterval(check, 6 * 60 * 60 * 1000);
    return () => {
      window.clearTimeout(initial);
      window.clearInterval(periodic);
    };
  }, [automatic, check]);

  return { version, status, check };
}

export type ReleaseCheck = ReturnType<typeof useReleaseCheck>;

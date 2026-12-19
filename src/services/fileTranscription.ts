import type { FileTranscriptionRecord } from '../types';
import { invoke } from '../utils/tauri';
import { createLogger } from './log';
import { listen } from '@tauri-apps/api/event';

const log = createLogger('FileTranscription');

/**
 * 获取音频时长
 */
export async function getAudioDuration(filePath: string): Promise<number> {
  try {
    const duration = await invoke<number>('get_audio_duration', { audioPath: filePath });
    return duration;
  } catch (error) {
    log.error(`Failed to get audio duration: ${error}`);
    return 0;
  }
}

export type FileSummary = Pick<FileTranscriptionRecord, 'id' | 'filename' | 'duration' | 'wordCount' | 'aiStatus'> & {
  preview: string;
  hasEdit: boolean;
};

export function listFileTranscriptions(page: number, size: number) {
  return invoke<{ total: number; items: FileSummary[] }>('list_file_transcriptions', { page, size });
}

export function getFileTranscription(id: string) {
  return invoke<FileTranscriptionRecord>('get_file_transcription', { id });
}

type Source = { path: string; name: string; size: number; duration: number; asrModelId: string };
type Progress = { current: number; total: number; percent: number };

export async function runFileJob(
  input: Source | string,
  edit: { prompt: string; name: string } | null,
  onProgress: (progress: Progress) => void,
  onEditing: () => void,
) {
  const offProgress = await listen<Progress>('transcribe-streaming-progress', ({ payload }) => {
    onProgress({ ...payload, total: payload.total ?? 0 });
  });
  let offEdit: (() => void) | undefined;
  try {
    offEdit = await listen('file-processing', onEditing);
    return await invoke<{ id: string; error: string | null; edited: boolean }>('run_file_job', {
      source: typeof input === 'string' ? null : input,
      id: typeof input === 'string' ? input : null,
      edit,
    });
  } finally {
    offEdit?.();
    offProgress();
  }
}

export function deleteFileTranscription(id: string) {
  return invoke<void>('delete_file_transcription', { id });
}

export function clearFileTranscriptionHistory() {
  return invoke<void>('clear_file_transcription_history');
}

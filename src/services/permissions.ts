/**
 * Permissions Service
 * macOS 辅助功能和输入监控权限的检查与授权引导（其他平台恒为已授权）
 */

import { invoke } from '../utils/tauri';
import { createLogger } from './log';

const log = createLogger('Permissions');

/**
 * 静默检查辅助功能权限（不弹任何系统弹窗）
 * @returns true 表示已授权（或非 macOS 平台 / 查询失败时按已授权处理，避免误打扰）
 */
export async function checkAccessibilityPermission(): Promise<boolean> {
  try {
    return await invoke<boolean>('check_accessibility_permission');
  } catch (error) {
    log.error(`checkAccessibilityPermission failed: ${error}`);
    return true;
  }
}

/**
 * 请求辅助功能权限，
 * 用户在系统设置里拨动开关即可。返回调用时刻的授权状态。
 */
export async function requestAccessibilityPermission(): Promise<boolean> {
  try {
    return await invoke<boolean>('request_accessibility_permission');
  } catch (error) {
    log.error(`requestAccessibilityPermission failed: ${error}`);
    return false;
  }
}

/** Request Input Monitoring only when the user selects the banner. */
export async function requestInputMonitoringPermission(): Promise<void> {
  try {
    await invoke('request_input_monitoring_permission');
  } catch (error) {
    log.error(`requestInputMonitoringPermission failed: ${error}`);
  }
}

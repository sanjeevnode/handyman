import { invoke, isTauri } from '@tauri-apps/api/core';

/** True inside the Handyman app; false when the UI is opened in a plain browser with `npm run ui:dev`. */
export const inApp = isTauri();

export type AppInfo = {
  version: string;
  dataFolder: string;
  schemaVersion: number;
  taskCount: number;
};

/** Basic facts from the background part. Null in a plain browser. */
export async function getAppInfo(): Promise<AppInfo | null> {
  if (!inApp) return null;
  return invoke<AppInfo>('app_info');
}

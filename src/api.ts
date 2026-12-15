import { invoke } from "@tauri-apps/api/core";
export const api = <T = any>(cmd: string, args?: Record<string, any>) => invoke<T>(cmd, args);
export type Config = {
  data_dir: string; accounts: any[]; active: string; ram_mb: number; width: number; height: number;
  fullscreen: boolean; jvm_args: string; bg_path: string; bg_blur: number; bg_dim: number; last_instance: string;
};
export const b64 = (f: File) => new Promise<string>((res, rej) => { const r = new FileReader(); r.onload = () => res(r.result as string); r.onerror = rej; r.readAsDataURL(f); });

import { api } from "../api";
import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";

export default function Settings({ cfg, save }: any) {
  const [maxRam, setMax] = useState(16384);
  useEffect(() => { api("system_ram").then(setMax); }, []);
  const set = (k: string, v: any) => save({ ...cfg, [k]: v });
  const Row = ({ t, children }: any) => <div className="flex items-center gap-3 py-2"><div className="w-56 text-sm opacity-80">{t}</div><div className="flex-1 flex items-center gap-2">{children}</div></div>;
  return (
    <div className="h-full glass p-6 overflow-auto">
      <h2 className="text-xl font-semibold mb-2">Настройки</h2>
      <Row t={`Память: ${cfg.ram_mb} МБ (${(cfg.ram_mb / 1024).toFixed(1)} ГБ)`}><input type="range" className="flex-1 accent-pink-400" min={1024} max={maxRam} step={256} value={cfg.ram_mb} onChange={(e) => set("ram_mb", +e.target.value)} /><span className="text-xs opacity-60">макс {maxRam} МБ</span></Row>
      <Row t="Разрешение окна игры"><input className="inp w-24" type="number" value={cfg.width} onChange={(e) => set("width", +e.target.value)} />×<input className="inp w-24" type="number" value={cfg.height} onChange={(e) => set("height", +e.target.value)} />
        <label className="flex items-center gap-1 ml-3"><input type="checkbox" className="accent-pink-400" checked={cfg.fullscreen} onChange={(e) => set("fullscreen", e.target.checked)} />Полный экран</label></Row>
      <Row t="Аргументы JVM"><input className="inp flex-1" value={cfg.jvm_args} placeholder="-XX:+UseG1GC" onChange={(e) => set("jvm_args", e.target.value)} /></Row>
      <Row t="Папка данных"><input className="inp flex-1" value={cfg.data_dir} onChange={(e) => set("data_dir", e.target.value)} />
        <button className="btn" onClick={async () => { const d = await open({ directory: true }); if (d) set("data_dir", d as string); }}>Выбрать</button></Row>
      <h3 className="text-lg font-semibold mt-5 mb-1">Фон</h3>
      <Row t="Свой фон (png/jpg/webp/gif/mp4/webm)"><button className="btn" onClick={async () => { const f = await open({ filters: [{ name: "Media", extensions: ["png", "jpg", "jpeg", "webp", "gif", "mp4", "webm"] }] }); if (f) set("bg_path", await api("set_background", { path: f })); }}>Загрузить</button>
        <button className="btn" onClick={() => set("bg_path", "")}>Сбросить</button></Row>
      <Row t={`Размытие: ${cfg.bg_blur}px`}><input type="range" className="flex-1 accent-pink-400" min={0} max={30} value={cfg.bg_blur} onChange={(e) => set("bg_blur", +e.target.value)} /></Row>
      <Row t={`Затемнение: ${cfg.bg_dim}%`}><input type="range" className="flex-1 accent-pink-400" min={0} max={90} value={cfg.bg_dim} onChange={(e) => set("bg_dim", +e.target.value)} /></Row>
      <h3 className="text-lg font-semibold mt-5 mb-1">Обновления</h3>
      <Row t="Проверить обновления"><button className="btn btn-pink" onClick={async () => { try { const { check } = await import("@tauri-apps/plugin-updater"); const u = await check(); if (u && confirm(`Версия ${u.version} доступна. Обновить?`)) { await u.downloadAndInstall(); const { relaunch } = await import("@tauri-apps/plugin-process"); await relaunch(); } else if (!u) alert("У вас последняя версия"); } catch (e) { alert("Обновления не настроены: " + e); } }}>Проверить</button></Row>
    </div>
  );
}

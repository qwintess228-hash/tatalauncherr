import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { api, Config } from "./api";
import Home from "./pages/Home";
import Accounts from "./pages/Accounts";
import Content from "./pages/Content";
import Settings from "./pages/Settings";

const tabs = [["home", "🏠", "Главная"], ["accounts", "👤", "Аккаунты"], ["content", "🧩", "Контент"], ["settings", "⚙️", "Настройки"]];

export default function App() {
  const [tab, setTab] = useState("home");
  const [cfg, setCfg] = useState<Config | null>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const [prog, setProg] = useState<{ label: string; current: number; total: number } | null>(null);
  const [instances, setInstances] = useState<any[]>([]);
  const [instance, setInstance] = useState("");

  const refresh = async () => { const i = await api("list_instances"); setInstances(i); if (!instance && i.length) setInstance(i[0].name); };
  const reload = async () => setCfg(await api("get_config"));
  useEffect(() => {
    reload(); refresh();
    const u1 = listen<string>("log", (e) => setLogs((l) => [...l.slice(-400), e.payload]));
    const u2 = listen<any>("progress", (e) => setProg(e.payload.total > 0 && e.payload.current >= e.payload.total ? null : e.payload));
    (async () => { try { const { check } = await import("@tauri-apps/plugin-updater"); const u = await check(); if (u) { setLogs((l) => [...l, `Доступно обновление ${u.version}`]); if (confirm(`Доступна версия ${u.version}. Обновить?`)) { await u.downloadAndInstall(); const { relaunch } = await import("@tauri-apps/plugin-process"); await relaunch(); } } } catch {} })();
    return () => { u1.then((f) => f()); u2.then((f) => f()); };
  }, []);
  if (!cfg) return null;
  const save = async (c: Config) => { setCfg(c); await api("save_config", { cfg: c }); };
  const bg = cfg.bg_path ? convertFileSrc(cfg.bg_path) : "/bg.jpg";
  const isVideo = /\.(mp4|webm)$/i.test(cfg.bg_path);
  const shared = { cfg, save, reload, logs, setLogs, prog, instances, instance, setInstance, refresh };
  return (
    <div className="h-full w-full relative">
      {isVideo ? <video src={bg} autoPlay loop muted className="absolute inset-0 w-full h-full object-cover" style={{ filter: `blur(${cfg.bg_blur}px)`, transform: "scale(1.05)" }} />
        : <img src={bg} className="absolute inset-0 w-full h-full object-cover" style={{ filter: `blur(${cfg.bg_blur}px)`, transform: "scale(1.05)" }} />}
      <div className="absolute inset-0" style={{ background: `rgba(10,6,14,${cfg.bg_dim / 100})` }} />
      <div className="relative h-full flex gap-3 p-3">
        <nav className="glass w-[68px] flex flex-col items-center py-4 gap-3">
          <div className="text-2xl mb-2">🌸</div>
          {tabs.map(([id, ic, t]) => (
            <button key={id} title={t} onClick={() => setTab(id)} className={`w-11 h-11 rounded-xl text-xl transition-all ${tab === id ? "bg-sakura-500/40 shadow-lg shadow-pink-500/20 scale-105" : "hover:bg-white/10"}`}>{ic}</button>
          ))}
        </nav>
        <main className="flex-1 min-w-0 fade" key={tab}>
          {tab === "home" && <Home {...shared} />}
          {tab === "accounts" && <Accounts {...shared} />}
          {tab === "content" && <Content {...shared} />}
          {tab === "settings" && <Settings {...shared} />}
        </main>
      </div>
    </div>
  );
}

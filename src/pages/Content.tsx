import { useEffect, useState } from "react";
import { api } from "../api";

export default function Content({ instances, instance, setInstance, logs }: any) {
  const [source, setSource] = useState("all");
  const [kind, setKind] = useState("mod");
  const [q, setQ] = useState("");
  const [res, setRes] = useState<any[]>([]);
  const [busy, setBusy] = useState("");
  const search = async () => {
    if (!instance) return alert("Выберите инстанс");
    setBusy("search");
    try { setRes(await api("content_search", { source, kind, query: q, instance })); } catch (e) { alert(e); }
    setBusy("");
  };
  useEffect(() => { if (instance) search(); }, [source, kind, instance]);
  return (
    <div className="h-full glass p-5 flex flex-col gap-3 min-h-0">
      <div className="flex gap-2 flex-wrap items-center">
        <select className="inp" value={instance} onChange={(e) => setInstance(e.target.value)}>{instances.map((i: any) => <option key={i.name} value={i.name}>{i.name} ({i.game_version} {i.loader})</option>)}</select>
        <select className="inp" value={kind} onChange={(e) => setKind(e.target.value)}><option value="mod">Моды</option><option value="resourcepack">Ресурспаки</option><option value="shader">Шейдеры</option></select>
        {[["modrinth", "Только Modrinth"], ["curseforge", "Только CurseForge"], ["all", "Все вместе"]].map(([v, t]) => (
          <label key={v} className="flex items-center gap-1 text-sm cursor-pointer"><input type="radio" checked={source === v} onChange={() => setSource(v)} className="accent-pink-400" />{t}</label>
        ))}
        <input className="inp flex-1 min-w-[160px]" placeholder="Поиск..." value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => e.key === "Enter" && search()} />
        <button className="btn btn-pink" onClick={search}>Найти</button>
      </div>
      <div className="flex-1 overflow-auto grid gap-2">
        {busy === "search" && <div className="opacity-60">Загрузка...</div>}
        {res.map((r) => (
          <div key={r.source + r.id} className="flex gap-3 items-center p-3 rounded-xl bg-white/5 hover:bg-white/10 transition">
            {r.icon ? <img src={r.icon} className="w-14 h-14 rounded-xl object-cover" /> : <div className="w-14 h-14 rounded-xl bg-white/10" />}
            <div className="flex-1 min-w-0"><div className="font-semibold">{r.title} <span className="text-[10px] px-2 py-0.5 rounded-full bg-sakura-500/30 ml-1">{r.source}</span></div>
              <div className="text-sm opacity-70 line-clamp-2">{r.description}</div><div className="text-xs opacity-50">⬇ {Number(r.downloads).toLocaleString("ru")}</div></div>
            <button className="btn btn-pink" disabled={busy === r.id} onClick={async () => { setBusy(r.id); try { const d = await api("content_install", { source: r.source, kind, id: String(r.id), instance }); alert("Установлено: " + d.join(", ")); } catch (e) { alert(e); } setBusy(""); }}>{busy === r.id ? "..." : "Установить"}</button>
          </div>
        ))}
      </div>
    </div>
  );
}

import { useEffect, useState } from "react";
import { api } from "../api";
import SkinView from "../components/SkinView";
import { open } from "@tauri-apps/plugin-dialog";

const mb = (b: number) => (b / 1048576).toFixed(1);
const fmtEta = (s: number) => (s >= 60 ? `${Math.floor(s / 60)}м ${Math.round(s % 60)}с` : `${Math.round(s)}с`);
const pct = (p: any) => (p.total_bytes > 0 ? (p.bytes / p.total_bytes) * 100 : (p.current / Math.max(1, p.total)) * 100);

export default function Home(p: any) {
  const { cfg, instances, instance, setInstance, refresh, logs, setLogs, prog } = p;
  const [skin, setSkin] = useState("");
  const [modal, setModal] = useState(false);
  const [busy, setBusy] = useState(false);
  const acc = cfg.accounts.find((a: any) => a.id === cfg.active);

  useEffect(() => { if (acc) api("fetch_skin", { name: acc.kind === "offline" ? "Steve" : acc.name }).then(setSkin).catch(() => api("fetch_skin", { name: "Steve" }).then(setSkin).catch(() => {})); }, [cfg.active]);

  const play = async () => {
    if (!instance) return alert("Создайте или выберите инстанс");
    if (!acc) return alert("Добавьте аккаунт во вкладке «Аккаунты»");
    setBusy(true);
    try { await api("launch", { name: instance }); } catch (e) { setLogs((l: string[]) => [...l, "ОШИБКА: " + e]); alert(e); }
    setBusy(false);
  };
  const importPack = async () => {
    const f = await open({ filters: [{ name: "Modpack", extensions: ["mrpack", "zip"] }] });
    if (!f) return;
    setBusy(true);
    try { const n = await api("import_modpack", { path: f }); await refresh(); setInstance(n); } catch (e) { alert(e); }
    setBusy(false);
  };

  return (
    <div className="h-full grid grid-cols-[280px_1fr] gap-3">
      <div className="glass p-4 flex flex-col items-center">
        <div className="text-sm opacity-70 mb-1">{acc ? `${acc.name} · ${acc.kind}` : "Нет аккаунта"}</div>
        <SkinView skin={skin} />
      </div>
      <div className="flex flex-col gap-3 min-h-0">
        <div className="glass p-5">
          <h1 className="text-3xl font-bold bg-gradient-to-r from-pink-300 to-sakura-500 bg-clip-text text-transparent">Tata Launcher</h1>
          <div className="flex gap-2 mt-4 flex-wrap">
            <select className="inp flex-1 min-w-[200px]" value={instance} onChange={(e) => setInstance(e.target.value)}>
              {instances.length === 0 && <option>— нет инстансов —</option>}
              {instances.map((i: any) => <option key={i.name} value={i.name}>{i.name} · {i.game_version} {i.loader}</option>)}
            </select>
            <button className="btn" onClick={() => setModal(true)}>+ Создать</button>
            <button className="btn" onClick={importPack}>Импорт сборки</button>
            {instance && <button className="btn" onClick={async () => { if (confirm("Удалить инстанс?")) { await api("delete_instance", { name: instance }); setInstance(""); refresh(); } }}>🗑</button>}
          </div>
          <div className="mt-5 flex items-center gap-4">
            <button disabled={busy} onClick={play} className="btn btn-pink text-xl px-12 py-4 disabled:opacity-50">▶ Играть</button>
            {prog && (
              <div className="flex-1">
                <div className="text-xs opacity-80 mb-1 flex flex-wrap gap-x-3">
                  <b>{prog.label}</b>
                  <span>файлы {prog.current}/{prog.total}</span>
                  {prog.total_bytes > 0 && <span>{mb(prog.bytes)} / {mb(prog.total_bytes)} МБ</span>}
                  {prog.speed > 0 && <span>{mb(prog.speed)} МБ/с</span>}
                  {prog.eta > 0 && <span>осталось ~{fmtEta(prog.eta)}</span>}
                </div>
                <div className="h-2.5 bg-black/40 rounded-full overflow-hidden"><div className="h-full bg-gradient-to-r from-pink-300 to-sakura-600 transition-all" style={{ width: `${pct(prog)}%` }} /></div>
              </div>
            )}
          </div>
        </div>
        <div className="glass flex-1 min-h-0 p-3 flex flex-col">
          <div className="flex justify-between text-sm opacity-70 mb-1"><span>Консоль</span><button onClick={() => setLogs([])}>очистить</button></div>
          <pre className="flex-1 overflow-auto text-xs font-mono whitespace-pre-wrap">{logs.join("\n")}</pre>
        </div>
      </div>
      {modal && <CreateModal close={() => setModal(false)} done={(n: string) => { refresh(); setInstance(n); }} />}
    </div>
  );
}

function CreateModal({ close, done }: any) {
  const [vers, setVers] = useState<any[]>([]);
  const [type, setType] = useState("release");
  const [name, setName] = useState("");
  const [mc, setMc] = useState("");
  const [loader, setLoader] = useState("vanilla");
  const [busy, setBusy] = useState(false);
  useEffect(() => { api("versions").then(setVers); }, []);
  const list = vers.filter((v) => v.type === type);
  useEffect(() => { if (list.length) setMc(list[0].id); }, [type, vers]);
  const go = async () => {
    if (!name.trim()) return alert("Введите имя");
    setBusy(true);
    try { await api("create_instance", { name: name.trim(), mc, loader }); done(name.trim()); close(); } catch (e) { alert(e); }
    setBusy(false);
  };
  return (
    <div className="fixed inset-0 bg-black/60 flex items-center justify-center z-50">
      <div className="glass p-6 w-[440px] flex flex-col gap-3 fade">
        <h2 className="text-xl font-semibold">Новый инстанс</h2>
        <input className="inp" placeholder="Название" value={name} onChange={(e) => setName(e.target.value)} />
        <select className="inp" value={type} onChange={(e) => setType(e.target.value)}>
          <option value="release">Релизы</option><option value="snapshot">Снапшоты</option><option value="old_beta">Old beta</option><option value="old_alpha">Old alpha</option>
        </select>
        <select className="inp" value={mc} onChange={(e) => setMc(e.target.value)}>{list.map((v) => <option key={v.id}>{v.id}</option>)}</select>
        <select className="inp" value={loader} onChange={(e) => setLoader(e.target.value)}>
          {["vanilla", "fabric", "quilt", "forge", "neoforge"].map((l) => <option key={l}>{l}</option>)}
        </select>
        <div className="flex gap-2 justify-end">
          <button className="btn" onClick={close} disabled={busy}>Отмена</button>
          <button className="btn btn-pink" onClick={go} disabled={busy}>{busy ? "Установка..." : "Создать"}</button>
        </div>
      </div>
    </div>
  );
}

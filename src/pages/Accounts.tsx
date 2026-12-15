import { useEffect, useState } from "react";
import { api, b64 } from "../api";
import Head from "../components/Head";

export default function Accounts({ cfg, reload }: any) {
  const [off, setOff] = useState("");
  const [ely, setEly] = useState({ u: "", p: "" });
  const [code, setCode] = useState<any>(null);
  const [skins, setSkins] = useState<any[]>([]);
  const [imgs, setImgs] = useState<Record<string, string>>({});
  const [sname, setSname] = useState("");
  const [model, setModel] = useState("classic");

  const loadSkins = async () => { const s = await api("skin_list"); setSkins(s); const m: any = {}; for (const k of s) m[k.id] = await api("skin_data", { id: k.id }); setImgs(m); };
  useEffect(() => { loadSkins(); }, []);

  const msLogin = async () => {
    try {
      const r = await api("ms_start"); setCode(r);
      const iv = setInterval(async () => {
        try { const a = await api("ms_poll", { deviceCode: r.device_code }); if (a) { clearInterval(iv); setCode(null); reload(); } } catch (e) { clearInterval(iv); setCode(null); alert(e); }
      }, (r.interval || 5) * 1000);
    } catch (e) { alert(e); }
  };
  const upload = async (f?: File) => {
    if (!f) return;
    try { await api("skin_add", { name: sname || f.name.replace(/\.png$/i, ""), model, data: await b64(f) }); setSname(""); loadSkins(); } catch (e) { alert(e); }
  };

  return (
    <div className="h-full overflow-auto flex flex-col gap-3">
      <div className="glass p-5">
        <h2 className="text-xl font-semibold mb-3">Аккаунты</h2>
        <div className="flex flex-col gap-2">
          {cfg.accounts.map((a: any) => (
            <div key={a.id} className={`flex items-center gap-3 p-3 rounded-xl ${a.id === cfg.active ? "bg-sakura-500/25" : "bg-white/5"}`}>
              <div className="flex-1"><b>{a.name}</b> <span className="text-xs opacity-60">{a.kind}</span></div>
              {a.id !== cfg.active && <button className="btn" onClick={async () => { await api("set_active", { id: a.id }); reload(); }}>Выбрать</button>}
              <button className="btn" onClick={async () => { await api("remove_account", { id: a.id }); reload(); }}>✕</button>
            </div>
          ))}
        </div>
        <div className="grid grid-cols-3 gap-3 mt-4">
          <div className="flex flex-col gap-2"><b className="text-sm">Оффлайн</b>
            <input className="inp" placeholder="Никнейм" value={off} onChange={(e) => setOff(e.target.value)} />
            <button className="btn btn-pink" onClick={async () => { if (off.trim()) { await api("add_offline", { name: off }); setOff(""); reload(); } }}>Добавить</button></div>
          <div className="flex flex-col gap-2"><b className="text-sm">Microsoft</b>
            <button className="btn btn-pink" onClick={msLogin}>Войти через Microsoft</button>
            {code && <div className="text-sm p-2 bg-black/30 rounded-lg">Откройте <a className="underline text-sakura-300" href={code.verification_uri} target="_blank">{code.verification_uri}</a> и введите код <b className="text-lg">{code.user_code}</b></div>}</div>
          <div className="flex flex-col gap-2"><b className="text-sm">Ely.by</b>
            <input className="inp" placeholder="Логин / email" value={ely.u} onChange={(e) => setEly({ ...ely, u: e.target.value })} />
            <input className="inp" type="password" placeholder="Пароль" value={ely.p} onChange={(e) => setEly({ ...ely, p: e.target.value })} />
            <button className="btn btn-pink" onClick={async () => { try { await api("elyby_login", { user: ely.u, pass: ely.p }); setEly({ u: "", p: "" }); reload(); } catch (e) { alert(e); } }}>Войти</button></div>
        </div>
      </div>
      <div className="glass p-5">
        <div className="flex items-center gap-2 mb-3 flex-wrap">
          <h2 className="text-xl font-semibold mr-auto">Гардероб скинов</h2>
          <input className="inp" placeholder="Название скина" value={sname} onChange={(e) => setSname(e.target.value)} />
          <select className="inp" value={model} onChange={(e) => setModel(e.target.value)}><option value="classic">Classic</option><option value="slim">Slim</option></select>
          <label className="btn btn-pink cursor-pointer">+ Загрузить PNG<input type="file" accept="image/png" hidden onChange={(e) => { upload(e.target.files?.[0]); e.target.value = ""; }} /></label>
        </div>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(130px,1fr))] gap-3">
          {skins.map((s) => (
            <div key={s.id} className="bg-white/5 rounded-xl p-3 flex flex-col items-center gap-2 hover:bg-white/10 transition">
              {imgs[s.id] && <Head src={imgs[s.id]} />}
              <div className="text-sm truncate w-full text-center">{s.name}</div><div className="text-[10px] opacity-60">{s.model}</div>
              <div className="flex gap-1">
                <button className="btn text-xs !px-2 !py-1" onClick={async () => { try { alert(await api("skin_apply", { id: s.id })); } catch (e) { alert(e); } }}>Применить</button>
                <button className="btn text-xs !px-2 !py-1" onClick={async () => { await api("skin_delete", { id: s.id }); loadSkins(); }}>🗑</button>
              </div>
            </div>
          ))}
          {skins.length === 0 && <div className="opacity-60 text-sm">Скинов пока нет</div>}
        </div>
      </div>
    </div>
  );
}

use crate::util::*;
use futures::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Instance {
    pub name: String, pub game_version: String, pub loader: String, pub loader_version: String,
    pub version_id: String, pub ram_mb: u32, pub jvm_args: String,
}

pub fn progress(app: &AppHandle, label: &str, cur: usize, total: usize) {
    let _ = app.emit("progress", json!({"label": label, "current": cur, "total": total}));
}
pub fn log(app: &AppHandle, s: &str) { let _ = app.emit("log", s.to_string()); }

pub async fn manifest() -> R<Value> { get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await }

pub fn read_json(p: &Path) -> R<Value> { serde_json::from_str(&std::fs::read_to_string(p).map_err(es)?).map_err(es) }

pub fn resolve(root: &Path, id: &str) -> R<Value> {
    let mut v = read_json(&root.join("versions").join(id).join(format!("{id}.json")))?;
    let Some(parent) = v.get("inheritsFrom").and_then(|x| x.as_str()).map(String::from) else {
        v["_jar"] = json!(id); return Ok(v);
    };
    let mut p = resolve(root, &parent)?;
    let mut libs = v["libraries"].as_array().cloned().unwrap_or_default();
    libs.extend(p["libraries"].as_array().cloned().unwrap_or_default());
    let mut args = json!({"game": [], "jvm": []});
    for k in ["game", "jvm"] {
        let mut a = p["arguments"][k].as_array().cloned().unwrap_or_default();
        a.extend(v["arguments"][k].as_array().cloned().unwrap_or_default());
        args[k] = Value::Array(a);
    }
    for (k, val) in v.as_object().unwrap() { if k != "libraries" && k != "arguments" { p[k] = val.clone(); } }
    p["libraries"] = Value::Array(libs);
    if !args["game"].as_array().unwrap().is_empty() || !args["jvm"].as_array().unwrap().is_empty() { p["arguments"] = args; }
    p["_jar"] = json!(parent);
    Ok(p)
}

pub async fn ensure_vanilla(root: &Path, mc: &str) -> R<()> {
    let p = root.join("versions").join(mc).join(format!("{mc}.json"));
    if p.exists() { return Ok(()); }
    let m = manifest().await?;
    let url = m["versions"].as_array().ok_or("manifest")?.iter().find(|x| x["id"] == mc)
        .and_then(|x| x["url"].as_str()).ok_or(format!("Версия {mc} не найдена"))?.to_string();
    download(&url, &p).await
}

fn rules_ok(rules: &Value) -> bool {
    let Some(arr) = rules.as_array() else { return true };
    if arr.is_empty() { return true; }
    let mut allowed = false;
    for r in arr {
        let mut m = true;
        if let Some(os) = r.get("os") {
            if let Some(n) = os["name"].as_str() { if n != "windows" { m = false; } }
            if let Some(a) = os["arch"].as_str() { if a == "x86" || a == "arm64" { m = false; } }
        }
        if r.get("features").is_some() { m = false; }
        if m { allowed = r["action"] == "allow"; }
    }
    allowed
}

fn maven_path(name: &str) -> String {
    let base = name.split('@').next().unwrap();
    let p: Vec<&str> = base.split(':').collect();
    let (g, a, v) = (p[0].replace('.', "/"), p[1], p[2]);
    let cl = if p.len() > 3 { format!("-{}", p[3]) } else { String::new() };
    format!("{g}/{a}/{v}/{a}-{v}{cl}.jar")
}

pub struct LibFile { pub path: PathBuf, pub url: String, pub native: bool, pub size: u64 }

fn collect_libs(root: &Path, v: &Value) -> Vec<LibFile> {
    let mut out = vec![];
    for l in v["libraries"].as_array().cloned().unwrap_or_default() {
        if !rules_ok(&l["rules"]) { continue; }
        let name = l["name"].as_str().unwrap_or("");
        let libdir = root.join("libraries");
        if let Some(cls) = l["natives"]["windows"].as_str() {
            let key = cls.replace("${arch}", "64");
            if let Some(a) = l["downloads"]["classifiers"].get(key.as_str()) {
                out.push(LibFile { path: libdir.join(a["path"].as_str().unwrap_or("")), url: a["url"].as_str().unwrap_or("").into(), native: true, size: a["size"].as_u64().unwrap_or(0) });
            }
        }
        if let Some(a) = l["downloads"].get("artifact") {
            let path = a["path"].as_str().unwrap_or("");
            out.push(LibFile { path: libdir.join(path), url: a["url"].as_str().unwrap_or("").into(), native: name.contains(":natives-windows"), size: a["size"].as_u64().unwrap_or(0) });
        } else if !name.is_empty() && l.get("natives").is_none() {
            let rel = maven_path(name);
            let base = l["url"].as_str().unwrap_or("https://libraries.minecraft.net/");
            let base = if base.ends_with('/') { base.to_string() } else { format!("{base}/") };
            out.push(LibFile { path: libdir.join(&rel), url: format!("{base}{rel}"), native: false, size: 0 });
        }
    }
    out
}

pub async fn ensure_files(app: &AppHandle, root: &Path, v: &Value) -> R<(Vec<PathBuf>, PathBuf)> {
    let jar_id = v["_jar"].as_str().unwrap_or("").to_string();
    let jar = root.join("versions").join(&jar_id).join(format!("{jar_id}.jar"));
    if !jar.exists() {
        let size = v["downloads"]["client"]["size"].as_u64().unwrap_or(0);
        let tr = Tracker::new(app, "Клиент Minecraft", 1, size);
        download_t(v["downloads"]["client"]["url"].as_str().ok_or("нет client url")?, &jar, &tr, size > 0).await?;
    }
    let libs = collect_libs(root, v);
    let todo: Vec<&LibFile> = libs.iter().filter(|l| !l.path.exists() && !l.url.is_empty()).collect();
    if !todo.is_empty() {
        let total: u64 = todo.iter().map(|l| l.size).sum();
        let tr = Tracker::new(app, "Библиотеки", todo.len(), total);
        let trr = &tr;
        let mut s = stream::iter(todo.into_iter().map(move |l| async move { download_t(&l.url, &l.path, trr, l.size > 0).await })).buffer_unordered(16);
        while let Some(r) = s.next().await { r?; }
    }
    let natives = root.join("versions").join(&jar_id).join("natives");
    let _ = std::fs::create_dir_all(&natives);
    for l in libs.iter().filter(|l| l.native && l.path.exists()) { let _ = extract_zip(&l.path, &natives, None, true); }
    let cp: Vec<PathBuf> = {
        let mut seen = std::collections::HashSet::new();
        libs.iter().filter(|l| l.path.exists()).map(|l| l.path.clone()).filter(|p| seen.insert(p.clone())).collect()
    };
    let ai = &v["assetIndex"];
    let idx_path = root.join("assets/indexes").join(format!("{}.json", ai["id"].as_str().unwrap_or("legacy")));
    if !idx_path.exists() { download(ai["url"].as_str().ok_or("нет assetIndex")?, &idx_path).await?; }
    let idx = read_json(&idx_path)?;
    let mut missing: Vec<(String, u64)> = vec![];
    if let Some(o) = idx["objects"].as_object() {
        for x in o.values() {
            if let Some(h) = x["hash"].as_str() {
                if !root.join("assets/objects").join(&h[..2]).join(h).exists() { missing.push((h.to_string(), x["size"].as_u64().unwrap_or(0))); }
            }
        }
    }
    if !missing.is_empty() {
        let total: u64 = missing.iter().map(|m| m.1).sum();
        let tr = Tracker::new(app, "Ресурсы игры", missing.len(), total);
        let trr = &tr;
        let mut s = stream::iter(missing.into_iter().map(move |(h, sz)| async move {
            let url = format!("https://resources.download.minecraft.net/{}/{}", &h[..2], h);
            download_t(&url, &root.join("assets/objects").join(&h[..2]).join(&h), trr, sz > 0).await
        })).buffer_unordered(32);
        while let Some(r) = s.next().await { r?; }
    }
    let mut full: Vec<PathBuf> = cp;
    full.push(jar);
    Ok((full, natives))
}

pub async fn ensure_java(app: &AppHandle, root: &Path, major: u32) -> R<PathBuf> {
    let dir = root.join("runtimes").join(format!("jre-{major}"));
    let find = |d: &Path| -> Option<PathBuf> { walkdir::WalkDir::new(d).into_iter().filter_map(|e| e.ok()).find(|e| e.file_name() == "java.exe").map(|e| e.into_path()) };
    if let Some(p) = find(&dir) { return Ok(p); }
    let url = format!("https://api.adoptium.net/v3/binary/latest/{major}/ga/windows/x64/jre/hotspot/normal/eclipse");
    let z = root.join("runtimes").join(format!("jre-{major}.zip"));
    let tr = Tracker::new(app, &format!("Java {major} (Temurin)"), 1, 0);
    download_t(&url, &z, &tr, false).await?;
    log(app, "Распаковка Java...");
    extract_zip(&z, &dir, None, false)?;
    let _ = std::fs::remove_file(&z);
    find(&dir).ok_or_else(|| "java.exe не найден после распаковки".to_string())
}

pub async fn ensure_authlib(root: &Path) -> R<PathBuf> {
    let p = root.join("runtimes").join("authlib-injector.jar");
    if !p.exists() {
        let j = get_json("https://authlib-injector.yushi.moe/artifact/latest.json").await?;
        download(j["download_url"].as_str().ok_or("authlib url")?, &p).await?;
    }
    Ok(p)
}

fn subst(s: &str, m: &HashMap<&str, String>) -> String {
    let mut r = s.to_string();
    for (k, v) in m { r = r.replace(&format!("${{{k}}}"), v); }
    r
}
fn flatten(args: &Value, m: &HashMap<&str, String>) -> Vec<String> {
    let mut out = vec![];
    for a in args.as_array().cloned().unwrap_or_default() {
        if let Some(s) = a.as_str() { out.push(subst(s, m)); continue; }
        if !rules_ok(&a["rules"]) { continue; }
        match &a["value"] {
            Value::String(s) => out.push(subst(s, m)),
            Value::Array(l) => for x in l { if let Some(s) = x.as_str() { out.push(subst(s, m)); } },
            _ => {}
        }
    }
    out
}

pub fn instance_dir(root: &Path, name: &str) -> PathBuf { root.join("instances").join(name) }
pub fn read_instance(root: &Path, name: &str) -> R<Instance> {
    serde_json::from_value(read_json(&instance_dir(root, name).join("instance.json"))?).map_err(es)
}

pub async fn launch(app: AppHandle, name: String) -> R<()> {
    let root = root();
    let cfg = load_cfg();
    let inst = read_instance(&root, &name)?;
    let acc = crate::auth::fresh_active().await?;
    let v = resolve(&root, &inst.version_id)?;
    let major = v["javaVersion"]["majorVersion"].as_u64().unwrap_or(8) as u32;
    let java = ensure_java(&app, &root, major).await?;
    let (cp, natives) = ensure_files(&app, &root, &v).await?;
    let gdir = instance_dir(&root, &name).join("minecraft");
    let sep = ";";
    let cp_s = cp.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>().join(sep);
    let utype = if acc.kind == "microsoft" { "msa" } else if acc.kind == "elyby" { "mojang" } else { "legacy" };
    let mut m: HashMap<&str, String> = HashMap::new();
    m.insert("auth_player_name", acc.name.clone()); m.insert("version_name", inst.version_id.clone());
    m.insert("game_directory", gdir.to_string_lossy().into()); m.insert("assets_root", root.join("assets").to_string_lossy().into());
    m.insert("assets_index_name", v["assetIndex"]["id"].as_str().unwrap_or("legacy").into());
    m.insert("auth_uuid", acc.uuid.clone());
    m.insert("auth_access_token", if acc.access_token.is_empty() { "0".into() } else { acc.access_token.clone() });
    let tok = m["auth_access_token"].clone();
    m.insert("auth_session", tok);
    m.insert("clientid", "tata".into()); m.insert("auth_xuid", "0".into()); m.insert("user_type", utype.into());
    m.insert("version_type", "Tata Launcher".into()); m.insert("natives_directory", natives.to_string_lossy().into());
    m.insert("launcher_name", "TataLauncher".into()); m.insert("launcher_version", "0.1.0".into());
    m.insert("classpath", cp_s.clone()); m.insert("library_directory", root.join("libraries").to_string_lossy().into());
    m.insert("classpath_separator", sep.into()); m.insert("user_properties", "{}".into());
    m.insert("game_assets", root.join("assets/virtual/legacy").to_string_lossy().into());
    let mut jvm: Vec<String> = vec![format!("-Xmx{}M", if inst.ram_mb > 0 { inst.ram_mb } else { cfg.ram_mb })];
    jvm.extend(cfg.jvm_args.split_whitespace().map(String::from));
    jvm.extend(inst.jvm_args.split_whitespace().map(String::from));
    if acc.kind == "elyby" {
        let a = ensure_authlib(&root).await?;
        jvm.push(format!("-javaagent:{}=https://authserver.ely.by/api/authlib-injector", a.to_string_lossy()));
    }
    let mut vj: Vec<String> = if v["arguments"]["jvm"].is_null() {
        vec!["-Djava.library.path=${natives_directory}".to_string(), "-cp".into(), "${classpath}".into()].into_iter().map(|s| subst(&s, &m)).collect()
    } else { flatten(&v["arguments"]["jvm"], &m) };
    jvm.append(&mut vj);
    let mut game: Vec<String> = if let Some(s) = v["minecraftArguments"].as_str() { s.split_whitespace().map(|x| subst(x, &m)).collect() } else { flatten(&v["arguments"]["game"], &m) };
    if cfg.fullscreen { game.push("--fullscreen".into()); } else { game.extend(["--width".into(), cfg.width.to_string(), "--height".into(), cfg.height.to_string()]); }
    let mut cmd = tokio::process::Command::new(&java);
    cmd.args(&jvm).arg(v["mainClass"].as_str().ok_or("mainClass")?).args(&game).current_dir(&gdir)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)] { cmd.creation_flags(0x08000000); }
    log(&app, "Запуск игры...");
    let mut child = cmd.spawn().map_err(es)?;
    let (so, se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    for r in [Box::new(so) as Box<dyn tokio::io::AsyncRead + Unpin + Send>, Box::new(se)] {
        let a = app.clone();
        tokio::spawn(async move { let mut l = BufReader::new(r).lines(); while let Ok(Some(s)) = l.next_line().await { log(&a, &s); } });
    }
    let a = app.clone();
    tokio::spawn(async move { let c = child.wait().await.map(|s| s.code().unwrap_or(-1)).unwrap_or(-1); log(&a, &format!("Игра завершилась, код {c}")); let _ = a.emit("game-exit", c); });
    Ok(())
}

pub async fn list_versions() -> R<Value> {
    let m = manifest().await?;
    Ok(m["versions"].clone())
}

async fn run_installer(app: &AppHandle, root: &Path, url: &str, file: &str) -> R<()> {
    let jar = root.join("runtimes").join(file);
    download(url, &jar).await?;
    let lp = root.join("launcher_profiles.json");
    if !lp.exists() { std::fs::write(&lp, r#"{"profiles":{},"selectedProfile":"x"}"#).map_err(es)?; }
    let java = ensure_java(app, root, 21).await?;
    log(app, "Запуск установщика загрузчика...");
    let out = tokio::process::Command::new(java).arg("-jar").arg(&jar).arg("--installClient").arg(root).current_dir(root).output().await.map_err(es)?;
    log(app, &String::from_utf8_lossy(&out.stdout));
    if !out.status.success() { return Err(format!("Установщик завершился с ошибкой: {}", String::from_utf8_lossy(&out.stderr))); }
    Ok(())
}
fn versions_set(root: &Path) -> std::collections::HashSet<String> {
    std::fs::read_dir(root.join("versions")).map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default()
}
fn between(s: &str, a: &str, b: &str) -> Vec<String> {
    let mut out = vec![]; let mut rest = s;
    while let Some(i) = rest.find(a) { rest = &rest[i + a.len()..]; if let Some(j) = rest.find(b) { out.push(rest[..j].to_string()); rest = &rest[j..]; } else { break; } }
    out
}

pub async fn install_loader(app: &AppHandle, root: &Path, mc: &str, loader: &str, lv: &str) -> R<(String, String)> {
    match loader {
        "fabric" | "quilt" => {
            let base = if loader == "fabric" { "https://meta.fabricmc.net/v2/versions/loader" } else { "https://meta.quiltmc.org/v3/versions/loader" };
            let ver = if lv.is_empty() || lv == "latest" {
                let l = get_json(&format!("{base}/{mc}")).await?;
                l[0]["loader"]["version"].as_str().ok_or(format!("{loader} не поддерживает {mc}"))?.to_string()
            } else { lv.to_string() };
            let pj = get_json(&format!("{base}/{mc}/{ver}/profile/json")).await?;
            let id = pj["id"].as_str().ok_or("profile id")?.to_string();
            let p = root.join("versions").join(&id).join(format!("{id}.json"));
            std::fs::create_dir_all(p.parent().unwrap()).map_err(es)?;
            std::fs::write(&p, serde_json::to_string_pretty(&pj).map_err(es)?).map_err(es)?;
            Ok((id, ver))
        }
        "forge" => {
            let ver = if lv.is_empty() || lv == "latest" {
                let p = get_json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").await?;
                p["promos"][format!("{mc}-latest")].as_str().ok_or(format!("Forge для {mc} не найден"))?.to_string()
            } else { lv.to_string() };
            let before = versions_set(root);
            let full = format!("{mc}-{ver}");
            run_installer(app, root, &format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{full}/forge-{full}-installer.jar"), "forge-installer.jar").await?;
            let after = versions_set(root);
            let id = after.difference(&before).next().cloned().or_else(|| after.iter().find(|x| x.contains("forge") && x.contains(&ver)).cloned()).ok_or("версия Forge не найдена после установки")?;
            Ok((id, ver))
        }
        "neoforge" => {
            let ver = if lv.is_empty() || lv == "latest" {
                let xml = client().get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml").send().await.map_err(es)?.text().await.map_err(es)?;
                let parts: Vec<&str> = mc.split('.').collect();
                let prefix = format!("{}.{}.", parts.get(1).unwrap_or(&"0"), parts.get(2).unwrap_or(&"0"));
                between(&xml, "<version>", "</version>").into_iter().filter(|v| v.starts_with(&prefix)).last().ok_or(format!("NeoForge для {mc} не найден"))?
            } else { lv.to_string() };
            let before = versions_set(root);
            run_installer(app, root, &format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{ver}/neoforge-{ver}-installer.jar"), "neoforge-installer.jar").await?;
            let after = versions_set(root);
            let id = after.difference(&before).next().cloned().or_else(|| after.iter().find(|x| x.to_lowercase().contains("neoforge") && x.contains(&ver)).cloned()).ok_or("версия NeoForge не найдена")?;
            Ok((id, ver))
        }
        _ => Ok((mc.to_string(), String::new())),
    }
}

pub async fn create_instance(app: &AppHandle, name: &str, mc: &str, loader: &str, lv: &str) -> R<Instance> {
    let root = root();
    let dir = instance_dir(&root, name);
    if dir.join("instance.json").exists() { return Err("Инстанс с таким именем уже существует".into()); }
    progress(app, "Установка версии", 0, 1);
    ensure_vanilla(&root, mc).await?;
    let (vid, lver) = install_loader(app, &root, mc, loader, lv).await?;
    let g = dir.join("minecraft");
    for d in ["mods", "resourcepacks", "shaderpacks", "saves", "config"] { std::fs::create_dir_all(g.join(d)).map_err(es)?; }
    if !g.join("options.txt").exists() { std::fs::write(g.join("options.txt"), "").map_err(es)?; }
    let inst = Instance { name: name.into(), game_version: mc.into(), loader: loader.into(), loader_version: lver, version_id: vid, ram_mb: 0, jvm_args: String::new() };
    std::fs::write(dir.join("instance.json"), serde_json::to_string_pretty(&inst).map_err(es)?).map_err(es)?;
    progress(app, "Готово", 1, 1);
    Ok(inst)
}

pub fn list_instances() -> Vec<Instance> {
    let root = root();
    std::fs::read_dir(root.join("instances")).map(|d| d.filter_map(|e| e.ok()).filter_map(|e| read_instance(&root, &e.file_name().to_string_lossy()).ok()).collect()).unwrap_or_default()
}

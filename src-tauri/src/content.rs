use crate::game;
use crate::util::*;
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::AppHandle;

pub const CF_KEY: &str = match option_env!("CURSEFORGE_API_KEY") { Some(k) => k, None => "$2a$10$1qYFAHOmazARncr6nXSsteeswlHcB4o4CnDI/xCy6iA/HbJSnGOwS" };

fn folder(kind: &str) -> &'static str { match kind { "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => "mods" } }
fn cf_class(kind: &str) -> u32 { match kind { "resourcepack" => 12, "shader" => 6552, _ => 6 } }
fn cf_loader(l: &str) -> u32 { match l { "forge" => 1, "fabric" => 4, "quilt" => 5, "neoforge" => 6, _ => 0 } }

async fn cf_get(path: &str) -> R<Value> {
    client().get(format!("https://api.curseforge.com/v1{path}")).header("x-api-key", CF_KEY).send().await.map_err(es)?.error_for_status().map_err(es)?.json().await.map_err(es)
}

pub async fn search(source: &str, kind: &str, query: &str, instance: &str) -> R<Vec<Value>> {
    let inst = game::read_instance(&root(), instance)?;
    let mut out = vec![];
    if source == "modrinth" || source == "all" {
        let mut facets = vec![json!([format!("project_type:{}", match kind { "resourcepack" => "resourcepack", "shader" => "shader", _ => "mod" })]), json!([format!("versions:{}", inst.game_version)])];
        if kind == "mod" && inst.loader != "vanilla" { facets.push(json!([format!("categories:{}", inst.loader)])); }
        let facets_s = Value::Array(facets).to_string();
        let r: Value = client().get("https://api.modrinth.com/v2/search").query(&[("query", query), ("limit", "20"), ("facets", facets_s.as_str())])
            .send().await.map_err(es)?.json().await.map_err(es)?;
        for h in r["hits"].as_array().cloned().unwrap_or_default() {
            out.push(json!({"source": "modrinth", "id": h["project_id"], "title": h["title"], "description": h["description"], "icon": h["icon_url"], "downloads": h["downloads"]}));
        }
    }
    if source == "curseforge" || source == "all" {
        let mut q = format!("/mods/search?gameId=432&classId={}&searchFilter={}&gameVersion={}&sortField=2&sortOrder=desc&pageSize=20", cf_class(kind), urlenc(query), inst.game_version);
        if kind == "mod" && cf_loader(&inst.loader) > 0 { q += &format!("&modLoaderType={}", cf_loader(&inst.loader)); }
        let r = cf_get(&q).await?;
        for h in r["data"].as_array().cloned().unwrap_or_default() {
            out.push(json!({"source": "curseforge", "id": h["id"].to_string(), "title": h["name"], "description": h["summary"], "icon": h["logo"]["thumbnailUrl"], "downloads": h["downloadCount"]}));
        }
    }
    if source == "all" { out.sort_by(|a, b| b["downloads"].as_f64().partial_cmp(&a["downloads"].as_f64()).unwrap()); }
    Ok(out)
}
fn urlenc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{:02X}", b) }).collect() }

fn inst_dir(instance: &str, kind: &str) -> PathBuf { game::instance_dir(&root(), instance).join("minecraft").join(folder(kind)) }

pub async fn install(app: &AppHandle, source: &str, kind: &str, id: &str, instance: &str) -> R<Vec<String>> {
    let inst = game::read_instance(&root(), instance)?;
    let mut done = vec![]; let mut seen = std::collections::HashSet::new();
    let mut queue = vec![(source.to_string(), id.to_string())];
    let mut depth = 0;
    while let Some((src, pid)) = queue.pop() {
        depth += 1; if depth > 40 { break; }
        if !seen.insert(format!("{src}:{pid}")) { continue; }
        let dir = inst_dir(instance, kind);
        if src == "modrinth" {
            let mut q = vec![("game_versions", json!([inst.game_version]).to_string())];
            if kind == "mod" && inst.loader != "vanilla" { q.push(("loaders", json!([inst.loader]).to_string())); }
            let vs: Value = client().get(format!("https://api.modrinth.com/v2/project/{pid}/version")).query(&q).send().await.map_err(es)?.json().await.map_err(es)?;
            let Some(v) = vs.as_array().and_then(|a| a.first()) else { if pid == id { return Err("Нет совместимой версии".into()); } continue };
            let f = v["files"].as_array().and_then(|a| a.iter().find(|f| f["primary"] == true).or(a.first())).ok_or("нет файлов")?;
            let name = f["filename"].as_str().unwrap_or("file.jar");
            game::log(app, &format!("Скачивание {name}"));
            download(f["url"].as_str().ok_or("url")?, &dir.join(name)).await?;
            done.push(name.to_string());
            for d in v["dependencies"].as_array().cloned().unwrap_or_default() {
                if d["dependency_type"] == "required" { if let Some(p) = d["project_id"].as_str() { queue.push(("modrinth".into(), p.into())); } }
            }
        } else {
            let mut q = format!("/mods/{pid}/files?gameVersion={}&pageSize=1", inst.game_version);
            if kind == "mod" && cf_loader(&inst.loader) > 0 { q += &format!("&modLoaderType={}", cf_loader(&inst.loader)); }
            let r = cf_get(&q).await?;
            let Some(f) = r["data"].as_array().and_then(|a| a.first()) else { if pid == id { return Err("Нет совместимого файла".into()); } continue };
            let name = f["fileName"].as_str().unwrap_or("file.jar");
            let url = f["downloadUrl"].as_str().map(String::from).unwrap_or_else(|| { let fid = f["id"].as_u64().unwrap_or(0); format!("https://edge.forgecdn.net/files/{}/{}/{}", fid / 1000, fid % 1000, name) });
            game::log(app, &format!("Скачивание {name}"));
            download(&url, &dir.join(name)).await?;
            done.push(name.to_string());
            for d in f["dependencies"].as_array().cloned().unwrap_or_default() {
                if d["relationType"] == 3 { queue.push(("curseforge".into(), d["modId"].to_string())); }
            }
        }
    }
    Ok(done)
}

struct Pack { name: String, mc: String, loader: String, lver: String, files: Vec<(String, Vec<String>)>, cf_files: Vec<(u64, u64)>, overrides: Vec<String> }

fn parse_pack(p: &std::path::Path) -> R<Pack> {
    use std::io::Read;
    let mut ar = zip::ZipArchive::new(std::fs::File::open(p).map_err(es)?).map_err(es)?;
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("modpack").to_string();
    let mut read = |n: &str| -> Option<String> { let mut s = String::new(); ar.by_name(n).ok()?.read_to_string(&mut s).ok()?; Some(s) };
    if let Some(s) = read("modrinth.index.json") {
        let j: Value = serde_json::from_str(&s).map_err(es)?;
        let d = &j["dependencies"];
        let mc = d["minecraft"].as_str().ok_or("нет версии minecraft")?.to_string();
        let (l, v) = if let Some(v) = d["fabric-loader"].as_str() { ("fabric", v) } else if let Some(v) = d["quilt-loader"].as_str() { ("quilt", v) }
            else if let Some(v) = d["neoforge"].as_str() { ("neoforge", v) } else if let Some(v) = d["forge"].as_str() { ("forge", v) } else { ("vanilla", "") };
        let mut files: Vec<(String, Vec<String>)> = vec![];
        for f in j["files"].as_array().cloned().unwrap_or_default() {
            if f["env"]["client"] == "unsupported" { continue; }
            let urls: Vec<String> = f["downloads"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            files.push((f["path"].as_str().unwrap_or("").to_string(), urls));
        }
        return Ok(Pack { name: j["name"].as_str().unwrap_or(&stem).to_string(), mc, loader: l.into(), lver: v.into(), files, cf_files: vec![], overrides: vec!["overrides".into(), "client-overrides".into()] });
    }
    if let Some(s) = read("manifest.json") {
        let j: Value = serde_json::from_str(&s).map_err(es)?;
        let mc = j["minecraft"]["version"].as_str().ok_or("нет версии minecraft")?.to_string();
        let ml = j["minecraft"]["modLoaders"].as_array().and_then(|a| a.iter().find(|x| x["primary"] == true).or(a.first())).and_then(|x| x["id"].as_str()).unwrap_or("").to_string();
        let (l, v) = ml.split_once('-').unwrap_or(("vanilla", ""));
        let mut cf_files = vec![];
        for f in j["files"].as_array().cloned().unwrap_or_default() { cf_files.push((f["projectID"].as_u64().unwrap_or(0), f["fileID"].as_u64().unwrap_or(0))); }
        return Ok(Pack { name: j["name"].as_str().unwrap_or(&stem).to_string(), mc, loader: l.into(), lver: v.into(), files: vec![], cf_files,
            overrides: vec![j["overrides"].as_str().unwrap_or("overrides").to_string()] });
    }
    Err("Не найден modrinth.index.json или manifest.json".into())
}

pub async fn import_modpack(app: &AppHandle, path: &str) -> R<String> {
    let root = root();
    let p = PathBuf::from(path);
    let pack = parse_pack(&p)?;
    let mut iname = pack.name.replace(|c: char| "\\/:*?\"<>|".contains(c), "_");
    if game::instance_dir(&root, &iname).exists() { iname = format!("{iname}-{}", &uuid::Uuid::new_v4().simple().to_string()[..4]); }
    game::create_instance(app, &iname, &pack.mc, &pack.loader, &pack.lver).await?;
    let g = game::instance_dir(&root, &iname).join("minecraft");
    for o in &pack.overrides { let _ = extract_zip(&p, &g, Some(o.as_str()), false); }
    let total = pack.files.len() + pack.cf_files.len();
    let tr = Tracker::new(app, "Файлы сборки", total, 0);
    for (rel, urls) in &pack.files {
        if rel.contains("..") { tr.file_done(); continue; }
        if let Some(u) = urls.first() { download_t(u, &g.join(rel), &tr, false).await?; } else { tr.file_done(); }
    }
    for (pid, fid) in &pack.cf_files {
        let r = cf_get(&format!("/mods/{pid}/files/{fid}")).await?;
        let f = &r["data"];
        let fname = f["fileName"].as_str().unwrap_or("mod.jar");
        let url = f["downloadUrl"].as_str().map(String::from).unwrap_or_else(|| format!("https://edge.forgecdn.net/files/{}/{}/{}", fid / 1000, fid % 1000, fname));
        download_t(&url, &g.join("mods").join(fname), &tr, false).await?;
    }
    Ok(iname)
}

use crate::util::*;
use base64::Engine;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
pub struct Skin { pub id: String, pub name: String, pub model: String, pub file: String }

fn dir() -> std::path::PathBuf { root().join("skins") }
fn read() -> Vec<Skin> { std::fs::read_to_string(dir().join("index.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
fn write(v: &[Skin]) -> R<()> { std::fs::write(dir().join("index.json"), serde_json::to_string_pretty(v).map_err(es)?).map_err(es) }

pub fn list() -> Vec<Skin> { read() }
pub fn add(name: &str, model: &str, b64: &str) -> R<Skin> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.split(',').last().unwrap_or("")).map_err(es)?;
    if bytes.len() < 8 || &bytes[1..4] != b"PNG" { return Err("Нужен PNG-файл".into()); }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let file = format!("{id}.png");
    std::fs::write(dir().join(&file), bytes).map_err(es)?;
    let s = Skin { id, name: name.into(), model: model.into(), file };
    let mut v = read(); v.push(s.clone()); write(&v)?; Ok(s)
}
pub fn delete(id: &str) -> R<()> {
    let mut v = read();
    if let Some(s) = v.iter().find(|s| s.id == id) { let _ = std::fs::remove_file(dir().join(&s.file)); }
    v.retain(|s| s.id != id); write(&v)
}
pub fn data(id: &str) -> R<String> {
    let s = read().into_iter().find(|s| s.id == id).ok_or("скин не найден")?;
    let b = std::fs::read(dir().join(s.file)).map_err(es)?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}
pub async fn fetch_by_name(name: &str) -> R<String> {
    let b = client().get(format!("https://minotar.net/skin/{name}")).send().await.map_err(es)?.error_for_status().map_err(es)?.bytes().await.map_err(es)?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}
pub async fn apply(id: &str) -> R<String> {
    let s = read().into_iter().find(|s| s.id == id).ok_or("скин не найден")?;
    let acc = crate::auth::fresh_active().await?;
    match acc.kind.as_str() {
        "microsoft" => {
            let bytes = std::fs::read(dir().join(&s.file)).map_err(es)?;
            let form = reqwest::multipart::Form::new()
                .text("variant", if s.model == "slim" { "slim" } else { "classic" })
                .part("file", reqwest::multipart::Part::bytes(bytes).file_name("skin.png").mime_str("image/png").map_err(es)?);
            let r = client().post("https://api.minecraftservices.com/minecraft/profile/skins").bearer_auth(&acc.access_token).multipart(form).send().await.map_err(es)?;
            if !r.status().is_success() { return Err(format!("Mojang: {}", r.text().await.unwrap_or_default())); }
            Ok("Скин применён к аккаунту Microsoft".into())
        }
        "elyby" => {
            let bytes = std::fs::read(dir().join(&s.file)).map_err(es)?;
            let form = reqwest::multipart::Form::new()
                .text("model", if s.model == "slim" { "slim" } else { "default" })
                .part("file", reqwest::multipart::Part::bytes(bytes).file_name("skin.png").mime_str("image/png").map_err(es)?);
            let r = client().put(format!("https://authserver.ely.by/api/user/skin/{}", acc.uuid)).bearer_auth(&acc.access_token).multipart(form).send().await.map_err(es)?;
            if !r.status().is_success() { return Err(format!("Ely.by не принял скин ({}). Скин сохранён локально; загрузите его на ely.by вручную.", r.status())); }
            Ok("Скин отправлен на Ely.by".into())
        }
        _ => Ok("Оффлайн-аккаунт: скин сохранён локально (виден только в превью)".into()),
    }
}

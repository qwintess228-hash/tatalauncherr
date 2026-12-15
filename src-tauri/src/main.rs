#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod auth; mod content; mod game; mod skins; mod util;
use serde_json::Value;
use tauri::AppHandle;
use util::*;

#[tauri::command] fn get_config() -> Config { let mut c = load_cfg(); if c.accounts.is_empty() { c.active.clear(); } c }
#[tauri::command] fn save_config(cfg: Config) -> R<()> { save_cfg(&cfg) }
#[tauri::command] fn system_ram() -> u64 { let mut s = sysinfo::System::new(); s.refresh_memory(); s.total_memory() / 1024 / 1024 }
#[tauri::command] async fn versions() -> R<Value> { game::list_versions().await }
#[tauri::command] fn list_instances() -> Vec<game::Instance> { game::list_instances() }
#[tauri::command] async fn create_instance(app: AppHandle, name: String, mc: String, loader: String) -> R<game::Instance> { game::create_instance(&app, &name, &mc, &loader, "latest").await }
#[tauri::command] fn delete_instance(name: String) -> R<()> { std::fs::remove_dir_all(game::instance_dir(&root(), &name)).map_err(es) }
#[tauri::command] async fn launch(app: AppHandle, name: String) -> R<()> { game::launch(app, name).await }
#[tauri::command] fn add_offline(name: String) -> R<Account> { auth::add_offline(name.trim()) }
#[tauri::command] async fn ms_start() -> R<Value> { auth::ms_start().await }
#[tauri::command] async fn ms_poll(device_code: String) -> R<Option<Account>> { auth::ms_poll(&device_code).await }
#[tauri::command] async fn elyby_login(user: String, pass: String) -> R<Account> { auth::elyby_login(&user, &pass).await }
#[tauri::command] fn remove_account(id: String) -> R<()> { let mut c = load_cfg(); c.accounts.retain(|a| a.id != id); if c.active == id { c.active = c.accounts.first().map(|a| a.id.clone()).unwrap_or_default(); } save_cfg(&c) }
#[tauri::command] fn set_active(id: String) -> R<()> { let mut c = load_cfg(); c.active = id; save_cfg(&c) }
#[tauri::command] fn skin_list() -> Vec<skins::Skin> { skins::list() }
#[tauri::command] fn skin_add(name: String, model: String, data: String) -> R<skins::Skin> { skins::add(&name, &model, &data) }
#[tauri::command] fn skin_delete(id: String) -> R<()> { skins::delete(&id) }
#[tauri::command] fn skin_data(id: String) -> R<String> { skins::data(&id) }
#[tauri::command] async fn skin_apply(id: String) -> R<String> { skins::apply(&id).await }
#[tauri::command] async fn fetch_skin(name: String) -> R<String> { skins::fetch_by_name(&name).await }
#[tauri::command] async fn content_search(source: String, kind: String, query: String, instance: String) -> R<Vec<Value>> { content::search(&source, &kind, &query, &instance).await }
#[tauri::command] async fn content_install(app: AppHandle, source: String, kind: String, id: String, instance: String) -> R<Vec<String>> { content::install(&app, &source, &kind, &id, &instance).await }
#[tauri::command] async fn import_modpack(app: AppHandle, path: String) -> R<String> { content::import_modpack(&app, &path).await }
#[tauri::command] fn set_background(path: String) -> R<String> {
    let ext = std::path::Path::new(&path).extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
    let dest = app_dir().join(format!("background.{ext}"));
    std::fs::copy(&path, &dest).map_err(es)?;
    Ok(dest.to_string_lossy().to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let pk = app.config().plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(|p| p.as_str()).unwrap_or("REPLACE").to_string();
            if !pk.contains("REPLACE") { app.handle().plugin(tauri_plugin_updater::Builder::new().build())?; }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_config, save_config, system_ram, versions, list_instances, create_instance, delete_instance, launch,
            add_offline, ms_start, ms_poll, elyby_login, remove_account, set_active, skin_list, skin_add, skin_delete, skin_data, skin_apply, fetch_skin,
            content_search, content_install, import_modpack, set_background])
        .run(tauri::generate_context!())
        .expect("error while running Tata Launcher");
}

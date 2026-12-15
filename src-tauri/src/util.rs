use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::io::Write;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use tauri::Emitter;

pub type R<T> = Result<T, String>;
pub fn es<E: std::fmt::Display>(e: E) -> String { e.to_string() }

pub fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().user_agent("TataLauncher/0.1 (github.com/tata-launcher)").build().unwrap())
}

pub fn app_dir() -> PathBuf {
    let p = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("TataLauncher");
    let _ = std::fs::create_dir_all(&p);
    p
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Account {
    pub id: String, pub kind: String, pub name: String, pub uuid: String,
    pub access_token: String, pub refresh_token: String, pub client_token: String, pub expires: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub data_dir: String, pub accounts: Vec<Account>, pub active: String,
    pub ram_mb: u32, pub width: u32, pub height: u32, pub fullscreen: bool, pub jvm_args: String,
    pub bg_path: String, pub bg_blur: u32, pub bg_dim: u32, pub last_instance: String,
}
impl Default for Config {
    fn default() -> Self {
        Config { data_dir: app_dir().to_string_lossy().to_string(), accounts: vec![], active: String::new(),
            ram_mb: 4096, width: 854, height: 480, fullscreen: false, jvm_args: String::new(),
            bg_path: String::new(), bg_blur: 3, bg_dim: 8, last_instance: String::new() }
    }
}
pub fn load_cfg() -> Config {
    std::fs::read_to_string(app_dir().join("config.json")).ok()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
pub fn save_cfg(c: &Config) -> R<()> {
    std::fs::write(app_dir().join("config.json"), serde_json::to_string_pretty(c).map_err(es)?).map_err(es)
}
pub fn root() -> PathBuf {
    let r = PathBuf::from(load_cfg().data_dir);
    for d in ["assets", "libraries", "versions", "runtimes", "skins", "instances"] { let _ = std::fs::create_dir_all(r.join(d)); }
    r
}

pub async fn get_json(url: &str) -> R<Value> {
    client().get(url).send().await.map_err(es)?.error_for_status().map_err(es)?.json().await.map_err(es)
}
pub async fn download(url: &str, path: &Path) -> R<()> {
    if let Some(p) = path.parent() { std::fs::create_dir_all(p).map_err(es)?; }
    let b = client().get(url).send().await.map_err(es)?.error_for_status().map_err(es)?.bytes().await.map_err(es)?;
    std::fs::write(path, b).map_err(es)
}
pub struct Tracker {
    app: tauri::AppHandle, label: String, pub done: AtomicU64, pub total: AtomicU64,
    files_done: AtomicUsize, files_total: usize, start: Instant, last: Mutex<Instant>,
}
impl Tracker {
    pub fn new(app: &tauri::AppHandle, label: &str, files_total: usize, total_bytes: u64) -> Tracker {
        Tracker { app: app.clone(), label: label.into(), done: AtomicU64::new(0), total: AtomicU64::new(total_bytes),
            files_done: AtomicUsize::new(0), files_total, start: Instant::now(), last: Mutex::new(Instant::now().checked_sub(std::time::Duration::from_secs(1)).unwrap_or_else(Instant::now)) }
    }
    pub fn emit(&self, force: bool) {
        {
            let mut l = self.last.lock().unwrap();
            if !force && l.elapsed().as_millis() < 200 { return; }
            *l = Instant::now();
        }
        let done = self.done.load(Ordering::Relaxed);
        let total = self.total.load(Ordering::Relaxed);
        let el = self.start.elapsed().as_secs_f64().max(0.001);
        let speed = done as f64 / el;
        let eta = if speed > 1.0 && total > done { (total - done) as f64 / speed } else { 0.0 };
        let _ = self.app.emit("progress", serde_json::json!({
            "label": self.label, "current": self.files_done.load(Ordering::Relaxed), "total": self.files_total,
            "bytes": done, "total_bytes": total, "speed": speed, "eta": eta }));
    }
    pub fn file_done(&self) { self.files_done.fetch_add(1, Ordering::Relaxed); self.emit(true); }
}

pub async fn download_t(url: &str, path: &Path, tr: &Tracker, sized: bool) -> R<()> {
    if let Some(p) = path.parent() { std::fs::create_dir_all(p).map_err(es)?; }
    let mut r = client().get(url).send().await.map_err(es)?.error_for_status().map_err(es)?;
    if !sized { tr.total.fetch_add(r.content_length().unwrap_or(0), Ordering::Relaxed); }
    let tmp = PathBuf::from(format!("{}.part", path.display()));
    {
        let mut f = std::fs::File::create(&tmp).map_err(es)?;
        while let Some(c) = r.chunk().await.map_err(es)? {
            f.write_all(&c).map_err(es)?;
            tr.done.fetch_add(c.len() as u64, Ordering::Relaxed);
            tr.emit(false);
        }
    }
    std::fs::rename(&tmp, path).map_err(es)?;
    tr.file_done();
    Ok(())
}

pub fn extract_zip(zip_path: &Path, dest: &Path, prefix: Option<&str>, skip_meta: bool) -> R<()> {
    let mut ar = zip::ZipArchive::new(std::fs::File::open(zip_path).map_err(es)?).map_err(es)?;
    for i in 0..ar.len() {
        let mut f = ar.by_index(i).map_err(es)?;
        let Some(name) = f.enclosed_name() else { continue };
        let mut rel = name.clone();
        if skip_meta && name.starts_with("META-INF") { continue; }
        if let Some(p) = prefix {
            match name.strip_prefix(p) { Ok(r) => rel = r.to_path_buf(), Err(_) => continue }
        }
        if rel.as_os_str().is_empty() { continue; }
        let out = dest.join(rel);
        if f.is_dir() { std::fs::create_dir_all(&out).map_err(es)?; continue; }
        if let Some(p) = out.parent() { std::fs::create_dir_all(p).map_err(es)?; }
        let mut o = std::fs::File::create(&out).map_err(es)?;
        std::io::copy(&mut f, &mut o).map_err(es)?;
    }
    Ok(())
}
pub fn offline_uuid(name: &str) -> String {
    let mut b = md5::compute(format!("OfflinePlayer:{}", name)).0;
    b[6] = (b[6] & 0x0f) | 0x30; b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{:02x}", x)).collect();
    format!("{}{}{}{}{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}
pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() }

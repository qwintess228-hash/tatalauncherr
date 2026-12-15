use crate::util::*;
use serde_json::{json, Value};

const MS_CLIENT_ID: &str = match option_env!("MS_CLIENT_ID") { Some(s) => s, None => "REPLACE_WITH_AZURE_CLIENT_ID" };
const SCOPE: &str = "XboxLive.signin offline_access";
const TOK: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";

pub fn upsert(acc: Account) -> R<()> {
    let mut c = load_cfg();
    c.accounts.retain(|a| a.id != acc.id);
    c.active = acc.id.clone();
    c.accounts.push(acc);
    save_cfg(&c)
}

pub fn add_offline(name: &str) -> R<Account> {
    let a = Account { id: format!("offline:{name}"), kind: "offline".into(), name: name.into(), uuid: offline_uuid(name), ..Default::default() };
    upsert(a.clone())?; Ok(a)
}

pub async fn ms_start() -> R<Value> {
    let r: Value = client().post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[("client_id", MS_CLIENT_ID), ("scope", SCOPE)]).send().await.map_err(es)?.json().await.map_err(es)?;
    if r["device_code"].is_null() { return Err(format!("Ошибка Microsoft: {r}")); }
    Ok(r)
}

async fn ms_chain(ms_access: &str) -> R<(String, u64, String, String)> {
    let c = client();
    let xbl: Value = c.post("https://user.auth.xboxlive.com/user/authenticate").json(&json!({
        "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access}")},
        "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"})).send().await.map_err(es)?.json().await.map_err(es)?;
    let xt = xbl["Token"].as_str().ok_or("XBL token")?.to_string();
    let uhs = xbl["DisplayClaims"]["xui"][0]["uhs"].as_str().ok_or("uhs")?.to_string();
    let xsts: Value = c.post("https://xsts.auth.xboxlive.com/xsts/authorize").json(&json!({
        "Properties": {"SandboxId": "RETAIL", "UserTokens": [xt]},
        "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"})).send().await.map_err(es)?.json().await.map_err(es)?;
    let st = xsts["Token"].as_str().ok_or(format!("XSTS: {xsts}"))?.to_string();
    let mc: Value = c.post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({"identityToken": format!("XBL3.0 x={uhs};{st}")})).send().await.map_err(es)?.json().await.map_err(es)?;
    let tok = mc["access_token"].as_str().ok_or(format!("MC login: {mc}"))?.to_string();
    let exp = now() + mc["expires_in"].as_u64().unwrap_or(86400) - 60;
    let p: Value = c.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(&tok).send().await.map_err(es)?.json().await.map_err(es)?;
    let id = p["id"].as_str().ok_or("На аккаунте нет лицензии Minecraft Java")?.to_string();
    Ok((tok, exp, id, p["name"].as_str().unwrap_or("").to_string()))
}

pub async fn ms_poll(device_code: &str) -> R<Option<Account>> {
    let r: Value = client().post(TOK).form(&[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ("client_id", MS_CLIENT_ID), ("device_code", device_code)]).send().await.map_err(es)?.json().await.map_err(es)?;
    if let Some(e) = r["error"].as_str() { return if e == "authorization_pending" || e == "slow_down" { Ok(None) } else { Err(format!("{e}: {}", r["error_description"])) }; }
    let (tok, exp, id, name) = ms_chain(r["access_token"].as_str().ok_or("token")?).await?;
    let a = Account { id: format!("ms:{id}"), kind: "microsoft".into(), name, uuid: id, access_token: tok, refresh_token: r["refresh_token"].as_str().unwrap_or("").into(), expires: exp, ..Default::default() };
    upsert(a.clone())?; Ok(Some(a))
}

pub async fn elyby_login(user: &str, pass: &str) -> R<Account> {
    let ct = uuid::Uuid::new_v4().simple().to_string();
    let r: Value = client().post("https://authserver.ely.by/auth/authenticate").json(&json!({"username": user, "password": pass, "clientToken": ct, "requestUser": true}))
        .send().await.map_err(es)?.json().await.map_err(es)?;
    if r["accessToken"].is_null() { return Err(format!("Ely.by: {}", r["errorMessage"].as_str().unwrap_or("ошибка входа (при 2FA добавьте код через ':' к паролю)"))); }
    let p = &r["selectedProfile"];
    let a = Account { id: format!("ely:{}", p["id"].as_str().unwrap_or("")), kind: "elyby".into(), name: p["name"].as_str().unwrap_or(user).into(), uuid: p["id"].as_str().unwrap_or("").into(),
        access_token: r["accessToken"].as_str().unwrap().into(), client_token: ct, expires: now() + 86400 * 2, ..Default::default() };
    upsert(a.clone())?; Ok(a)
}

pub async fn fresh_active() -> R<Account> {
    let mut c = load_cfg();
    let idx = c.accounts.iter().position(|a| a.id == c.active).ok_or("Не выбран аккаунт")?;
    let mut a = c.accounts[idx].clone();
    if a.kind == "microsoft" && a.expires <= now() {
        let r: Value = client().post(TOK).form(&[("grant_type", "refresh_token"), ("client_id", MS_CLIENT_ID), ("refresh_token", a.refresh_token.as_str()), ("scope", SCOPE)])
            .send().await.map_err(es)?.json().await.map_err(es)?;
        let (tok, exp, id, name) = ms_chain(r["access_token"].as_str().ok_or("Сессия Microsoft истекла, войдите заново")?).await?;
        a.access_token = tok; a.expires = exp; a.uuid = id; a.name = name;
        if let Some(rt) = r["refresh_token"].as_str() { a.refresh_token = rt.into(); }
    } else if a.kind == "elyby" && a.expires <= now() {
        let r: Value = client().post("https://authserver.ely.by/auth/refresh").json(&json!({"accessToken": a.access_token, "clientToken": a.client_token}))
            .send().await.map_err(es)?.json().await.map_err(es)?;
        a.access_token = r["accessToken"].as_str().ok_or("Сессия Ely.by истекла, войдите заново")?.into();
        a.expires = now() + 86400 * 2;
    } else { return Ok(a); }
    c.accounts[idx] = a.clone();
    save_cfg(&c)?;
    Ok(a)
}

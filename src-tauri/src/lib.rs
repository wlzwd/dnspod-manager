mod dns;
mod vault;

use dns::{Answer, Change, Domain, Record, Session};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Mutex;
use zeroize::Zeroizing;

type AppState = Mutex<Option<Session>>;
#[derive(Serialize)]
struct Connected {
    domains: Vec<Domain>,
    saved: bool,
    warning: Option<String>,
}
#[tauri::command]
async fn restore(app: AppHandle, state: State<'_, AppState>) -> Answer<Option<Connected>> {
    let mut slot = state.lock().await;
    let Some(secret) = vault::read(&app)? else {
        return Ok(None);
    };
    let session = Session::connect(secret).await?;
    let domains = session.domains.clone();
    *slot = Some(session);
    Ok(Some(Connected {
        domains,
        saved: true,
        warning: None,
    }))
}
#[tauri::command]
async fn connect(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    token: String,
    remember: bool,
) -> Answer<Connected> {
    let mut slot = state.lock().await;
    let id = id.trim();
    let token = Zeroizing::new(token);
    let t = token.trim();
    if id.is_empty()
        || !id.bytes().all(|c| c.is_ascii_digit())
        || t.is_empty()
        || t.contains([',', '\r', '\n'])
        || t.len() > 1024
    {
        return Err("请输入数字 API ID 和对应的 DNSPod Token".into());
    }
    let pair = Zeroizing::new(format!("{id},{t}"));
    let session = Session::connect(pair.clone()).await?;
    let (saved, warning) = if remember {
        match vault::save(&app, &pair) {
            Ok(w) => (true, w),
            Err(e) => (
                false,
                Some(format!(
                    "连接成功，凭据保存失败。{e}。下次启动可能仍会使用旧凭据。"
                )),
            ),
        }
    } else {
        vault::erase(&app)?;
        (false, None)
    };
    let domains = session.domains.clone();
    *slot = Some(session);
    Ok(Connected {
        domains,
        saved,
        warning,
    })
}
#[tauri::command]
async fn forget(app: AppHandle, state: State<'_, AppState>) -> Answer<()> {
    let mut slot = state.lock().await;
    vault::erase(&app)?;
    *slot = None;
    Ok(())
}
#[tauri::command]
async fn domains(state: State<'_, AppState>) -> Answer<Vec<Domain>> {
    let mut slot = state.lock().await;
    let s = slot.as_mut().ok_or("请先连接 DNSPod")?;
    s.domains = s.list_domains().await?;
    s.selected.clear();
    s.records.clear();
    Ok(s.domains.clone())
}
#[tauri::command]
async fn records(state: State<'_, AppState>, domain: String) -> Answer<Vec<Record>> {
    state
        .lock()
        .await
        .as_mut()
        .ok_or("请先连接 DNSPod")?
        .load(&domain)
        .await
}
#[tauri::command]
async fn change(
    state: State<'_, AppState>,
    domain: String,
    change: Change,
) -> Answer<Option<String>> {
    state
        .lock()
        .await
        .as_mut()
        .ok_or("请先连接 DNSPod")?
        .apply(&domain, change)
        .await
}
#[tauri::command]
async fn author(app: AppHandle) -> Answer<()> {
    app.opener()
        .open_url("https://github.com/wlzwd", None::<String>)
        .map_err(|_| "无法打开浏览器".into())
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .manage(AppState::default())
        .plugin(tauri_plugin_opener::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(
        tauri::plugin::Builder::<tauri::Wry>::new("credential-vault")
            .setup(|app, api| {
                use tauri::Manager;
                let handle =
                    api.register_android_plugin("com.wlzwd.dnspodmanager", "VaultPlugin")?;
                app.manage(handle);
                Ok(())
            })
            .build(),
    );
    builder
        .invoke_handler(tauri::generate_handler![
            restore, connect, forget, domains, records, change, author
        ])
        .run(tauri::generate_context!())
        .expect("无法启动 DNSPod 管理器");
}

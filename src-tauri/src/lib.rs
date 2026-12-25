mod dns;
mod vault;

use dns::{Answer, Change, Domain, Provider, Record, Session};
use serde::Serialize;
use std::collections::BTreeMap;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Mutex;
use zeroize::Zeroizing;

struct Active {
    session: Session,
    stamp: Option<String>,
}

type AppState = Mutex<Option<Active>>;

#[derive(Serialize)]
struct Connected {
    provider: Provider,
    domains: Vec<Domain>,
    saved: bool,
    warning: Option<String>,
}
#[derive(Serialize)]
struct Opened {
    account: Connected,
    records: Vec<Record>,
}

#[derive(Serialize)]
struct Listing {
    domains: Vec<Domain>,
    warning: Option<String>,
}

impl Active {
    fn cache(&self, app: &AppHandle) -> Option<String> {
        let tag = self.stamp.as_deref()?;
        vault::open(app)
            .and_then(|v| v.remember_domains(self.session.provider, tag, &self.session.domains))
            .err()
    }

    fn activate(
        self,
        slot: &mut Option<Active>,
        app: &AppHandle,
        warning: Option<String>,
    ) -> Connected {
        let cache_error = self.cache(app);
        let connected = Connected {
            provider: self.session.provider,
            domains: self.session.domains.clone(),
            saved: self.stamp.is_some(),
            warning: warning.or(cache_error),
        };
        *slot = Some(self);
        connected
    }
}

#[tauri::command]
async fn saved_providers(
    app: AppHandle,
    state: State<'_, AppState>,
    legacy_last: Option<String>,
) -> Answer<vault::Saved> {
    let _guard = state.lock().await;
    vault::open(&app)?.start(legacy_last.as_deref())
}

#[tauri::command]
async fn cached_domains(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Answer<BTreeMap<Provider, Vec<Domain>>> {
    let _guard = state.lock().await;
    vault::open(&app)?.cached_domains()
}

// Only publish a new session after the requested zone AND its records are available.
// Network failures, revoked access and stale cache entries leave the old slot intact.
async fn from_saved(
    app: &AppHandle,
    slot: &mut Option<Active>,
    provider: Provider,
    target: Option<(&str, &str)>,
) -> Answer<Option<Opened>> {
    let vault = vault::open(app)?;
    let Some((secret, stamp)) = vault.bound_secret(provider)? else {
        return Ok(None);
    };
    let mut session = Session::connect(provider, secret).await?;
    let records = match target {
        Some((id, name)) => session.load_cached(id, name).await?,
        None => Vec::new(),
    };
    vault.check_stamp(provider, &stamp)?;
    let warning = vault
        .select(provider)
        .err()
        .map(|e| format!("连接成功，未能更新自动连接偏好。{e}"));
    let account = Active {
        session,
        stamp: Some(stamp),
    }
    .activate(slot, app, warning);
    Ok(Some(Opened { account, records }))
}

#[tauri::command]
async fn restore(
    app: AppHandle,
    provider: Provider,
    state: State<'_, AppState>,
) -> Answer<Option<Connected>> {
    let mut slot = state.lock().await;
    Ok(from_saved(&app, &mut slot, provider, None)
        .await?
        .map(|o| o.account))
}

#[tauri::command]
async fn open_domain(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: Provider,
    domain: String,
    name: String,
) -> Answer<Option<Opened>> {
    let mut slot = state.lock().await;
    from_saved(&app, &mut slot, provider, Some((&domain, &name))).await
}

// Use a temporary session for inactive providers. No network I/O while holding
// the active slot, no change to the selected domain or auto-connect preference.
#[tauri::command]
async fn inspect_domains(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: Provider,
) -> Answer<Option<Listing>> {
    let vault = vault::open(&app)?;
    let (secret, stamp) = {
        let _guard = state.lock().await;
        let Some(pair) = vault.bound_secret(provider)? else {
            return Ok(None);
        };
        pair
    };
    let session = Session::connect(provider, secret).await?;
    let _guard = state.lock().await;
    vault.check_stamp(provider, &stamp)?;
    let warning = vault
        .remember_domains(provider, &stamp, &session.domains)
        .err();
    Ok(Some(Listing {
        domains: session.domains,
        warning,
    }))
}

#[tauri::command]
async fn connect(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: Provider,
    id: String,
    token: String,
    remember: bool,
) -> Answer<Connected> {
    let mut slot = state.lock().await;
    let id = id.trim();
    let token = Zeroizing::new(token);
    let t = token.trim();
    provider.validate(id, t)?;
    let pair = Zeroizing::new(format!("{id},{t}"));
    let session = Session::connect(provider, pair.clone()).await?;
    let (stamp, warning) = if remember {
        match vault::open(&app).and_then(|v| v.save(provider, &pair)) {
            Ok(tag) => (Some(tag), None),
            Err(e) => (
                None,
                Some(format!(
                    "连接成功，凭据保存失败。{e}。下次启动可能仍会使用旧凭据。"
                )),
            ),
        }
    } else {
        vault::open(&app)?.erase(provider, true)?;
        (None, None)
    };
    Ok(Active { session, stamp }.activate(&mut slot, &app, warning))
}

#[tauri::command]
async fn forget(app: AppHandle, provider: Provider, state: State<'_, AppState>) -> Answer<()> {
    let mut slot = state.lock().await;
    let stop_auto = slot.as_ref().is_none_or(|s| s.session.provider == provider);
    vault::open(&app)?.erase(provider, stop_auto)?;
    if slot
        .as_ref()
        .is_some_and(|s| s.session.provider == provider)
    {
        *slot = None;
    }
    Ok(())
}

fn current(slot: &mut Option<Active>, provider: Provider) -> Answer<&mut Active> {
    let active = slot.as_mut().ok_or("请先连接 DNS 服务商")?;
    if active.session.provider != provider {
        return Err("当前服务商已改变，请刷新后重试".into());
    }
    Ok(active)
}

#[tauri::command]
async fn domains(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: Provider,
) -> Answer<Listing> {
    let mut slot = state.lock().await;
    let active = current(&mut slot, provider)?;
    let s = &mut active.session;
    s.domains = s.list_domains().await?;
    s.selected.clear();
    s.records.clear();
    Ok(Listing {
        domains: s.domains.clone(),
        warning: active.cache(&app),
    })
}

#[tauri::command]
async fn records(
    state: State<'_, AppState>,
    provider: Provider,
    domain: String,
) -> Answer<Vec<Record>> {
    let mut slot = state.lock().await;
    current(&mut slot, provider)?.session.load(&domain).await
}

#[tauri::command]
async fn change(
    state: State<'_, AppState>,
    provider: Provider,
    domain: String,
    change: Change,
) -> Answer<Option<String>> {
    let mut slot = state.lock().await;
    current(&mut slot, provider)?
        .session
        .apply(&domain, change)
        .await
}
#[tauri::command]
async fn author(app: AppHandle) -> Answer<()> {
    app.opener()
        .open_url("https://github.com/wlzwd/DNSHub", None::<String>)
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
                let handle = api.register_android_plugin("com.wlzwd.dnshub", "VaultPlugin")?;
                app.manage(handle);
                Ok(())
            })
            .build(),
    );
    builder
        .invoke_handler(tauri::generate_handler![
            saved_providers,
            cached_domains,
            inspect_domains,
            open_domain,
            restore,
            connect,
            forget,
            domains,
            records,
            change,
            author
        ])
        .run(tauri::generate_context!())
        .expect("无法启动 DNSHub");
}

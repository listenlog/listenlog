#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use listenlog_server::{AppState, ServerConfig, build_router, db};
use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::{Manager, State};
use url::Url;

use crate::config::{
    ConnectionMode, DesktopConfig, DesktopStatus, load_config, resolved_db_path, save_config,
};

struct DesktopState {
    config: Mutex<DesktopConfig>,
    local_url: String,
}

#[tauri::command]
fn desktop_get_status(state: State<'_, DesktopState>) -> Result<DesktopStatus, String> {
    let cfg = state
        .config
        .lock()
        .map_err(|_| "desktop state lock poisoned".to_string())?
        .clone();
    Ok(DesktopStatus {
        mode: cfg.mode,
        db_path: resolved_db_path(&cfg).display().to_string(),
        remote_url: cfg.remote_url,
        local_url: state.local_url.clone(),
    })
}

#[tauri::command]
fn desktop_set_local(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    db_path: Option<String>,
) -> Result<(), String> {
    let mut cfg = state
        .config
        .lock()
        .map_err(|_| "desktop state lock poisoned".to_string())?;
    cfg.mode = ConnectionMode::Local;
    if let Some(p) = db_path {
        let trimmed = p.trim().to_string();
        cfg.db_path = (!trimmed.is_empty()).then_some(trimmed);
    }
    save_config(&cfg)?;
    let target = Url::parse(&state.local_url).map_err(|e| e.to_string())?;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.navigate(target);
    }
    Ok(())
}

#[tauri::command]
fn desktop_set_remote(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    remote_url: String,
) -> Result<(), String> {
    let parsed = Url::parse(remote_url.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("remote URL must use http:// or https://".to_string());
    }
    let mut cfg = state
        .config
        .lock()
        .map_err(|_| "desktop state lock poisoned".to_string())?;
    cfg.mode = ConnectionMode::Remote;
    cfg.remote_url = Some(parsed.to_string());
    save_config(&cfg)?;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.navigate(parsed);
    }
    Ok(())
}

fn spawn_local_server(db_path: std::path::PathBuf) -> Result<String, String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("failed starting tokio runtime: {e}"))?;

    let (addr_tx, addr_rx) = std::sync::mpsc::channel::<Result<SocketAddr, String>>();
    std::thread::Builder::new()
        .name("listenlog-desktop-server".to_string())
        .spawn(move || {
            rt.block_on(async move {
                let srv_cfg = ServerConfig {
                    db_path,
                    bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
                    enable_scrobble_api: false,
                    scrobble_dedupe_debounce_secs: 3,
                    no_ui: false,
                    cors_origin: None,
                    trust_proxy: false,
                    max_upload_mb: 512,
                    unsafe_no_auth: false,
                    api_token: None,
                    scrobble_token: None,
                    scrobble_user: "listenlog".to_string(),
                };
                let state = match AppState::open(srv_cfg) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = addr_tx.send(Err(e));
                        return;
                    }
                };
                db::spawn_startup_orphan_recovery(state.writer.clone());
                let router = build_router(Arc::clone(&state));
                let listener = match tokio::net::TcpListener::bind(state.config.bind).await {
                    Ok(l) => l,
                    Err(e) => {
                        let _ = addr_tx.send(Err(format!("bind failed: {e}")));
                        return;
                    }
                };
                let bound = match listener.local_addr() {
                    Ok(a) => a,
                    Err(e) => {
                        let _ = addr_tx.send(Err(format!("local_addr failed: {e}")));
                        return;
                    }
                };
                let _ = addr_tx.send(Ok(bound));
                let _ = axum::serve(listener, router).await;
            });
        })
        .map_err(|e| format!("failed spawning server thread: {e}"))?;

    let addr = addr_rx
        .recv()
        .map_err(|_| "local server thread exited prematurely".to_string())??;
    Ok(format!("http://127.0.0.1:{}", addr.port()))
}

fn main() {
    let initial_cfg = load_config();
    let db_path = resolved_db_path(&initial_cfg);
    let local_url = match spawn_local_server(db_path) {
        Ok(u) => u,
        Err(err) => {
            eprintln!("ListenLog desktop failed to start local server: {err}");
            std::process::exit(1);
        }
    };

    let start_url = match initial_cfg.mode {
        ConnectionMode::Remote => initial_cfg
            .remote_url
            .clone()
            .filter(|u| Url::parse(u).is_ok())
            .unwrap_or_else(|| local_url.clone()),
        ConnectionMode::Local => local_url.clone(),
    };
    let local_url_for_menu = local_url.clone();

    let builder = tauri::Builder::default()
        .manage(DesktopState {
            config: Mutex::new(initial_cfg),
            local_url,
        })
        .invoke_handler(tauri::generate_handler![
            desktop_get_status,
            desktop_set_local,
            desktop_set_remote
        ])
        .setup(move |app| {
            let switch_local =
                MenuItemBuilder::with_id("switch_local", "Switch to Local Library").build(app)?;
            let quit = MenuItemBuilder::with_id("quit", "Quit ListenLog").build(app)?;
            let app_menu = SubmenuBuilder::new(app, "ListenLog")
                .item(&switch_local)
                .separator()
                .item(&quit)
                .build()?;
            let edit_menu = SubmenuBuilder::new(app, "Edit")
                .item(&PredefinedMenuItem::undo(app, None)?)
                .item(&PredefinedMenuItem::redo(app, None)?)
                .separator()
                .item(&PredefinedMenuItem::cut(app, None)?)
                .item(&PredefinedMenuItem::copy(app, None)?)
                .item(&PredefinedMenuItem::paste(app, None)?)
                .item(&PredefinedMenuItem::select_all(app, None)?)
                .build()?;
            let menu = MenuBuilder::new(app)
                .item(&app_menu)
                .item(&edit_menu)
                .build()?;
            app.set_menu(menu)?;

            if let Some(win) = app.get_webview_window("main")
                && let Ok(url) = Url::parse(&start_url)
            {
                let _ = win.navigate(url);
            }
            Ok(())
        })
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "switch_local" => {
                if let Some(state) = app.try_state::<DesktopState>()
                    && let Ok(mut cfg) = state.config.lock()
                {
                    cfg.mode = ConnectionMode::Local;
                    let _ = save_config(&cfg);
                }
                if let Some(win) = app.get_webview_window("main")
                    && let Ok(url) = Url::parse(&local_url_for_menu)
                {
                    let _ = win.navigate(url);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        });

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("ListenLog desktop runtime error: {err}");
        std::process::exit(1);
    }
}

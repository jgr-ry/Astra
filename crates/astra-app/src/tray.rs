//! Notification-area icon: Show, Settings, Do not disturb, Quit.

use std::sync::Arc;

use astra_core::config::{self, GeneralConfig};
use astra_core::i18n::Catalog;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::{agents, settings, surface, AppCore};

const ID: &str = "astra";

fn menu(app: &AppHandle, catalog: &Catalog, do_not_disturb: bool) -> tauri::Result<Menu<Wry>> {
    let show = MenuItem::with_id(app, "show", catalog.t("tray.showBubble", &[]), true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", catalog.t("tray.settings", &[]), true, None::<&str>)?;
    // Do not disturb: nothing opens by itself and agents ask in their terminal.
    let pause = CheckMenuItem::with_id(app, "pause", catalog.t("tray.pause", &[]), true, do_not_disturb, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", catalog.t("tray.quit", &[]), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&show, &settings, &sep, &pause, &sep2, &quit])
}

/// Saves do-not-disturb like any other setting, so Settings, the drop and the
/// tray agree (the tray, an automation or the palette may change it).
pub fn set_do_not_disturb(app: &AppHandle, on: bool) {
    let core = app.state::<Arc<AppCore>>();
    let next = GeneralConfig {
        do_not_disturb: on,
        ..core.general.lock().clone()
    };
    if let Err(err) = config::save(&core.paths.config, &next) {
        tracing::warn!(target: "core", %err, "cannot save do-not-disturb");
    }
    *core.general.lock() = next;
    agents::set_paused(on);
    tracing::info!(target: "core", on, "do not disturb");
    refresh(app, &core.catalog.lock(), on);
    let _ = app.emit("astra://settings-changed", &settings::snapshot(&core));
}

pub fn build(app: &AppHandle, catalog: &Catalog, do_not_disturb: bool) -> tauri::Result<()> {
    let mut builder = TrayIconBuilder::with_id(ID)
        .tooltip(catalog.t("tray.tooltip", &[]))
        .menu(&menu(app, catalog, do_not_disturb)?)
        .on_menu_event(|app: &AppHandle, event| match event.id.as_ref() {
            "quit" => app.exit(0),
            "settings" => settings::open(app, None),
            "pause" => {
                let on = !app.state::<Arc<AppCore>>().general.lock().do_not_disturb;
                set_do_not_disturb(app, on);
            }
            "show" => {
                if let Some(s) = surface::surface() {
                    s.reveal();
                }
            }
            _ => {}
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

/// Redraws the menu (new language, do-not-disturb changed elsewhere).
pub fn refresh(app: &AppHandle, catalog: &Catalog, do_not_disturb: bool) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(ID), menu(app, catalog, do_not_disturb)) {
        let _ = tray.set_menu(Some(menu));
        let _ = tray.set_tooltip(Some(catalog.t("tray.tooltip", &[])));
    }
}

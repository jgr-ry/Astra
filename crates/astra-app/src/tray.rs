//! Notification-area icon. The only place (besides Settings, later) to quit ASTRA.

use astra_core::i18n::Catalog;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::AppHandle;

use crate::{agents, surface};

pub fn build(app: &AppHandle, catalog: &Catalog) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", catalog.t("tray.showBubble", &[]), true, None::<&str>)?;
    // Do not disturb: nothing opens by itself and agents ask in their terminal.
    let pause = CheckMenuItem::with_id(app, "pause", catalog.t("tray.pause", &[]), true, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", catalog.t("tray.quit", &[]), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &pause, &sep, &quit])?;
    let pause_item = pause.clone();

    let mut builder = TrayIconBuilder::with_id("astra")
        .tooltip(catalog.t("tray.tooltip", &[]))
        .menu(&menu)
        .on_menu_event(move |app: &AppHandle, event| match event.id.as_ref() {
            "quit" => app.exit(0),
            "pause" => {
                let paused = pause_item.is_checked().unwrap_or(false);
                tracing::info!(target: "core", paused, "do not disturb");
                agents::set_paused(paused);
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

//! Notification-area icon. The only place (besides Settings, later) to quit ASTRA.

use astra_core::i18n::Catalog;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::AppHandle;

use crate::surface;

pub fn build(app: &AppHandle, catalog: &Catalog) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", catalog.t("tray.showBubble", &[]), true, None::<&str>)?;
    let reset = MenuItem::with_id(app, "reset", catalog.t("tray.resetBubble", &[]), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", catalog.t("tray.quit", &[]), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &reset, &sep, &quit])?;

    let mut builder = TrayIconBuilder::with_id("astra")
        .tooltip(catalog.t("tray.tooltip", &[]))
        .menu(&menu)
        .on_menu_event(|app: &AppHandle, event| match event.id.as_ref() {
            "quit" => app.exit(0),
            "show" => {
                if let Some(s) = surface::surface() {
                    s.reveal();
                }
            }
            "reset" => {
                if let Some(s) = surface::surface() {
                    s.reset_position();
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

//! Notification-area icon: Show, Settings, the modes, Do not disturb, Quit.

use std::sync::Arc;

use astra_core::config::GeneralConfig;
use astra_core::i18n::Catalog;
use astra_core::personality::Mode;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

use crate::{agents, settings, surface, AppCore};

pub const ID: &str = "astra";

fn menu(app: &AppHandle, catalog: &Catalog, do_not_disturb: bool) -> tauri::Result<Menu<Wry>> {
    let show = MenuItem::with_id(app, "show", catalog.t("tray.showBubble", &[]), true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", catalog.t("tray.settings", &[]), true, None::<&str>)?;
    // Do not disturb: nothing opens by itself and agents ask in their terminal.
    let pause = CheckMenuItem::with_id(app, "pause", catalog.t("tray.pause", &[]), true, do_not_disturb, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", catalog.t("tray.quit", &[]), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &settings, &sep, &pause, &sep2, &quit])?;
    // The modes (Trabajo, Juego, Noche, Normal), unless switched off: one
    // ticked, a click switches (and "Normal" puts everything back).
    let (modes, on) = {
        let core = app.state::<Arc<AppCore>>();
        let p = core.personality.lock();
        (p.modes, p.mode)
    };
    if modes {
        let items = Mode::ALL
            .into_iter()
            .map(|m| {
                let label = catalog.t(&format!("tray.mode.{}", m.id()), &[]);
                CheckMenuItem::with_id(app, format!("mode:{}", m.id()), label, true, m == on, None::<&str>)
            })
            .collect::<tauri::Result<Vec<_>>>()?;
        let refs: Vec<&dyn tauri::menu::IsMenuItem<Wry>> = items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<Wry>).collect();
        let sub = Submenu::with_items(app, catalog.t("tray.modes", &[]), true, &refs)?;
        menu.insert(&sub, 3)?;
    }
    Ok(menu)
}

/// Redraws the menu from what ASTRA has now (a mode switched, the modes
/// turned on or off). Call it holding no lock of ours.
pub fn refresh_now(app: &AppHandle, core: &AppCore) {
    let catalog = core.catalog.lock().clone();
    let dnd = core.general.lock().do_not_disturb;
    refresh(app, &catalog, dnd);
}

/// Saves do-not-disturb like any other setting, so Settings, the drop and the
/// tray agree (the tray, an automation or the palette may change it).
pub fn set_do_not_disturb(app: &AppHandle, on: bool) {
    let core = app.state::<Arc<AppCore>>();
    // Read, change and store under one lock, so a Settings change made at the
    // same moment is not lost.
    {
        let mut general = core.general.lock();
        let next = GeneralConfig {
            do_not_disturb: on,
            ..general.clone()
        };
        if let Err(err) = core.save(&next) {
            tracing::warn!(target: "core", %err, "cannot save do-not-disturb");
        }
        *general = next;
    }
    agents::set_paused(on);
    crate::quick::refresh(app);
    tracing::info!(target: "core", on, "do not disturb");
    // The menu is rebuilt on the main thread: hold no lock of ours meanwhile.
    let catalog = core.catalog.lock().clone();
    refresh(app, &catalog, on);
    settings::broadcast(app, &core);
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
            id if id.starts_with("mode:") => {
                if let Some(mode) = Mode::from_id(&id["mode:".len()..]) {
                    let core = app.state::<Arc<AppCore>>().inner().clone();
                    if let Err(err) = crate::personality::switch_mode(app, &core, mode) {
                        tracing::warn!(target: "core", %err, "mode not switched from the tray");
                    }
                }
            }
            "show" => {
                if let Some(s) = surface::surface() {
                    s.reveal();
                }
            }
            _ => {}
        });
    // Its own small picture, drawn for 16–32 px (a bigger star, a lighter
    // square): the app icon scaled down was a dark blur on a dark taskbar.
    builder = builder.icon(tauri::include_image!("icons/tray.png"));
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

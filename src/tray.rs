use crate::{
    app::{Bus, Event},
    presets::Preset,
};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
    TrayIcon, TrayIconBuilder, TrayIconEvent,
};

/// Builds the menu. Presets carry their path as the identifier.
pub fn menu(presets: &[Preset], device: &str, on: Option<bool>) -> anyhow::Result<Menu> {
    let menu = Menu::new();
    menu.append(&MenuItem::with_id("show", "Show Ravelin", true, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::new(device.replace('&', "&&"), false, None))?;
    if let Some(on) = on {
        let label = if on { "Turn EQ off" } else { "Turn EQ on" };
        menu.append(&MenuItem::with_id("toggle", label, true, None))?;
    }
    let list = Submenu::new("Presets", !presets.is_empty());
    for p in presets {
        let id = format!("preset:{}", p.path.display());
        list.append(&MenuItem::with_id(id, p.name.replace('&', "&&"), true, None))?;
    }
    menu.append(&list)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id("quit", "Quit Ravelin", true, None))?;
    Ok(menu)
}
pub fn start(bus: Bus) -> anyhow::Result<TrayIcon> {
    let b = bus.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let _ = b.try_send(match e.id.0.as_str() {
            "toggle" => Event::Toggle,
            "quit" => Event::Quit,
            id => match id.strip_prefix("preset:") {
                Some(path) => Event::Preset(path.into()),
                None => Event::Open,
            },
        });
    })));
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(
            e,
            TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            }
        ) {
            let _ = bus.try_send(Event::Open);
        }
    }));
    let icon = include_bytes!(concat!(env!("OUT_DIR"), "/tray.png"));
    let icon = image::load_from_memory(icon)?.into_rgba8();
    Ok(TrayIconBuilder::new()
        .with_menu_on_left_click(false)
        .with_tooltip("Ravelin")
        .with_icon(tray_icon::Icon::from_rgba(icon.into_raw(), 32, 32)?)
        .build()?)
}

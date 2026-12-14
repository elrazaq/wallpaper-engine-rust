use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub enum TrayAction {
    TogglePause,
    ToggleAutoStart,
    ReloadTheme,
    Exit,
}

pub struct AppTray {
    _tray: TrayIcon,
    id_pause: MenuId,
    item_autostart: CheckMenuItem,
    id_autostart: MenuId,
    id_reload: MenuId,
    id_exit: MenuId,
}

impl AppTray {
    pub fn create(autostart_checked: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let menu = Menu::new();
        let item_pause = MenuItem::new("Pause / Resume", true, None);
        let item_autostart = CheckMenuItem::new("Auto-Start on Boot", true, autostart_checked, None);
        let item_reload = MenuItem::new("Reload Theme (theme.toml)", true, None);
        let item_exit = MenuItem::new("Exit", true, None);

        let id_pause = item_pause.id().clone();
        let id_autostart = item_autostart.id().clone();
        let id_reload = item_reload.id().clone();
        let id_exit = item_exit.id().clone();

        menu.append(&item_pause)?;
        menu.append(&item_autostart)?;
        menu.append(&item_reload)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&item_exit)?;

        let icon = build_cyberpunk_tray_icon()?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Rust Wallpaper Engine (Cyberpunk)")
            .with_icon(icon)
            .build()?;

        Ok(Self {
            _tray: tray,
            id_pause,
            item_autostart,
            id_autostart,
            id_reload,
            id_exit,
        })
    }

    pub fn set_autostart_checked(&self, checked: bool) {
        self.item_autostart.set_checked(checked);
    }

    pub fn poll_action(&self) -> Option<TrayAction> {
        if let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.id_pause {
                return Some(TrayAction::TogglePause);
            } else if ev.id == self.id_autostart {
                return Some(TrayAction::ToggleAutoStart);
            } else if ev.id == self.id_reload {
                return Some(TrayAction::ReloadTheme);
            } else if ev.id == self.id_exit {
                return Some(TrayAction::Exit);
            }
        }
        None
    }
}

fn build_cyberpunk_tray_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    let size = 16u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let border = x == 0 || y == 0 || x == size - 1 || y == size - 1;
            let inner = x >= 4 && x <= 11 && y >= 5 && y <= 10;
            if border {
                rgba[idx..idx + 4].copy_from_slice(&[230, 0, 220, 255]);
            } else if inner {
                rgba[idx..idx + 4].copy_from_slice(&[0, 230, 245, 255]);
            } else {
                rgba[idx..idx + 4].copy_from_slice(&[14, 6, 24, 255]);
            }
        }
    }
    Ok(Icon::from_rgba(rgba, size, size)?)
}

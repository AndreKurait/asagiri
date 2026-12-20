//! The Linux tray (issue #405): a StatusNotifierItem over D-Bus, through
//! ksni, the same shape as the Windows tray and the Mac menu bar item: the
//! engine's state, the running containers and Compose projects, Start/Stop,
//! Quit. Windows and
//! macOS already have a tray, so this is Linux-only; the `window` feature
//! owns it, and the engine and CLI stay tray-free.
//!
//! The tray lives on its own thread (ksni's blocking API spawns one): its
//! callbacks never touch GTK directly, they send `Cmd` down the engine
//! thread's channel or ask GTK's main thread to show the window. The menu
//! is built fresh from `menu_state()` each time the host opens it, as the
//! Mac's `fill_menu` does.
//!
//! No tray host (no `org.kde.StatusNotifierWatcher` on the session bus, or
//! no host registered) means no tray: `spawn` fails, `active()` stays
//! false, and closing the window quits as it always has. The watcher
//! going away later clears `active()` the same way, through
//! `watcher_offline`, so a close then quits instead of hiding the window
//! behind a tray that is gone.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem, SubMenu};
use ksni::{Category, Icon, Status, Tray};

// `PixbufLoaderExt` (write/close/pixbuf): gtk.rs gets it from
// `gtk::prelude`, this file takes it directly. The `Pixbuf` methods used
// below (scale, rows) are inherent, not trait methods.
use gtk::gdk_pixbuf::prelude::PixbufLoaderExt;

use super::{Cmd, MenuProject, emit, json_str, menu_state, prefs, trf};
use crate::diag;

/// The tray service, while it runs; and whether it is showing, which the
/// window's close handler reads. Both change on the tray thread and on
/// GTK's main thread, never at once.
static HANDLE: Mutex<Option<Handle<AsagiriTray>>> = Mutex::new(None);
static UP: AtomicBool = AtomicBool::new(false);

/// Whether the tray is up: only then does closing the window hide it.
pub(super) fn active() -> bool {
    UP.load(Ordering::SeqCst)
}

/// Starts the tray when `on` and the session bus has a watcher for it, or
/// stops it when `off`. `tx` is the engine thread's channel, kept for the
/// menu's Start/Stop/Quit; the icon comes from the app icon PNG, scaled
/// here so the host gets pixels, not a theme name that may not be installed.
pub(super) fn set_active(on: bool, tx: &Sender<Cmd>, icon_png: &[u8]) {
    let mut handle = HANDLE.lock().unwrap_or_else(|e| e.into_inner());
    if !on {
        if let Some(h) = handle.take() {
            UP.store(false, Ordering::SeqCst);
            h.shutdown().wait();
        }
        return;
    }
    if handle.is_some() {
        return;
    }
    let tray = AsagiriTray { tx: tx.clone(), icon: pixmap(icon_png) };
    match tray.spawn() {
        Ok(h) => {
            *handle = Some(h);
            UP.store(true, Ordering::SeqCst);
        }
        Err(e) => diag::warn!("tray not started", error = e.to_string()),
    }
}

/// The app icon as the tray's pixels: 22 px, the size hosts draw, and 32 px
/// for the ones that ask bigger. ARGB32, as StatusNotifierItem wants it.
fn pixmap(png: &[u8]) -> Vec<Icon> {
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    if loader.write(png).is_err() || loader.close().is_err() {
        return Vec::new();
    }
    let Some(full) = loader.pixbuf() else { return Vec::new() };
    [22, 32]
        .iter()
        .filter_map(|&size| {
            let scaled = full.scale_simple(size, size, gtk::gdk_pixbuf::InterpType::Bilinear)?;
            let bytes = scaled.read_pixel_bytes();
            let (w, h) = (scaled.width() as usize, scaled.height() as usize);
            let (stride, alpha) = (scaled.rowstride() as usize, scaled.has_alpha());
            let mut data = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                for x in 0..w {
                    // Rows can be padded past the pixels, and a pixbuf
                    // without alpha is three bytes a pixel: read by row.
                    let i = y * stride + x * if alpha { 4 } else { 3 };
                    let (r, g, b, a) = if alpha { (bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]) } else { (bytes[i], bytes[i + 1], bytes[i + 2], 0xFF) };
                    // Pixbuf is RGBA; the tray wants ARGB, alpha first.
                    data.extend_from_slice(&[a, r, g, b]);
                }
            }
            Some(Icon { width: size, height: size, data })
        })
        .collect()
}

/// Shows the window again, from the tray thread: GTK's main thread does it.
fn show_window() {
    super::window::show();
}

/// A tray menu item: a label, and what it does with the tray's channel.
fn item(label: String, enabled: bool, act: impl Fn(&mut AsagiriTray) + Send + 'static) -> MenuItem<AsagiriTray> {
    MenuItem::Standard(StandardItem { label, enabled, activate: Box::new(act), ..Default::default() })
}

/// Shows the window on a container's page, as the Windows tray does.
fn open_container(id: &str) {
    show_window();
    let mut ev = String::from(r#"{"type":"detail","id":"#);
    json_str(&mut ev, id);
    ev.push('}');
    emit(ev);
}

/// A Compose project as a submenu, as on the Mac and Windows (Kiri PR 1157):
/// Start all, Stop all and Restart all for the whole project, then its
/// services (up to 12), running ones first and stopped ones as disabled rows.
/// A project with nothing running is titled "<project> · Stopped".
fn project_menu(project: &MenuProject, tr: &dyn Fn(&str) -> String) -> MenuItem<AsagiriTray> {
    let label = if project.running == 0 { format!("{} · {}", project.name, tr("Stopped")) } else { project.name.clone() };
    let action = |label: String, enabled: bool, what: &'static str| {
        let name = project.name.clone();
        item(label, enabled, move |t| {
            let _ = t.tx.send(Cmd::Compose { action: what.to_owned(), name: name.clone() });
        })
    };
    let mut submenu = vec![
        action(tr("Start all"), project.running < project.services.len(), "start"),
        action(tr("Stop all"), project.running > 0, "stop"),
        action(tr("Restart all"), project.running > 0, "restart"),
    ];
    if !project.services.is_empty() {
        submenu.push(MenuItem::Separator);
    }
    for svc in project.services.iter().take(12) {
        let title = match &svc.url {
            Some(u) => format!("{}  ·  {}", svc.name, u.trim_start_matches("http://")),
            None if svc.running => svc.name.clone(),
            None => format!("{} · {}", svc.name, tr("Stopped")),
        };
        if svc.running {
            let id = svc.id.clone();
            submenu.push(item(title, true, move |_| open_container(&id)));
        } else {
            submenu.push(item(title, false, |_| {}));
        }
    }
    if project.services.len() > 12 {
        submenu.push(item(trf("and {n} more…", &[("n", &(project.services.len() - 12).to_string())]), true, |_| show_window()));
    }
    MenuItem::SubMenu(SubMenu { label, submenu, ..Default::default() })
}

struct AsagiriTray {
    tx: Sender<Cmd>,
    icon: Vec<Icon>,
}

impl Tray for AsagiriTray {
    fn id(&self) -> String {
        "asagiri".into()
    }

    fn title(&self) -> String {
        "Asagiri".into()
    }

    fn category(&self) -> Category {
        Category::ApplicationStatus
    }

    fn status(&self) -> Status {
        Status::Active
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icon.clone()
    }

    /// Left-click reopens the window, as on Windows.
    fn activate(&mut self, _x: i32, _y: i32) {
        show_window();
    }

    /// The watcher is gone: the icon is gone with it, so a close must quit
    /// again. The service keeps running and comes back with the watcher.
    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        UP.store(false, Ordering::SeqCst);
        super::window::tray_disconnected();
        true
    }

    fn watcher_online(&self) {
        UP.store(true, Ordering::SeqCst);
    }

    /// Built fresh on each open, as the Mac's menu is: the engine's state,
    /// Compose projects as submenus and the running containers outside a
    /// project (up to 12 of each, as there), Start/Stop, Quit.
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let state = menu_state();
        let lang = super::lang::resolve(prefs()["lang"].as_str());
        let tr = |en: &str| super::lang::tr(lang, en);
        let mut items = vec![item(
            trf("Asagiri: {state}", &[("state", &tr(state.vm))]),
            false,
            |_| {},
        )];
        items.push(MenuItem::Separator);
        // `running` holds only containers outside a Compose project: with
        // only Compose running, the projects are listed, not "No containers".
        if state.running.is_empty() && state.projects.is_empty() {
            items.push(item(tr("No containers running"), false, |_| {}));
        }
        for project in state.projects.iter().take(12) {
            items.push(project_menu(project, &tr));
        }
        if state.projects.len() > 12 {
            items.push(item(trf("and {n} more…", &[("n", &(state.projects.len() - 12).to_string())]), true, |_| show_window()));
        }
        for (id, name, url) in state.running.iter().take(12) {
            let title = match url {
                Some(u) => format!("{name}  ·  {}", u.trim_start_matches("http://")),
                None => name.clone(),
            };
            let id = id.clone();
            // As the Windows tray does: show the window on the container's page.
            items.push(item(title, true, move |_| open_container(&id)));
        }
        if state.running.len() > 12 {
            items.push(item(trf("and {n} more…", &[("n", &(state.running.len() - 12).to_string())]), true, |_| show_window()));
        }
        items.push(MenuItem::Separator);
        items.push(item(tr("Open Asagiri"), true, |_| show_window()));
        items.push(item(tr("Start"), true, |t| {
            let _ = t.tx.send(Cmd::Start);
        }));
        items.push(item(tr("Stop"), true, |t| {
            let _ = t.tx.send(Cmd::Stop);
        }));
        items.push(MenuItem::Separator);
        items.push(item(tr("Quit Asagiri"), true, |t| {
            super::window::quit_now(&t.tx);
        }));
        items
    }
}

#[cfg(test)]
mod tests {
    use super::{AsagiriTray, MenuItem, project_menu};
    use crate::ui::{Cmd, MenuProject, MenuService};

    fn svc(id: &str, name: &str, running: bool, url: Option<&str>) -> MenuService {
        MenuService { id: id.into(), name: name.into(), url: url.map(Into::into), running }
    }

    /// Kiri PR 1157 on Asagiri's ksni tray: a Compose project is a submenu
    /// whose Start all / Stop all / Restart all send `Cmd::Compose` for that
    /// project, with its services listed inside and stopped ones disabled.
    #[test]
    fn a_compose_project_is_a_submenu_with_its_actions_and_services() {
        let tr = |en: &str| en.to_owned();
        let shop = MenuProject {
            name: "shop".into(),
            running: 1,
            services: vec![svc("s1", "shop-web-1", true, Some("http://web.shop.asagiri.local")), svc("s2", "shop-db-1", false, None)],
        };
        let MenuItem::SubMenu(sub) = project_menu(&shop, &tr) else { panic!("not a submenu") };
        assert_eq!(sub.label, "shop");
        let rows: Vec<(String, bool)> = sub
            .submenu
            .iter()
            .map(|i| match i {
                MenuItem::Standard(s) => (s.label.clone(), s.enabled),
                MenuItem::Separator => ("-".into(), false),
                _ => panic!("unexpected item"),
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("Start all".to_owned(), true),
                ("Stop all".to_owned(), true),
                ("Restart all".to_owned(), true),
                ("-".to_owned(), false),
                ("shop-web-1  ·  web.shop.asagiri.local".to_owned(), true),
                ("shop-db-1 · Stopped".to_owned(), false),
            ]
        );
        let (tx, rx) = std::sync::mpsc::channel();
        let mut tray = AsagiriTray { tx, icon: Vec::new() };
        for (i, want) in [(0, "start"), (1, "stop"), (2, "restart")] {
            let MenuItem::Standard(s) = &sub.submenu[i] else { panic!("not an item") };
            (s.activate)(&mut tray);
            match rx.try_recv() {
                Ok(Cmd::Compose { action, name }) => assert_eq!((action.as_str(), name.as_str()), (want, "shop")),
                _ => panic!("{want}: no Cmd::Compose sent"),
            }
        }

        let idle = MenuProject { name: "zoo".into(), running: 0, services: vec![svc("z1", "zoo-web-1", false, None)] };
        let MenuItem::SubMenu(sub) = project_menu(&idle, &tr) else { panic!("not a submenu") };
        assert_eq!(sub.label, "zoo · Stopped");
        let enabled: Vec<bool> = sub.submenu[..3].iter().map(|i| matches!(i, MenuItem::Standard(s) if s.enabled)).collect();
        assert_eq!(enabled, [true, false, false], "only Start all for a stopped project");
    }
}

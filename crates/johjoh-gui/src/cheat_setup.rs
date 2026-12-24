//! What the user chose in the cheats window, and where it starts from.
//!
//! Only `Johjoh` holds this state, so closing the window keeps the choices.
//! Nothing here writes: johjoh-core makes the changes when Install runs.

use std::path::Path;
use std::rc::Rc;

use gpui::{px, size, AppContext, Context, Window, WindowHandle};
use johjoh_core::cheat_catalog::{Cheat, CheatCatalog, Setting};
use johjoh_core::cheats::{self, CheatList};
use johjoh_core::{CheatChanges, CheatsChoice};
use johjoh_profiles::Port;
use silvestris::window_role::{centered_on, role_options, WindowRole};

use crate::app::Johjoh;
use crate::views::cheats::{CheatsWindow, WINDOW_H, WINDOW_W};

/// The cheats of both ports: what each `cheats.txt` says now, and what the user
/// changed.
#[derive(Default)]
pub struct CheatSetup {
    /// Read from the bundle the first time the window opens.
    catalog: Option<Rc<CheatCatalog>>,
    kohjoh: CheatList,
    sinjoh: CheatList,
    changes: CheatChanges,
    window: Option<WindowHandle<CheatsWindow>>,
}

impl CheatSetup {
    /// With the checkout's own bundle, wherever the tests are built.
    #[cfg(test)]
    pub fn bundled() -> CheatSetup {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bundled");
        let bundle = johjoh_profiles::bundle::Bundle::load(&root).expect("a bundle");
        CheatSetup {
            catalog: Some(Rc::new(CheatCatalog::load(&bundle).expect("valid cheats"))),
            ..CheatSetup::default()
        }
    }

    pub fn catalog(&self) -> Option<Rc<CheatCatalog>> {
        self.catalog.clone()
    }

    pub fn changes(&self) -> &CheatChanges {
        &self.changes
    }

    fn list(&self, port: Port) -> &CheatList {
        match port {
            Port::Kohjoh => &self.kohjoh,
            Port::Sinjoh => &self.sinjoh,
        }
    }

    /// Read each port's `cheats.txt` from the destination, or start from the
    /// bundled one. The user's changes stay on top. Returns the files that are
    /// there but can't be read.
    pub fn reload(&mut self, destination: Option<&Path>) -> Vec<String> {
        let Some(catalog) = self.catalog.clone() else {
            return Vec::new(); // nothing to show yet
        };
        let mut problems = Vec::new();
        for port in Port::ALL {
            let rel = cheats::list_rel_path(port);
            let found = destination
                .map(|root| rel.split('/').fold(root.to_path_buf(), |p, c| p.join(c)))
                .filter(|path| path.exists());
            let list = match found.map(std::fs::read) {
                None => catalog.list().clone(),
                Some(Ok(bytes)) if bytes.len() <= cheats::MAX_LIST_BYTES => CheatList::new(bytes),
                Some(Ok(_)) => {
                    problems.push(format!("{rel} is too large for the game to read"));
                    catalog.list().clone()
                }
                Some(Err(error)) => {
                    problems.push(format!("{rel} cannot be read: {error}"));
                    catalog.list().clone()
                }
            };
            match port {
                Port::Kohjoh => self.kohjoh = list,
                Port::Sinjoh => self.sinjoh = list,
            }
        }
        problems
    }

    pub fn is_on(&self, port: Port, cheat: &Cheat) -> bool {
        match self.changes.get(port).get(&cheat.name) {
            Some(value) => value == "on",
            None => self.list(port).is_on(&cheat.name),
        }
    }

    /// The value a setting will have after the install.
    pub fn value(&self, port: Port, cheat: &Cheat, setting: &Setting) -> String {
        let key = cheat.key(setting);
        match self.changes.get(port).get(&key) {
            Some(value) => value.clone(),
            None => self.starting_value(port, &key, &setting.usual),
        }
    }

    fn starting_value(&self, port: Port, key: &str, usual: &str) -> String {
        self.list(port)
            .value(key)
            .unwrap_or_else(|| usual.to_string())
    }

    /// Choose a value. Going back to what the file already says is no change.
    fn choose(&mut self, port: Port, key: &str, usual: &str, value: &str) {
        let start = self.starting_value(port, key, usual);
        let changes = self.changes.get_mut(port);
        if start.eq_ignore_ascii_case(value) {
            changes.remove(key);
        } else {
            changes.insert(key.to_string(), value.to_string());
        }
    }
}

impl Johjoh {
    pub fn set_cheat_on(&mut self, port: Port, cheat: &Cheat, on: bool, cx: &mut Context<Self>) {
        let value = if on { "on" } else { "off" };
        self.choose_cheat(port, &cheat.name, "off", value, cx);
    }

    /// Choose a setting's value. A value it can't have changes nothing.
    pub fn set_cheat_value(
        &mut self,
        port: Port,
        cheat: &Cheat,
        setting: &Setting,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(value) = setting.accept(value) {
            self.choose_cheat(port, &cheat.key(setting), &setting.usual, &value, cx);
        }
    }

    fn choose_cheat(
        &mut self,
        port: Port,
        key: &str,
        usual: &str,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        if self.busy() {
            return;
        }
        self.cheat_setup.choose(port, key, usual, value);
        self.outcome = None;
        cx.notify();
    }

    /// Read `cheats.txt` again, for a new destination or a newly opened window.
    pub fn reload_cheats(&mut self) {
        for problem in self.cheat_setup.reload(self.destination.as_deref()) {
            self.push_log(problem);
        }
    }

    /// Load the bundled cheats once. False, with a line in the log, when the
    /// bundle is missing or damaged.
    pub fn load_cheats(&mut self) -> bool {
        if self.cheat_setup.catalog.is_none() {
            let loaded = johjoh_core::load_bundle().and_then(|b| CheatCatalog::load(&b));
            match loaded {
                Ok(catalog) => self.cheat_setup.catalog = Some(Rc::new(catalog)),
                Err(error) => {
                    self.push_log(format!("error: {}", error.message));
                    return false;
                }
            }
        }
        self.reload_cheats();
        true
    }

    /// Whether the cheats window has anything to set up.
    pub fn can_set_up_cheats(&self) -> bool {
        self.cheats == CheatsChoice::Install && !self.scale_bars().is_empty()
    }

    /// Open the cheats window, or bring it to the front.
    pub fn open_cheats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_set_up_cheats() || self.busy() {
            return;
        }
        if let Some(open) = self.cheat_setup.window {
            let front = open.update(cx, |_, window, _| window.activate_window());
            if front.is_ok() {
                return;
            }
        }
        if !self.load_cheats() {
            cx.notify();
            return;
        }
        let parent = silvestris::chrome::visible_frame(window);
        let root = cx.entity();
        // The new window draws at once and reads this entity, so wait until it
        // is no longer being updated.
        cx.defer(move |cx| {
            let bounds = centered_on(parent, size(px(WINDOW_W), px(WINDOW_H)));
            let options = role_options(WindowRole::Dialog, "Cheats", bounds, cx);
            let view = root.clone();
            let opened = silvestris::chrome::open_window(options, cx, |window, cx| {
                cx.new(|cx| CheatsWindow::new(view, window, cx))
            });
            root.update(cx, |this, cx| {
                match opened {
                    Ok(handle) => this.cheat_setup.window = Some(handle),
                    Err(error) => this.push_log(format!("Couldn’t open the window: {error:#}")),
                }
                cx.notify();
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> CheatSetup {
        let mut setup = CheatSetup::bundled();
        assert!(setup.reload(None).is_empty());
        setup
    }

    fn cheat(setup: &CheatSetup, name: &str) -> Cheat {
        let catalog = setup.catalog().expect("loaded");
        let found = catalog.cheats().iter().find(|c| c.name == name);
        found.expect("a bundled cheat").clone()
    }

    #[test]
    fn choices_start_from_the_card_and_only_differences_count() {
        let mut setup = setup();
        let exp = cheat(&setup, "exp_rate");
        let percent = &exp.settings[0];
        assert!(!setup.is_on(Port::Kohjoh, &exp));
        assert_eq!(setup.value(Port::Kohjoh, &exp, percent), "200");

        let card = std::env::temp_dir().join(format!("johjoh-cheats-{}", std::process::id()));
        let folder = card.join("3ds/kohjoh/cheats");
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        std::fs::write(
            folder.join("cheats.txt"),
            "exp_rate = on\nexp_rate.percent = 300\n",
        )
        .expect("a scratch file");
        assert!(setup.reload(Some(&card)).is_empty());
        std::fs::remove_dir_all(&card).expect("our own scratch folder");
        assert!(setup.is_on(Port::Kohjoh, &exp));
        assert_eq!(setup.value(Port::Kohjoh, &exp, percent), "300");
        assert!(!setup.is_on(Port::Sinjoh, &exp), "Platinum has its own");

        setup.choose(Port::Kohjoh, "exp_rate.percent", "200", "250");
        assert_eq!(setup.value(Port::Kohjoh, &exp, percent), "250");
        setup.choose(Port::Kohjoh, "exp_rate.percent", "200", "300");
        assert_eq!(setup.changes(), &CheatChanges::default());

        setup.choose(Port::Kohjoh, "exp_rate", "off", "off");
        assert!(setup.reload(None).is_empty());
        assert!(!setup.is_on(Port::Kohjoh, &exp), "a reload keeps choices");
    }
}

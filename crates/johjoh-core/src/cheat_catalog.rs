//! What the bundled cheats are: names, descriptions, groups and settings.
//!
//! The cheats describe themselves, so there is no second list here to keep up
//! to date. A script does it in its first comments, which are read the way
//! pndse's `src/cheats/settings.c` reads them:
//!
//! ```text
//! -- Trainers bring stronger Pokemon.
//! --@ group = Challenge
//! --@ percent = 120; 10 to 500 by 5; Level %
//! ```
//!
//! A switch built into the games does it in the bundled `cheats.txt`:
//!
//! ```text
//! fast_text = off  # Speed: messages appear at once
//! ```

use johjoh_profiles::bundle::Bundle;

use crate::cheats::{self, CheatList};
use crate::{Error, ErrorKind};

/// The limits in pndse's `settings.h`.
const MAX_SETTINGS: usize = 8;
const MAX_NAME: usize = 15;
const MAX_WORD: usize = 23;
const MAX_CHOICES_TEXT: usize = 127;
const HIGHEST_NUMBER: u32 = 99_999;
const LAST_SPECIES: u32 = 493;

/// Where a cheat is shown.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum CheatGroup {
    Modern,
    Speed,
    Cheats,
    Challenge,
    Randomizers,
}

impl CheatGroup {
    pub const ALL: [CheatGroup; 5] = [
        CheatGroup::Modern,
        CheatGroup::Speed,
        CheatGroup::Cheats,
        CheatGroup::Challenge,
        CheatGroup::Randomizers,
    ];

    /// The group's name, as the scripts write it and as it is shown.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            CheatGroup::Modern => "Modern",
            CheatGroup::Speed => "Speed",
            CheatGroup::Cheats => "Cheats",
            CheatGroup::Challenge => "Challenge",
            CheatGroup::Randomizers => "Randomizers",
        }
    }

    fn parse(text: &str) -> Option<CheatGroup> {
        CheatGroup::ALL
            .into_iter()
            .find(|g| g.name().eq_ignore_ascii_case(text))
    }
}

/// What a setting may be.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SettingKind {
    /// `on` or `off`.
    Switch,
    /// Any number from `low` to `high`. The arrows move by `step`.
    Number { low: u32, high: u32, step: u32 },
    /// A Pokemon by its National Pokedex number.
    Species,
    /// One of these words.
    Choice(Vec<String>),
}

/// One setting of a cheat script, `exp_rate.percent` in `cheats.txt`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Setting {
    pub name: String,
    pub label: String,
    pub kind: SettingKind,
    /// The value a script uses when `cheats.txt` has none.
    pub usual: String,
}

impl Setting {
    /// `text` as `cheats.txt` should have it, or `None` if it isn't allowed.
    #[must_use]
    pub fn accept(&self, text: &str) -> Option<String> {
        let text = text.trim();
        match &self.kind {
            SettingKind::Switch => parse_switch(text).map(|on| switch_word(on).to_string()),
            SettingKind::Choice(words) => {
                words.iter().find(|w| w.eq_ignore_ascii_case(text)).cloned()
            }
            SettingKind::Number { .. } | SettingKind::Species => {
                let (low, high, _) = self.range()?;
                parse_number(text)
                    .filter(|n| (low..=high).contains(n))
                    .map(|n| n.to_string())
            }
        }
    }

    /// The lowest and highest number and the step of the arrows, for a number.
    #[must_use]
    pub fn range(&self) -> Option<(u32, u32, u32)> {
        match self.kind {
            SettingKind::Number { low, high, step } => Some((low, high, step)),
            SettingKind::Species => Some((1, LAST_SPECIES, 1)),
            SettingKind::Switch | SettingKind::Choice(_) => None,
        }
    }

    /// The number one step up or down from `current`, onto the round numbers:
    /// 1, 10, 20 and so on, as in the game's menu.
    #[must_use]
    pub fn step(&self, current: &str, up: bool) -> Option<String> {
        let (low, high, step) = self.range()?;
        let value = parse_number(current.trim()).or_else(|| parse_number(&self.usual))?;
        let below = value / step * step;
        let next = match (up, below == value) {
            (true, _) => below + step,
            (false, true) => below.saturating_sub(step),
            (false, false) => below,
        };
        Some(next.clamp(low, high).to_string())
    }

    /// What someone may write for this setting, for an error message.
    #[must_use]
    pub fn allowed(&self) -> String {
        match &self.kind {
            SettingKind::Switch => "on or off".into(),
            SettingKind::Number { low, high, .. } => format!("{low} to {high}"),
            SettingKind::Species => format!("a National Pokedex number, 1 to {LAST_SPECIES}"),
            SettingKind::Choice(words) => words.join(", "),
        }
    }
}

/// One cheat: a bundled script, or a switch built into the games.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cheat {
    /// Its name in `cheats.txt`.
    pub name: String,
    pub group: CheatGroup,
    pub description: String,
    pub settings: Vec<Setting>,
}

impl Cheat {
    /// The name as the game's menu shows it.
    #[must_use]
    pub fn title(&self) -> String {
        menu_name(&self.name)
    }

    /// The key of one of its settings in `cheats.txt`.
    #[must_use]
    pub fn key(&self, setting: &Setting) -> String {
        format!("{}.{}", self.name, setting.name)
    }
}

/// Every bundled cheat, in the order of the bundled `cheats.txt`.
#[derive(Clone, Debug)]
pub struct CheatCatalog {
    cheats: Vec<Cheat>,
    list: CheatList,
    species: Vec<(u32, String)>,
    unread: Vec<String>,
}

impl CheatCatalog {
    /// Read the cheats of a bundle, after checking the files' hashes.
    pub fn load(bundle: &Bundle) -> Result<CheatCatalog, Error> {
        let list = std::fs::read(bundle.verified_ref(&bundle.cheats.list)?)?;
        let species = std::fs::read_to_string(bundle.verified_ref(&bundle.cheats.species)?)?;
        let mut scripts = Vec::new();
        for script in &bundle.cheats.scripts {
            let source = std::fs::read_to_string(bundle.verified_ref(script)?)?;
            let file = script.file.rsplit('/').next().unwrap_or(&script.file);
            scripts.push((file.trim_end_matches(".lua").to_string(), source));
        }
        Ok(CheatCatalog::from_sources(list, &scripts, &species))
    }

    fn from_sources(list: Vec<u8>, scripts: &[(String, String)], species: &str) -> CheatCatalog {
        let mut cheats: Vec<Cheat> = Vec::new();
        let mut unread = Vec::new();
        let text = String::from_utf8_lossy(&list).into_owned();
        for line in text.lines() {
            let (code, comment) = line.split_once('#').unwrap_or((line, ""));
            let Some((name, _)) = code.split_once('=') else {
                continue;
            };
            let name = name.trim();
            // The checkbox is the switch for `menu`.
            if name.contains('.') || name == cheats::MENU || cheats.iter().any(|c| c.name == name) {
                continue;
            }
            let cheat = match scripts.iter().find(|(script, _)| script == name) {
                Some((_, source)) => read_script(name, source, &mut unread),
                None => read_switch(name, comment),
            };
            match cheat {
                Some(cheat) => cheats.push(cheat),
                None => unread.push(line.to_string()),
            }
        }
        for (name, source) in scripts {
            if !cheats.iter().any(|c| c.name == *name) {
                match read_script(name, source, &mut unread) {
                    Some(cheat) => cheats.push(cheat),
                    None => unread.push(name.clone()),
                }
            }
        }
        let species = species
            .lines()
            .filter_map(|line| {
                let (number, name) = line.split_once(' ')?;
                Some((parse_number(number)?, menu_name(name.trim())))
            })
            .collect();
        CheatCatalog {
            cheats,
            list: CheatList::new(list),
            species,
            unread,
        }
    }

    #[must_use]
    pub fn cheats(&self) -> &[Cheat] {
        &self.cheats
    }

    pub fn group(&self, group: CheatGroup) -> impl Iterator<Item = &Cheat> {
        self.cheats.iter().filter(move |c| c.group == group)
    }

    /// The bundled `cheats.txt`, what a card without one starts from.
    #[must_use]
    pub fn list(&self) -> &CheatList {
        &self.list
    }

    /// The name of a Pokemon by its National Pokedex number.
    #[must_use]
    pub fn species_name(&self, number: &str) -> Option<&str> {
        let number = parse_number(number)?;
        self.species
            .iter()
            .find(|(n, _)| *n == number)
            .map(|(_, name)| name.as_str())
    }

    /// Bundled lines that could not be read. They are left out, as they are in
    /// the game.
    #[must_use]
    pub fn unread(&self) -> &[String] {
        &self.unread
    }

    /// Check one `NAME=VALUE` or `NAME.SETTING=VALUE`, and return the key and
    /// value as `cheats.txt` should have them.
    pub fn parse_change(&self, text: &str) -> Result<(String, String), Error> {
        let (key, value) = text
            .split_once('=')
            .ok_or_else(|| invalid(format!("'{text}' is not NAME=VALUE or NAME.SETTING=VALUE")))?;
        let key = key.trim().to_ascii_lowercase();
        self.check(&key, value).map(|value| (key, value))
    }

    /// Check a value for a key of `cheats.txt`, and return it as written there.
    pub fn check(&self, key: &str, value: &str) -> Result<String, Error> {
        let (name, setting) = match key.split_once('.') {
            Some((name, setting)) => (name, Some(setting)),
            None => (key, None),
        };
        if name == cheats::MENU {
            return Err(invalid(
                "the cheat menu is always on when cheats are installed".into(),
            ));
        }
        let cheat = self
            .cheats
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| invalid(format!("there is no cheat named '{name}'")))?;
        let Some(setting) = setting else {
            return parse_switch(value.trim())
                .map(|on| switch_word(on).to_string())
                .ok_or_else(|| {
                    invalid(format!("{name} can be on or off, not '{}'", value.trim()))
                });
        };
        let setting = cheat
            .settings
            .iter()
            .find(|s| s.name == setting)
            .ok_or_else(|| {
                let names: Vec<&str> = cheat.settings.iter().map(|s| s.name.as_str()).collect();
                let has = if names.is_empty() {
                    "no settings".into()
                } else {
                    names.join(", ")
                };
                invalid(format!("{name} has no setting '{setting}'; it has {has}"))
            })?;
        setting.accept(value).ok_or_else(|| {
            invalid(format!(
                "{key} can be {}, not '{}'",
                setting.allowed(),
                value.trim()
            ))
        })
    }
}

fn invalid(message: String) -> Error {
    Error::new(ErrorKind::InvalidArguments, message)
}

fn switch_word(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

fn parse_switch(text: &str) -> Option<bool> {
    if text.eq_ignore_ascii_case("on") {
        Some(true)
    } else if text.eq_ignore_ascii_case("off") {
        Some(false)
    } else {
        None
    }
}

/// Digits only, up to the highest number the games read.
fn parse_number(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 7 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|n| *n <= HIGHEST_NUMBER)
}

/// A name as the game's menu shows it: `fast_hp_bars` is "Fast HP Bars".
/// The same words as `put_name` in pndse's `src/cheats/menu.c`.
#[must_use]
pub fn menu_name(name: &str) -> String {
    const CAPITALS: [&str; 9] = ["hp", "hm", "hms", "tm", "tms", "pp", "ev", "ivs", "ai"];
    let word = |word: &str| {
        if CAPITALS.iter().any(|c| c.eq_ignore_ascii_case(word)) {
            // HMs, TMs, IVs: a third letter is only ever the plural.
            let (short, plural) = word.split_at(2);
            return short.to_ascii_uppercase() + &plural.to_ascii_lowercase();
        }
        let mut out = word.to_ascii_lowercase();
        if let Some(first) = out.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        out
    };
    name.split('_').map(word).collect::<Vec<_>>().join(" ")
}

/// `# Speed: messages appear at once`
fn read_switch(name: &str, comment: &str) -> Option<Cheat> {
    let (group, description) = comment.split_once(':')?;
    let mut characters = description.trim().chars();
    let first = characters.next()?;
    Some(Cheat {
        name: name.to_string(),
        group: CheatGroup::parse(group.trim())?,
        // A sentence, like the scripts' descriptions.
        description: format!("{}{}.", first.to_ascii_uppercase(), characters.as_str()),
        settings: Vec::new(),
    })
}

/// Read the comments a script starts with. A setting that can't be read is
/// added to `unread` and left out; `None` means the script has no group.
fn read_script(name: &str, source: &str, unread: &mut Vec<String>) -> Option<Cheat> {
    let mut group = None;
    let mut description: Vec<&str> = Vec::new();
    let mut in_description = true;
    let mut settings = Vec::new();
    for line in source.lines().map_while(|line| line.strip_prefix("--")) {
        if let Some(marked) = line.strip_prefix('@') {
            in_description = false;
            if let Some((_, value)) = marked
                .split_once('=')
                .filter(|(key, _)| key.trim() == "group")
            {
                group = CheatGroup::parse(value.trim());
            } else if let Some(setting) =
                read_setting(marked).filter(|_| settings.len() < MAX_SETTINGS)
            {
                settings.push(setting);
            } else {
                unread.push(format!("{name}: --@{marked}"));
            }
            continue;
        }
        // An indented line starts a list of details, which is for people who
        // read the script.
        in_description = in_description && !line.starts_with("  ");
        if in_description {
            description.push(line.trim());
        }
    }
    Some(Cheat {
        name: name.to_string(),
        group: group?,
        description: description.join(" "),
        settings,
    })
}

/// `limit = 50; 1 to 100; Level`
fn read_setting(line: &str) -> Option<Setting> {
    let (name, rest) = line.split_once('=')?;
    let mut parts = rest.splitn(3, ';').map(str::trim);
    let (usual, kind, label) = (parts.next()?, parts.next()?, parts.next()?);
    let name = name.trim();
    let fits = |text: &str, most: usize| !text.is_empty() && text.len() <= most;
    if !fits(name, MAX_NAME) || !fits(label, MAX_WORD) || !fits(usual, MAX_WORD) {
        return None;
    }
    let mut setting = Setting {
        name: name.to_string(),
        label: label.to_string(),
        kind: read_kind(kind)?,
        usual: String::new(),
    };
    setting.usual = setting.accept(usual)?;
    Some(setting)
}

fn read_kind(text: &str) -> Option<SettingKind> {
    if text.eq_ignore_ascii_case("on or off") {
        return Some(SettingKind::Switch);
    }
    if text.eq_ignore_ascii_case("species") {
        return Some(SettingKind::Species);
    }
    if text.contains(',') {
        let words: Vec<String> = text.split(',').map(|w| w.trim().to_string()).collect();
        let fit = text.len() <= MAX_CHOICES_TEXT
            && words.iter().all(|w| !w.is_empty() && w.len() <= MAX_WORD);
        return fit.then_some(SettingKind::Choice(words));
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let (low, high, step) = match words[..] {
        [low, "to", high] => (low, high, "1"),
        [low, "to", high, "by", step] => (low, high, step),
        _ => return None,
    };
    let (low, high, step) = (parse_number(low)?, parse_number(high)?, parse_number(step)?);
    (low < high && step > 0).then_some(SettingKind::Number { low, high, step })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> CheatCatalog {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bundled");
        let bundle = Bundle::load(&root).expect("the checkout has a bundle");
        CheatCatalog::load(&bundle).expect("the bundled cheats match their hashes")
    }

    #[test]
    fn every_bundled_cheat_and_setting_is_read() {
        let catalog = bundled();
        assert_eq!(
            catalog.unread(),
            [""; 0],
            "lines the window would leave out"
        );

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bundled/cheats");
        let list = std::fs::read_to_string(root.join("cheats.txt")).expect("the list is bundled");
        let keys = list
            .lines()
            .filter_map(|l| l.split('#').next()?.split_once('='))
            .map(|(key, _)| key.trim());
        for key in keys.filter(|key| *key != cheats::MENU) {
            let (name, setting) = key
                .split_once('.')
                .map_or((key, None), |(n, s)| (n, Some(s)));
            let cheat = catalog
                .cheats()
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("no {name}"));
            assert!(!cheat.description.is_empty(), "{name} has no description");
            if let Some(setting) = setting {
                assert!(cheat.settings.iter().any(|s| s.name == setting), "no {key}");
            }
        }
        let scripts = std::fs::read_dir(&root)
            .expect("the scripts are bundled")
            .filter(|entry| {
                entry
                    .as_ref()
                    .expect("a readable folder")
                    .path()
                    .extension()
                    .is_some_and(|e| e == "lua")
            });
        let (from_scripts, switches): (Vec<_>, Vec<_>) = catalog
            .cheats()
            .iter()
            .partition(|c| root.join(format!("{}.lua", c.name)).exists());
        assert_eq!(from_scripts.len(), scripts.count());
        assert_eq!(switches.len(), 20, "every built-in switch but menu");
        for group in CheatGroup::ALL {
            assert!(
                catalog.group(group).next().is_some(),
                "{} is empty",
                group.name()
            );
        }
        assert!((1..=LAST_SPECIES).all(|n| catalog.species_name(&n.to_string()).is_some()));
        assert_eq!(catalog.species_name("133"), Some("Eevee"));
    }

    #[test]
    fn a_script_describes_itself() {
        let source = "-- Trainers bring\n-- stronger ones.\n--   * A detail.\n-- More.\n--@ group = Challenge\n--@ percent = 120; 10 to 500 by 5; Level %\n--@ sky = Rain; clear, rain; Sky\n--@ broken = 5; 9 to 1; No\nlocal x = 1\n--@ late = on; on or off; Late\n";
        let mut unread = Vec::new();
        let cheat = read_script("tougher", source, &mut unread).expect("it has a group");
        assert_eq!(cheat.description, "Trainers bring stronger ones.");
        assert_eq!(cheat.group, CheatGroup::Challenge);
        assert_eq!(cheat.settings.len(), 2);
        assert_eq!(
            cheat.settings[0].kind,
            SettingKind::Number {
                low: 10,
                high: 500,
                step: 5
            }
        );
        assert_eq!(cheat.settings[1].usual, "rain");
        assert_eq!(unread, ["tougher: --@ broken = 5; 9 to 1; No"]);
    }

    #[test]
    fn names_are_those_of_the_games_menu() {
        assert_eq!(menu_name("fast_hp_bars"), "Fast HP Bars");
        assert_eq!(menu_name("hm_without_move"), "HM Without Move");
        assert_eq!(menu_name("forget_hms"), "Forget HMs");
        assert_eq!(menu_name("good_ivs"), "Good IVs");
        assert_eq!(menu_name("MR_MIME"), "Mr Mime");
    }

    #[test]
    fn arrows_go_to_round_numbers_and_stop_at_the_ends() {
        let setting = read_setting("one_in = 512; 1 to 8192 by 10; One in").expect("a valid line");
        assert_eq!(setting.step("512", true).as_deref(), Some("520"));
        assert_eq!(setting.step("512", false).as_deref(), Some("510"));
        assert_eq!(setting.step("10", false).as_deref(), Some("1"));
        assert_eq!(setting.step("1", true).as_deref(), Some("10"));
        assert_eq!(setting.step("8190", true).as_deref(), Some("8192"));
        assert_eq!(
            setting.step("nonsense", true).as_deref(),
            Some("520"),
            "starts from the usual value"
        );
    }

    #[test]
    fn changes_are_checked_against_the_bundled_cheats() {
        let catalog = bundled();
        let change = |text: &str| catalog.parse_change(text).map_err(|e| e.message);
        assert_eq!(
            change("Fast_Text=ON"),
            Ok(("fast_text".into(), "on".into()))
        );
        assert_eq!(
            change("exp_rate.percent = 300"),
            Ok(("exp_rate.percent".into(), "300".into()))
        );
        assert_eq!(
            change("weather.sky=Rain"),
            Ok(("weather.sky".into(), "rain".into()))
        );
        for wrong in [
            "fast_text",
            "fast_text=1",
            "nothing=on",
            "menu=off",
            "exp_rate.percent=1001",
            "exp_rate.rate=1",
            "weather.sky=mud",
            "fast_text.x=1",
        ] {
            assert!(change(wrong).is_err(), "{wrong} was accepted");
        }
    }
}

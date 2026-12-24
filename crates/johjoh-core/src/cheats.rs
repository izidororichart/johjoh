//! The ports' `cheats/` folders (`3ds/kohjoh/cheats`, `3ds/sinjoh/cheats`).
//!
//! The `.lua` scripts are ordinary Johjoh-generated files. `cheats.txt` is
//! not: the user and the game's own cheat menu both edit it, so once it
//! exists Johjoh only makes sure `menu` is on, changes the values the user
//! changed, and keeps every other byte.

use std::collections::BTreeMap;
use std::ops::Range;

use johjoh_profiles::bundle::FileRef;
use johjoh_profiles::Port;

use crate::{Error, ErrorKind};

/// Whether an install adds the cheat menu and scripts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CheatsChoice {
    /// Write, change and delete nothing in any cheats folder.
    #[default]
    LeaveAlone,
    /// Add the scripts, turn on the game's cheat menu and make the user's
    /// changes. Whatever the user didn't turn on starts off.
    Install,
}

/// The games ignore a longer `cheats.txt`, so refuse one instead.
pub const MAX_LIST_BYTES: usize = 8192;

/// The built-in switch that lets the player turn on the rest in the game.
pub(crate) const MENU: &str = "menu";

/// What the user changed in each port's `cheats.txt`: keys like `exp_rate` or
/// `exp_rate.percent`, and the value each should have.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CheatChanges {
    kohjoh: BTreeMap<String, String>,
    sinjoh: BTreeMap<String, String>,
}

impl CheatChanges {
    #[must_use]
    pub fn get(&self, port: Port) -> &BTreeMap<String, String> {
        match port {
            Port::Kohjoh => &self.kohjoh,
            Port::Sinjoh => &self.sinjoh,
        }
    }

    pub fn get_mut(&mut self, port: Port) -> &mut BTreeMap<String, String> {
        match port {
            Port::Kohjoh => &mut self.kohjoh,
            Port::Sinjoh => &mut self.sinjoh,
        }
    }
}

/// `cheats.txt` inside the destination, '/'-separated.
#[must_use]
pub fn list_rel_path(port: Port) -> String {
    format!("{}/cheats/cheats.txt", port.sd_dir())
}

/// A bundled script's place inside the destination, '/'-separated.
#[must_use]
pub fn script_rel_path(port: Port, script: &FileRef) -> String {
    let name = script.file.rsplit('/').next().unwrap_or(&script.file);
    format!("{}/cheats/{name}", port.sd_dir())
}

/// C's `isspace`, which the games trim with.
fn is_space(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == 0x0b
}

fn trim(text: &[u8]) -> &[u8] {
    let Some(start) = text.iter().position(|b| !is_space(*b)) else {
        return &[];
    };
    let end = text
        .iter()
        .rposition(|b| !is_space(*b))
        .map_or(start, |last| last + 1);
    &text[start..end]
}

/// The key and value of a line, read as the games read it, or `None` for a
/// comment or a line without `=`.
fn key_value(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let code = line.split(|b| *b == b'#').next()?;
    let equals = code.iter().position(|b| *b == b'=')?;
    Some((trim(&code[..equals]), trim(&code[equals + 1..])))
}

fn is_switch_word(value: &[u8]) -> bool {
    value.eq_ignore_ascii_case(b"on") || value.eq_ignore_ascii_case(b"off")
}

/// A `cheats.txt`. Bytes, not text: comments may be in any encoding.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CheatList(Vec<u8>);

impl CheatList {
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> CheatList {
        CheatList(bytes)
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    /// Where the value for `key` is. The last line for a key is the one that
    /// counts. A cheat's own line with a word other than on or off is ignored.
    fn find(&self, key: &str) -> Option<Range<usize>> {
        let is_cheat = !key.contains('.');
        let mut found = None;
        let mut line_start = 0;
        for line in self.0.split(|b| *b == b'\n') {
            if let Some((name, value)) = key_value(line) {
                if name.eq_ignore_ascii_case(key.as_bytes()) && (!is_cheat || is_switch_word(value))
                {
                    // An empty value has no place of its own: use the end of
                    // what comes before it.
                    let start = if value.is_empty() {
                        line.iter()
                            .position(|b| *b == b'=')
                            .map_or(line.len(), |at| at + 1)
                    } else {
                        value.as_ptr() as usize - line.as_ptr() as usize
                    };
                    found = Some(line_start + start..line_start + start + value.len());
                }
            }
            line_start += line.len() + 1;
        }
        found
    }

    /// The value the list has for `key`.
    #[must_use]
    pub fn value(&self, key: &str) -> Option<String> {
        self.find(key)
            .map(|at| String::from_utf8_lossy(&self.0[at]).into_owned())
    }

    /// Whether the cheat `name` is on.
    #[must_use]
    pub fn is_on(&self, name: &str) -> bool {
        self.value(name)
            .is_some_and(|value| value.eq_ignore_ascii_case("on"))
    }

    /// Give `key` a value in place, or add a line when there is none, like
    /// `kj_cheats_set_line` in pndse. Every other byte stays, and so does a
    /// value that already says the same.
    pub fn set(&mut self, key: &str, value: &str) {
        match self.find(key) {
            Some(at) if self.0[at.clone()].eq_ignore_ascii_case(value.as_bytes()) => {}
            Some(at) => {
                self.0.splice(at, value.bytes());
            }
            None => {
                if !self.0.is_empty() && !self.0.ends_with(b"\n") {
                    self.0.push(b'\n');
                }
                self.0
                    .extend_from_slice(format!("{key} = {value}\n").as_bytes());
            }
        }
    }
}

/// Return `list` with `menu` on and the user's changes made.
pub fn merge_list(
    port: Port,
    list: &[u8],
    changes: &BTreeMap<String, String>,
) -> Result<Vec<u8>, Error> {
    let mut list = CheatList::new(list.to_vec());
    list.set(MENU, "on");
    for (key, value) in changes {
        list.set(key, value);
    }
    let out = list.into_bytes();
    check_size(port, out.len())?;
    Ok(out)
}

/// Refuse a list the game would not read.
pub fn check_size(port: Port, bytes: usize) -> Result<(), Error> {
    if bytes <= MAX_LIST_BYTES {
        return Ok(());
    }
    Err(Error::new(
        ErrorKind::InvalidArguments,
        format!(
            "{} would be larger than the {MAX_LIST_BYTES} bytes {} can read; Johjoh will not truncate it",
            list_rel_path(port),
            port.display()
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turned_on(list: &str) -> String {
        let out =
            merge_list(Port::Kohjoh, list.as_bytes(), &BTreeMap::new()).expect("the list is small");
        String::from_utf8(out).expect("the list was UTF-8")
    }

    #[test]
    fn only_the_menu_value_changes() {
        let list = "# mine\r\nMenu = OFF # the menu\r\nexp_rate = on\r\nexp_rate.percent = 300\r\n";
        assert_eq!(
            turned_on(list),
            "# mine\r\nMenu = on # the menu\r\nexp_rate = on\r\nexp_rate.percent = 300\r\n"
        );
    }

    #[test]
    fn the_last_valid_line_is_the_one_that_counts() {
        assert_eq!(
            turned_on("menu = on\nmenu = off\nmenu = maybe\n"),
            "menu = on\nmenu = on\nmenu = maybe\n"
        );
        let already_on = "menu = off\n  menu=On";
        assert_eq!(turned_on(already_on), already_on);
    }

    #[test]
    fn a_list_without_the_menu_gets_one_line() {
        assert_eq!(turned_on(""), "menu = on\n");
        assert_eq!(
            turned_on("# menu = off\nmenu.x = off"),
            "# menu = off\nmenu.x = off\nmenu = on\n"
        );
    }

    #[test]
    fn other_encodings_survive() {
        let out = merge_list(Port::Sinjoh, b"# caf\xe9\nmenu = off\n", &BTreeMap::new())
            .expect("the list is small");
        assert_eq!(out, b"# caf\xe9\nmenu = on\n");
    }

    #[test]
    fn only_changed_values_change() {
        let list = "exp_rate = off # mine\nexp_rate.percent = 150   # a bit\nEXP_RATE.percent = 250\nmine = on\nmine.x = 4\nguests.one_in = \nmenu = on";
        let changes = [
            ("exp_rate", "on"),
            ("exp_rate.percent", "300"),
            ("guests.one_in", "5"),
            ("weather", "on"),
            ("weather.sky", "rain"),
        ]
        .map(|(key, value)| (key.to_string(), value.to_string()));
        let out = merge_list(Port::Kohjoh, list.as_bytes(), &BTreeMap::from(changes))
            .expect("the list is small");
        assert_eq!(
            String::from_utf8(out).expect("the list was UTF-8"),
            "exp_rate = on # mine\nexp_rate.percent = 150   # a bit\nEXP_RATE.percent = 300\nmine = on\nmine.x = 4\nguests.one_in =5 \nmenu = on\nweather = on\nweather.sky = rain\n"
        );
    }

    #[test]
    fn a_list_the_game_cannot_read_is_refused() {
        let full = "#".repeat(MAX_LIST_BYTES);
        let e = merge_list(Port::Sinjoh, full.as_bytes(), &BTreeMap::new())
            .expect_err("no room for the menu line");
        assert_eq!(e.kind, ErrorKind::InvalidArguments);
        assert!(e.message.starts_with("3ds/sinjoh/cheats/cheats.txt"));
    }
}

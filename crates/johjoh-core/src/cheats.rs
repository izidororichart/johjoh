//! The ports' `cheats/` folders (`3ds/kohjoh/cheats`, `3ds/sinjoh/cheats`).
//!
//! The `.lua` scripts are ordinary Johjoh-generated files. `cheats.txt` is
//! not: the user and the game's own cheat menu both edit it, so once it
//! exists Johjoh only makes sure `menu` is on and keeps every other byte.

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
    /// Add the scripts, all off, and turn on the game's cheat menu.
    Install,
}

/// The games ignore a longer `cheats.txt`, so refuse one instead.
pub const MAX_LIST_BYTES: usize = 8192;

/// The built-in switch that lets the player turn on the rest in the game.
const MENU: &[u8] = b"menu";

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

/// The value of a `menu = on` or `menu = off` line, read as the games read it:
/// any case, with an optional `#` comment after it.
fn menu_value(line: &[u8]) -> Option<&[u8]> {
    let code = line.split(|b| *b == b'#').next()?;
    let equals = code.iter().position(|b| *b == b'=')?;
    let value = trim(&code[equals + 1..]);
    let is_switch = value.eq_ignore_ascii_case(b"on") || value.eq_ignore_ascii_case(b"off");
    (trim(&code[..equals]).eq_ignore_ascii_case(MENU) && is_switch).then_some(value)
}

/// Return `list` with `menu` on. The last line for a name is the one that
/// counts, so only that line's value changes; without one, a line is added.
/// Bytes, not text: comments may be in any encoding.
pub fn turn_on_menu(port: Port, list: &[u8]) -> Result<Vec<u8>, Error> {
    let mut last = None;
    let mut line_start = 0;
    for line in list.split(|b| *b == b'\n') {
        if let Some(value) = menu_value(line) {
            let offset = value.as_ptr() as usize - line.as_ptr() as usize;
            last = Some(line_start + offset..line_start + offset + value.len());
        }
        line_start += line.len() + 1;
    }

    let mut out = list.to_vec();
    match last {
        Some(value) if list[value.clone()].eq_ignore_ascii_case(b"on") => {}
        Some(value) => {
            out.splice(value, *b"on");
        }
        None => {
            if !list.is_empty() && !list.ends_with(b"\n") {
                out.push(b'\n');
            }
            out.extend_from_slice(b"menu = on\n");
        }
    }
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
        let out = turn_on_menu(Port::Kohjoh, list.as_bytes()).expect("the list is small");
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
        let out =
            turn_on_menu(Port::Sinjoh, b"# caf\xe9\nmenu = off\n").expect("the list is small");
        assert_eq!(out, b"# caf\xe9\nmenu = on\n");
    }

    #[test]
    fn a_list_the_game_cannot_read_is_refused() {
        let full = "#".repeat(MAX_LIST_BYTES);
        let e = turn_on_menu(Port::Sinjoh, full.as_bytes()).expect_err("no room for the menu line");
        assert_eq!(e.kind, ErrorKind::InvalidArguments);
        assert!(e.message.starts_with("3ds/sinjoh/cheats/cheats.txt"));
    }
}

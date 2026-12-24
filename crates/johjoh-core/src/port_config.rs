//! Each port's own `config.txt` (`3ds/kohjoh`, `3ds/sinjoh`) is a
//! user-editable file, not a Johjoh-generated artifact. One managed setting is
//! exposed to the appliance: the overworld display scale. Everything else in
//! the file is preserved. HeartGold and SoulSilver share Kohjoh's file.

use johjoh_profiles::Port;

use crate::{Error, ErrorKind};

/// The three choices shown by Johjoh's display-scaling controls.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FieldScaleChoice {
    /// 1×, sharper but wider perspective.
    SharpWide,
    /// 1.25×, the ports' `legacy` original perspective (the appliance default).
    #[default]
    Original125,
    /// 2×, sharp with bigger sprites.
    SharpLarge,
}

impl FieldScaleChoice {
    /// Both ports share one parser, which accepts `legacy`, `1x` and `2x`.
    /// `legacy` is the existing 1.25× presentation.
    pub fn as_config_value(self) -> &'static str {
        match self {
            Self::SharpWide => "1x",
            Self::Original125 => "legacy",
            Self::SharpLarge => "2x",
        }
    }
}

/// The display scale chosen for each port.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize)]
pub struct FieldScales {
    pub kohjoh: FieldScaleChoice,
    pub sinjoh: FieldScaleChoice,
}

impl FieldScales {
    #[must_use]
    pub fn get(&self, port: Port) -> FieldScaleChoice {
        match port {
            Port::Kohjoh => self.kohjoh,
            Port::Sinjoh => self.sinjoh,
        }
    }

    pub fn set(&mut self, port: Port, choice: FieldScaleChoice) {
        match port {
            Port::Kohjoh => self.kohjoh = choice,
            Port::Sinjoh => self.sinjoh = choice,
        }
    }
}

/// The port's config file inside the destination, '/'-separated.
#[must_use]
pub fn rel_path(port: Port) -> String {
    format!("{}/config.txt", port.sd_dir())
}

/// The ports' own parser refuses a larger file; refuse it too instead of
/// truncating a user's edits.
pub const MAX_CONFIG_BYTES: usize = 4096;

fn is_field_scale_assignment(line: &str) -> bool {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix("field_scale").unwrap_or(trimmed);
    if rest.len() == trimmed.len() {
        return false;
    }
    rest.trim_start().starts_with('=')
}

/// Remove every existing assignment and append exactly one canonical one.
/// Blank lines, comments, `text_renderer` and unknown future keys survive in
/// their original order. The whole file is refused if it exceeds the port's
/// parser limit.
pub fn merge_field_scale(port: Port, existing: &str, choice: FieldScaleChoice) -> Result<String, Error> {
    if existing.len() > MAX_CONFIG_BYTES {
        return Err(Error::new(
            ErrorKind::InvalidArguments,
            format!("{} is larger than the {MAX_CONFIG_BYTES} bytes {} can read; Johjoh will not truncate it", rel_path(port), port.display()),
        ));
    }
    if !existing.is_ascii() {
        return Err(Error::new(ErrorKind::InvalidArguments, format!("{} has non-ASCII content Johjoh cannot merge safely", rel_path(port))));
    }
    let trailing = existing.ends_with('\n');
    let mut kept: Vec<&str> = existing.split('\n').filter(|line| !is_field_scale_assignment(line)).collect();
    if trailing {
        // `split` emits a final empty segment after the trailing newline.
        if kept.last() == Some(&"") {
            kept.pop();
        }
    }
    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str("field_scale = ");
    out.push_str(choice.as_config_value());
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_map_to_the_ports_own_values() {
        assert_eq!(FieldScaleChoice::SharpWide.as_config_value(), "1x");
        assert_eq!(FieldScaleChoice::Original125.as_config_value(), "legacy");
        assert_eq!(FieldScaleChoice::SharpLarge.as_config_value(), "2x");
    }

    #[test]
    fn each_port_keeps_its_own_file_and_choice() {
        assert_eq!(rel_path(Port::Kohjoh), "3ds/kohjoh/config.txt");
        assert_eq!(rel_path(Port::Sinjoh), "3ds/sinjoh/config.txt");
        let mut scales = FieldScales::default();
        scales.set(Port::Sinjoh, FieldScaleChoice::SharpLarge);
        assert_eq!(scales.get(Port::Kohjoh), FieldScaleChoice::Original125);
        assert_eq!(scales.get(Port::Sinjoh), FieldScaleChoice::SharpLarge);
    }

    #[test]
    fn merge_preserves_everything_but_field_scale() {
        let existing = "\
# Kohjoh settings
text_renderer = native

field_scale = 2x
future_key = keep me
";
        let merged = merge_field_scale(Port::Kohjoh, existing, FieldScaleChoice::Original125).unwrap();
        assert_eq!(merged, "# Kohjoh settings\ntext_renderer = native\n\nfuture_key = keep me\nfield_scale = legacy\n");
        assert_eq!(merged.matches("field_scale =").count(), 1);
        assert!(merged.contains("text_renderer = native"));
        assert!(merged.contains("future_key = keep me"));
        assert!(merged.contains("# Kohjoh settings"));
    }

    #[test]
    fn merge_replaces_multiple_assignments_and_handles_an_empty_file() {
        let merged = merge_field_scale(Port::Kohjoh, "field_scale=1x\nfield_scale = legacy\n", FieldScaleChoice::SharpLarge).unwrap();
        assert_eq!(merged, "field_scale = 2x\n");
        assert_eq!(merge_field_scale(Port::Kohjoh, "", FieldScaleChoice::Original125).unwrap(), "field_scale = legacy\n");
    }

    #[test]
    fn merge_refuses_an_oversize_or_unreadable_file() {
        let too_big = "x".repeat(MAX_CONFIG_BYTES + 1);
        assert_eq!(merge_field_scale(Port::Kohjoh, &too_big, FieldScaleChoice::SharpWide).unwrap_err().kind, ErrorKind::InvalidArguments);
        let sinjoh = merge_field_scale(Port::Sinjoh, &too_big, FieldScaleChoice::SharpWide).unwrap_err();
        assert!(sinjoh.message.starts_with("3ds/sinjoh/config.txt") && sinjoh.message.contains("Sinjoh can read"));
        assert!(merge_field_scale(Port::Kohjoh, "text_renderer = é", FieldScaleChoice::SharpWide).is_err());
    }
}

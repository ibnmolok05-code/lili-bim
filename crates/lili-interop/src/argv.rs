//! The argv contract every Lili app parses, identically.

use crate::presets::Preset;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Args {
    pub open: Option<PathBuf>,
    pub page: Option<u32>,
    pub export: Option<PathBuf>,
    pub export_preset: Option<Preset>,
    pub project: Option<PathBuf>,
    pub handoff: Option<PathBuf>,
    pub lang: Option<String>,
    pub theme: Option<Theme>,
    pub new_window: bool,
    pub quiet: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgError {
    UnknownFlag(String),
    MissingValue(String),
    BadValue { flag: String, value: String },
}

impl std::fmt::Display for ArgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArgError::UnknownFlag(fl) => write!(f, "خيار مش معروف: --{fl}"),
            ArgError::MissingValue(fl) => write!(f, "خيار من غير قيمة: --{fl}"),
            ArgError::BadValue { flag, value } => write!(f, "قيمة غير سليمة لـ--{flag}: {value}"),
        }
    }
}

/// Parse the process arguments (without the program name).
pub fn parse_args<I, S>(args: I) -> Result<Args, ArgError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out = Args::default();
    let mut it = args
        .into_iter()
        .map(|s| s.as_ref().to_string())
        .collect::<Vec<_>>()
        .into_iter();
    while let Some(arg) = it.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut value = |name: &str| -> Result<String, ArgError> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            it.next()
                .ok_or_else(|| ArgError::MissingValue(name.to_string()))
        };
        match flag.as_str() {
            "--open" => out.open = Some(PathBuf::from(value("open")?)),
            "--export" => out.export = Some(PathBuf::from(value("export")?)),
            "--project" => out.project = Some(PathBuf::from(value("project")?)),
            "--handoff" => out.handoff = Some(PathBuf::from(value("handoff")?)),
            "--page" => {
                let raw = value("page")?;
                let n: u32 = raw.parse().map_err(|_| ArgError::BadValue {
                    flag: "page".into(),
                    value: raw.clone(),
                })?;
                if n == 0 {
                    return Err(ArgError::BadValue {
                        flag: "page".into(),
                        value: "0".into(),
                    });
                }
                out.page = Some(n);
            }
            "--export-preset" => {
                let raw = value("export-preset")?;
                out.export_preset = Some(Preset::parse(&raw).ok_or(ArgError::BadValue {
                    flag: "export-preset".into(),
                    value: raw,
                })?);
            }
            "--lang" => {
                let raw = value("lang")?;
                if raw != "ar" && raw != "en" {
                    return Err(ArgError::BadValue {
                        flag: "lang".into(),
                        value: raw,
                    });
                }
                out.lang = Some(raw);
            }
            "--theme" => {
                let raw = value("theme")?;
                out.theme = Some(match raw.as_str() {
                    "system" => Theme::System,
                    "light" => Theme::Light,
                    "dark" => Theme::Dark,
                    _ => {
                        return Err(ArgError::BadValue {
                            flag: "theme".into(),
                            value: raw,
                        })
                    }
                });
            }
            "--new-window" => out.new_window = true,
            "--quiet" => out.quiet = true,
            other => {
                // Unknown flags are an error: a typo must not silently open the
                // wrong file.
                return Err(ArgError::UnknownFlag(
                    other.trim_start_matches('-').to_string(),
                ));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_full_handoff_launch() {
        let a = parse_args([
            "--handoff",
            "C:\\Temp\\ho.json",
            "--page=12",
            "--export-preset",
            "email",
            "--lang",
            "ar",
            "--theme",
            "dark",
            "--quiet",
        ])
        .unwrap();
        assert_eq!(a.handoff, Some(PathBuf::from("C:\\Temp\\ho.json")));
        assert_eq!(a.page, Some(12));
        assert_eq!(a.export_preset, Some(Preset::Email));
        assert_eq!(a.lang.as_deref(), Some("ar"));
        assert_eq!(a.theme, Some(Theme::Dark));
        assert!(a.quiet);
    }

    #[test]
    fn rejects_typos_and_bad_values() {
        assert_eq!(
            parse_args(["--opne", "x"]),
            Err(ArgError::UnknownFlag("opne".into()))
        );
        assert_eq!(
            parse_args(["--page", "0"]),
            Err(ArgError::BadValue {
                flag: "page".into(),
                value: "0".into()
            })
        );
        assert_eq!(
            parse_args(["--export-preset", "pdf"]),
            Err(ArgError::BadValue {
                flag: "export-preset".into(),
                value: "pdf".into()
            })
        );
        assert_eq!(
            parse_args(["--open"]),
            Err(ArgError::MissingValue("open".into()))
        );
    }
}

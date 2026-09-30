use std::{collections::BTreeMap, path::PathBuf};

use nutype::nutype;

use super::ui;
use crate::error::Error;

#[nutype(
    validate(greater_or_equal = 1, less_or_equal = 604_800),
    derive(Debug, Clone, Copy, FromStr)
)]
pub struct JobTimeoutSeconds(u64);

#[derive(Debug, Clone)]
pub struct Exec {
    pub program: String,
    pub arguments: Vec<String>,
    pub cwd: Option<String>,
    pub environment: BTreeMap<String, String>,
    pub desktop: bool,
}

#[derive(Debug, Clone)]
pub enum GuestAction {
    Ui(ui::UiAction),
    Exec(Exec),
    Script {
        path: PathBuf,
        arguments: Vec<String>,
    },
    Send {
        source: PathBuf,
        destination: String,
        replace: bool,
    },
    Get {
        source: String,
        destination: PathBuf,
        replace: bool,
    },
    Screenshot {
        destination: PathBuf,
    },
}

#[derive(Debug, Clone)]
pub struct GuestRequest {
    action: GuestAction,
    elevated: bool,
    timeout_seconds: JobTimeoutSeconds,
}

impl GuestRequest {
    pub fn try_new(
        action: GuestAction,
        elevated: bool,
        timeout_seconds: JobTimeoutSeconds,
    ) -> Result<Self, Error> {
        let request = Self {
            action,
            elevated,
            timeout_seconds,
        };
        request.validate_values()?;
        Ok(request)
    }

    #[must_use]
    pub const fn action(&self) -> &GuestAction {
        &self.action
    }

    #[must_use]
    pub const fn elevated(&self) -> bool {
        self.elevated
    }

    #[must_use]
    pub const fn timeout_seconds(&self) -> JobTimeoutSeconds {
        self.timeout_seconds
    }

    fn validate_values(&self) -> Result<(), Error> {
        match &self.action {
            GuestAction::Ui(_) => {
                if self.elevated {
                    return Err(Error::InvalidRequest(
                        "UI operations require the signed-in standard user".into(),
                    ));
                }
            }
            GuestAction::Exec(exec) => {
                if exec.program.is_empty()
                    || exec.program.contains('\0')
                    || exec.arguments.iter().any(|arg| arg.contains('\0'))
                    || exec
                        .cwd
                        .as_ref()
                        .is_some_and(|cwd| cwd.is_empty() || cwd.contains('\0'))
                    || exec.environment.iter().any(|(key, value)| {
                        key.is_empty() || key.contains(['=', '\0']) || value.contains('\0')
                    })
                {
                    return Err(Error::InvalidRequest(
                        "command, directory, and environment must contain valid Windows strings"
                            .into(),
                    ));
                }
            }
            GuestAction::Script { path, arguments } => {
                if !path.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat")
                }) {
                    return Err(Error::InvalidRequest(
                        "scripts must be .cmd or .bat files".into(),
                    ));
                }
                if arguments.iter().any(|arg| {
                    arg.contains([
                        '&', '|', '<', '>', '^', '(', ')', '%', '!', '"', '\r', '\n', '\0',
                    ])
                }) {
                    return Err(Error::InvalidRequest("batch script arguments cannot contain shell metacharacters; put shell expressions in the script itself".into()));
                }
            }
            GuestAction::Send { destination, .. } => {
                if destination.trim().is_empty() || destination.contains('\0') {
                    return Err(Error::InvalidRequest(
                        "guest destination cannot be empty or contain NUL".into(),
                    ));
                }
            }
            GuestAction::Get { source, .. } => {
                if source.trim().is_empty() || source.contains('\0') {
                    return Err(Error::InvalidRequest(
                        "guest source cannot be empty or contain NUL".into(),
                    ));
                }
            }
            GuestAction::Screenshot { .. } => {
                if self.elevated {
                    return Err(Error::InvalidRequest(
                        "screenshots require the signed-in standard user".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_requests_reject_system_identity_at_construction() {
        let timeout = JobTimeoutSeconds::try_new(30).unwrap();
        for action in [
            GuestAction::Ui(ui::UiAction::Click { x: 1, y: 2 }),
            GuestAction::Screenshot {
                destination: PathBuf::from("capture.png"),
            },
        ] {
            assert!(GuestRequest::try_new(action.clone(), false, timeout).is_ok());
            assert!(matches!(
                GuestRequest::try_new(action, true, timeout),
                Err(Error::InvalidRequest(_))
            ));
        }
    }

    #[test]
    fn executable_requests_reject_invalid_windows_strings_at_construction() {
        let timeout = JobTimeoutSeconds::try_new(300).unwrap();
        let valid = Exec {
            program: "tool.exe".into(),
            arguments: vec!["日本語".into()],
            cwd: None,
            environment: BTreeMap::new(),
            desktop: false,
        };
        assert!(GuestRequest::try_new(GuestAction::Exec(valid.clone()), false, timeout).is_ok());
        for invalid in [
            Exec {
                program: String::new(),
                ..valid.clone()
            },
            Exec {
                arguments: vec!["invalid\0argument".into()],
                ..valid.clone()
            },
            Exec {
                cwd: Some(String::new()),
                ..valid.clone()
            },
            Exec {
                environment: BTreeMap::from([("KEY=PART".into(), "value".into())]),
                ..valid
            },
        ] {
            assert!(matches!(
                GuestRequest::try_new(GuestAction::Exec(invalid), false, timeout),
                Err(Error::InvalidRequest(_))
            ));
        }
    }
}

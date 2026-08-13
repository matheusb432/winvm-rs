use std::ffi::{OsStr, OsString};

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Step {
    label: String,
    program: OsString,
    arguments: Vec<OsString>,
}

impl Step {
    pub(super) fn new(
        label: impl Into<String>,
        program: impl Into<OsString>,
        arguments: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Self {
        Self {
            label: label.into(),
            program: program.into(),
            arguments: arguments.into_iter().map(Into::into).collect(),
        }
    }

    pub(super) fn with_arguments(
        mut self,
        arguments_extra: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Self {
        self.arguments
            .extend(arguments_extra.into_iter().map(Into::into));
        self
    }

    pub(super) fn label(&self) -> &str {
        &self.label
    }

    pub(super) fn program(&self) -> &OsStr {
        &self.program
    }

    pub(super) fn arguments(&self) -> &[OsString] {
        &self.arguments
    }
}

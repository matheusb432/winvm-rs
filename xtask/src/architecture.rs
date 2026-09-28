use std::{collections::HashMap, path::Path};

use anyhow::{Context, Result, bail};
use cargo_metadata::{DependencyKind, MetadataCommand, PackageId};

const APPLICATION_DEPENDENCY_POLICY: &str =
    "application packages cannot depend on infrastructure or process-root packages";
const INFRASTRUCTURE_DEPENDENCY_POLICY: &str =
    "infrastructure packages cannot depend on process-root packages";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Application,
    Infrastructure,
    ProcessRoot,
}

struct DependencyViolation<'package> {
    source: &'package str,
    target: &'package str,
    kind: DependencyKind,
    policy: &'static str,
}

pub(super) fn run() -> Result<()> {
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let metadata = MetadataCommand::new()
        .manifest_path(repository_root.join("Cargo.toml"))
        .current_dir(&repository_root)
        .other_options(vec!["--locked".to_owned()])
        .exec()
        .context("failed to load locked Cargo metadata")?;
    let packages_by_id: HashMap<&PackageId, &str> = metadata
        .packages
        .iter()
        .map(|package| (&package.id, package.name.as_str()))
        .collect();
    let resolve = metadata
        .resolve
        .context("Cargo metadata did not include a dependency graph")?;
    let mut violations = Vec::new();

    for node in &resolve.nodes {
        let Some(source) = packages_by_id.get(&node.id).copied() else {
            continue;
        };
        let Some(source_layer) = classify(source) else {
            continue;
        };
        for dependency in &node.deps {
            let Some(target) = packages_by_id.get(&dependency.pkg).copied() else {
                continue;
            };
            let Some(target_layer) = classify(target) else {
                continue;
            };
            let Some(policy) = forbidden_dependency(source_layer, target_layer) else {
                continue;
            };
            violations.extend(dependency.dep_kinds.iter().map(|kind| DependencyViolation {
                source,
                target,
                kind: kind.kind,
                policy,
            }));
        }
    }

    if violations.is_empty() {
        return Ok(());
    }

    let diagnostics = violations
        .iter()
        .map(|violation| {
            format!(
                "  {} --{}--> {}: {}",
                violation.source, violation.kind, violation.target, violation.policy
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    bail!("architecture dependency violations:\n{diagnostics}")
}

fn classify(package_name: &str) -> Option<Layer> {
    match package_name {
        "winvm-application" => Some(Layer::Application),
        "winvm-infra" => Some(Layer::Infrastructure),
        "winvm-rs" | "winvm-gui" => Some(Layer::ProcessRoot),
        _ => None,
    }
}

const fn forbidden_dependency(source: Layer, target: Layer) -> Option<&'static str> {
    match (source, target) {
        (Layer::Application, Layer::Infrastructure | Layer::ProcessRoot) => {
            Some(APPLICATION_DEPENDENCY_POLICY)
        }
        (Layer::Infrastructure, Layer::ProcessRoot) => Some(INFRASTRUCTURE_DEPENDENCY_POLICY),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_root_may_depend_on_application_and_infrastructure() {
        assert_eq!(
            forbidden_dependency(Layer::ProcessRoot, Layer::Application),
            None
        );
        assert_eq!(
            forbidden_dependency(Layer::ProcessRoot, Layer::Infrastructure),
            None
        );
    }

    #[test]
    fn application_cannot_depend_on_outward_layers() {
        assert_eq!(
            forbidden_dependency(Layer::Application, Layer::Infrastructure),
            Some(APPLICATION_DEPENDENCY_POLICY)
        );
        assert_eq!(
            forbidden_dependency(Layer::Application, Layer::ProcessRoot),
            Some(APPLICATION_DEPENDENCY_POLICY)
        );
    }

    #[test]
    fn infrastructure_cannot_depend_on_the_process_root() {
        assert_eq!(
            forbidden_dependency(Layer::Infrastructure, Layer::ProcessRoot),
            Some(INFRASTRUCTURE_DEPENDENCY_POLICY)
        );
    }
}

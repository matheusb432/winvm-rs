use std::{fs, path::Path};

#[test]
fn workspace_includes_embedded_xtask_crate() {
    let cargo_toml = fs::read_to_string("Cargo.toml").unwrap();

    assert!(cargo_toml.contains("[workspace]"));
    assert!(cargo_toml.contains(r#"members = [".", "xtask"]"#));
    assert!(Path::new("xtask/Cargo.toml").is_file());
}

#[test]
fn winvm_recipes_delegate_to_xtask_instead_of_legacy_scripts() {
    let recipes = fs::read_to_string("just/winvm.justfile").unwrap();

    for verb in ["build", "fmt", "test", "run", "install", "uninstall"] {
        assert!(
            recipes.contains(&format!("cargo run --quiet -p xtask -- {verb}")),
            "`just winvm {verb}` should forward to xtask"
        );
    }

    for retired_script in [
        "scripts/format.sh",
        "scripts/test.sh",
        "scripts/run.sh",
        "scripts/install.sh",
    ] {
        assert!(
            !recipes.contains(retired_script),
            "{retired_script} should not remain in active recipes"
        );
    }
}

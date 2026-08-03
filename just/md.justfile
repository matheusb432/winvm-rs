# Markdown formatting (rumdl) — synced from tooling by `tooling projects sync-markdown`.
# rumdl's walker honors .gitignore and the `.rumdl.toml` excludes (excludes win even for
# explicitly passed paths), so vendored/build Markdown is never touched.
set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set working-directory := '..'

# Format all Markdown in place.
fmt:
    rumdl fmt .

# Verify Markdown formatting; non-zero on drift.
fmt-check:
    rumdl fmt --check .

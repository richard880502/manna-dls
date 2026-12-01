//! Dependency rules for the application/domain boundary. These checks prevent shared
//! logic from drifting back into an HTTP module as new entry points are introduced.
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("source directory") {
        let path = entry.expect("source entry").path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
}

fn code(path: &Path) -> String {
    std::fs::read_to_string(path)
        .expect("Rust source")
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect::<String>()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

#[test]
fn application_and_domain_code_do_not_import_http_routes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    for path in files {
        let relative = path.strip_prefix(&root).unwrap();
        if relative.starts_with("routes") || matches!(relative.to_str(), Some("lib.rs" | "main.rs"))
        {
            continue;
        }
        assert!(
            !code(&path).contains("crate::routes"),
            "{} depends on HTTP routes; move the reusable operation or type below the transport layer",
            relative.display()
        );
    }
}

/// Route modules that others may import: they hold HTTP-only helpers.
const SHARED_ROUTE_HELPERS: [&str; 2] = ["http", "upload"];

#[test]
fn route_modules_do_not_import_other_route_modules() {
    let routes = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/routes");
    let mut files = Vec::new();
    rust_files(&routes, &mut files);
    let siblings: Vec<String> = std::fs::read_dir(&routes)
        .expect("routes directory")
        .map(|e| e.expect("routes entry").path())
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .filter(|name| name != "mod" && !SHARED_ROUTE_HELPERS.contains(&name.as_str()))
        .collect();
    for path in files {
        let relative = path.strip_prefix(&routes).unwrap();
        if relative == Path::new("mod.rs") {
            continue;
        }
        let own = relative.iter().next().unwrap().to_string_lossy();
        let own = own.trim_end_matches(".rs");
        let source = code(&path);
        let mut targets: Vec<String> = Vec::new();
        for part in source.split("crate::routes::").skip(1) {
            // `crate::routes::{a, b::c}` lists several modules; otherwise one path follows.
            let names = match part.strip_prefix('{') {
                Some(group) => group.split('}').next().unwrap_or_default(),
                None => part,
            };
            targets.extend(
                names
                    .split(',')
                    .map(|n| n.split(|c: char| !c.is_alphanumeric() && c != '_').next())
                    .map(|n| n.unwrap_or_default().to_string())
                    .take(if part.starts_with('{') { usize::MAX } else { 1 }),
            );
        }
        // A top-level route file may also name a sibling through `super::`.
        if relative.components().count() == 1 {
            for sibling in &siblings {
                if source.contains(&format!("super::{sibling}::"))
                    || source.contains(&format!("usesuper::{sibling};"))
                {
                    targets.push(sibling.clone());
                }
            }
        }
        for target in targets {
            assert!(
                target == own || SHARED_ROUTE_HELPERS.contains(&target.as_str()),
                "routes/{} imports routes::{target}; move the shared logic below the transport layer",
                relative.display()
            );
        }
    }
}

#[test]
fn provider_execution_has_no_application_or_feature_dependencies() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ai/execution.rs");
    let source = code(&path);
    for dependency in [
        "application",
        "memory",
        "prep",
        "sop",
        "worksheet",
        "objectives",
    ] {
        assert!(
            !source.contains(&format!("crate::{dependency}")),
            "provider execution must not orchestrate {dependency}; enrich the request in the application layer"
        );
    }
}

#[test]
fn worksheet_revision_rules_do_not_depend_on_io_or_persistence() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/worksheet/revise/rules.rs");
    let source = code(&path);
    let production = source.split("#[cfg(test)]").next().unwrap();
    for dependency in [
        "usesuper::*",
        "super::persistence",
        "worksheet::revise::persistence",
        "worksheet::store",
        "super::super::store",
        "sqlx::",
        "reqwest::",
        "axum::",
        "crate::routes",
    ] {
        assert!(
            !production.contains(dependency),
            "worksheet revision rules must not depend on I/O or persistence: {dependency}"
        );
    }
}

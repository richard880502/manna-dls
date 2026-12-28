//! Dependency rules for the application/domain boundary. These checks prevent shared
//! logic from drifting back into an HTTP module as new entry points are introduced.
use std::collections::BTreeSet;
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

fn without_comments(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(|line| line.split("//").next().unwrap_or_default())
}

fn strip(text: &str) -> String {
    without_comments(text)
        .flat_map(str::chars)
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Return the name and the syntax following it on a module declaration.
fn module_decl(line: &str) -> Option<(&str, &str)> {
    let line = line.split("//").next()?.trim();
    let line = ["pub ", "pub(crate) ", "pub(super) "]
        .iter()
        .find_map(|visibility| line.strip_prefix(visibility))
        .unwrap_or(line);
    let declaration = line.strip_prefix("mod ")?;
    let name = identifier(declaration);
    (!name.is_empty()).then(|| (name, declaration[name.len()..].trim()))
}

fn identifier(text: &str) -> &str {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or_default()
}

fn production_text(text: &str) -> (String, Vec<&str>) {
    let lines: Vec<_> = text.lines().collect();
    let mut inline_free = String::new();
    let mut external_tests = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim() == "#[cfg(test)]" {
            let mut item = i + 1;
            while lines
                .get(item)
                .is_some_and(|line| line.trim_start().starts_with("#["))
            {
                item += 1;
            }
            if let Some((name, tail)) = lines.get(item).and_then(|line| module_decl(line)) {
                if tail == ";" {
                    external_tests.push(name);
                    i = item + 1;
                    continue;
                }
                if tail == "{" {
                    let indent = lines[item].len() - lines[item].trim_start().len();
                    let close = format!("{}{}", &lines[item][..indent], "}");
                    let closing_line = lines[item + 1..]
                        .iter()
                        .position(|line| line.trim_end() == close)
                        .unwrap_or_else(|| panic!("missing closing brace for test module {name}"));
                    i = item + closing_line + 2;
                    continue;
                }
            }
        }
        inline_free.push_str(lines[i]);
        inline_free.push('\n');
        i += 1;
    }
    (inline_free, external_tests)
}

fn read_production(path: &Path) -> String {
    let text = std::fs::read_to_string(path).expect("Rust source");
    production_text(&text).0
}

fn production(path: &Path) -> String {
    strip(&read_production(path))
}

fn production_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    rust_files(root, &mut files);
    let mut tests = BTreeSet::new();
    for path in &files {
        let text = std::fs::read_to_string(path).expect("Rust source");
        let (_, external) = production_text(&text);
        let parent = path.parent().unwrap();
        let directory = match path.file_name().and_then(|name| name.to_str()) {
            Some("mod.rs" | "lib.rs" | "main.rs") => parent.to_path_buf(),
            _ => parent.join(path.file_stem().unwrap()),
        };
        for name in external {
            tests.insert(directory.join(format!("{name}.rs")));
            tests.insert(directory.join(name).join("mod.rs"));
        }
    }
    files.retain(|path| !tests.contains(path));
    files.sort();
    files
}

/// Names at the root of a path or import group, excluding names in nested groups.
fn module_targets(text: &str) -> Vec<&str> {
    let text = text.trim_start();
    let Some(group) = text.strip_prefix('{') else {
        return vec![identifier(text)];
    };
    let mut targets = vec![identifier(group.trim_start())];
    let mut depth = 0;
    for (i, token) in group.char_indices() {
        match token {
            '{' => depth += 1,
            '}' if depth == 0 => break,
            '}' => depth -= 1,
            ',' if depth == 0 => targets.push(identifier(group[i + 1..].trim_start())),
            _ => {}
        }
    }
    targets.retain(|name| !name.is_empty());
    targets
}

/// Top-level modules kept public for the server binary and integration tests.
const PUB_MODULES: &[&str] = &[
    "ai",
    "application",
    "auth",
    "community",
    "config",
    "curriculum",
    "db",
    "embedding",
    "error",
    "google_login",
    "identity",
    "kb_embeddings",
    "material_embeddings",
    "materials",
    "memory",
    "notifications",
    "preferences",
    "prompt_registry",
    "queue",
    "research",
    "retrieval",
    "storage",
    "unit_core",
    "vocabulary",
    "worksheet",
];

#[test]
fn only_listed_modules_are_pub() {
    let source = include_str!("../src/lib.rs");
    let actual: BTreeSet<_> = without_comments(source)
        .filter_map(|line| line.trim().strip_prefix("pub mod ")?.strip_suffix(';'))
        .collect();
    let expected = PUB_MODULES.iter().copied().collect();
    assert_eq!(actual, expected);
}

#[test]
fn production_keeps_only_production_code() {
    let (source, external) = production_text(
        r#"
#[cfg(test)]
fn helper() {}
use crate::before;
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) mod tests {
        const BRACE: &str = "}";
        use crate::only_in_tests;
    }
use crate::{after, other::{nested, deeper::item}, final_item};
#[cfg(test)]
mod external_tests;
"#,
    );
    let source = strip(&source);
    assert!(source.contains("fnhelper()"));
    assert!(source.contains("crate::before"));
    assert!(source.contains("final_item"));
    assert!(!source.contains("only_in_tests"));
    assert!(!source.contains("modexternal_tests;"));
    assert_eq!(external, ["external_tests"]);
    assert_eq!(
        module_targets("{after as alias, other::{nested, deeper::item}, final_item,}"),
        ["after", "other", "final_item"]
    );
}

#[test]
fn application_and_domain_code_do_not_import_http_routes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for path in production_files(&root) {
        let relative = path.strip_prefix(&root).unwrap();
        if relative.starts_with("routes") || matches!(relative.to_str(), Some("lib.rs" | "main.rs"))
        {
            continue;
        }
        assert!(
            !production(&path).contains("crate::routes"),
            "{} depends on HTTP routes; move the reusable operation or type below the transport layer",
            relative.display()
        );
    }
}

/// Route modules that others may import: they hold HTTP-only helpers.
const SHARED_ROUTE_HELPERS: [&str; 3] = ["http", "upload", "worksheet_state"];

#[test]
fn route_modules_do_not_import_other_route_modules() {
    let routes = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/routes");
    let files = production_files(&routes);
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
        let raw = read_production(&path);
        let imports = without_comments(&raw).collect::<Vec<_>>().join("\n");
        let mut targets: Vec<String> = imports
            .split("crate::routes::")
            .skip(1)
            .flat_map(module_targets)
            .map(str::to_owned)
            .collect();
        let source = strip(&raw);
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
    let source = production(&path);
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
    let worksheet = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/worksheet");
    for path in production_files(&worksheet.join("revise/rules")) {
        if path.ends_with("tests.rs") {
            continue;
        }
        let source = production(&path);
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
            "crate::prep",
        ] {
            assert!(
                !source.contains(dependency),
                "worksheet revision rules must not depend on I/O or persistence: {dependency}"
            );
        }
    }

    let mut files = production_files(&worksheet.join("model"));
    files.push(worksheet.join("words.rs"));
    for file in files {
        let source = production(&file);
        for dependency in [
            "sqlx::",
            "reqwest::",
            "axum::",
            "crate::ai",
            "crate::generation",
            "crate::prep",
            "crate::routes",
            "AppState",
        ] {
            assert!(
                !source.contains(dependency),
                "{} must not depend on {dependency}",
                file.display()
            );
        }
    }
}

const ORDER: &[&str] = &[
    "error",
    "text",
    "validation",
    "teacher_names",
    "cefr",
    "class_start",
    "serde_support",
    "syllables",
    "db",
    "jobs",
    "checks",
    "lesson_text",
    "auth",
    "submissions",
    "identity",
    "storage",
    "audit",
    "settings",
    "progress",
    "search",
    "prompts",
    "prompt_registry",
    "embedding",
    "retrieval",
    "google_login",
    "ai",
    "queue",
    "blind",
    "memory",
    "generation",
    "preferences",
    "teaching_context",
    "unit_core",
    "unit_store",
    "lesson_store",
    "record",
    "class_store",
    "accounts",
    "curriculum",
    "vocabulary",
    "word_family",
    "wordnet",
    "kb_import",
    "kb_embeddings",
    "notifications",
    "announcements",
    "research_consent",
    "teacher_tags",
    "materials",
    "material_embeddings",
    "request_images",
    "objectives",
    "worksheet",
    "sop",
    "application",
    "avatars",
    "community",
    "prep",
    "home",
    "global_search",
    "prompt_try",
    "setup",
    "research",
    "routes",
];

const EXEMPT: &[&str] = &["lib.rs", "main.rs", "config.rs", "wiring"];
const BASELINE: &[(&str, &str, Option<&str>, &str)] = &[
    (
        "kb_embeddings",
        "material_embeddings",
        None,
        "Shares the vector index with teacher materials",
    ),
    (
        "kb_embeddings",
        "worksheet",
        None,
        "The one background index run also indexes the exam papers' sentences",
    ),
    (
        "materials",
        "material_embeddings",
        None,
        "Similar-material search",
    ),
    (
        "materials",
        "worksheet",
        Some("materials/browse.rs"),
        "教材庫的版型卡片",
    ),
    (
        "materials",
        "sop",
        Some("materials/store/delete.rs"),
        "刪除教材時清掉 SOP 版本中的證據",
    ),
    (
        "objectives",
        "worksheet",
        None,
        "Uses worksheet Objective, Origin, Settings, and Material types",
    ),
    ("avatars", "community", None, "Shares teacher-card creation"),
    (
        "community",
        "prep",
        Some("community/process/candidates.rs"),
        "Tells a chip's label from a request the author typed",
    ),
];

#[test]
fn modules_follow_the_layer_order() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let lib = std::fs::read_to_string(root.join("lib.rs")).expect("crate root");
    let (lib, _) = production_text(&lib);
    for (module, _) in lib.lines().filter_map(module_decl) {
        assert!(
            module == "config" || module == "wiring" || ORDER.contains(&module),
            "add {module} to ORDER"
        );
    }

    let mut seen = BTreeSet::new();
    let mut unexpected = BTreeSet::new();
    for path in production_files(&root) {
        let relative = path.strip_prefix(&root).unwrap().to_str().unwrap();
        let first = relative.split('/').next().unwrap();
        if EXEMPT.contains(&first) {
            continue;
        }
        let source = first.trim_end_matches(".rs");
        let Some(rank) = ORDER.iter().position(|&module| module == source) else {
            panic!("add {source} ({relative}) to ORDER");
        };
        // Keep identifier boundaries, so `crate::module as alias` still names `module`.
        let raw = read_production(&path);
        let imports = without_comments(&raw).collect::<Vec<_>>().join("\n");
        for target in imports.split("crate::").skip(1).flat_map(module_targets) {
            if !ORDER[rank + 1..].contains(&target) {
                continue;
            }
            match BASELINE.iter().position(|&(from, to, file, _)| {
                from == source && to == target && file.is_none_or(|file| file == relative)
            }) {
                Some(index) => {
                    seen.insert(index);
                }
                None => {
                    unexpected.insert(format!("{source} -> {target} in {relative}"));
                }
            }
        }
    }
    let obsolete: Vec<_> = BASELINE
        .iter()
        .enumerate()
        .filter(|(index, _)| !seen.contains(index))
        .map(|(_, &(from, to, file, _))| {
            format!("{from} -> {to} ({})", file.unwrap_or("all files"))
        })
        .collect();
    assert!(
        unexpected.is_empty() && obsolete.is_empty(),
        "Unexpected upward dependencies: {unexpected:#?}\nRemove unused BASELINE entries: {obsolete:#?}"
    );
}

const AXUM_ALLOWED: &[&str] = &[
    "error.rs",
    "auth.rs",
    "lib.rs",
    "main.rs",
    "memory/graph/client.rs",
    "memory/graph/forwarder.rs",
    "submissions.rs",
];

#[test]
fn axum_stays_in_the_transport_layer() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let using_axum: BTreeSet<_> = production_files(&root)
        .into_iter()
        .filter(|path| production(path).contains("axum::"))
        .map(|path| {
            path.strip_prefix(&root)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    let unexpected: Vec<_> = using_axum
        .iter()
        .filter(|path| {
            !path.starts_with("routes/")
                && !path.starts_with("research/")
                && !AXUM_ALLOWED.contains(&path.as_str())
        })
        .collect();
    assert!(
        unexpected.is_empty(),
        "Unexpected axum usage: {unexpected:#?}"
    );
}

const ROUTE_SQL: &[(&str, usize)] = &[
    ("lessons.rs", 13),
    ("admin/accounts.rs", 6),
    ("units.rs", 10),
    ("admin/prompts.rs", 9),
    ("admin_ai_traffic.rs", 6),
    ("memory.rs", 4),
    ("prep.rs", 4),
    ("feedback.rs", 2),
    ("worksheet_snapshots.rs", 3),
    ("knowledge.rs", 2),
    ("home_stats.rs", 2),
    ("library.rs", 1),
    ("worksheet_state.rs", 1),
    ("worksheets.rs", 1),
];

#[test]
fn run_auto_end_rule_lives_in_record_runs() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let outside: Vec<_> = production_files(&src)
        .into_iter()
        .filter(|path| !path.ends_with("record/runs.rs"))
        .filter(|path| production(path).contains("auto_end_at<=now()"))
        .map(|path| path.display().to_string())
        .collect();
    assert!(
        outside.is_empty(),
        "the auto-end rule belongs in record::runs (ended_at!, has_ended!): {outside:?}"
    );
}

#[test]
fn route_sql_budget() {
    let routes = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/routes");
    let mut counts = std::collections::BTreeMap::new();
    for path in production_files(&routes) {
        let relative = path.strip_prefix(&routes).unwrap().to_str().unwrap();
        let actual = production(&path).matches("sqlx::query").count();
        counts.insert(relative.to_owned(), actual);
    }

    let mut violations = Vec::new();
    for (path, actual) in &counts {
        let cap = ROUTE_SQL
            .iter()
            .find(|(route, _)| *route == path)
            .map_or(0, |(_, cap)| *cap);
        if *actual > cap {
            violations.push(format!(
                "{path} uses {actual} SQL calls (limit {cap}); move SQL below the route"
            ));
        }
    }
    for &(path, cap) in ROUTE_SQL {
        let actual = counts.get(path).copied().unwrap_or_default();
        if actual < cap {
            let change = if actual == 0 {
                "remove the ROUTE_SQL entry".to_owned()
            } else {
                format!("lower its ROUTE_SQL limit to {actual}")
            };
            violations.push(format!(
                "{path} now uses {actual} SQL calls (limit {cap}); {change}"
            ));
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn only_application_entry_points_reference_wiring() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for path in production_files(&src) {
        if path == src.join("lib.rs") || path == src.join("main.rs") {
            continue;
        }
        assert!(
            !production(&path).contains("crate::wiring"),
            "{} must not reference crate::wiring",
            path.display()
        );
    }
}

fn assert_insert_owner(table: &str, owner: &str) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let insert = format!("INSERTINTO{table}");
    let writers: Vec<_> = production_files(&src)
        .into_iter()
        .filter(|file| production(file).contains(&insert))
        .collect();
    assert_eq!(writers, [src.join(owner)]);
}

#[test]
fn teacher_decisions_are_written_only_by_decisions() {
    assert_insert_owner("teacher_decisions", "ai/decisions.rs");
}

#[test]
fn usage_logs_are_written_only_by_audit() {
    assert_insert_owner("usage_logs", "audit.rs");
}

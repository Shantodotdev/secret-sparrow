//! `ssp import --find`: env files in every worktree of a repository, with their conflicts. Values
//! are compared in memory and never printed.

use super::{env_file, init::default_id};
use crate::{
    output::{Failure, clip, escape, note, say},
    project::{self, git, shown},
    run,
};
use ssp_core::{SecretText, model::env::check_key_name, model::env::check_stage};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const MAX_DEPTH: usize = 6;
const MAX_ENTRIES: usize = 100_000;
const MAX_FILES: usize = 500;
/// Folders that hold other people's code or build output.
const SKIPPED: [&str; 8] =
    [".git", "node_modules", "target", "vendor", "dist", "build", ".venv", ".next"];

/// One env file that was found.
struct Found {
    path: PathBuf,
    stage: String,
    /// Set when the import command has to name the project.
    needs_project: Option<String>,
    values: BTreeMap<String, SecretText>,
}

pub fn find(folder: Option<PathBuf>) -> Result<u8, Failure> {
    run::harden().map_err(|error| Failure::new(escape(&error.to_string())))?;
    let start = folder.unwrap_or_else(|| ".".into());
    let start = fs::canonicalize(&start)
        .map_err(|_| Failure::new(format!("{} was not found", shown(&start))))?;

    let mut paths = BTreeSet::new();
    let mut budget = MAX_ENTRIES;
    for tree in worktrees(&start) {
        walk(&tree, 0, &mut budget, &mut paths);
    }
    if budget == 0 || paths.len() >= MAX_FILES {
        note("ssp: the search stopped early, because there is too much to look through");
    }

    let mut projects: BTreeMap<String, Vec<Found>> = BTreeMap::new();
    for path in paths {
        match examine(path) {
            Ok((project, found)) => projects.entry(project).or_default().push(found),
            Err(failure) => note(&format!("ssp: skipped: {}", failure.message)),
        }
    }
    if projects.is_empty() {
        say("No env files were found.");
    }
    projects.iter().for_each(|(project, files)| report(project, files));

    Ok(0)
}

/// The folders of every worktree, or only the start folder outside a repository.
fn worktrees(start: &Path) -> Vec<PathBuf> {
    let listed = git(start, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let trees: Vec<PathBuf> = listed
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .filter_map(|path| fs::canonicalize(path).ok())
        .collect();

    if trees.is_empty() { vec![start.to_owned()] } else { trees }
}

fn walk(folder: &Path, depth: usize, budget: &mut usize, found: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if *budget == 0 || found.len() >= MAX_FILES {
            return;
        }
        *budget -= 1;

        let name = entry.file_name();
        let name = name.to_string_lossy();
        // The type of the entry itself, so a symlinked folder is not followed.
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if depth < MAX_DEPTH && !SKIPPED.contains(&name.as_ref()) {
                walk(&entry.path(), depth + 1, budget, found);
            }
        } else if kind.is_file() && is_env_file(&name) {
            found.insert(entry.path());
        }
    }
}

fn is_env_file(name: &str) -> bool {
    let example = [".example", ".sample", ".template"].iter().any(|end| name.ends_with(end));

    (name == ".env" || name.starts_with(".env.")) && !example
}

/// The stage a file name suggests.
fn stage_of(name: &str) -> String {
    let middle = name.strip_prefix(".env").unwrap_or_default().trim_start_matches('.');
    let first = middle.split('.').next().unwrap_or_default().to_ascii_lowercase();
    match first.as_str() {
        "" | "local" | "development" => "dev".to_owned(),
        "production" => "prod".to_owned(),
        _ if check_stage(&first).is_ok() => first,
        _ => "dev".to_owned(),
    }
}

fn examine(path: PathBuf) -> Result<(String, Found), Failure> {
    let place = project::locate(path.parent().unwrap_or(&path))?;
    let (project, needs_project) = match (&place.file, place.origin()) {
        (Some(file), _) => (file.project.clone(), None),
        (None, Some(origin)) => (default_id(&place).unwrap_or(origin), None),
        (None, None) => {
            let id = default_id(&place).unwrap_or_else(|| "my-project".to_owned());
            (id.clone(), Some(id))
        }
    };

    let parsed = env_file::read(&path)?;
    let values =
        parsed.values.into_iter().filter(|(name, _)| check_key_name(name).is_ok()).collect();
    let stage = stage_of(&path.file_name().unwrap_or_default().to_string_lossy());

    Ok((project, Found { path, stage, needs_project, values }))
}

fn report(project: &str, files: &[Found]) {
    say(&format!("Project {}", clip(project, 80)));
    for file in files {
        let names: Vec<&str> = file.values.keys().map(String::as_str).collect();
        say(&format!("  {} (stage {})", shown(&file.path), file.stage));
        say(&format!("    {}", clip(&names.join(", "), 2_000)));
    }

    // Every value of a key in a stage, to say whether the files agree.
    let mut keys: BTreeMap<(&str, &str), Vec<&SecretText>> = BTreeMap::new();
    for file in files {
        for (name, value) in &file.values {
            keys.entry((&file.stage, name)).or_default().push(value);
        }
    }
    let shared: Vec<_> = keys.iter().filter(|(_, values)| values.len() > 1).collect();
    if !shared.is_empty() {
        say("  In more than one file:");
        for ((stage, name), values) in &shared {
            let same = values.windows(2).all(|pair| pair.first() == pair.last());
            let result = if same { "same" } else { "different" };
            say(&format!("    {name} ({stage}): {result}"));
        }
        say("  Where values differ, the file imported last wins. Each import needs your approval.");
    }

    say("  Import with:");
    for file in files {
        let project =
            file.needs_project.as_ref().map_or_else(String::new, |id| format!(" --project {id}"));
        say(&format!("    ssp import {} --stage {}{project}", quoted(&file.path), file.stage));
    }
}

/// A path as one word of a shell command.
fn quoted(path: &Path) -> String {
    let text = shown(path);
    let plain = text.bytes().all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c));

    if plain { text } else { format!("'{}'", text.replace('\'', r"'\''")) }
}

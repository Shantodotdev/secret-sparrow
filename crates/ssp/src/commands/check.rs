//! `ssp check`: compares `.ssp.toml` with the vault.

use super::{here, list};
use crate::{
    agent,
    output::{self, Failure, escape, say},
};
use serde::Serialize;
use std::collections::BTreeSet;

/// Shorter values are not masked in a program's output.
const MASKED_FROM: u32 = 6;

#[derive(Serialize)]
struct Stage {
    stage: String,
    missing: Vec<String>,
    extra: Vec<String>,
    short: Vec<String>,
}

#[derive(Serialize)]
struct Report {
    project: String,
    ok: bool,
    stages: Vec<Stage>,
}

pub fn check(json: bool) -> Result<u8, Failure> {
    let place = here()?;
    let project = place.reference()?;
    let file = place
        .file
        .ok_or_else(|| Failure::new("there is no .ssp.toml here. Run `ssp init` to add one."))?;

    let listing = agent::block_on(async {
        let mut client = agent::connect().await?;
        list(&mut client, Some(project), None).await
    })?;
    let keys: Vec<_> = listing.iter().flat_map(|project| &project.keys).collect();

    let names: BTreeSet<&String> =
        file.stages.keys().chain(keys.iter().map(|key| &key.stage)).collect();
    let stages: Vec<Stage> = names
        .into_iter()
        .map(|stage| {
            let empty = BTreeSet::new();
            let listed = file.stages.get(stage).unwrap_or(&empty);
            let stored = keys.iter().filter(|key| &key.stage == stage);
            let present: BTreeSet<&str> = stored.clone().map(|key| key.name.as_str()).collect();
            Stage {
                stage: stage.clone(),
                missing: listed
                    .iter()
                    .filter(|name| !present.contains(name.as_str()))
                    .cloned()
                    .collect(),
                extra: present
                    .iter()
                    .filter(|name| !listed.contains(**name))
                    .map(|name| (*name).to_owned())
                    .collect(),
                short: stored
                    .filter(|key| key.length < MASKED_FROM)
                    .map(|key| key.name.clone())
                    .collect(),
            }
        })
        .collect();
    let report =
        Report { project: file.project, ok: stages.iter().all(|s| s.missing.is_empty()), stages };

    if json {
        output::json(&report)?;
    } else {
        print(&report);
    }

    Ok(u8::from(!report.ok))
}

fn print(report: &Report) {
    for stage in &report.stages {
        let lines = [
            ("missing in the vault", &stage.missing),
            ("not in .ssp.toml", &stage.extra),
            ("shorter than 6 characters, so never masked", &stage.short),
        ];
        if lines.iter().all(|(_, names)| names.is_empty()) {
            continue;
        }
        say(&format!("Stage {}", escape(&stage.stage)));
        for (what, names) in lines.iter().filter(|(_, names)| !names.is_empty()) {
            say(&format!("  {what}: {}", escape(&names.join(", "))));
        }
    }
    if report.ok {
        say("Every key that .ssp.toml lists is in the vault.");
    }
}

//! `ssp projects`.

use super::list;
use crate::{
    agent,
    output::{self, Failure, clip, escape},
};
use serde::Serialize;

#[derive(Serialize)]
struct Project {
    id: String,
    name: String,
    stages: Vec<Stage>,
}

#[derive(Serialize)]
struct Stage {
    name: String,
    protected: bool,
    keys: usize,
}

pub fn projects(json: bool) -> Result<u8, Failure> {
    let listing = agent::block_on(async {
        let mut client = agent::connect().await?;
        list(&mut client, None, None).await
    })?;
    let projects: Vec<Project> = listing
        .into_iter()
        .map(|project| Project {
            stages: project
                .stages
                .iter()
                .map(|stage| Stage {
                    name: stage.name.clone(),
                    protected: stage.protected,
                    keys: project.keys.iter().filter(|key| key.stage == stage.name).count(),
                })
                .collect(),
            id: project.id,
            name: project.name,
        })
        .collect();

    if json {
        output::json(&projects)?;
        return Ok(0);
    }
    let rows: Vec<Vec<String>> = projects
        .iter()
        .map(|project| {
            let stages: Vec<String> = project
                .stages
                .iter()
                .map(|stage| {
                    let mark = if stage.protected { ", protected" } else { "" };
                    format!("{} ({} keys{mark})", escape(&stage.name), stage.keys)
                })
                .collect();
            vec![escape(&project.id), clip(&project.name, 80), stages.join(", ")]
        })
        .collect();
    output::table(&["PROJECT", "NAME", "STAGES"], &rows);

    Ok(0)
}

//! `ssp ls`.

use super::{here, list};
use crate::{
    agent,
    output::{self, Failure, clip, date, escape},
};
use serde::Serialize;
use ssp_core::model::env::check_stage;

#[derive(Serialize)]
struct Row {
    project: String,
    stage: String,
    name: String,
    prefix: Option<String>,
    length: u32,
    fingerprint: Option<String>,
    rotated_at: i64,
}

pub fn ls(stage: Option<String>, all: bool, json: bool) -> Result<u8, Failure> {
    stage.as_deref().map_or(Ok(()), check_stage)?;
    let project = if all { None } else { Some(here()?.reference()?) };

    let listing = agent::block_on(async {
        let mut client = agent::connect().await?;
        list(&mut client, project, stage.clone()).await
    })?;
    let rows: Vec<Row> = listing
        .iter()
        .flat_map(|project| project.keys.iter().map(move |key| (project, key)))
        .filter(|(_, key)| stage.as_ref().is_none_or(|stage| &key.stage == stage))
        .map(|(project, key)| Row {
            project: project.id.clone(),
            stage: key.stage.clone(),
            name: key.name.clone(),
            prefix: key.prefix.clone(),
            length: key.length,
            fingerprint: key.fingerprint.clone(),
            rotated_at: key.rotated_at,
        })
        .collect();

    if json {
        output::json(&rows)?;
    } else if rows.is_empty() {
        output::note("No keys yet. Add them in the app or with `ssp import`.");
    } else {
        print(&rows, all);
    }

    Ok(0)
}

fn print(rows: &[Row], all: bool) {
    let mut headers = vec!["KEY", "STAGE", "PREFIX", "LENGTH", "FINGERPRINT", "ROTATED"];
    if all {
        headers.insert(0, "PROJECT");
    }
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            let mut cells = vec![
                escape(&row.name),
                escape(&row.stage),
                // A public prefix is a few characters. Anything longer is not one.
                row.prefix.as_deref().map_or_else(|| "-".to_owned(), |prefix| clip(prefix, 16)),
                row.length.to_string(),
                row.fingerprint.as_deref().map_or_else(|| "-".to_owned(), |print| clip(print, 16)),
                date(row.rotated_at),
            ];
            if all {
                cells.insert(0, escape(&row.project));
            }
            cells
        })
        .collect();

    output::table(&headers, &cells);
}

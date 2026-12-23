//! `ssp diff`: compares two stages by fingerprint.

use super::{here, list};
use crate::{
    agent,
    output::{self, Failure, escape},
};
use serde::Serialize;
use ssp_core::model::env::check_stage;
use ssp_proto::types::MaskedKey;
use std::collections::BTreeSet;

#[derive(Serialize)]
struct Row {
    name: String,
    result: String,
}

pub fn diff(first: &str, second: &str, json: bool) -> Result<u8, Failure> {
    check_stage(first)?;
    check_stage(second)?;
    let project = here()?.reference()?;

    let listing = agent::block_on(async {
        let mut client = agent::connect().await?;
        list(&mut client, Some(project), None).await
    })?;
    let project =
        listing.first().ok_or_else(|| Failure::new("this project is not in the vault yet"))?;
    for stage in [first, second] {
        if !project.stages.iter().any(|known| known.name == stage) {
            return Err(Failure::new(format!("the project has no stage {stage}")));
        }
    }

    let find = |stage: &str, name: &str| {
        project.keys.iter().find(|key| key.stage == stage && key.name == name)
    };
    let names: BTreeSet<&str> = project
        .keys
        .iter()
        .filter(|key| key.stage == first || key.stage == second)
        .map(|key| key.name.as_str())
        .collect();
    let rows: Vec<Row> = names
        .into_iter()
        .map(|name| Row {
            name: name.to_owned(),
            result: match (find(first, name), find(second, name)) {
                (Some(a), Some(b)) => compare(a, b).to_owned(),
                (Some(_), None) => format!("only in {first}"),
                _ => format!("only in {second}"),
            },
        })
        .collect();

    if json {
        output::json(&rows)?;
    } else {
        let cells: Vec<_> =
            rows.iter().map(|row| vec![escape(&row.name), row.result.clone()]).collect();
        output::table(&["KEY", "RESULT"], &cells);
    }

    Ok(0)
}

fn compare(a: &MaskedKey, b: &MaskedKey) -> &'static str {
    match (&a.fingerprint, &b.fingerprint) {
        (Some(a), Some(b)) if a == b => "same",
        (Some(_), Some(_)) => "different",
        _ => "unknown (short value)",
    }
}

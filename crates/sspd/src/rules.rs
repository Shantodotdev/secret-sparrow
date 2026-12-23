//! Which saved and 8 hour rules allow a run.

use crate::{
    activity::{NewActivity, RunDetail},
    agent::{Agent, Catalog, State, error},
};
use ssp_core::{Id, format::Namespace, model::Rule};
use ssp_proto::{ErrorCode, ProtoError, types::*};
use std::collections::BTreeSet;

/// How long an "8 hours" decision lasts.
pub(crate) const SHORT_RULE_MS: i64 = 8 * 3_600_000;

/// A rule that lives only in memory, until it ends or the vault locks.
pub(crate) struct ShortRule {
    pub id: Id,
    pub rule: Rule,
    /// On the boot clock.
    pub ends_at: i64,
}

/// What a run asks for, as far as rules care.
pub(crate) struct Question<'a> {
    pub project: &'a str,
    pub stage: &'a str,
    pub root: &'a str,
    pub command: &'a [String],
    pub keys: &'a BTreeSet<String>,
    pub unmasked: bool,
}

impl Question<'_> {
    /// Whether the rule is about this command in this place, whatever it may get.
    fn same_command(&self, rule: &Rule) -> bool {
        rule.project == self.project
            && rule.stage == self.stage
            && rule.root == self.root
            && rule.command.covers(self.command)
    }

    fn allowed_by(&self, rule: &Rule) -> bool {
        self.same_command(rule)
            && self.keys.is_subset(&rule.keys)
            && (!self.unmasked || rule.unmasked)
    }
}

/// The rule that allows the run. The caller has checked that the stage is not protected.
pub(crate) fn matching(
    catalog: &Catalog,
    short: &[ShortRule],
    question: &Question<'_>,
) -> Option<Id> {
    all(catalog, short).find(|(_, rule)| question.allowed_by(rule)).map(|(id, _)| id)
}

/// The wanted keys that no rule for this command has, when there is such a rule.
pub(crate) fn new_keys(
    catalog: &Catalog,
    short: &[ShortRule],
    question: &Question<'_>,
) -> BTreeSet<String> {
    let known: Vec<&Rule> = all(catalog, short)
        .map(|(_, rule)| rule)
        .filter(|rule| question.same_command(rule))
        .collect();
    if known.is_empty() {
        return BTreeSet::new();
    }

    question
        .keys
        .iter()
        .filter(|key| !known.iter().any(|rule| rule.keys.contains(*key)))
        .cloned()
        .collect()
}

fn all<'a>(catalog: &'a Catalog, short: &'a [ShortRule]) -> impl Iterator<Item = (Id, &'a Rule)> {
    let saved = catalog.rules.iter().map(|(id, rule)| (*id, rule));
    saved.chain(short.iter().map(|short| (short.id, &short.rule)))
}

impl Agent {
    pub(crate) fn rules(&self, state: &State) -> Result<Vec<RuleInfo>, ProtoError> {
        let catalog = Catalog::read(state.open()?)?;
        let info = |id: Id, rule: &Rule, expires_at: Option<i64>| RuleInfo {
            id,
            project: rule.project.clone(),
            project_name: catalog
                .project(&rule.project)
                .map_or_else(|| rule.project.clone(), |project| project.name.clone()),
            stage: rule.stage.clone(),
            command: rule.command.clone(),
            root: rule.root.clone(),
            keys: rule.keys.clone(),
            unmasked: rule.unmasked,
            created_at: rule.created_at,
            expires_at,
            last_used_at: state.activity.as_ref().and_then(|log| log.last_used(id)),
        };

        let saved = catalog.rules.iter().map(|(id, rule)| info(*id, rule, None));
        let short = state
            .short_rules
            .iter()
            .map(|short| info(short.id, &short.rule, Some(self.clock.to_wall(short.ends_at))));
        let mut rules: Vec<RuleInfo> = saved.chain(short).collect();
        rules.sort_by_key(|rule| std::cmp::Reverse(rule.created_at));

        Ok(rules)
    }

    /// Deletes a saved or 8 hour rule. An id of anything else is not found.
    pub(crate) fn revoke_rule(&self, state: &mut State, id: Id) -> Result<(), ProtoError> {
        let rule = if let Some(at) = state.short_rules.iter().position(|short| short.id == id) {
            state.short_rules.remove(at).rule
        } else {
            let rule = Catalog::read(state.open()?)?
                .rules
                .into_iter()
                .find_map(|(found, rule)| (found == id).then_some(rule))
                .ok_or_else(|| error(ErrorCode::NotFound, "there is no such rule"))?;
            state
                .open_mut()?
                .change(|draft| draft.vault.remove(Namespace::Env, id).map_err(ProtoError::from))?;
            rule
        };

        let entry = NewActivity {
            project: Some(rule.project),
            stage: Some(rule.stage),
            keys: rule.keys,
            ..NewActivity::new(ActivityEvent::RuleRevoked)
        };
        self.record(state, entry, RunDetail::default());

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssp_core::model::CommandScope;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn names(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    #[test]
    fn a_rule_covers_only_its_project_stage_folder_command_keys_and_masking() {
        let rule = Rule {
            project: "demo".into(),
            stage: "dev".into(),
            command: CommandScope::of(&words("/bin/bun dev")),
            root: "/home/demo/app".into(),
            keys: names(&["A", "B"]),
            unmasked: false,
            created_at: 0,
        };
        let command = words("/bin/bun dev --port 1");
        let keys = names(&["A"]);
        let allowed = Question {
            project: "demo",
            stage: "dev",
            root: "/home/demo/app",
            command: &command,
            keys: &keys,
            unmasked: false,
        };
        assert!(allowed.allowed_by(&rule));

        let (other_command, more) = (words("/bin/bun build"), names(&["A", "C"]));
        for question in [
            Question { project: "other", ..allowed },
            Question { stage: "staging", ..allowed },
            Question { root: "/home/demo/copy", ..allowed },
            Question { command: &other_command, ..allowed },
            Question { keys: &more, ..allowed },
            Question { unmasked: true, ..allowed },
        ] {
            assert!(!question.allowed_by(&rule));
        }
    }
}

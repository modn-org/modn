//! Deterministic evaluation of installer steps, groups and conditions.

use super::config::{
    Condition, Config, FileItem, GroupKind, Plugin, PluginType, Step, TypeDescriptor,
};
use super::{Choice, Selections};
use anyhow::{bail, Result};
use std::collections::{BTreeMap, BTreeSet};

type Flags = BTreeMap<String, String>;

/// The install items in evaluation order, with the choice made in each group.
pub(super) struct Evaluation {
    pub(super) choices: Vec<Choice>,
    pub(super) items: Vec<FileItem>,
}

pub(super) fn evaluate(config: &Config, selections: &Selections) -> Result<Evaluation> {
    let mut flags = Flags::new();
    if let Some(condition) = &config.module_dependencies {
        if !holds(condition, &flags)? {
            bail!("the FOMOD installer's module dependencies are not met");
        }
    }
    let mut items = config.required.clone();
    let mut choices = Vec::new();
    let mut used: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut seen_steps = BTreeSet::new();
    for step in &config.steps {
        if !seen_steps.insert(step.name.as_str()) {
            bail!(
                "the FOMOD installer has more than one step named {:?}",
                step.name
            );
        }
        let visible = match &step.visible {
            Some(condition) => holds(condition, &flags)?,
            None => true,
        };
        if !visible {
            if selections.steps.contains_key(&step.name) {
                bail!(
                    "the FOMOD step {:?} is hidden by earlier choices",
                    step.name
                );
            }
            continue;
        }
        let mut step_flags = Vec::new();
        for (group, chosen) in choose_step(step, selections, &flags, &mut used)? {
            for (index, plugin) in group.plugins.iter().enumerate() {
                let kind = plugin_type(plugin, &flags)?;
                if chosen.contains(&index) {
                    step_flags.extend(plugin.flags.iter().cloned());
                    items.extend(plugin.files.iter().cloned());
                } else {
                    items.extend(
                        plugin
                            .files
                            .iter()
                            .filter(|item| {
                                item.always_install
                                    || (item.install_if_usable && kind != PluginType::NotUsable)
                            })
                            .cloned(),
                    );
                }
            }
            choices.push(Choice {
                step: step.name.clone(),
                group: group.name.clone(),
                plugins: chosen
                    .iter()
                    .map(|index| group.plugins[*index].name.clone())
                    .collect(),
            });
        }
        flags.extend(step_flags);
    }
    for (step, groups) in &selections.steps {
        for group in groups.keys() {
            if !used.contains(&(step.as_str(), group.as_str())) {
                bail!("the FOMOD installer has no visible group {group:?} in step {step:?}");
            }
        }
    }
    for (condition, files) in &config.conditional {
        if holds(condition, &flags)? {
            items.extend(files.iter().cloned());
        }
    }
    Ok(Evaluation { choices, items })
}

fn choose_step<'a>(
    step: &'a Step,
    selections: &'a Selections,
    flags: &Flags,
    used: &mut BTreeSet<(&'a str, &'a str)>,
) -> Result<Vec<(&'a super::config::Group, Vec<usize>)>> {
    let requested = selections.steps.get(&step.name);
    let mut chosen = Vec::new();
    let mut seen_groups = BTreeSet::new();
    for group in &step.groups {
        let explicit = requested.and_then(|groups| groups.get(&group.name));
        if !seen_groups.insert(group.name.as_str()) {
            bail!(
                "the FOMOD step {:?} has more than one group named {:?}",
                step.name,
                group.name
            );
        }
        let kinds = group
            .plugins
            .iter()
            .map(|plugin| plugin_type(plugin, flags))
            .collect::<Result<Vec<_>>>()?;
        let picked = match explicit {
            Some(names) => {
                used.insert((step.name.as_str(), group.name.as_str()));
                explicit_choice(&step.name, group, &kinds, names)?
            }
            None => default_choice(group.kind, &kinds),
        };
        check_cardinality(&step.name, &group.name, group.kind, &kinds, &picked)?;
        chosen.push((group, picked));
    }
    Ok(chosen)
}

/// Required and recommended plugins, or the first usable one when the group
/// needs at least one; `SelectAll` takes every usable plugin.
fn default_choice(kind: GroupKind, kinds: &[PluginType]) -> Vec<usize> {
    let usable = |index: &usize| kinds[*index] != PluginType::NotUsable;
    if kind == GroupKind::All {
        return (0..kinds.len()).filter(usable).collect();
    }
    let mut picked: Vec<usize> = (0..kinds.len())
        .filter(|index| {
            matches!(
                kinds[*index],
                PluginType::Required | PluginType::Recommended
            )
        })
        .collect();
    if matches!(kind, GroupKind::ExactlyOne | GroupKind::AtMostOne) {
        let required: Vec<usize> = picked
            .iter()
            .copied()
            .filter(|index| kinds[*index] == PluginType::Required)
            .collect();
        if !required.is_empty() {
            picked = required;
        }
        picked.truncate(1);
    }
    if picked.is_empty() && matches!(kind, GroupKind::ExactlyOne | GroupKind::AtLeastOne) {
        picked.extend((0..kinds.len()).find(usable));
    }
    picked
}

fn explicit_choice(
    step: &str,
    group: &super::config::Group,
    kinds: &[PluginType],
    names: &[String],
) -> Result<Vec<usize>> {
    let mut picked = BTreeSet::new();
    for name in names {
        let mut matches = group
            .plugins
            .iter()
            .enumerate()
            .filter(|(_, plugin)| &plugin.name == name)
            .map(|(index, _)| index);
        let Some(index) = matches.next() else {
            bail!(
                "the FOMOD group {:?} in step {step:?} has no option {name:?}",
                group.name
            );
        };
        if matches.next().is_some() {
            bail!(
                "the FOMOD group {:?} in step {step:?} has more than one option {name:?}",
                group.name
            );
        }
        if kinds[index] == PluginType::NotUsable {
            bail!("the FOMOD option {name:?} in step {step:?} is not usable");
        }
        if !picked.insert(index) {
            bail!("the FOMOD option {name:?} in step {step:?} is selected twice");
        }
    }
    for (index, kind) in kinds.iter().enumerate() {
        if *kind == PluginType::Required && !picked.contains(&index) {
            bail!(
                "the FOMOD option {:?} in step {step:?} is required",
                group.plugins[index].name
            );
        }
    }
    Ok(picked.into_iter().collect())
}

fn check_cardinality(
    step: &str,
    group: &str,
    kind: GroupKind,
    kinds: &[PluginType],
    picked: &[usize],
) -> Result<()> {
    let usable = kinds
        .iter()
        .filter(|kind| **kind != PluginType::NotUsable)
        .count();
    let valid = match kind {
        GroupKind::ExactlyOne => picked.len() == 1,
        GroupKind::AtMostOne => picked.len() <= 1,
        GroupKind::AtLeastOne => !picked.is_empty(),
        GroupKind::All => picked.len() == usable,
        GroupKind::Any => true,
    };
    if !valid {
        let rule = match kind {
            GroupKind::ExactlyOne => "exactly one option",
            GroupKind::AtMostOne => "at most one option",
            GroupKind::AtLeastOne => "at least one option",
            GroupKind::All => "every usable option",
            GroupKind::Any => "any options",
        };
        bail!(
            "the FOMOD group {group:?} in step {step:?} needs {rule}, but {} are selected",
            picked.len()
        );
    }
    Ok(())
}

fn plugin_type(plugin: &Plugin, flags: &Flags) -> Result<PluginType> {
    match &plugin.kind {
        TypeDescriptor::Fixed(kind) => Ok(*kind),
        TypeDescriptor::Dependent { default, patterns } => {
            for (condition, kind) in patterns {
                if holds(condition, flags)? {
                    return Ok(*kind);
                }
            }
            Ok(*default)
        }
    }
}

/// Whether `condition` holds. Every part is evaluated, so an unsupported
/// dependency is refused even when another part already decides the result.
/// The FOMOD XML spec compares an unset flag as the empty string.
fn holds(condition: &Condition, flags: &Flags) -> Result<bool> {
    match condition {
        Condition::Flag { name, value } => Ok(flags.get(name).map_or("", String::as_str) == value),
        Condition::All(parts) => {
            let mut all = true;
            for part in parts {
                all &= holds(part, flags)?;
            }
            Ok(all)
        }
        Condition::Any(parts) => {
            let mut any = false;
            for part in parts {
                any |= holds(part, flags)?;
            }
            Ok(any)
        }
        Condition::Unsupported(kind) => {
            bail!("the FOMOD installer uses an unsupported condition: {kind}")
        }
    }
}

//! A read-only description of a FOMOD installer for an option wizard.
//!
//! The schema lists steps, groups and options in installer order, with the
//! conditions that hide steps or change option types. A client renders it,
//! collects a [`Selections`](super::Selections) value and checks it with an
//! install dry run; the schema itself never selects or installs anything.

use super::config::{Condition, Config, GroupKind, PluginType, TypeDescriptor};
use super::Choice;
use serde::Serialize;

/// The steps of one installer and the choices its defaults make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct InstallerSchema {
    /// The installer config entry in the archive.
    pub installer: String,
    /// The steps in evaluation order.
    pub steps: Vec<StepSchema>,
    /// The choices that bare `--fomod` makes, when the defaults are valid.
    pub defaults: Option<Vec<Choice>>,
    /// Why the defaults cannot install, such as an unsupported condition.
    pub defaults_error: Option<String>,
}

/// One installer step.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct StepSchema {
    pub name: String,
    /// The condition that shows the step; `None` means always visible.
    pub visible: Option<ConditionSchema>,
    pub groups: Vec<GroupSchema>,
}

/// One option group and its selection rule.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct GroupSchema {
    pub name: String,
    /// `exactly_one`, `at_most_one`, `at_least_one`, `all` or `any`.
    pub rule: &'static str,
    pub options: Vec<OptionSchema>,
}

/// One option of a group.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct OptionSchema {
    pub name: String,
    /// The option type when no pattern matches the current flags.
    pub default_type: &'static str,
    /// Flag conditions that change the type, first match wins.
    pub type_patterns: Vec<TypePattern>,
    /// The flags that choosing the option sets.
    pub flags: Vec<FlagValue>,
    /// The number of file and folder items the option installs.
    pub files: usize,
}

/// A conditional option type.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct TypePattern {
    pub condition: ConditionSchema,
    #[serde(rename = "type")]
    pub kind: &'static str,
}

/// A flag name and value.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct FlagValue {
    pub name: String,
    pub value: String,
}

/// A condition over installer flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ConditionSchema {
    /// The flag holds the value; an empty value means the flag is unset.
    Flag(FlagValue),
    /// Every condition holds.
    All(Vec<ConditionSchema>),
    /// At least one condition holds.
    Any(Vec<ConditionSchema>),
    /// A dependency kind Modn refuses, such as `fileDependency`.
    Unsupported(String),
}

pub(super) fn describe(config: &Config) -> Vec<StepSchema> {
    config
        .steps
        .iter()
        .map(|step| StepSchema {
            name: step.name.clone(),
            visible: step.visible.as_ref().map(condition),
            groups: step
                .groups
                .iter()
                .map(|group| GroupSchema {
                    name: group.name.clone(),
                    rule: rule(group.kind),
                    options: group
                        .plugins
                        .iter()
                        .map(|plugin| {
                            let (default, patterns) = match &plugin.kind {
                                TypeDescriptor::Fixed(kind) => (*kind, &[][..]),
                                TypeDescriptor::Dependent { default, patterns } => {
                                    (*default, patterns.as_slice())
                                }
                            };
                            OptionSchema {
                                name: plugin.name.clone(),
                                default_type: plugin_type(default),
                                type_patterns: patterns
                                    .iter()
                                    .map(|(when, kind)| TypePattern {
                                        condition: condition(when),
                                        kind: plugin_type(*kind),
                                    })
                                    .collect(),
                                flags: plugin
                                    .flags
                                    .iter()
                                    .map(|(name, value)| FlagValue {
                                        name: name.clone(),
                                        value: value.clone(),
                                    })
                                    .collect(),
                                files: plugin.files.len(),
                            }
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect()
}

fn condition(condition: &Condition) -> ConditionSchema {
    match condition {
        Condition::Flag { name, value } => ConditionSchema::Flag(FlagValue {
            name: name.clone(),
            value: value.clone(),
        }),
        Condition::All(all) => ConditionSchema::All(all.iter().map(self::condition).collect()),
        Condition::Any(any) => ConditionSchema::Any(any.iter().map(self::condition).collect()),
        Condition::Unsupported(kind) => ConditionSchema::Unsupported(kind.clone()),
    }
}

fn rule(kind: GroupKind) -> &'static str {
    match kind {
        GroupKind::ExactlyOne => "exactly_one",
        GroupKind::AtMostOne => "at_most_one",
        GroupKind::AtLeastOne => "at_least_one",
        GroupKind::All => "all",
        GroupKind::Any => "any",
    }
}

fn plugin_type(kind: PluginType) -> &'static str {
    match kind {
        PluginType::Required => "required",
        PluginType::Recommended => "recommended",
        PluginType::Optional => "optional",
        PluginType::CouldBeUsable => "could_be_usable",
        PluginType::NotUsable => "not_usable",
    }
}

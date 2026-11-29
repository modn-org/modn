//! The FOMOD `ModuleConfig.xml` model that Modn evaluates.

use super::xml::Element;
use anyhow::{bail, Context, Result};

/// A `file` or `folder` element of an install list.
#[derive(Debug, Clone)]
pub(super) struct FileItem {
    pub(super) source: String,
    pub(super) destination: Option<String>,
    pub(super) folder: bool,
    pub(super) priority: i64,
    pub(super) always_install: bool,
    pub(super) install_if_usable: bool,
}

/// A condition over installer flags.
#[derive(Debug, Clone)]
pub(super) enum Condition {
    Flag {
        name: String,
        value: String,
    },
    All(Vec<Condition>),
    Any(Vec<Condition>),
    /// A dependency kind Modn cannot evaluate, such as `fileDependency`.
    Unsupported(String),
}

/// How a plugin may be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PluginType {
    Required,
    Recommended,
    Optional,
    CouldBeUsable,
    NotUsable,
}

#[derive(Debug, Clone)]
pub(super) enum TypeDescriptor {
    Fixed(PluginType),
    Dependent {
        default: PluginType,
        patterns: Vec<(Condition, PluginType)>,
    },
}

#[derive(Debug, Clone)]
pub(super) struct Plugin {
    pub(super) name: String,
    pub(super) files: Vec<FileItem>,
    pub(super) flags: Vec<(String, String)>,
    pub(super) kind: TypeDescriptor,
}

/// The cardinality rule of an option group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GroupKind {
    ExactlyOne,
    AtMostOne,
    AtLeastOne,
    All,
    Any,
}

#[derive(Debug, Clone)]
pub(super) struct Group {
    pub(super) name: String,
    pub(super) kind: GroupKind,
    pub(super) plugins: Vec<Plugin>,
}

#[derive(Debug, Clone)]
pub(super) struct Step {
    pub(super) name: String,
    pub(super) visible: Option<Condition>,
    pub(super) groups: Vec<Group>,
}

/// A parsed installer, with steps, groups and plugins in their display order.
#[derive(Debug, Clone)]
pub(super) struct Config {
    pub(super) module_dependencies: Option<Condition>,
    pub(super) required: Vec<FileItem>,
    pub(super) steps: Vec<Step>,
    pub(super) conditional: Vec<(Condition, Vec<FileItem>)>,
}

pub(super) fn parse(root: &Element) -> Result<Config> {
    if !root.name.eq_ignore_ascii_case("config") {
        bail!("the FOMOD installer XML root must be <config>");
    }
    let module_dependencies = root
        .child("moduleDependencies")
        .map(dependencies)
        .transpose()?;
    let required = root
        .child("requiredInstallFiles")
        .map(file_list)
        .transpose()?
        .unwrap_or_default();
    let steps = match root.child("installSteps") {
        Some(list) => ordered(
            list,
            list.children_named("installStep")
                .map(step)
                .collect::<Result<_>>()?,
            |step: &Step| step.name.clone(),
        )?,
        None => Vec::new(),
    };
    let mut conditional = Vec::new();
    if let Some(installs) = root.child("conditionalFileInstalls") {
        for pattern in installs
            .child("patterns")
            .into_iter()
            .flat_map(|patterns| patterns.children_named("pattern"))
        {
            let condition = dependencies(
                pattern
                    .child("dependencies")
                    .context("a FOMOD conditional install has no dependencies")?,
            )?;
            let files = pattern
                .child("files")
                .map(file_list)
                .transpose()?
                .unwrap_or_default();
            conditional.push((condition, files));
        }
    }
    Ok(Config {
        module_dependencies,
        required,
        steps,
        conditional,
    })
}

/// Sort `items` by the `order` attribute of `list`; FOMOD's default is ascending.
fn ordered<T>(list: &Element, mut items: Vec<T>, name: impl Fn(&T) -> String) -> Result<Vec<T>> {
    match list.attribute("order").unwrap_or("Ascending") {
        "Explicit" => {}
        "Ascending" => items.sort_by_key(|item| name(item)),
        "Descending" => {
            items.sort_by_key(|item| name(item));
            items.reverse();
        }
        other => bail!("unknown FOMOD order: {other}"),
    }
    Ok(items)
}

fn required_name(element: &Element) -> Result<String> {
    Ok(element
        .attribute("name")
        .with_context(|| format!("a FOMOD <{}> has no name", element.name))?
        .to_owned())
}

fn step(element: &Element) -> Result<Step> {
    let visible = element.child("visible").map(dependencies).transpose()?;
    let groups = match element.child("optionalFileGroups") {
        Some(list) => ordered(
            list,
            list.children_named("group")
                .map(group)
                .collect::<Result<_>>()?,
            |group: &Group| group.name.clone(),
        )?,
        None => Vec::new(),
    };
    Ok(Step {
        name: required_name(element)?,
        visible,
        groups,
    })
}

fn group(element: &Element) -> Result<Group> {
    let kind = match element
        .attribute("type")
        .context("a FOMOD group has no type")?
    {
        "SelectExactlyOne" => GroupKind::ExactlyOne,
        "SelectAtMostOne" => GroupKind::AtMostOne,
        "SelectAtLeastOne" => GroupKind::AtLeastOne,
        "SelectAll" => GroupKind::All,
        "SelectAny" => GroupKind::Any,
        other => bail!("unknown FOMOD group type: {other}"),
    };
    let plugins = match element.child("plugins") {
        Some(list) => ordered(
            list,
            list.children_named("plugin")
                .map(plugin)
                .collect::<Result<_>>()?,
            |plugin: &Plugin| plugin.name.clone(),
        )?,
        None => Vec::new(),
    };
    Ok(Group {
        name: required_name(element)?,
        kind,
        plugins,
    })
}

fn plugin(element: &Element) -> Result<Plugin> {
    let files = element
        .child("files")
        .map(file_list)
        .transpose()?
        .unwrap_or_default();
    let flags = element
        .child("conditionFlags")
        .into_iter()
        .flat_map(|flags| flags.children_named("flag"))
        .map(|flag| Ok((required_name(flag)?, flag.text().to_owned())))
        .collect::<Result<_>>()?;
    let descriptor = element
        .child("typeDescriptor")
        .context("a FOMOD plugin has no typeDescriptor")?;
    let kind = if let Some(fixed) = descriptor.child("type") {
        TypeDescriptor::Fixed(plugin_type(fixed)?)
    } else {
        let dependent = descriptor
            .child("dependencyType")
            .context("a FOMOD typeDescriptor has no type")?;
        let default = plugin_type(
            dependent
                .child("defaultType")
                .context("a FOMOD dependencyType has no defaultType")?,
        )?;
        let mut patterns = Vec::new();
        for pattern in dependent
            .child("patterns")
            .into_iter()
            .flat_map(|patterns| patterns.children_named("pattern"))
        {
            let condition = dependencies(
                pattern
                    .child("dependencies")
                    .context("a FOMOD type pattern has no dependencies")?,
            )?;
            let kind = plugin_type(
                pattern
                    .child("type")
                    .context("a FOMOD type pattern has no type")?,
            )?;
            patterns.push((condition, kind));
        }
        TypeDescriptor::Dependent { default, patterns }
    };
    Ok(Plugin {
        name: required_name(element)?,
        files,
        flags,
        kind,
    })
}

fn plugin_type(element: &Element) -> Result<PluginType> {
    Ok(
        match element
            .attribute("name")
            .context("a FOMOD type has no name")?
        {
            "Required" => PluginType::Required,
            "Recommended" => PluginType::Recommended,
            "Optional" => PluginType::Optional,
            "CouldBeUsable" => PluginType::CouldBeUsable,
            "NotUsable" => PluginType::NotUsable,
            other => bail!("unknown FOMOD plugin type: {other}"),
        },
    )
}

fn dependencies(element: &Element) -> Result<Condition> {
    let mut parts = Vec::new();
    for child in &element.children {
        let name = child.name.as_str();
        if name.eq_ignore_ascii_case("flagDependency") {
            parts.push(Condition::Flag {
                name: child
                    .attribute("flag")
                    .context("a FOMOD flagDependency has no flag")?
                    .to_owned(),
                value: child.attribute("value").unwrap_or("").to_owned(),
            });
        } else if name.eq_ignore_ascii_case("dependencies") {
            parts.push(dependencies(child)?);
        } else {
            parts.push(Condition::Unsupported(name.to_owned()));
        }
    }
    match element.attribute("operator").unwrap_or("And") {
        "And" => Ok(Condition::All(parts)),
        "Or" => Ok(Condition::Any(parts)),
        other => bail!("unknown FOMOD dependency operator: {other}"),
    }
}

fn file_list(element: &Element) -> Result<Vec<FileItem>> {
    let mut items = Vec::new();
    for child in &element.children {
        let folder = if child.name.eq_ignore_ascii_case("folder") {
            true
        } else if child.name.eq_ignore_ascii_case("file") {
            false
        } else {
            bail!("unknown FOMOD install item: <{}>", child.name);
        };
        let priority = match child.attribute("priority") {
            Some(value) => value
                .trim()
                .parse()
                .with_context(|| format!("invalid FOMOD priority: {value}"))?,
            None => 0,
        };
        items.push(FileItem {
            source: child
                .attribute("source")
                .context("a FOMOD install item has no source")?
                .to_owned(),
            destination: child.attribute("destination").map(str::to_owned),
            folder,
            priority,
            always_install: flag(child.attribute("alwaysInstall")),
            install_if_usable: flag(child.attribute("installIfUsable")),
        });
    }
    Ok(items)
}

fn flag(value: Option<&str>) -> bool {
    value.is_some_and(|value| value == "true" || value == "1")
}

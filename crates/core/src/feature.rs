//! How a feature plugs in (ARCHITECTURE.md, section 3): a factory builds it from a table of a mouse file, and the
//! feature reads settings and plans writes. A feature never sends a write; the write guard does.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::command::Command;
use crate::error::{Error, Result};
use crate::mouse::Header;
use crate::transport::Exchange;
use crate::value::Value;

/// What a setting is, for the interface: how to draw it and its limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SettingKind {
    Stages {
        min: u16,
        max: u16,
        step: u16,
        max_stages: u8,
        separate_axes: bool,
    },
    Dpi {
        min: u16,
        max: u16,
    },
    Choice {
        values: Vec<u32>,
        unit: Unit,
    },
    Range {
        min: u32,
        max: u32,
        step: u32,
        unit: Unit,
    },
    /// A 0–255 level shown as a percentage, with the lowest level that may be written.
    Level {
        min: u8,
    },
    Readout {
        unit: Unit,
    },
    /// What a control does. `actions` are the kinds of action this mouse offers ("mouse", "key", "media", "nothing",
    /// "hypershift"), `media` the media and app codes it may be given.
    Action {
        control: Control,
        actions: Vec<String>,
        media: Vec<u16>,
    },
    Effect {
        zone: String,
        effects: Vec<String>,
    },
    Identity,
    Switch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Dpi,
    Hz,
    Seconds,
    Percent,
    None,
}

/// A control on the mouse, as its file describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub id: String,
    pub code: u8,
    /// What it is called: "Thumb button, back".
    pub name: String,
    /// The same in the middle of a sentence: "the back thumb button".
    pub inside: String,
    /// Where on the mouse it is, in a sentence, when its name does not say it: "Under your thumb, at the back."
    #[serde(default)]
    pub place: Option<String>,
    #[serde(default)]
    pub locked: bool,
    /// "up" or "down" for a wheel direction, whose normal job is scrolling.
    #[serde(default)]
    pub wheel: Option<String>,
    /// The control that holds HyperShift when the mouse ships.
    #[serde(default)]
    pub hypershift: bool,
}

/// What a setting is called in the texts a person reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Name {
    /// Alone, or at the beginning of a sentence: "Sleep timer".
    pub first: String,
    /// In the middle of one: "the sleep timer".
    pub inside: String,
}

impl Name {
    pub fn new(first: impl Into<String>, inside: impl Into<String>) -> Self {
        Self { first: first.into(), inside: inside.into() }
    }

    /// The same in both places.
    pub fn plain(name: impl Into<String>) -> Self {
        let name = name.into();
        Self { first: name.clone(), inside: name }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingSpec {
    pub id: String,
    pub name: Name,
    pub kind: SettingKind,
    /// The mouse can report it.
    pub readable: bool,
    /// The interface may change it.
    pub writable: bool,
    /// Kept in backups and put back by a restore. Written by a restore even when the interface may not change it.
    pub restorable: bool,
    /// Restores run in this order, low first, so a setting that moves another is written before it.
    pub restore_order: u8,
}

/// One exchange of a planned write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub command: Command,
    pub args: Vec<u8>,
}

/// The exchanges that write a value, built but not sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WritePlan {
    pub steps: Vec<Step>,
    /// Other settings the steps write as well, with the value each should hold after them. When the mouse answered a
    /// step busy, the write guard reads these too, as the mouse may have dropped that step.
    pub also: Vec<(String, Value)>,
}

impl WritePlan {
    #[must_use]
    pub fn one(command: Command, args: Vec<u8>) -> Self {
        Self { steps: vec![Step { command, args }], also: Vec::new() }
    }
}

pub trait Feature: Send + Sync {
    /// The table name in a mouse file.
    fn name(&self) -> &'static str;
    fn settings(&self) -> Vec<SettingSpec>;
    fn read(&self, link: &mut dyn Exchange, setting: &str) -> Result<Value>;
    /// The exchanges that change `setting` from `before` (what the mouse holds now, if it can be read) to `value`.
    /// Refuses a value the interface does not offer.
    fn plan_write(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan>;
    /// The exchanges that put back a value the mouse held before (Undo, a restore). Other software may have set one
    /// the interface does not offer, so a feature whose `plan_write` refuses such values accepts them here: whatever
    /// `read` can return can be written back.
    fn plan_put_back(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        self.plan_write(setting, before, value)
    }
    /// Every write command this feature may plan. The guard sends nothing else.
    fn writes(&self) -> Vec<Command>;
}

pub trait FeatureFactory: Send + Sync {
    /// The table name in a mouse file, such as "sensitivity".
    fn key(&self) -> &'static str;
    fn build(&self, table: &toml::Value, mouse: &Header) -> Result<Box<dyn Feature>>;
}

/// The features this build knows, by table name.
pub struct Registry {
    factories: BTreeMap<&'static str, Box<dyn FeatureFactory>>,
}

impl Registry {
    /// The shared features of ARCHITECTURE.md, section 3.
    #[must_use]
    pub fn standard() -> Self {
        let mut registry = Self { factories: BTreeMap::new() };
        for factory in crate::features::standard() {
            registry.factories.insert(factory.key(), factory);
        }
        registry
    }

    /// Adds a feature from outside the core, such as one only a single mouse has.
    #[must_use]
    pub fn with(mut self, factory: impl FeatureFactory + 'static) -> Self {
        self.factories.insert(factory.key(), Box::new(factory));
        self
    }

    /// Builds every feature a mouse file names; an unknown table is an error naming the file.
    pub fn build(&self, file: &str, header: &Header, tables: &toml::Table) -> Result<Vec<Box<dyn Feature>>> {
        let mut features: Vec<Box<dyn Feature>> = vec![Box::new(crate::features::identity::Identity)];
        for (key, table) in tables {
            let factory = self.factories.get(key.as_str()).ok_or_else(|| Error::MouseFile {
                file: file.to_owned(),
                reason: format!("[{key}] is not a feature this build knows"),
            })?;
            let feature = factory
                .build(table, header)
                .map_err(|error| Error::MouseFile { file: file.to_owned(), reason: format!("[{key}]: {error}") })?;
            features.push(feature);
        }
        Ok(features)
    }
}

/// Reads a table into a typed configuration, with a readable error.
pub fn config<T: serde::de::DeserializeOwned>(table: &toml::Value) -> Result<T> {
    table.clone().try_into().map_err(|error: toml::de::Error| Error::Internal(error.message().to_owned()))
}

/// Reads a list of parts, such as the controls, for `#[serde(deserialize_with)]`: a mistake is told with the `id` of the
/// part it is in, as there are many of them.
pub fn parts<'de, D, T>(from: D) -> std::result::Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let read = |part: toml::Value| {
        let id = part.get("id").and_then(toml::Value::as_str).unwrap_or("one without an id").to_owned();
        part.try_into().map_err(|error: toml::de::Error| serde::de::Error::custom(format!("{id}: {}", error.message())))
    };
    <Vec<toml::Value> as serde::Deserialize>::deserialize(from)?.into_iter().map(read).collect()
}

/// The arguments of an answer, checked to be long enough.
pub fn args_of(answer: &crate::report::Report, at_least: usize) -> Result<&[u8]> {
    let args = answer.args();
    if args.len() < at_least {
        return Err(Error::Internal(format!("{} answered with too few bytes", answer.command())));
    }
    Ok(args)
}

/// An error for a value of the wrong type for a setting.
pub fn wrong_value(setting: &str, value: &Value) -> Error {
    Error::out_of_range(setting, format!("not a value for this setting: {value:?}"))
}

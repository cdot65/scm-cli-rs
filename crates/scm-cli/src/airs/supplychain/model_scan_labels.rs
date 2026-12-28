//! The labels of a scan: the actions `label`, `unlabel` and `replace-labels` of `scm airs supplychain model-scans`.
//!
//! The service answers to a change with nothing, so each action reads the scan again and says what that shows.

use std::collections::{BTreeMap, BTreeSet};

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::model_security::ModelSecurityScansClient;
use scm_sdk::airs::model_security::models::LabelsCreateRequest;
use scm_sdk::validation::Mode;
use serde_json::{Value, json};

use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::resource::{Found, Resource, Shows};

/// How many labels or keys the service takes at once.
const MOST: usize = 50;
const LONGEST_KEY: usize = 128;
const LONGEST_VALUE: usize = 256;

/// The values of the labels by their keys.
type Labels = BTreeMap<String, String>;

const ROWS: &[Column] = &[
    Column::new("Key", "/key"),
    Column::new("Value", "/value"),
    Column::new("Before", "/before"),
    Column::new("Change", "/change"),
];

const NOT_KNOWN: &str = "the service does not show its labels, or shows a key twice";

const NOTE: &str = "A key and a value are letters, digits, `-` and `_`. The command takes up to 50 labels. Never put a \
                    secret in a label: whoever sees the scan sees it.\n\n\
                    A key that starts with `-` needs an equals sign after the flag: `--label=<key>=<value>`.";

const UNLABEL_NOTE: &str =
    "A key that starts with `-` needs an equals sign after the flag: `--key=<key>`.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Label,
    Unlabel,
    Replace,
}

/// Adds the actions to the scans.
pub(super) fn with_labels(
    scans: Resource<ModelSecurityScansClient>,
) -> Resource<ModelSecurityScansClient> {
    let labels = || {
        Arg::new("label")
            .long("label")
            .value_name("KEY=VALUE")
            .value_parser(label)
            .action(ArgAction::Append)
            .required(true)
            .help("A label; can be repeated")
    };
    let keys = Arg::new("key")
        .long("key")
        .value_name("KEY")
        .value_parser(key)
        .action(ArgAction::Append)
        .required(true)
        .help("Key of a label to remove; can be repeated");
    let label = Command::new("label")
        .about("Add labels to one scan; a label overwrites the value of its key")
        .args([labels(), flags::dry_run()])
        .after_help(NOTE);
    let unlabel = Command::new("unlabel")
        .about("Remove the labels with these keys from one scan")
        .args([keys, flags::force(), flags::dry_run()])
        .after_help(UNLABEL_NOTE);
    let replace = Command::new("replace-labels")
        .about("Give one scan new labels; every label that is not given is removed")
        .args([labels(), flags::force(), flags::dry_run()])
        .after_help(NOTE);
    [
        (label, Action::Label),
        (unlabel, Action::Unlabel),
        (replace, Action::Replace),
    ]
    .into_iter()
    .fold(scans, |scans, (command, action)| {
        let name = match action {
            Action::Label => "label",
            Action::Unlabel => "unlabel",
            Action::Replace => "replace-labels",
        };
        scans
            .action(
                command,
                Shows::Other(ROWS),
                async move |client, found, matches| change(action, client, found, matches).await,
            )
            .plan(name, move |scan, matches| {
                let change = Change::new(action, scan, matches)?;
                Ok(change.plan(scan))
            })
    })
}

/// Reads a key. Clap's text is never shown.
fn key(text: &str) -> Result<String, &'static str> {
    let is_key = is_word(text, LONGEST_KEY);
    is_key.then(|| text.to_owned()).ok_or("not a key")
}

fn label(text: &str) -> Result<(String, String), &'static str> {
    let (name, value) = text.split_once('=').ok_or("not a label")?;
    if !is_word(value, LONGEST_VALUE) {
        return Err("not a value");
    }
    Ok((key(name)?, value.to_owned()))
}

/// Whether the service takes `text` as a part of a label.
fn is_word(text: &str, longest: usize) -> bool {
    let fits = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    (1..=longest).contains(&text.len()) && text.bytes().all(fits)
}

/// What an action does to the labels that a scan has.
struct Change {
    action: Action,
    /// None if the service does not say.
    before: Option<Labels>,
    /// What was typed. A key to remove has no value.
    typed: BTreeMap<String, Option<String>>,
}

impl Change {
    /// Fails if the action cannot be done, or if nobody could say what it removes.
    fn new(action: Action, scan: &Value, matches: &ArgMatches) -> Result<Self, Error> {
        let typed: Vec<(String, Option<String>)> = if action == Action::Unlabel {
            let keys = matches.get_many::<String>("key").into_iter().flatten();
            keys.map(|key| (key.clone(), None)).collect()
        } else {
            let labels = matches.get_many::<(String, String)>("label");
            let labels = labels.into_iter().flatten().cloned();
            labels.map(|(key, value)| (key, Some(value))).collect()
        };
        if typed.len() > MOST {
            return Err(Error::Usage(format!(
                "the service takes up to {MOST} labels at once"
            )));
        }
        let mut all = BTreeMap::new();
        for (key, value) in typed {
            if all.contains_key(&key) {
                return Err(Error::Usage(format!(
                    "the key {key} is given more than once"
                )));
            }
            all.insert(key, value);
        }
        let change = Self {
            action,
            before: labels_of(scan),
            typed: all,
        };
        let problem = match &change.before {
            None if action == Action::Label => return Ok(change),
            None => format!("{NOT_KNOWN}, so scm cannot say what would be removed"),
            Some(_) if action == Action::Unlabel && change.losses().is_empty() => {
                format!("it has no label {}", change.absent().join(", "))
            }
            Some(_) => return Ok(change),
        };
        Err(Error::Operational(format!(
            "{}: {problem}; nothing changed",
            name_of(scan)
        )))
    }

    /// The value that the label with this key is to have, or nothing if it is to be gone.
    fn wanted(&self, key: &str) -> Option<&String> {
        match self.typed.get(key) {
            Some(value) => value.as_ref(),
            None if self.action == Action::Replace => None,
            None => self.before.as_ref()?.get(key),
        }
    }

    /// The labels that the scan has now and will not have any more, or not with this value.
    fn losses(&self) -> Labels {
        let mut losses = self.before.clone().unwrap_or_default();
        losses.retain(|key, value| self.wanted(key) != Some(value));
        losses
    }

    /// The keys to remove that are not there.
    fn absent(&self) -> Vec<&str> {
        let is_there = |key: &str| {
            let before = self.before.as_ref();
            before.is_some_and(|before| before.contains_key(key))
        };
        let removed = self.typed.iter().filter(|(_, value)| value.is_none());
        let keys = removed.map(|(key, _)| key.as_str());
        keys.filter(|key| !is_there(key)).collect()
    }

    /// Goes on after the name of the action.
    fn plan(&self, scan: &Value) -> String {
        let typed = self.typed.iter();
        let typed = typed.filter_map(|(key, value)| Some((key, value.as_ref()?)));
        let (typed, losses) = (join(typed), join(&self.losses()));
        let scan = name_of(scan);
        let mut plan = match self.action {
            Action::Label => format!("{scan} with {typed}"),
            Action::Unlabel => scan,
            Action::Replace => format!("of {scan} with only {typed}"),
        };
        if self.before.is_none() {
            plan.push_str(&format!("; {NOT_KNOWN}, so a value may be overwritten"));
        } else if losses.is_empty() {
            plan.push_str("; it loses no label");
        } else {
            plan.push_str(&format!("; it loses {losses}"));
        }
        let absent = self.absent();
        if !absent.is_empty() {
            plan.push_str(&format!("; it has no label {}", absent.join(", ")));
        }
        plan
    }

    /// Whether the scan now has the labels that the action was to give it. What `label` and `unlabel` are not
    /// about can be different: somebody else may have changed it.
    fn is_done(&self, now: &Labels) -> bool {
        let is_right = |key: &String| now.get(key) == self.wanted(key);
        self.typed.keys().all(is_right)
            && (self.action != Action::Replace || now.keys().all(is_right))
    }

    /// Every label that the scan had or has, and each key that was typed.
    fn rows(&self, now: &Labels) -> Vec<Value> {
        let before = self.before.as_ref();
        let keys = before.into_iter().flat_map(BTreeMap::keys);
        let keys: BTreeSet<&String> = keys.chain(now.keys()).chain(self.typed.keys()).collect();
        let row = |key: &String| {
            let (old, new) = (before.and_then(|before| before.get(key)), now.get(key));
            let change = before.map(|_| match (old, new) {
                (None, None) => "not there",
                (None, Some(_)) => "added",
                (Some(_), None) => "removed",
                (Some(old), Some(new)) if old == new => "kept",
                (Some(_), Some(_)) => "changed",
            });
            json!({"key": key, "value": new, "before": old, "change": change})
        };
        keys.into_iter().map(row).collect()
    }
}

async fn change(
    action: Action,
    client: ModelSecurityScansClient,
    found: Found,
    matches: ArgMatches,
) -> Result<Vec<Value>, Error> {
    let mut change = Change::new(action, &found.item, &matches)?;
    if action != Action::Label {
        // The question may have been open for a while.
        let now = Change::new(action, &read(&client, &found.id).await?, &matches)?;
        if now.losses() != change.losses() {
            return Err(Error::Operational(
                "somebody else changed the labels of the scan in the meantime; look at them again first; nothing \
                 changed"
                    .into(),
            ));
        }
        change = now;
    }
    let options = Some(&without_response_defaults()?);
    if action == Action::Unlabel {
        // Not those that are absent: somebody could add one just now.
        let keys: Vec<String> = change.losses().into_keys().collect();
        client.delete_labels(&found.id, &keys, options).await?;
    } else {
        let labels = change.typed.iter();
        let labels = labels.map(|(key, value)| json!({"key": key, "value": value}));
        let body = json!({"labels": labels.collect::<Vec<_>>()});
        let body = LabelsCreateRequest::parse(body, Mode::Request)?;
        if action == Action::Replace {
            client.set_labels(&found.id, &body, options).await?;
        } else {
            client.add_labels(&found.id, &body, options).await?;
        }
    }
    let after = read(&client, &found.id).await.map_err(|error| {
        failed(&format!(
            "the labels of the scan could not be read after the change: {error}"
        ))
    })?;
    match labels_of(&after) {
        None => Err(failed(&format!("after the change, {NOT_KNOWN}"))),
        Some(now) if change.is_done(&now) => Ok(change.rows(&now)),
        Some(_) => Err(failed(
            "the scan does not show the labels that it should have now; somebody else may have changed them too",
        )),
    }
}

fn failed(problem: &str) -> Error {
    Error::may_have_acted(problem).with_advice("look at the labels with `model-scans get`")
}

async fn read(client: &ModelSecurityScansClient, id: &str) -> Result<Value, Error> {
    let scan = client.get(id, Some(&without_response_defaults()?)).await?;
    serde_json::to_value(scan).map_err(|_| Error::Operational("the scan cannot be read".into()))
}

/// The labels that the service shows with the scan. None if it does not show them, or shows a key twice.
fn labels_of(scan: &Value) -> Option<Labels> {
    let list = scan["labels"].as_array()?;
    let text = |label: &Value, field: &str| label[field].as_str().map(str::to_owned);
    let labels = list.iter();
    let labels = labels.map(|label| Some((text(label, "key")?, text(label, "value")?)));
    let labels: Labels = labels.collect::<Option<_>>()?;
    (labels.len() == list.len()).then_some(labels)
}

fn name_of(scan: &Value) -> String {
    format!(
        "the model scan {}",
        scan["uuid"].as_str().unwrap_or_default()
    )
}

fn join<'a>(labels: impl IntoIterator<Item = (&'a String, &'a String)>) -> String {
    let labels = labels.into_iter();
    let labels: Vec<String> = labels
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    labels.join(", ")
}

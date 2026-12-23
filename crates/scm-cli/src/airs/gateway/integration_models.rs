//! `list-models`, `set-models` and `delete-models` of `scm airs gateway integrations`: which models of the AI provider
//! can be used through one.

use std::collections::HashSet;
use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::gateway::models::{
    GatewayIntegrationModelUpdate, GatewayIntegrationModelsBulkUpdateRequest,
};
use scm_sdk::{Client, Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Value, json};

use super::integrations::INTEGRATION;
use super::item_lists::{
    self, Change, Entry, Holder, List, Plan, Site, State, Step, about, check_file, settable, unread,
};
use super::{Gateway, HOST};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::redact;
use crate::resource::{
    IdForm, Identity, Names, Resource, WhenUnchanged, has_mask, hide_suspects, is_same, merge,
    read_definition,
};
use crate::shortcut::Program;

const ALLOW_ALL: &str = "allow_all_models";
const SETTINGS: &str = "configurations";
const FIELDS: &[&str] = &[
    "enabled",
    "is_custom",
    "is_finetune",
    "base_model_slug",
    "pricing_config",
    SETTINGS,
];

pub(super) fn with_models(resource: Resource<Gateway>) -> Resource<Gateway> {
    let list = Command::new("list-models")
        .about("List the models of one integration")
        .arg(flags::item())
        .after_help(
            "With `--output json` this is one object, which `set-models --file` takes after you have edited it.",
        );
    let set = Command::new("set-models")
        .about("Change models of one integration")
        .args([
            flags::item(),
            flags::file(),
            Arg::new("allow-all-models")
                .long("allow-all-models")
                .value_name("BOOLEAN")
                .value_parser(["true", "false"])
                .conflicts_with("file")
                .help("Whether a model that the AI provider adds later is enabled by itself"),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(
            "Only the models in the file change, and only the fields that it has of each. Every other model stays as \
             it is.\n\n\
             The file is YAML or JSON in the form of what `list-models --output json` shows, with `models`, \
             `allow_all_models` or both. The `slug` says which model it is, and `name` is ignored. A `slug` that the \
             integration does not have needs `is_custom: true`, and is then a new custom model.\n\n\
             The service may not show the `configurations` of a custom model, such as its host and its headers. If it \
             does not, nobody knows whether a change of the model keeps them, so put them in the file.\n\n\
             This asks first if a model gets disabled, or if `allow_all_models` is turned off.",
        );
    let delete = Command::new("delete-models")
        .about("Delete custom models of one integration")
        .args([
            flags::item(),
            Arg::new("model")
                .long("model")
                .value_name("SLUG")
                .value_parser(slug)
                .action(ArgAction::Append)
                .required(true)
                .help("Slug of a custom model to delete; can be repeated"),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(
            "Only a custom model can be deleted. One of the catalog can be disabled with `set-models`. Configs may \
             still use a model, and nobody says what happens to them then.",
        );
    resource
        .hand_written(list, item_lists::list::<Models>)
        .hand_written(set, |program, matches| {
            if !matches.contains_id("file") && !matches.contains_id("allow-all-models") {
                return Err(Error::Usage(
                    "there is nothing to set; give `--file` or `--allow-all-models`".into(),
                ));
            }
            item_lists::change(program, matches, || Wanted::read(program, matches))
        })
        .hand_written(delete, |program, matches| {
            let slugs = matches.get_many::<String>("model").into_iter().flatten();
            let slugs: Vec<String> = slugs.cloned().collect();
            let mut seen = HashSet::new();
            if let Some(twice) = slugs.iter().find(|slug| !seen.insert(*slug)) {
                return Err(Error::Usage(format!(
                    "the model {twice} is named more than once"
                )));
            }
            item_lists::change(program, matches, || Ok(Unwanted { slugs }))
        })
}

/// The service takes several, with commas between them. Clap's text is never shown.
fn slug(text: &str) -> Result<String, &'static str> {
    let is_slug = !text.trim().is_empty() && !text.contains(',');
    is_slug.then(|| text.to_owned()).ok_or("not a slug")
}

/// Where a model has a secret. It is no command.
fn described() -> Resource<Client> {
    const KEEP: WhenUnchanged = WhenUnchanged::SendBack;
    Resource::new(
        Names {
            name: "models",
            one: "model",
            about: "Models",
        },
        Identity::id(IdForm::Any, "/slug"),
        HOST,
        Ok::<Client, _>,
    )
    .secret_at("/configurations/custom_headers/*", KEEP)
    .address_at("/configurations/custom_host")
    .secret_unless("/configurations", KEEP, |model, name| {
        model[name].is_object()
    })
    .secret_unless("/configurations/*", KEEP, |settings, name| match name {
        "custom_headers" => settings[name].is_object(),
        // Its secrets are in the address.
        "custom_host" => settings[name].is_string(),
        _ => false,
    })
}

pub(super) struct Models;

impl List for Models {
    const HOLDER: Holder = INTEGRATION;
    const COMMAND: &'static str = "list-models";
    const ENTRIES: &'static str = "models";
    const SETTING: Option<&'static str> = Some(ALLOW_ALL);
    const FIELDS: &'static [&'static str] = FIELDS;
    const COLUMNS: &'static [Column] = &[
        Column::new("Allow all models", "/allow_all_models"),
        Column::new("Models", "/total"),
    ];
    const ENTRY_COLUMNS: &'static [Column] = &[
        Column::new("Slug", "/slug"),
        Column::new("Name", "/name"),
        Column::new("Enabled", "/enabled"),
        Column::new("Custom", "/is_custom"),
        Column::new("Fine-tuned", "/is_finetune"),
        Column::new("Base model", "/base_model_slug"),
        Column::new("Pricing", "/pricing_config"),
    ];

    async fn read(site: &Site<'_>) -> Result<State, Error> {
        let unreadable = || Error::Operational("the answer of the service cannot be read".into());
        let defaults = without_response_defaults()?;
        let integrations = site.gateway.client.integrations();
        let answer = integrations.get_models(&site.id, Some(&defaults)).await;
        let answer = answer.map_err(|error| unread(&error))?;
        let mut answer = serde_json::to_value(answer).map_err(|_| unreadable())?;
        let models = answer["models"].as_array_mut().ok_or_else(unreadable)?;
        let models = models.iter_mut().map(|model| {
            // The service has 0 and 1 for some, and does not take that.
            for field in ["is_custom", "is_finetune"] {
                let number = model.get(field).and_then(Value::as_f64);
                if let Some(number) = number {
                    model[field] = (number != 0.0).into();
                }
            }
            // From here on, no output has a secret of it.
            described().hide(site.program, site.matches, model);
            let slug = model["slug"].as_str().ok_or_else(unreadable)?;
            Ok(Entry {
                key: slug.into(),
                label: format!("the model {slug}"),
                item: model.take(),
                is_new: false,
                unseen: None,
            })
        });
        let entries = models.collect::<Result<_, Error>>()?;
        hide_suspects(&answer);
        State::new(answer, entries, Self::ENTRIES)
    }

    fn comparable(_: &str, value: &Value) -> Value {
        value.clone()
    }

    fn hide(program: Program, matches: &ArgMatches, mut answer: Value) -> Value {
        for model in answer["models"].as_array_mut().into_iter().flatten() {
            *model = described().hide(program, matches, model);
        }
        hide_suspects(&answer)
    }
}

struct Wanted {
    models: Vec<Value>,
    allow_all: Option<Value>,
}

impl Wanted {
    fn read(program: Program, matches: &ArgMatches) -> Result<Self, Error> {
        let Some(path) = matches.get_one::<PathBuf>("file") else {
            let allow_all = matches.get_one::<String>("allow-all-models");
            return Ok(Self {
                models: Vec::new(),
                allow_all: allow_all.map(|value| (value == "true").into()),
            });
        };
        let file = read_definition(path)?;
        let models = file["models"].as_array().cloned().unwrap_or_default();
        for model in &models {
            described().learn_given(program, matches, model)?;
        }
        check_file::<Models>(&file, "slug")?;
        let mut seen = HashSet::new();
        for model in &models {
            described().check_given(program, matches, model, false)?;
            if !seen.insert(&model["slug"]) {
                return Err(Error::Operational(format!(
                    "the file has the model {} more than once",
                    model["slug"].as_str().unwrap_or_default()
                )));
            }
        }
        Ok(Self {
            models,
            allow_all: file.get(ALLOW_ALL).cloned(),
        })
    }
}

/// The models to enable, and what becomes of the others. For a workflow, which has looked with [`missing`](Self::missing).
pub(crate) struct Chosen<'a> {
    pub(crate) slugs: &'a [String],
    /// Whether the others of the catalog stay as they are, and those that the AI provider adds later too.
    pub(crate) keeps_others: bool,
}

impl Chosen<'_> {
    /// What the integration does not have.
    pub(super) fn missing(&self, before: &State) -> Vec<String> {
        let missing = self.slugs.iter();
        let missing = missing.filter(|slug| before.entry(slug).is_none());
        missing.cloned().collect()
    }
}

impl Change for Chosen<'_> {
    type List = Models;
    const VERB: &'static str = Wanted::VERB;
    const DONE: &'static str = Wanted::DONE;

    async fn settle(&self, site: &Site<'_>, before: &State) -> Result<Plan, Error> {
        let set = |slug: &String, enabled: bool| json!({"slug": slug, "enabled": enabled});
        let mut models: Vec<Value> = self.slugs.iter().map(|slug| set(slug, true)).collect();
        let mut custom = Vec::new();
        if !self.keeps_others {
            let others = before.entries.iter();
            let others = others.filter(|entry| entry.item["enabled"] == true);
            for other in others.filter(|entry| !self.slugs.contains(&entry.key)) {
                // Somebody added it on purpose, and a request could lose settings of it that the service hides.
                if is_custom(&other.item) {
                    custom.push(&*other.key);
                } else {
                    models.push(set(&other.key, false));
                }
            }
        }
        let wanted = Wanted {
            models,
            allow_all: (!self.keeps_others).then(|| false.into()),
        };
        let mut plan = wanted.settle(site, before).await?;
        // There is no file here that could have them.
        let mut rows = plan.body["models"].as_array().into_iter().flatten();
        if let Some(row) = rows.find(|row| is_custom(row) && row[SETTINGS].is_null()) {
            let set = site.program.spell("airs gateway integrations set-models");
            return Err(Error::Operational(format!(
                "this has to send the custom model {} again, and the service does not show whether that has \
                 `{SETTINGS}`, such as a host and headers, which could be lost then. Set the models yourself with a \
                 `--file` that has all of it: `{set} --help` says how. Then try again",
                row["slug"].as_str().unwrap_or_default()
            )));
        }
        if !custom.is_empty() {
            plan.notes.push(format!(
                "these custom models of the integration stay enabled: {}",
                custom.join(", ")
            ));
        }
        Ok(plan)
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        Wanted::send(gateway, id, body).await
    }
}

/// What a request has of a model that was `before`. The service returns null for some of what it does not take as null.
fn row(before: &Value, model: &Value) -> Value {
    let mut row = json!({"slug": model["slug"]});
    for field in FIELDS {
        if !(model[*field].is_null() && before[*field].is_null()) {
            row[*field] = model[*field].clone();
        }
    }
    row
}

fn check(label: &str, row: &Value) -> Result<(), Error> {
    if is_masked(row) {
        return Err(Error::Operational(format!(
            "{label} has a mask in the place of a secret, which would be lost; put `{SETTINGS}` in the file with the \
             secret"
        )));
    }
    let checked = refuse_wrong(GatewayIntegrationModelUpdate::SCHEMA, "model", row);
    checked.map_err(|error| about(label, error))
}

fn is_masked(value: &Value) -> bool {
    match value {
        // One in an address can be encoded, or too short to be seen in the whole of it.
        Value::String(text) => has_mask(text) || redact::is_hidden_address(text, has_mask),
        Value::Array(list) => list.iter().any(is_masked),
        Value::Object(fields) => fields.values().any(is_masked),
        _ => false,
    }
}

fn is_custom(model: &Value) -> bool {
    model["is_custom"] == true
}

impl Change for Wanted {
    type List = Models;
    const VERB: &'static str = "set the models of";
    const DONE: &'static str = "set the models of";

    async fn settle(&self, _: &Site<'_>, before: &State) -> Result<Plan, Error> {
        let mut after = before.clone();
        let (mut changes, mut notes) = (Vec::new(), Vec::new());
        let (mut rows, mut same) = (Vec::new(), None);
        for given in &self.models {
            let slug = given["slug"].as_str().unwrap_or_default();
            let there = before.entry(slug);
            let is_new = there.is_none();
            if is_new && !is_custom(given) {
                return Err(Error::Operational(format!(
                    "the integration has no model {slug}; `slug` must be one that `list-models` shows, and a new \
                     custom model needs `is_custom: true`"
                )));
            }
            let mut entry = there.cloned().unwrap_or_else(|| Entry {
                key: slug.into(),
                label: format!("the model {slug}"),
                item: json!({"slug": slug}),
                is_new,
                unseen: None,
            });
            let label = entry.label.clone();
            let old = entry.item.clone();
            let settable = settable(&label, given, &old, FIELDS, &["slug", "name"])?;
            for (field, value) in settable {
                if value.is_null() && old[&field].is_null() {
                    continue;
                }
                if field == SETTINGS && old[SETTINGS].is_null() {
                    entry.unseen = Some(SETTINGS);
                }
                merge(&mut entry.item, &json!({ field: value }));
            }
            let row = row(&old, &entry.item);
            let mut own = Vec::new();
            let step = |text: String, takes_away| Step { text, takes_away };
            let is_on = entry.item["enabled"] == true;
            if is_new {
                let access = if is_on { "enabled" } else { "disabled" };
                own.push(step(
                    format!("add the custom model {slug}, {access}"),
                    false,
                ));
            } else {
                if old["enabled"] != entry.item["enabled"] {
                    let verb = if is_on { "enable" } else { "disable" };
                    own.push(step(format!("{verb} {label}"), !is_on));
                }
                let others = FIELDS.iter().filter(|field| **field != "enabled");
                let others = others
                    .filter(|field| !is_same(Some(&old[**field]), Some(&entry.item[**field])));
                let others = others.map(|field| format!("change `{field}` of {label}"));
                own.extend(others.map(|text| step(text, false)));
            }
            if own.is_empty() {
                same.get_or_insert((entry, row));
                continue;
            }
            check(&label, &row)?;
            changes.append(&mut own);
            rows.push((entry.clone(), row));
            after.put(entry);
        }
        let allows = &before.answer[ALLOW_ALL];
        let allow_all = self.allow_all.as_ref().unwrap_or(allows);
        if !allow_all.is_boolean() {
            return Err(Error::Operational(format!(
                "`{ALLOW_ALL}` must be true or false"
            )));
        }
        if allow_all != allows {
            let verb = if *allow_all == true {
                "allow"
            } else {
                "no longer allow"
            };
            changes.push(Step {
                text: format!("{verb} all models that the AI provider adds later"),
                takes_away: *allow_all == false,
            });
            after.answer[ALLOW_ALL] = allow_all.clone();
        }
        // The service takes no request without a model. A custom one may have more than the service shows, so it goes
        // along only if there is no other.
        if rows.is_empty() && !changes.is_empty() {
            let mut catalog = before.entries.iter();
            let catalog = catalog.find(|entry| !is_custom(&entry.item));
            let catalog = catalog.map(|entry| (entry.clone(), row(&entry.item, &entry.item)));
            let (entry, row) = catalog.or(same).ok_or_else(|| {
                Error::Operational(format!(
                    "the service takes `{ALLOW_ALL}` only together with a model, and the integration has none of the \
                     catalog; name a custom one in a `--file`, with all that it has"
                ))
            })?;
            check(&entry.label, &row)?;
            rows.push((entry, row));
        }
        for (entry, _) in &rows {
            if !entry.is_new && is_custom(&entry.item) && entry.item[SETTINGS].is_null() {
                notes.push(format!(
                    "the service does not show whether {} has `{SETTINGS}`, such as a host and headers; if it has \
                     some, they may be lost unless they are in the file",
                    entry.label
                ));
            }
        }
        let rows: Vec<Value> = rows.into_iter().map(|(_, row)| row).collect();
        Ok(Plan {
            changes,
            notes,
            body: json!({"models": rows, ALLOW_ALL: allow_all}),
            after,
        })
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let body: GatewayIntegrationModelsBulkUpdateRequest =
            serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
        let integrations = gateway.client.integrations();
        let defaults = without_response_defaults()?;
        let sent = integrations.set_models(id, &body, Some(&defaults)).await;
        sent.map(drop)
    }
}

/// The custom models to delete.
struct Unwanted {
    slugs: Vec<String>,
}

impl Change for Unwanted {
    type List = Models;
    const VERB: &'static str = "delete custom models of";
    const DONE: &'static str = "deleted custom models of";

    async fn settle(&self, _: &Site<'_>, before: &State) -> Result<Plan, Error> {
        for slug in &self.slugs {
            let problem = match before.entry(slug) {
                None => format!(
                    "the integration has no model {slug}; `--model` takes a slug that `list-models` shows"
                ),
                Some(entry) if !is_custom(&entry.item) => format!(
                    "the model {slug} is not a custom one, and no other can be deleted; `set-models` can disable it"
                ),
                Some(_) => continue,
            };
            return Err(Error::Operational(problem));
        }
        let mut after = before.clone();
        after
            .entries
            .retain(|entry| !self.slugs.contains(&entry.key));
        let changes = self.slugs.iter();
        let changes = changes.map(|slug| Step {
            text: format!("delete the model {slug}"),
            takes_away: true,
        });
        Ok(Plan {
            changes: changes.collect(),
            notes: vec![
                "configs may still use such a model, and nobody says what happens to them then"
                    .into(),
            ],
            body: json!(self.slugs),
            after,
        })
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let slugs: Vec<String> =
            serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
        let integrations = gateway.client.integrations();
        let defaults = without_response_defaults()?;
        let sent = integrations
            .delete_models(id, &slugs, Some(&defaults))
            .await;
        sent.map(drop)
    }
}

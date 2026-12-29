//! The calls of shared configuration. Its SDK clients have the same methods and no trait in common, so a macro
//! writes the calls of each, and the compiler checks their types.

use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command};
use scm_sdk::strata::{Container, ListOptions, ListPage, RuleMoveRequest, Rulebase as SdkRulebase};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::{Deserialize, Serialize, Serializer, ser};
use serde_json::Value;

use crate::error::{Error, explain};
use crate::flags;
use crate::resource::{
    ContainerKind, Failure, Found, More, Query, Resource, Rulebase, hide_in_addresses,
};

/// The most items that `scm` asks for at once. The vendor names no limit, only this default.
pub(crate) const PAGE: u32 = 200;

/// Gives a resource the calls that read, and the kinds of container that its client takes. Without these, its items
/// live in none. A cause is what the error adds if the SDK cannot read a list. `page:` is for a list that the service
/// does not give as [`page`] asks for it, and names a function that takes and returns the same.
macro_rules! reading_calls {
    ($resource:expr) => {
        $crate::shared::calls::reading_calls!($resource, &[])
    };
    ($resource:expr, $containers:expr) => {
        $crate::shared::calls::reading_calls!($resource, $containers, |failure| failure)
    };
    ($resource:expr, $containers:expr, cause: $cause:expr) => {
        $crate::shared::calls::reading_calls!($resource, $containers, |failure| {
            $crate::shared::calls::with_cause(failure, $cause)
        })
    };
    ($resource:expr, $containers:expr, page: $page:path) => {
        $crate::shared::calls::reading_calls!($resource, $containers, |failure| failure, $page)
    };
    ($resource:expr, $containers:expr, cause: $cause:expr, page: $page:path) => {
        $crate::shared::calls::reading_calls!(
            $resource,
            $containers,
            |failure| $crate::shared::calls::with_cause(failure, $cause),
            $page
        )
    };
    ($resource:expr, $containers:expr, $explain:expr) => {
        $crate::shared::calls::reading_calls!(
            $resource,
            $containers,
            $explain,
            $crate::shared::calls::page
        )
    };
    ($resource:expr, $containers:expr, $explain:expr, $page:path) => {
        $resource
            .containers($containers)
            .list_by_offset_checked(
                $crate::shared::calls::PAGE,
                async |client, query, offset| {
                    let list = async |options| client.list(&options, None).await;
                    let page = $page(&query, offset, list).await;
                    page.map_err($explain)
                },
            )
            .get(async |client, id| client.get(&id, None).await)
    };
}
pub(crate) use reading_calls;

/// Adds the calls that write, and with them `export` and `import`. The clients take the container in the body, as
/// the item has it, and a change is a PUT of the whole item. Rules have a form of their own, [`rule_calls`].
/// `change_without_container:` is for a kind of which the service refuses such a PUT with the container (a real tenant,
/// 2026-12-26), and names the type of its body.
macro_rules! changing_calls {
    ($resource:expr) => {
        $crate::shared::calls::changing_calls!($resource, async |client, found, body| client
            .update(&found.id, &body, None)
            .await)
    };
    ($resource:expr, change_without_container: $body:ty) => {
        $crate::shared::calls::changing_calls!($resource, async |client, found, mut body: $body| {
            (body.folder, body.snippet, body.device) = Default::default();
            client.update(&found.id, &body, None).await
        })
    };
    ($resource:expr, $change:expr) => {
        $resource
            .create(async |client, body| client.create(&body, None).await)
            .replace($change)
            .delete(async |client, found| client.delete(&found.id, None).await)
            .done_note($crate::shared::calls::NOT_LIVE)
    };
}
pub(crate) use changing_calls;

/// Gives rules the calls that read. Their client is a pair with the rulebase: without it, the SDK would list `pre`.
/// The order needs a note, because not all kinds of rule have a [`move_call`].
macro_rules! rule_reading_calls {
    ($resource:expr, $containers:expr, cause: $cause:expr, order: $order:expr) => {
        $crate::shared::calls::with_places_of_snippets($resource)
            .containers($containers)
            .rulebase(|(client, _), rulebase| {
                Ok((client, $crate::shared::calls::sdk_rulebase(rulebase)))
            })
            .list_by_offset_checked(
                $crate::shared::calls::PAGE,
                async |(client, rulebase), query, offset| {
                    let list = async |options: ::scm_sdk::strata::ListOptions| {
                        client.list(&options.position(rulebase), None).await
                    };
                    let page = $crate::shared::calls::page(&query, offset, list).await;
                    page.map_err(|failure| $crate::shared::calls::with_cause(failure, $cause))
                },
            )
            .get(async |(client, _), id| client.get(&id, None).await)
            .order_note($order)
            .done_note($crate::shared::calls::NOT_LIVE)
    };
}
pub(crate) use rule_reading_calls;

/// Rules whose list can also have entries that are none. Every kind of rule needs this, and [`rule_reading_calls`] adds
/// it. Nobody knows what a change of such an entry does, and it could affect everything that the snippet brings.
pub(crate) fn with_places_of_snippets<C: 'static>(rules: Resource<C>) -> Resource<C> {
    rules
        .only_shows(
            "no rule but probably the place of a snippet in the order of the rules, because it has no settings",
            "no rules but probably the places of snippets in the order of the rules, because they have no settings",
            is_place_of_snippet,
        )
        .only_shown_are_no_items(
            "A list can have entries that are no rules but probably the places of snippets in the order of the rules: \
             they have no settings. `list` and `get` show them and say so. `export` leaves them out, and is an error for \
             one alone. scm refuses every change of one, and a file for `import` that has one, because nobody knows \
             what the service would do.",
        )
}

/// Whether an entry says only what it is called and where it is. A real tenant had such ones on 2026-12-26, with the
/// names of snippets. The types of the SDK add nothing to them, but keep a null.
fn is_place_of_snippet(entry: &Value) -> bool {
    const NO_SETTINGS: [&str; 7] = [
        "id",
        "name",
        "folder",
        "snippet",
        "device",
        "rulebase",
        "policy_type",
    ];
    entry.as_object().is_some_and(|fields| {
        let mut set = fields.iter().filter(|(_, value)| !value.is_null());
        set.all(|(name, _)| NO_SETTINGS.contains(&name.as_str()))
    })
}

/// Adds the calls that write to [`rule_reading_calls`], for a client that takes the rulebase in each of them.
macro_rules! rule_calls {
    ($resource:expr, $containers:expr, cause: $cause:expr, order: $order:expr) => {
        $crate::shared::calls::rule_reading_calls!($resource, $containers, cause: $cause, order: $order)
            .create(async |(client, rulebase), body| client.create(&body, rulebase, None).await)
            .replace(async |(client, rulebase), found, body| {
                client.update(&found.id, &body, rulebase, None).await
            })
            .delete(async |(client, rulebase), found| {
                client.delete(&found.id, rulebase, None).await
            })
    };
}
pub(super) use rule_calls;

/// Adds `move` to rules with [`rule_calls`]. It is one request, which the SDK does not repeat.
macro_rules! move_call {
    ($resource:expr, $one:literal) => {
        $resource
            .action(
                $crate::shared::calls::move_command(concat!(
                    "Move one ",
                    $one,
                    " to another place in its rulebase"
                )),
                $crate::resource::Shows::Item,
                async |(client, rulebase), found, matches| {
                    let place = $crate::shared::calls::place(&found, &matches, rulebase)?;
                    Ok(client.move_rule(&found.id, &place, None).await?)
                },
            )
            .says_where("move", "top", "to the top")
            .says_where("move", "bottom", "to the bottom")
            .names_another("move", "before", "to the place before")
            .names_another("move", "after", "to the place after")
    };
}
pub(super) use move_call;

pub(crate) fn sdk_rulebase(rulebase: Rulebase) -> SdkRulebase {
    match rulebase {
        Rulebase::Pre => SdkRulebase::Pre,
        Rulebase::Post => SdkRulebase::Post,
    }
}

pub(super) fn move_command(about: &'static str) -> Command {
    let help = [
        "Make it the first rule of its container and rulebase",
        "Make it the last rule of its container and rulebase",
        "Put it before this rule, given by its name or ID",
        "Put it after this rule, given by its name or ID",
    ];
    move_to_place(about, "RULE", help).after_help(
        "The other rule has to be in the same container and rulebase, and no place of a snippet. In a snippet, scm \
         cannot see whether it is in the same rulebase, and says so. This asks no \
         question, because another `move` can undo it. What the rules do depends on their order, so look first with \
         `--dry-run`. If the list has places of snippets, look at the list afterwards too: on one tenant, `--top` \
         put a rule only before the last of four places, and the other three stayed above it.",
    )
}

/// `move` with exactly one of `--top`, `--bottom`, `--before` and `--after`, which have `help` in this order. `one` is
/// what the last two take.
pub(crate) fn move_to_place(
    about: &'static str,
    one: &'static str,
    help: [&'static str; 4],
) -> Command {
    const PLACES: [&str; 4] = ["top", "bottom", "before", "after"];
    let places = PLACES.into_iter().zip(help).map(|(name, help)| {
        let flag = Arg::new(name).long(name).help(help);
        match name {
            "top" | "bottom" => flag.action(ArgAction::SetTrue),
            _ => flag.value_name(one),
        }
    });
    Command::new("move")
        .about(about)
        .args(places)
        .group(ArgGroup::new("place").args(PLACES).required(true))
        .arg(flags::dry_run())
}

/// Where a rule goes. The rulebase is always said, because the SDK would leave it out.
pub(super) fn place(
    found: &Found,
    matches: &ArgMatches,
    rulebase: SdkRulebase,
) -> Result<RuleMoveRequest, Error> {
    let place = match &found.other_id {
        Some(other) if matches.contains_id("before") => RuleMoveRequest::before(other)?,
        Some(other) => RuleMoveRequest::after(other)?,
        None if matches.get_flag("top") => RuleMoveRequest::top(),
        None => RuleMoveRequest::bottom(),
    };
    Ok(place.with_rulebase(rulebase))
}

/// For the types of the SDK that need an ID in every item of a list (scm-sdk-rs 0.13.0). The vendor's own came without
/// one where a real tenant had any.
pub(crate) const NO_ID: &str = "one known cause is an item without an ID, such as one of the vendor's, which scm cannot read here yet";

/// For the help of what cannot be created, so that only its list was read on 2026-12-26 (issue 270). An empty list proves
/// only that the service takes the request. A macro, because `concat!` takes no constant.
macro_rules! only_listed {
    () => {
        "With a real tenant, only lists were read so far with scm, and many of them were empty. Nobody has tried \
         anything else with scm yet, such as a deletion."
    };
}
pub(crate) use only_listed;

/// For the help of what came after the tries of 2026-12-26, of whose fields raw requests tried some on
/// 2026-12-28 (scm-sdk-rs issue 35).
macro_rules! only_names_tried {
    () => {
        "With a real tenant, only lists were read so far with scm. Nobody has tried any other command here with one yet. \
         The names of the fields are those of the vendor's documents. Only some were tried, on \
         2026-12-28, in requests of their own and not from these commands, and the service kept those."
    };
}
pub(crate) use only_names_tried;

/// The text of [`TRIED`], for a note that goes on after it with `concat!`.
macro_rules! tried {
    () => {
        "On 2026-12-26, every command here worked with one real tenant in a snippet, though not with every flag."
    };
}
pub(crate) use tried;

/// For the help of what was created, changed and deleted on 2026-12-26 (issue 308).
pub(crate) const TRIED: &str = tried!();

/// The text of [`RULES_TRIED`], for a note that goes on after it with `concat!`.
macro_rules! rules_tried {
    () => {
        "On 2026-12-26, every command here worked with one real tenant, though not with every flag, and only for \
         disabled rules. Pushes of new, changed and deleted ones to a firewall were delivered. So was one with an \
         enabled rule of this kind on 2026-12-28, but nobody has seen that rule on the firewall."
    };
}
pub(crate) use rules_tried;

/// For the help of the rules that were changed on 2026-12-26 (issue 308).
pub(crate) const RULES_TRIED: &str = rules_tried!();

/// What every change of shared configuration ends with. A description does not know which domain was typed.
pub(crate) const NOT_LIVE: &str = "a change is not live before it is pushed, with `scm firewalls commit` or `scm sase commit`, \
                                   which do the same";

/// Reads one page. Every list whose client answers with a [`ListPage`] goes through here, because the SDK does not say
/// what was missing in an answer: one without `data` is an empty list there. So an answer without a total is an
/// error, or a part of a list, or nothing at all, could look like the whole. So is a total lower than what came
/// already.
///
/// Asked for a name, the service answers with a list of one item, or with the item alone, of which the SDK makes a
/// page of one. If nothing has the name, it answers HTTP 404. Without a name, that stays an error.
///
/// This does not notice an answer that is a bare list: the SDK then gives the number of items that came as the
/// total. Nor does it notice that `data` is missing beside a total of 0.
pub(crate) async fn page<T>(
    query: &Query,
    offset: u64,
    list: impl AsyncFnOnce(ListOptions) -> SdkResult<ListPage<T>>,
) -> Result<(Vec<T>, More), Failure> {
    let page = match list(options(query, offset)?).await {
        Err(error) if query.name.is_some() && error.status() == Some(404) => {
            return Ok((Vec::new(), More::Total(0)));
        }
        page => page?,
    };
    let Some(total) = page.total else {
        return Err(Error::Operational(
            "the service did not say how many items the list has, so some could be missing".into(),
        )
        .into());
    };
    let more = more(offset, page.data.len(), total);
    Ok((page.data, more))
}

/// The same for a list that the service gives only without `limit` and `offset`, in one answer. That is a bare list, so
/// nothing says whether it is whole.
pub(crate) async fn page_without_limit<T>(
    query: &Query,
    offset: u64,
    list: impl AsyncFnOnce(ListOptions) -> SdkResult<ListPage<T>>,
) -> Result<(Vec<T>, More), Failure> {
    Ok(rest(whole(query, None, list).await?, offset))
}

/// Asks for all items in one answer, with `limit` or without any, whatever part of them is wanted. If the service says
/// that there are more or fewer than it sent, that is an error.
pub(super) async fn whole<T>(
    query: &Query,
    limit: Option<u32>,
    list: impl AsyncFnOnce(ListOptions) -> SdkResult<ListPage<T>>,
) -> Result<Vec<T>, Failure> {
    let list = async |mut options: ListOptions| {
        options.limit = limit;
        options.offset = limit.map(|_| 0);
        list(options).await
    };
    let (items, more) = page(query, 0, list).await?;
    let sent = items.len() as u64;
    let problem = match more {
        More::Total(total) if total == sent => return Ok(items),
        More::Total(total) => format!(
            "sent only a part of the list in the one answer that scm can ask for ({sent} of {total}), so an item may \
             be missing"
        ),
        _ => "sent more items than it announced, so the list cannot be read to its end".into(),
    };
    Err(Error::Operational(format!("the service {problem}")).into())
}

/// The part from `offset` on of a list that is there as a whole. It counts what is left of it, so nothing asks again.
pub(super) fn rest<T>(mut items: Vec<T>, offset: u64) -> (Vec<T>, More) {
    let total = items.len();
    let from = usize::try_from(offset).map_or(total, |offset| offset.min(total));
    (items.split_off(from), More::Total(total as u64))
}

/// What follows on a page of `count` items from `offset`. A total lower than what came already is
/// [`More::Passed`].
pub(super) fn more(offset: u64, count: usize, total: u64) -> More {
    // An offset past the end gives an empty page, which is no contradiction.
    if count > 0 && total < offset.saturating_add(count as u64) {
        More::Passed
    } else {
        More::Total(total)
    }
}

fn options(query: &Query, offset: u64) -> SdkResult<ListOptions> {
    let offset = u32::try_from(offset).map_err(|_| SdkError::new(ErrorKind::Validation))?;
    let mut options = ListOptions::new().limit(query.size).offset(offset);
    if let Some(container) = &query.container {
        let name = container.name().to_owned();
        options = options.container(match container.kind() {
            ContainerKind::Folder => Container::Folder(name),
            ContainerKind::Snippet => Container::Snippet(name),
            ContainerKind::Device => Container::Device(name),
        });
    }
    Ok(match &query.name {
        Some(name) => options.name(name),
        None => options,
    })
}

/// Adds what is known to an answer that the SDK cannot read. Its error does not say what in a list that was.
pub(crate) fn with_cause(failure: Failure, cause: &str) -> Failure {
    match failure {
        Failure::Sdk(error) if error.kind() == ErrorKind::Decode => {
            Error::Operational(format!("{}; {cause}", explain(&error))).into()
        }
        failure => failure,
    }
}

/// Adds what is known to HTTP 400 for a request. A sign-in that failed can have the same status.
pub(super) fn with_refusal(failure: Failure, cause: &str) -> Failure {
    match failure {
        Failure::Sdk(error) if error.kind() == ErrorKind::Http && error.status() == Some(400) => {
            Error::Operational(format!("{}; {cause}", explain(&error))).into()
        }
        failure => failure,
    }
}

/// Texts that can have JSON in them, of a configuration job and of a device.
const WITH_JSON: [&str; 3] = ["details", "opaque_str", "dev_cert_detail"];

/// An item as `scm` shows it: the texts with JSON in them as data, so that a secret in one is found by its name, and
/// no secret in an address.
#[derive(Deserialize)]
#[serde(transparent)]
pub(crate) struct Shown<T>(pub(crate) T);

impl<T: Serialize> Serialize for Shown<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut item = serde_json::to_value(&self.0).map_err(ser::Error::custom)?;
        for field in WITH_JSON {
            let text = item.get(field).and_then(Value::as_str);
            let data = text.and_then(|text| serde_json::from_str::<Value>(text).ok());
            if let Some(data) = data.filter(|data| data.is_object() || data.is_array()) {
                item[field] = data;
            }
        }
        clean(&mut item);
        item.serialize(serializer)
    }
}

fn clean(value: &mut Value) {
    match value {
        Value::String(text) => *text = hide_in_addresses(text),
        Value::Array(list) => list.iter_mut().for_each(clean),
        Value::Object(fields) => fields.values_mut().for_each(clean),
        _ => {}
    }
}

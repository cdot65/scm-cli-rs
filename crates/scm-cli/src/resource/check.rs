//! Finds the mistakes in a description that the compiler cannot find.

use std::collections::HashSet;

use clap::ArgAction;
use serde_json::{Value, json};

use super::api::{Api, Probe, Shape};
use super::describe::{Field, Kind};
use super::{Spec, command, guess, item};

/// The mistakes in a description that the compiler cannot find.
pub(super) fn problems(spec: &Spec, api: &dyn Api) -> Vec<String> {
    let offers = api.offers();
    let mut found = Vec::new();
    let mut check = |right: bool, problem: String| {
        if !right {
            found.push(problem);
        }
    };
    let can_find = offers.get || offers.list.is_some();
    let needs_item = offers.update || offers.replace || offers.delete || !spec.actions.is_empty();
    // A service may tell nothing about the items that it creates.
    let only_creates = offers.create && !can_find && !needs_item;
    check(
        can_find || only_creates,
        "it needs a `get` or a `list` call, or nothing can be found or changed".into(),
    );
    check(
        offers.get || !spec.short_list,
        "a list that leaves out fields needs a `get` call, or `export` would lose them".into(),
    );
    let has_name_and_id = spec
        .identity
        .is_some_and(|identity| identity.name.is_some());
    check(
        !offers.get || offers.list.is_some() || !has_name_and_id,
        "it needs a `list` call, or no item can be found by its name".into(),
    );
    for (action, _) in &spec.actions {
        check(
            action.get_positionals().next().is_none(),
            format!("`{}` takes flags only, besides its item", action.get_name()),
        );
    }
    let reserved: Vec<String> = command::common_flags()
        .iter()
        .map(|flag| flag.get_id().to_string())
        .collect();
    check(
        spec.filters.is_empty() || offers.list.is_some(),
        "its filters need a `list` call".into(),
    );
    let mut filters = HashSet::new();
    for filter in &spec.filters {
        let id = filter.get_id().as_str();
        check(
            filter.get_long() == Some(id),
            format!("the filter `{id}` is not a flag of that name"),
        );
        check(
            !reserved.iter().any(|flag| flag == id),
            format!("`--{id}` is a common flag"),
        );
        check(filters.insert(id), format!("`--{id}` is there twice"));
        let takes_one = matches!(filter.get_action(), ArgAction::Set | ArgAction::SetTrue)
            && filter.get_num_args().is_none_or(|count| count == 1.into())
            && filter.get_value_delimiter().is_none();
        check(
            takes_one && !filter.is_required_set() && filter.get_default_values().is_empty(),
            format!("the filter `--{id}` must take one value, be optional and have no default"),
        );
    }
    let own = [
        spec.identity.map(|identity| identity.key),
        spec.identity.and_then(|identity| identity.name),
        spec.version,
    ];
    let own = own.into_iter().flatten();
    let own = own.filter(|_| !(only_creates && spec.has_name_field()));
    let own: Vec<&str> = own
        .chain(spec.containers.iter().map(|kind| kind.pointer()))
        .collect();
    let mut flags = Vec::new();
    let mut pointers = Vec::new();
    for field in &spec.fields {
        for flag in field.flag_ids() {
            check(
                !reserved.contains(&flag),
                format!("`--{flag}` is a common flag"),
            );
            check(!flags.contains(&flag), format!("`--{flag}` is there twice"));
            flags.push(flag);
        }
        let pointer = &field.pointer;
        check(
            !own.contains(&pointer.as_str()) && !pointers.contains(pointer),
            format!("the field `{pointer}` is there twice"),
        );
        pointers.push(pointer.clone());
        check(
            !pointer.contains('*'),
            format!("`{pointer}` cannot have a flag, because it is many fields"),
        );
    }
    if let Some(slug) = spec.identity.and_then(|identity| identity.slug) {
        check(
            pointers.iter().any(|pointer| pointer == slug),
            format!("the slug `{slug}` needs a field, or nobody sees it"),
        );
    }
    let every_pointer = pointers
        .iter()
        .map(String::as_str)
        .chain(own.iter().copied());
    for pointer in every_pointer.chain(spec.secrets.iter().map(|(pointer, _)| *pointer)) {
        check(
            pointer.starts_with('/'),
            format!("`{pointer}` is not a JSON Pointer"),
        );
    }
    for (name, pointer) in &spec.shown_once {
        let mut actions = spec.actions.iter();
        let is_command = (*name == "create" && offers.create)
            || actions.any(|(action, _)| action.get_name() == *name);
        check(
            is_command,
            format!("a secret is shown once by `{name}`, which is not `create` or an action"),
        );
        check(
            pointer.starts_with('/') && !pointer.contains('*'),
            format!("`{pointer}` is not a JSON Pointer to one secret that is shown once"),
        );
    }
    for (name, _) in &spec.plans {
        let mut actions = spec.actions.iter();
        check(
            actions.any(|(action, _)| action.get_name() == *name),
            format!("there is a plan for `{name}`, which is not an action"),
        );
    }
    let shown_once: Vec<&str> = spec.shown_once.iter().map(|(name, _)| *name).collect();
    check(
        shown_once.iter().collect::<HashSet<_>>().len() == shown_once.len(),
        "a command can show only one secret once, because `--secret-output` is one file".into(),
    );
    let secret_fields = spec
        .fields
        .iter()
        .filter(|field| matches!(field.kind, Kind::Secret(_)));
    let secrets: Vec<&str> = secret_fields
        .map(|field| field.pointer.as_str())
        .chain(spec.secrets.iter().map(|(pointer, _)| *pointer))
        .chain(spec.shown_once.iter().map(|(_, pointer)| *pointer))
        .collect();
    for pointer in &spec.public {
        check(
            pointer.starts_with('/') && !secrets.contains(pointer),
            format!("`{pointer}` cannot be public: it is a secret or not a JSON Pointer"),
        );
        check(
            guess::is_suspect(pointer),
            format!("`{pointer}` is shown anyway, so it needs no `public_at`"),
        );
    }
    let texts = spec.fields.iter().filter(|field| {
        // Only a text is taken for a secret.
        !matches!(field.kind, Kind::Integer | Kind::Boolean)
    });
    for pointer in texts
        .map(|field| field.pointer.as_str())
        .chain(own.iter().copied())
    {
        check(
            !guess::is_suspect(pointer)
                || secrets.contains(&pointer)
                || spec.public.contains(&pointer),
            format!(
                "`{pointer}` looks like a secret and would be hidden; if it is none, add `public_at`"
            ),
        );
    }
    let mut groups: Vec<(&str, bool)> = spec
        .fields
        .iter()
        .filter_map(|field| field.group.map(|group| (group, field.required)))
        .collect();
    groups.dedup();
    let names = groups.iter().map(|(group, _)| *group);
    check(
        names.clone().count() == names.collect::<HashSet<_>>().len(),
        "the fields of a group must stand together and all be required, or none".into(),
    );
    if found.is_empty() {
        found.extend(unknown_fields(spec, api.types()));
        found.extend(needs_whole_item(spec, api.types()));
    }
    found
}

/// The pointers that the SDK's types do not know, which are most likely typos. Each type of a body has
/// to know the fields that are sent in it. Of everything else, one type has to know it.
///
/// Some types do not tell. Most of IAM's accept a wrong value for the fields they know too, and a few of
/// AIRS's do not say what is wrong. They seem to know nothing, and then nothing is said about them.
fn unknown_fields(spec: &Spec, types: &[(Shape, Probe)]) -> Vec<String> {
    let is_read_only = |field: &&Field| matches!(field.kind, Kind::ReadOnly);
    let fields = || spec.fields.iter().filter(|field| !is_read_only(field));
    let read_only = spec.fields.iter().filter(is_read_only);
    let others: Vec<&str> = read_only
        .map(|field| field.pointer.as_str())
        .chain(spec.secrets.iter().map(|(pointer, _)| *pointer))
        .chain(spec.shown_once("create"))
        .chain(spec.public.iter().copied())
        .chain(spec.version)
        .chain(spec.identity.map(|identity| identity.key))
        .chain(spec.identity.and_then(|identity| identity.name))
        .chain(spec.containers.iter().map(|kind| kind.pointer()))
        .collect();
    let mut all: Vec<&str> = fields().map(|field| field.pointer.as_str()).collect();
    all.extend(&others);
    // Most types know one of these, whatever is wrong in the description.
    all.extend(["/id", "/name"]);

    let sample = sample(spec);
    let types: Vec<(Shape, Type)> = types
        .iter()
        .map(|(shape, probe)| (*shape, Type::new(*probe, &sample)))
        .collect();
    let (telling, silent): (Vec<_>, Vec<_>) = types
        .iter()
        .partition(|(_, known)| all.iter().any(|pointer| known.knows(pointer)));

    let mut unknown = Vec::new();
    for field in fields() {
        let is_sent = |shape| match shape {
            Shape::Create => true,
            Shape::Update | Shape::Replace => !field.only_on_create,
            Shape::Answer => false,
        };
        let mut bodies = telling.iter().filter(|(shape, _)| is_sent(*shape));
        if bodies.any(|(_, body)| !body.knows(&field.pointer)) {
            unknown.push(field.pointer.as_str());
        }
    }
    let mut wrong_names = Vec::new();
    if let Some(identity) = spec.identity
        && let Some(name) = identity.name_pointer()
        && !identity.has_fixed_name
        && !spec.untyped.contains(&name)
    {
        let mut changes = telling
            .iter()
            .filter(|(shape, _)| matches!(shape, Shape::Update | Shape::Replace));
        if changes.any(|(_, body)| !body.knows(name)) {
            wrong_names.push(format!(
                "the SDK's type for a change does not know the name `{name}`; if it cannot change, \
                 add `name_is_fixed`"
            ));
        }
    }
    if silent.is_empty() {
        let is_known = |pointer: &str| telling.iter().any(|(_, known)| known.knows(pointer));
        unknown.extend(others.into_iter().filter(|pointer| !is_known(pointer)));
    }
    unknown.retain(|pointer| !spec.untyped.contains(pointer));
    unknown
        .into_iter()
        .map(|pointer| {
            format!(
                "the SDK does not know the field `{pointer}`; if the service does, add `untyped`"
            )
        })
        .chain(wrong_names)
        .collect()
}

/// A type for `update` that does not take an empty change is most likely one for a whole item.
fn needs_whole_item(spec: &Spec, types: &[(Shape, Probe)]) -> Option<String> {
    let (_, probe) = types.iter().find(|(shape, _)| *shape == Shape::Update)?;
    let error = probe("{}").err()?;
    let takes_version = spec.version.is_some_and(|pointer| {
        [json!(1), json!("a")].into_iter().any(|version| {
            let mut change = json!({});
            item::set(&mut change, pointer, version);
            probe(&change.to_string()).is_ok()
        })
    });
    let takes_whole = is_missing(&error) || probe(&sample(spec).to_string()).is_ok();
    (takes_whole && !takes_version).then(|| {
        format!(
            "the SDK's type for `update` takes more than the changes ({error}), so this is most \
             likely a call for `replace`"
        )
    })
}

/// An item with everything that the description knows.
fn sample(spec: &Spec) -> Value {
    let mut sample = json!({});
    if let Some(identity) = spec.identity {
        for pointer in [Some(identity.key), identity.name].into_iter().flatten() {
            item::set(&mut sample, pointer, "sample".into());
        }
    }
    for field in &spec.fields {
        let value = field.sample();
        if !value.is_null() {
            item::set(&mut sample, &field.pointer, value);
        }
    }
    sample
}

/// A type of the SDK.
struct Type {
    probe: Probe,
    /// An item in which the type notices a wrong value, if there is one.
    base: Value,
}

/// Stands for a value that is not JSON of its own, such as an object with the same key twice.
const HERE: &str = "<here>";

impl Type {
    fn new(probe: Probe, sample: &Value) -> Self {
        let is_enough = match probe("{}") {
            Ok(()) => true,
            Err(error) => is_missing(&error),
        };
        let base = if is_enough { json!({}) } else { sample.clone() };
        Self { probe, base }
    }

    /// The error for `item` with this JSON at `pointer`.
    fn read(&self, item: &Value, pointer: &str, json: &str) -> Result<(), String> {
        let mut item = item.clone();
        if let Some(place) = item.pointer_mut(pointer) {
            *place = HERE.into();
        }
        (self.probe)(&item.to_string().replacen(&format!("\"{HERE}\""), json, 1))
    }

    /// Whether the type has a field at `pointer`, where `*` is any item of a list or field of an
    /// object. True if there is no telling what is in a field that it has.
    ///
    /// A type that has the field refuses some value for it. One of any JSON is noticed too: it cannot
    /// be there twice.
    fn knows(&self, pointer: &str) -> bool {
        // Items that have an object where the next key belongs, and where that is.
        let mut places = vec![(self.base.clone(), String::new())];
        for key in pointer.split('/').skip(1) {
            let mut inner = Vec::new();
            for (item, at) in places {
                let empty = self.read(&item, "", &item.to_string());
                let is_open = match &empty {
                    Ok(()) => true,
                    Err(error) if is_missing(error) => true,
                    // It is not an object, such as a list.
                    Err(error) if error.starts_with("invalid type") => {
                        if key != "*" {
                            continue;
                        }
                        false
                    }
                    // At the start, the type tells nothing at all.
                    Err(_) => return !at.is_empty(),
                };
                let values = ["null", "1", "\"a\"", "[]"];
                if is_open && values.iter().all(|v| self.read(&item, &at, v) == empty) {
                    return true;
                }
                if key == "*" {
                    for (all, key) in [(json!([{}]), "0"), (json!({"a": {}}), "a")] {
                        let mut item = item.clone();
                        if let Some(place) = item.pointer_mut(&at) {
                            *place = all;
                        }
                        inner.push((item, format!("{at}/{key}")));
                    }
                    continue;
                }
                let place = format!("{at}/{key}");
                let mut with = item.clone();
                if let Some(Value::Object(fields)) = with.pointer_mut(&at) {
                    fields.insert(key.replace("~1", "/").replace("~0", "~"), json!({}));
                }
                let is_refused = |json: &str| {
                    let error = self.read(&with, &place, json).err();
                    error.is_some_and(|error| !is_missing(&error) && Err(error) != empty)
                };
                let name = Value::from(key);
                let twice = format!("null,{name}:null");
                if values
                    .into_iter()
                    .chain([r#"{"":[{}]}"#, &twice])
                    .any(is_refused)
                {
                    inner.push((with, place));
                }
            }
            places = inner;
        }
        !places.is_empty()
    }
}

fn is_missing(error: &str) -> bool {
    error.starts_with("missing field")
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use clap::Arg;
    use scm_sdk::Client;
    use scm_sdk::data::JsonValue;
    use serde::{Deserialize, Serialize};
    use serde_json::Map;

    use super::*;
    use crate::resource::{Area, IdForm, Identity, Names, Resource, Shows, WhenUnchanged};
    use crate::tenant::Service;

    #[derive(Serialize, Deserialize)]
    struct Body {
        name: String,
        size: Option<i64>,
        #[serde(flatten)]
        rest: Map<String, Value>,
    }

    fn resource() -> Resource<Client> {
        Resource::new(
            Names {
                name: "things",
                one: "thing",
                about: "Things",
            },
            Identity::id(IdForm::Uuid, "/id").named("/name"),
            Service::Strata,
            Ok::<Client, _>,
        )
        .list(async |_, _| Ok(Vec::<JsonValue>::new()))
    }

    /// The mistakes in a resource with these fields, of which a typed `create` takes a `size`.
    fn mistakes(fields: impl IntoIterator<Item = Field>) -> String {
        let resource = resource()
            .create(async |_, body: Body| Ok(body))
            .fields(fields);
        problems(&resource.spec, &resource.calls).join("; ")
    }

    #[test]
    fn a_right_description_has_no_problems() {
        assert_eq!(mistakes([Field::integer("size", "Size")]), "");
    }

    #[test]
    fn a_plan_needs_its_action() {
        let resource = resource().plan("detahc", |_, _| Ok(String::new()));
        let problems = problems(&resource.spec, &resource.calls).join("; ");
        assert!(problems.contains("a plan for `detahc`"), "{problems}");
    }

    #[test]
    fn a_slug_needs_a_field_that_shows_it() {
        let mut resource = resource();
        let identity = Identity::id(IdForm::Uuid, "/id").named("/name");
        resource.spec.identity = Some(identity.with_slug("/slug"));
        assert!(found(&resource).contains("the slug `/slug` needs a field"));
        let resource = resource.fields([Field::read_only("slug")]);
        assert_eq!(found(&resource), "");
    }

    #[test]
    fn a_typo_in_a_field_without_a_flag_is_found() {
        assert_eq!(mistakes([Field::only_in_file("size")]), "");
        let problems = mistakes([Field::only_in_file("siez")]);
        assert!(problems.contains("field `/siez`"), "{problems}");
    }

    #[test]
    fn a_mistake_in_a_description_is_found_and_named() {
        for (fields, problem) in [
            (
                vec![Field::integer("siez", "Size")],
                "does not know the field `/siez`",
            ),
            (
                vec![Field::text("file", "File")],
                "`--file` is a common flag",
            ),
            (
                vec![Field::text("name", "Name")],
                "`--name` is a common flag",
            ),
            (
                vec![Field::text("a", "A"), Field::text("a", "A")],
                "`--a` is there twice",
            ),
            (
                vec![Field::text("a", "A"), Field::text("b", "B").at("/a")],
                "the field `/a` is there twice",
            ),
            (
                vec![Field::text("a", "A").at("/id")],
                "the field `/id` is there twice",
            ),
            (
                vec![Field::text("a", "A").at("a")],
                "`a` is not a JSON Pointer",
            ),
            (
                vec![Field::text("a", "A").at("/b/*/a")],
                "it is many fields",
            ),
            (
                vec![
                    Field::text("a", "A").one_of("x").required(),
                    Field::text("b", "B").one_of("x"),
                ],
                "all be required, or none",
            ),
        ] {
            let found = mistakes(fields);
            assert!(found.contains(problem), "{problem}: {found}");
        }
    }

    #[test]
    fn what_looks_like_a_secret_has_to_be_declared() {
        let field = || Field::text("join-token", "Token");
        assert!(mistakes([field()]).contains("`/join_token` looks like a secret"));
        let secret = Field::secret("join-token", WhenUnchanged::LeaveOut, "");
        assert!(!mistakes([secret]).contains("looks like a secret"));
        let public = |resource: Resource<Client>| {
            let resource = resource.fields([field()]).public_at("/join_token");
            problems(&resource.spec, &resource.calls).join("; ")
        };
        assert_eq!(public(resource()), "");
        let both = resource().secret_at("/join_token", WhenUnchanged::LeaveOut);
        assert!(public(both).contains("`/join_token` cannot be public"));
        assert!(public(resource().public_at("/token_url")).contains("needs no `public_at`"));
    }

    #[test]
    fn a_secret_that_is_shown_once_belongs_to_one_command() {
        let once = |list: &[(&'static str, &'static str)]| {
            let resource = resource().create(async |_, body: Value| Ok(body)).action(
                clap::Command::new("reset"),
                Shows::Item,
                async |_, _, _| Ok(()),
            );
            let resource = list.iter().fold(resource, |resource, (command, pointer)| {
                resource.shown_once(command, pointer)
            });
            problems(&resource.spec, &resource.calls).join("; ")
        };
        assert_eq!(once(&[("create", "/secret"), ("reset", "/secret")]), "");
        assert!(once(&[("update", "/secret")]).contains("not `create` or an action"));
        assert!(once(&[("create", "/*/secret")]).contains("one secret"));
        assert!(once(&[("create", "/secret"), ("create", "/key")]).contains("one file"));
    }

    #[test]
    fn a_filter_is_a_flag_of_its_own() {
        let flag = |name: &'static str| Arg::new(name).long(name);
        let mistakes = |filters: Vec<Arg>| found(&resource().filters(filters));
        // A field may have the same flag, which `list` does not have.
        let role = resource().fields([Field::text("role", "Role")]);
        let role = role.filters([flag("role"), flag("all-roles").action(ArgAction::SetTrue)]);
        assert_eq!(found(&role), "");
        for common in command::common_flags() {
            let name = common.get_id().to_string();
            let same = Arg::new(name.clone()).long(name.clone());
            let problem = mistakes(vec![same]);
            assert!(problem.contains(&format!("`--{name}` is a common flag")));
        }
        for (filters, problem) in [
            (vec![flag("a"), flag("a")], "`--a` is there twice"),
            (vec![Arg::new("a").long("limit")], "not a flag of that name"),
            (vec![Arg::new("a")], "not a flag of that name"),
            (vec![flag("a").required(true)], "be optional"),
            (vec![flag("a").default_value("b")], "no default"),
            (vec![flag("a").action(ArgAction::Append)], "one value"),
            (vec![flag("a").num_args(1..)], "one value"),
            (vec![flag("a").num_args(0..=1)], "one value"),
            (vec![flag("a").value_delimiter(',')], "one value"),
        ] {
            let found = mistakes(filters);
            assert!(found.contains(problem), "{problem}: {found}");
        }
        let no_list = unlisted(Identity::name("/name")).filters([flag("a")]);
        assert!(found(&no_list).contains("need a `list` call"));
    }

    #[test]
    fn a_name_beside_an_id_needs_a_list_to_be_found_in() {
        let id = Identity::id(IdForm::Uuid, "/id");
        assert!(found(&unlisted(id.named("/name"))).contains("found by its name"));
        assert_eq!(found(&unlisted(id)), "");
        // The API's own calls take the name.
        assert_eq!(found(&unlisted(Identity::name("/name"))), "");
        let listed = resource().get(async |_, _| Ok(Value::Null));
        assert_eq!(found(&listed), "");
    }

    /// It has only `get`.
    fn unlisted(identity: Identity) -> Resource<Client> {
        let names = Names {
            name: "things",
            one: "thing",
            about: "Things",
        };
        Resource::new(names, identity, Service::Strata, Ok::<Client, _>)
            .get(async |_, _| Ok(Value::Null))
    }

    #[test]
    fn a_wrong_description_does_not_build() {
        let area = Area::new("area", "Area").resource(resource().fields([Field::text("all", "")]));
        let built = catch_unwind(AssertUnwindSafe(|| area.command()));
        assert!(built.is_err());
    }

    /// As the SDK's types are: it needs some fields, knows others and keeps the rest.
    #[derive(Serialize, Deserialize)]
    struct Answer {
        id: String,
        name: String,
        revision: Option<u64>,
        policy: Map<String, Value>,
        servers: Option<Vec<Server>>,
        headers: Option<std::collections::BTreeMap<String, Server>>,
        anything: Option<JsonValue>,
        #[serde(flatten)]
        rest: Map<String, Value>,
    }

    #[derive(Serialize, Deserialize)]
    struct Server {
        host: String,
        key: Option<String>,
    }

    fn typed(identity: Identity) -> Resource<Client> {
        let names = Names {
            name: "things",
            one: "thing",
            about: "Things",
        };
        Resource::new(names, identity, Service::Strata, Ok::<Client, _>)
            .list(async |_, _| Ok(Vec::<Answer>::new()))
    }

    fn found(resource: &Resource<Client>) -> String {
        problems(&resource.spec, &resource.calls).join("; ")
    }

    const RIGHT: Identity = Identity::id(IdForm::Uuid, "/id").named("/name");

    #[test]
    fn every_pointer_is_looked_for_in_the_types_of_the_answers() {
        let right = typed(RIGHT)
            .version("/revision")
            .fields([Field::read_only("policy")])
            .secret_at("/servers/*/key", WhenUnchanged::SendBack)
            .secret_at("/headers/*/key", WhenUnchanged::SendBack)
            .secret_at("/anything/a/b", WhenUnchanged::SendBack);
        assert_eq!(found(&right), "");

        let secret = |pointer| typed(RIGHT).secret_at(pointer, WhenUnchanged::LeaveOut);
        for (wrong, pointer) in [
            (
                typed(Identity::id(IdForm::Uuid, "/idd").named("/name")),
                "/idd",
            ),
            (
                typed(Identity::id(IdForm::Uuid, "/id").named("/nam")),
                "/nam",
            ),
            (typed(RIGHT).version("/revison"), "/revison"),
            (typed(RIGHT).fields([Field::read_only("polcy")]), "/polcy"),
            (secret("/kye"), "/kye"),
            (secret("/servers/*/kye"), "/servers/*/kye"),
            (secret("/headers/*/kye"), "/headers/*/kye"),
            (secret("/severs/*/key"), "/severs/*/key"),
            (secret("/id/*/key"), "/id/*/key"),
        ] {
            let found = found(&wrong);
            assert!(
                found.contains(&format!("the field `{pointer}`;")),
                "{pointer}: {found}"
            );
        }
        assert_eq!(found(&secret("/kye").untyped("/kye")), "");
    }

    #[test]
    fn a_typo_is_found_where_the_body_needs_a_field_without_a_flag() {
        let create = |flag| {
            let resource = typed(RIGHT).create(async |_, body: Answer| Ok(body));
            found(&resource.fields([Field::integer(flag, "Revision")]))
        };
        assert_eq!(create("revision"), "");
        assert!(create("revison").contains("`/revison`"));
    }

    #[test]
    fn a_call_that_takes_a_whole_item_is_not_an_update() {
        let whole = typed(RIGHT).update(async |_, _, body: Answer| Ok(body));
        let problem = found(&whole);
        assert!(problem.contains("missing field `id`"), "{problem}");
        assert!(problem.contains("`replace`"), "{problem}");

        #[derive(Serialize, Deserialize)]
        struct Changes {
            name: Option<String>,
            revision: u64,
        }
        let changes = |resource: Resource<Client>| {
            found(&resource.update(async |_, _, body: Changes| Ok(body)))
        };
        assert_eq!(changes(typed(RIGHT).version("/revision")), "");
        assert!(changes(typed(RIGHT)).contains("missing field `revision`"));
    }

    #[test]
    fn only_a_resource_that_does_nothing_but_create_can_do_without_finding_items() {
        let names = Names {
            name: "things",
            one: "thing",
            about: "Things",
        };
        let users =
            Resource::<Client>::new(names, Identity::name("/email"), Service::Strata, Ok::<_, _>)
                .fields([Field::text("email", "Email address").required()])
                .create(async |_, body: Value| Ok(body));
        assert_eq!(found(&users), "");
        let users = users.delete(async |_, _| Ok(()));
        let problems = found(&users);
        assert!(problems.contains("needs a `get` or a `list`"), "{problems}");
        assert!(problems.contains("`/email` is there twice"), "{problems}");
    }

    #[test]
    fn a_name_that_a_change_does_not_take_is_found() {
        #[derive(Serialize, Deserialize)]
        struct Changes {
            id: Option<String>,
        }
        let changes =
            |identity| found(&typed(identity).update(async |_, _, body: Changes| Ok(body)));
        assert!(changes(RIGHT).contains("add `name_is_fixed`"));
        assert_eq!(changes(RIGHT.name_is_fixed()), "");
    }

    /// Some of the SDK's types say only that something is wrong.
    struct Terse;

    impl Serialize for Terse {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.serialize_unit()
        }
    }

    impl<'de> Deserialize<'de> for Terse {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let value = Value::deserialize(deserializer)?;
            let read = serde_json::from_value::<Body>(value);
            read.map(|_| Self)
                .map_err(|_| serde::de::Error::custom("it does not fit"))
        }
    }

    #[test]
    fn a_type_that_does_not_say_what_is_wrong_is_tried_on_a_whole_item() {
        let create = |flag| {
            let resource = resource().create(async |_, _: Terse| Ok(Terse));
            found(&resource.fields([Field::integer(flag, "Size")]))
        };
        assert_eq!(create("size"), "");
        assert!(create("siez").contains("`/siez`"));

        let whole = resource().update(async |_, _, _: Terse| Ok(Terse));
        assert!(found(&whole).contains("`replace`"));
    }
}

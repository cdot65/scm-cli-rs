//! Finds the mistakes in a description that the compiler cannot find.

use std::collections::HashSet;

use clap::ArgAction;
use serde_json::{Value, json};

use super::api::{Api, Offers, Probe, Shape};
use super::describe::{Field, IdForm, Identity, Kind};
use super::parent::{Parent, takes_only_an_id};
use super::{Spec, ToldBy, WorkspaceForm, command, guess, item};

#[cfg(test)]
thread_local! {
    /// The resources whose descriptions this thread has checked.
    static CHECKED: std::cell::RefCell<Vec<(&'static str, &'static str)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The resources whose descriptions are checked while `build` makes commands: the name and what it is about, because
/// two areas can have different resources with the same name. It has a thread of its own, so that no other test counts.
#[cfg(test)]
pub(crate) fn checked_by(build: fn() -> clap::Command) -> Vec<(&'static str, &'static str)> {
    let thread = std::thread::spawn(move || {
        build();
        CHECKED.take()
    });
    thread.join().unwrap()
}

/// The mistakes in a description that the compiler cannot find.
pub(super) fn problems(spec: &Spec, api: &dyn Api) -> Vec<String> {
    #[cfg(test)]
    CHECKED.with_borrow_mut(|checked| checked.push((spec.names.name, spec.names.about)));
    let offers = api.offers();
    let mut found = Vec::new();
    let mut check = |right: bool, problem: String| {
        if !right {
            found.push(problem);
        }
    };
    let can_find = offers.get || offers.list.is_some();
    let has_actions = !spec.actions.is_empty() || !spec.item_lists.is_empty();
    let needs_item = offers.update || offers.replace || offers.delete || has_actions;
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
    let can_be_named = has_name_and_id || spec.identity.is_some_and(|it| it.form.is_none());
    check(
        !offers.get || offers.list.is_some() || !has_name_and_id,
        "it needs a `list` call, or no item can be found by its name".into(),
    );
    check(
        !spec.id_changes() || has_name_and_id,
        "an ID that changes needs a name beside it, or nothing finds the item again".into(),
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
    let mut days = spec.days.iter();
    check(
        days.all(|flag| flag.get_id() == "days" && offers.list.is_some()),
        "its window needs a `list` call and the flag from `flags::days`".into(),
    );
    check(
        !spec.has_start_and_end || offers.list.is_some(),
        "its times need a `list` call".into(),
    );
    let is_any = |id: Identity| id.form.is_none_or(|form| form == IdForm::Any);
    check(
        !spec.bad_request_is_missing || (offers.get && !spec.identity.is_none_or(is_any)),
        "HTTP 400 can only stand for an unknown ID if IDs have a form of their own and there is a `get` call"
            .into(),
    );
    let apart = spec.identity.map_or(&[][..], |id| id.told_apart_by);
    check(
        apart.iter().all(|pointer| pointer.starts_with('/')) && (apart.is_empty() || !offers.get),
        "an ID that several items can have needs JSON Pointers to tell them apart, and no `get` call by the \
         ID alone"
            .into(),
    );
    check(
        !spec.identity.is_some_and(|id| id.id_is_shared) || !offers.get,
        "an ID that several items share finds none of them, so there can be no `get` call".into(),
    );
    let parent = spec.parent.as_deref();
    let parent_flag = parent.map(|parent| parent.flag);
    if let Some(flag) = parent_flag {
        check(
            !reserved.iter().any(|reserved| reserved == flag),
            format!("`--{flag}` is a common flag"),
        );
    }
    let of_items = spec.item_lists.iter().map(|list| &list.command);
    let lists = of_items.map(|command| command.get_arguments().collect());
    for list in lists.chain([spec.filters.iter().collect::<Vec<_>>()]) {
        let mut filters: HashSet<&str> = parent_flag.into_iter().collect();
        for filter in list {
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
            let takes_one = matches!(
                filter.get_action(),
                ArgAction::Set | ArgAction::SetTrue | ArgAction::Append
            ) && filter.get_num_args().is_none_or(|count| count == 1.into())
                && filter.get_value_delimiter().is_none();
            check(
                takes_one && !filter.is_required_set() && filter.get_default_values().is_empty(),
                format!(
                    "the filter `--{id}` must take one value each time, be optional and have no default"
                ),
            );
        }
    }
    for (name, _) in &spec.only_requested {
        let mut actions = spec.actions.iter();
        check(
            actions.any(|(action, _)| action.get_name() == *name),
            format!("`{name}` is only requested, but it is no action"),
        );
    }
    for name in &spec.sends_item {
        let mut actions = spec.actions.iter();
        check(
            actions.any(|(action, _)| action.get_name() == *name) && offers.get && offers.update,
            format!(
                "`{name}` sends the item again, so it has to be an action, with calls of `get` and `update`"
            ),
        );
    }
    for place in &spec.places {
        let mut actions = spec.actions.iter();
        let action = actions.find(|(action, _)| action.get_name() == place.action);
        let has_flag = action.is_some_and(|(action, _)| {
            let mut flags = action.get_arguments();
            flags.any(|flag| flag.get_id() == place.flag)
        });
        check(
            has_flag && (!place.names_another || (can_be_named && offers.list.is_some())),
            format!(
                "`--{}` says where `{}` puts an item, so it has to be a flag of that action, and one that names \
                 another item needs items with a name and a `list` call",
                place.flag, place.action
            ),
        );
    }
    check(
        !spec.has_rulebase || (offers.list.is_some() && !spec.containers.is_empty()),
        "a rulebase needs containers and a `list` call, which tells whether a rule is in it".into(),
    );
    check(
        spec.no_new_in_post.is_none() || (spec.has_rulebase && offers.create),
        "only a rulebase can take no new rule, and that needs a `create` call".into(),
    );
    check(
        spec.order_note.is_none() || offers.create,
        "a note on the order needs a `create` call".into(),
    );
    for (name, _) in &spec.action_notes {
        let mut actions = spec.actions.iter();
        check(
            actions.any(|(action, _)| action.get_name() == *name),
            format!("there is a note on `{name}`, but it is no action"),
        );
    }
    check(
        !spec.no_get || (offers.list.is_some() && !offers.get),
        "to switch off `get`, leave out its call, and have a `list` call".into(),
    );
    check(
        !spec.no_export || command::can_import(spec, offers),
        "there is no `export` to switch off".into(),
    );
    check(
        spec.test.is_none() || offers.create || offers.update || offers.replace,
        "a test of what is saved needs a call that saves something".into(),
    );
    check(
        spec.draft.is_none() || offers.create || offers.update || offers.replace,
        "a run of what is saved needs a call that saves something".into(),
    );
    check(
        !spec.has_published || (offers.list.is_some() && offers.get && spec.identity.is_some()),
        "what is published needs a `list` and a `get` call that can ask for it".into(),
    );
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
    let mut flags: Vec<String> = parent_flag.map(str::to_owned).into_iter().collect();
    let mut pointers = Vec::new();
    for field in &spec.fields {
        check(
            !field.one_by_one
                || (matches!(field.kind, Kind::Texts)
                    && !field.only_on_create
                    && (offers.update || offers.replace)
                    && !spec.update_from_file),
            format!(
                "`--{}` changes one by one, so it must be a `Field::texts` that `update` sets, and only with flags",
                field.flag
            ),
        );
        for flag in field.flag_ids().into_iter().chain(field.single_flag_ids()) {
            check(
                !reserved.contains(&flag) || (flag == "name" && spec.identity.is_none()),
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
        if let Some(or) = field.or {
            check(or.starts_with('/'), format!("`{or}` is not a JSON Pointer"));
            check(
                matches!(field.kind, Kind::ReadOnly | Kind::InFile),
                format!(
                    "`{pointer}` can be in two places, so it must be only a `Field::read_only` or a \
                     `Field::only_in_file`"
                ),
            );
        }
        check(
            !field.never_returned || (field.required && matches!(field.kind, Kind::Text)),
            format!("`{pointer}` is never returned, so it must be a required `Field::text`"),
        );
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
        .chain(own.iter().copied())
        .chain(spec.deleted_mark);
    let more = spec.secrets.iter().map(|rule| rule.pointer);
    for pointer in every_pointer
        .chain(more)
        .chain(spec.addresses.iter().copied())
        .chain(spec.addresses_or_names.iter().copied())
    {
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
    for (name, pointer, _) in &spec.shown_if_sent {
        check(
            spec.shown_once(name).len() > spec.shown_if_sent(name).len(),
            format!("`{name}` need not show `{pointer}`, nor any other secret"),
        );
    }
    for (name, _) in &spec.if_lost {
        let is_create = *name == "create" && offers.create && !command::can_import(spec, offers);
        check(
            is_create || !spec.shown_once(name).is_empty(),
            format!(
                "`if_lost` is for `{name}`, which shows no secret once and is no `create` without `import`"
            ),
        );
    }
    if let Some(lookup) = &spec.lookup {
        let field = |pointer: &str| spec.fields.iter().find(|field| field.pointer == pointer);
        let (secret, by) = (field(lookup.secret), field(lookup.by));
        let is_group = secret.zip(by).is_some_and(|(secret, by)| {
            matches!((&secret.kind, &by.kind), (Kind::Secret(_), Kind::Text))
                && secret.required
                && secret.group.is_some()
                && secret.group == by.group
        });
        check(
            is_group && offers.create,
            format!(
                "to look up `{}` by `{}`, `create` needs a secret and a text field for them in one required \
                 group",
                lookup.secret, lookup.by
            ),
        );
        let of = &lookup.spec;
        let is_secret = of.secrets.iter().any(|rule| rule.pointer == lookup.secret)
            || of.fields.iter().any(|field| {
                field.pointer == lookup.secret && matches!(field.kind, Kind::Secret(_))
            });
        check(
            is_secret,
            format!(
                "the other resource does not name the secret `{}`",
                lookup.secret
            ),
        );
        let has_only_a_name = of.identity.is_some_and(|identity| identity.form.is_none());
        check(
            has_only_a_name
                && of.scopes.is_empty()
                && of.containers.is_empty()
                && of.parent.is_none(),
            "what is looked up must have a name and no ID, and be found without another flag"
                .into(),
        );
        check(
            !command::can_import(spec, offers),
            "`import` cannot look up a secret yet".into(),
        );
    }
    for reference in &spec.references {
        let at = reference.at;
        let is_field = spec.fields.iter().any(|field| {
            field.pointer == at
                && match reference.is_list {
                    true => matches!(field.kind, Kind::Texts),
                    false => matches!(field.kind, Kind::Text) && field.only_on_create,
                }
        });
        let kind = match reference.is_list {
            true => "other items, so it must be a `Field::texts`",
            false => "another item, so it must be a text field that only `create` sets",
        };
        check(
            is_field && offers.create,
            format!("`{at}` refers to {kind}"),
        );
        check(
            !reference.is_id_enough || reference.takes.is_empty(),
            format!("without a look at what `{at}` refers to, nothing can be taken from it"),
        );
        let of = &reference.spec;
        let is_same_region = of.has_region_of_tenant && spec.has_region_of_tenant;
        let mut scopes = of.scopes.iter();
        check(
            of.service == spec.service
                && of.identity.is_some_and(|identity| identity.form.is_some())
                && scopes.all(|flag| is_same_region && flag.get_id() == "region")
                && of.containers.is_empty()
                && of.parent.is_none()
                && reference.api.offers().list.is_some(),
            format!(
                "what `{at}` refers to must have an ID, be on the same host and be found in a list without another \
                 flag"
            ),
        );
    }
    if let Some((at, _)) = spec.workspaces_at {
        let mut fields = spec.fields.iter();
        check(
            fields.any(|field| field.pointer == at && matches!(field.kind, Kind::Texts))
                && !offers.replace,
            format!(
                "`{at}` has workspaces, so it must be a `Field::texts`, without a `replace` call"
            ),
        );
    }
    check(
        spec.difference_note.is_none() || offers.update || offers.replace,
        "a note on what a change does needs an `update` or a `replace` call".into(),
    );
    check(
        spec.check_flags.is_none() || offers.update || offers.replace,
        "a check of the flags of `update` needs an `update` or a `replace` call".into(),
    );
    check(
        (spec.check_among_all.is_none() && spec.delete_warning_among_all.is_none())
            || (offers.list.is_some() && spec.containers.is_empty()),
        "a look at all items needs a `list` call, and items that live in no container".into(),
    );
    check(
        spec.asks.is_none() || offers.update || offers.replace,
        "only an `update` or a `replace` call can ask before a change".into(),
    );
    // One question cannot say what a file does to each of its items.
    check(
        spec.asks.is_none()
            || spec.identity.is_none()
            || spec.no_export
            || !command::can_import(spec, offers),
        "an `import` of several items cannot ask before a change".into(),
    );
    for (secret, shown) in &spec.fingerprints {
        let field = |pointer: &str| spec.fields.iter().find(|field| field.pointer == pointer);
        check(
            spec.has_receipts
                && (spec.secrets.iter().any(|rule| rule.pointer == *secret)
                    || field(secret).is_some_and(|field| matches!(field.kind, Kind::Secret(_))))
                && field(shown).is_some_and(|field| matches!(field.kind, Kind::ReadOnly)),
            format!(
                "to tell `{secret}` by `{shown}`, it needs a secret and a read-only field there, and answers with a \
                 receipt"
            ),
        );
    }
    for field in spec.fields.iter().filter(|field| field.must_stay) {
        check(
            spec.has_receipts && matches!(field.kind, Kind::ReadOnly),
            format!(
                "only a read-only field of a resource that answers with a receipt can be one that must stay, not `{}`",
                field.pointer
            ),
        );
    }
    for (name, pointer) in &spec.updated_by {
        let mut actions = spec.actions.iter();
        let mut fields = spec.fields.iter();
        let is_right = match pointer {
            Some(at) => {
                ((*name == "create" && offers.create) || (*name == "update" && offers.update))
                    && fields
                        .any(|field| field.pointer == *at && matches!(field.kind, Kind::ReadOnly))
            }
            None => {
                (*name == "delete" && offers.delete)
                    || actions.any(|(action, _)| action.get_name() == *name)
            }
        };
        check(
            is_right,
            format!(
                "`{name}` cannot say who makes the change: use `updated_by` for `delete` and an action, and \
                 `updated_by_at` for `create` and `update`, with a `Field::read_only`"
            ),
        );
        check(
            spec.no_export || !command::can_import(spec, offers),
            "`import` cannot say who makes a change yet, so it needs `without_export`".into(),
        );
    }
    check(
        !spec.deleted_by_name || (offers.delete && offers.list.is_some() && has_name_and_id),
        "only an item with an ID, a name and a `list` call can be `deleted_by_name`".into(),
    );
    check(
        spec.deleted_mark.is_none() || (offers.delete && offers.get),
        "an item that is `deleted_softly` or `deleted_when` needs a `delete` call, and a `get` call that shows its mark".into(),
    );
    check(
        spec.largest_answer.is_none()
            || spec.workspace != Some(WorkspaceForm::ScopeName(ToldBy::Transport)),
        "a resource whose requests name the scope of a workspace cannot have larger answers yet"
            .into(),
    );
    check(
        spec.deletion_requested.is_none() || (offers.delete && spec.deleted_mark.is_none()),
        "`deletion_only_requested` needs a `delete` call, and no mark of `deleted_softly`".into(),
    );
    check(
        !spec.finds_new || (offers.create && offers.list.is_some() && has_name_and_id),
        "to find a new item by its name, it needs a `create` call, a `list` call, a name and an ID"
            .into(),
    );
    check(
        !spec.names_new
            || (offers.create
                && spec.has_receipts
                && spec.identity.is_some_and(|identity| identity.form.is_none())),
        "`names_new_itself` needs a `create` call that answers with a receipt, and items with only a name".into(),
    );
    check(
        !spec.update_from_file || (offers.update && !offers.replace),
        "only an `update` call without a `replace` call can take its changes from a file".into(),
    );
    check(
        !api.checks_new()
            || (offers.create && (spec.no_export || !command::can_import(spec, offers))),
        "`check_new` needs a `create` without `import`, whose dry run would not ask it".into(),
    );
    check(
        !spec.identity.is_some_and(|identity| identity.id_is_given)
            || (offers.create
                && spec.takes_a_file_to_create()
                && (spec.no_export || !command::can_import(spec, offers))),
        "an ID that the user gives needs a `create` that takes only a file, and no `import`".into(),
    );
    check(
        !spec.create_needs_file || offers.create,
        "there is no `create` that could need a file".into(),
    );
    for (name, _) in &spec.plans {
        let mut actions = spec.actions.iter();
        let is_create = *name == "create" && offers.create && !command::can_import(spec, offers);
        check(
            is_create || actions.any(|(action, _)| action.get_name() == *name),
            format!(
                "there is a plan for `{name}`, which is no action and no `create` without `import`"
            ),
        );
    }
    for (name, pointer) in &spec.saved_beside {
        check(
            pointer.starts_with('/') && !pointer.contains('*') && !guess::is_suspect(pointer),
            format!(
                "`{pointer}` is saved beside secrets, but it is no JSON Pointer or looks like a secret"
            ),
        );
        check(
            spec.shown_once(name).len() > 1,
            format!(
                "`{pointer}` is saved beside secrets, but `{name}` shows only one secret or none"
            ),
        );
    }
    let saved: Vec<_> = spec.shown_once.iter().chain(&spec.saved_beside).collect();
    for (index, (name, pointer)) in saved.iter().enumerate() {
        let is_in = |one: &str, other: &str| format!("{one}/").starts_with(&format!("{other}/"));
        let mut others = saved[index + 1..].iter().filter(|(other, _)| other == name);
        check(
            !others.any(|(_, other)| is_in(other, pointer) || is_in(pointer, other)),
            format!("`{name}` saves `{pointer}` and something else in the same place of its file"),
        );
    }
    let secret_fields = spec
        .fields
        .iter()
        .filter(|field| matches!(field.kind, Kind::Secret(_)));
    let secrets: Vec<&str> = secret_fields
        .map(|field| field.pointer.as_str())
        .chain(spec.secrets.iter().map(|rule| rule.pointer))
        .chain(spec.shown_once.iter().map(|(_, pointer)| *pointer))
        .collect();
    for pointer in spec.addresses.iter().chain(&spec.addresses_or_names) {
        let mut perhaps = spec.secrets.iter().filter(|rule| rule.has_condition());
        check(
            // An address can be a secret as a whole only sometimes, such as with a key in its path.
            !secrets.contains(pointer) || perhaps.any(|rule| rule.pointer == *pointer),
            format!("`{pointer}` is a secret as a whole, so it needs no `address_at`"),
        );
        let mut fields = spec.fields.iter().filter(|field| field.pointer == *pointer);
        check(
            fields.all(|field| matches!(field.kind, Kind::Text | Kind::ReadOnly | Kind::InFile)),
            format!("`{pointer}` is an address, so it must be a text"),
        );
    }
    for pointer in &spec.public {
        check(
            pointer.starts_with('/') && !secrets.contains(pointer),
            format!("`{pointer}` cannot be public: it is a secret or not a JSON Pointer"),
        );
        check(
            // Names that anybody can choose can look like one.
            pointer.ends_with("/*") || guess::is_suspect(pointer),
            format!("`{pointer}` is shown anyway, so it needs no `public_at`"),
        );
    }
    let texts = spec.fields.iter().filter(|field| {
        // Only a text is taken for a secret.
        !matches!(field.kind, Kind::Integer | Kind::Number | Kind::Boolean)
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
    for field in &spec.fields {
        let Some(object) = field.object else {
            continue;
        };
        let inside = |pointer: &str| format!("{pointer}/").starts_with(&format!("{object}/"));
        // Without a group, it goes with the field of a group that has the same object.
        let mut owners = spec.fields.iter().filter(|owner| owner.group.is_some());
        let owner = match field.group {
            Some(_) => Some(field),
            None => owners.find(|owner| field.required && owner.object == Some(object)),
        };
        let others = || {
            let fields = spec.fields.iter();
            fields.filter(|other| {
                owner.is_some_and(|owner| other.group == owner.group && other.flag != owner.flag)
            })
        };
        check(
            object.starts_with('/')
                && field.pointer != object
                && inside(&field.pointer)
                && owner.is_some()
                && !others().any(|other| inside(other.place())),
            format!(
                "`{object}` has to be an object around `{}` that no other field of its group is in",
                field.pointer
            ),
        );
        check(
            field.group.is_some() || others().all(|other| other.flag_ids().is_empty()),
            format!(
                "`create` would always ask for `{}`, although a flag can give another object than `{object}`",
                field.pointer
            ),
        );
    }
    if let Some(pointer) = spec.parent_at {
        let mut fields = spec.fields.iter();
        check(
            parent.is_some_and(|parent| !parent.only_to_list),
            format!("there is no `parent` whose ID could be at `{pointer}`"),
        );
        check(
            fields.any(|field| field.pointer == pointer && matches!(field.kind, Kind::ReadOnly)),
            format!("`{pointer}` has the ID of the parent, so it must be a `Field::read_only`"),
        );
    }
    let identity = spec.identity;
    let is_in_one_list = offers.list.is_some() && spec.containers.is_empty();
    let is_found_again = (offers.get || is_in_one_list) && !spec.id_changes();
    let mut fields = spec.fields.iter();
    check(
        !spec.has_receipts
            || ((offers.create || offers.update || offers.replace)
                && is_found_again
                && (!offers.create || identity.is_some())
                && !fields.any(|field| matches!(field.kind, Kind::InFile) && field.or.is_some())),
        "an item whose write answers with a receipt needs a `get` call or one list of all, an ID that stays the same, and no field \
         that the service returns in another place than it takes"
            .into(),
    );
    if let Some(parent) = parent {
        found.extend(parent_problems(spec, offers, parent));
    }
    if found.is_empty() {
        found.extend(unknown_fields(spec, api.types()));
        found.extend(needs_whole_item(spec, api.types()));
    }
    found
}

/// Why the parent could not be found, or would be looked for in another place than the items.
fn parent_problems(spec: &Spec, offers: Offers, parent: &Parent) -> Vec<String> {
    let flag = parent.flag;
    let only_id = takes_only_an_id(flag);
    let of = &parent.spec;
    let mut found = Vec::new();
    let mut check = |right: bool, problem: String| {
        if !right {
            found.push(problem);
        }
    };
    if only_id {
        let form = of.identity.and_then(|identity| identity.form);
        check(
            form.is_some(),
            format!("the parent of `--{flag}` has no ID"),
        );
    } else {
        let name = of.identity.and_then(|identity| identity.name_pointer());
        check(
            name.is_some(),
            format!("the parent of `--{flag}` has no name, so the flag must end in `-id`"),
        );
    }
    for scope in &of.scopes {
        let id = scope.get_id();
        check(
            spec.scopes.iter().any(|own| own.get_id() == id),
            format!("the parent has `--{id}`, so these items need `--{id}` too"),
        );
    }
    if let (Some(own), Some(other)) = (spec.workspace, of.workspace) {
        check(
            own == other,
            "the parent takes another form of the workspace, which would be looked up twice".into(),
        );
    }
    check(
        of.containers.is_empty(),
        "a parent cannot live in a container yet".into(),
    );
    if let Some(above) = &of.parent {
        check(
            above.only_to_list && only_id && parent.api.offers().get,
            format!("the parent of `--{flag}` needs a parent itself, which nobody can give"),
        );
    }
    let has_name = spec
        .identity
        .is_some_and(|identity| identity.name.is_some());
    check(
        !parent.only_to_list || (offers.get && !has_name),
        format!("without `--{flag}`, an item must be found by its ID alone, with a `get` call"),
    );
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
        .chain(spec.fields.iter().filter_map(|field| field.or))
        .chain(spec.secrets.iter().map(|rule| rule.pointer))
        .filter(|pointer| !pointer.ends_with("/**"))
        .chain(spec.shown_once("create"))
        .chain(spec.public.iter().copied())
        .chain(spec.version)
        .chain(spec.deleted_mark)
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

/// A type for `update` that does not take an empty change is most likely one for a whole item. The ID of
/// the parent is no change.
fn needs_whole_item(spec: &Spec, types: &[(Shape, Probe)]) -> Option<String> {
    let (_, probe) = types.iter().find(|(shape, _)| *shape == Shape::Update)?;
    let mut empty = json!({});
    if let Some(pointer) = spec.parent_at {
        item::set(&mut empty, pointer, "sample".into());
    }
    let error = probe(&empty.to_string()).err()?;
    // It may be the description that puts in the rest of the item.
    let mut whole = empty.clone();
    let is_finished = spec
        .prepare
        .is_some_and(|prepare| prepare(&mut whole, Some(&sample(spec))).is_ok());
    if is_finished && probe(&whole.to_string()).is_ok() {
        return None;
    }
    let takes_version = spec.version.is_some_and(|pointer| {
        [json!(1), json!("a")].into_iter().any(|version| {
            let mut change = empty.clone();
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

    use clap::{Arg, ArgMatches};
    use scm_sdk::Client;
    use scm_sdk::data::JsonValue;
    use serde::{Deserialize, Serialize};
    use serde_json::Map;

    use super::*;
    use crate::resource::{
        Area, Entries, IdForm, Identity, Names, Need, Resource, Shows, WhenUnchanged,
    };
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
    fn only_an_object_with_nothing_but_kinds_has_kinds_by_its_keys() {
        let field = |at: &'static str| Field::only_in_file("a").at(at);
        let one = |at| field(at).one_of("x");
        let kinds = |fields: Vec<Field>| {
            let resource = resource().fields(fields);
            let groups = resource.spec.kind_groups();
            groups.first().map(|(_, at)| at.to_string())
        };
        let found = Some("/kind".to_owned());
        assert_eq!(kinds(vec![one("/kind/a"), one("/kind/b")]), found);
        let port = one("/kind/a/port").in_object("/kind/a");
        let inside = field("/kind/a/source");
        assert_eq!(kinds(vec![port, one("/kind/b"), inside]), found);
        let outer = field("/kind").one_of("y");
        assert_eq!(kinds(vec![outer, one("/kind/a"), one("/kind/b")]), found);
        for fields in [
            vec![one("/a"), one("/b")],
            vec![one("/kind/a"), one("/b")],
            vec![one("/kind/a"), one("/other/b")],
            vec![one("/kind/a"), one("/kind/b"), field("/kind/ordinary")],
        ] {
            assert_eq!(kinds(fields), None);
        }
    }

    #[test]
    fn a_right_description_has_no_problems() {
        assert_eq!(mistakes([Field::integer("size", "Size")]), "");
    }

    #[test]
    fn a_mark_of_a_deletion_needs_its_calls_and_no_typo() {
        let get = async |_: Client, _: String| {
            Err::<Answer, _>(scm_sdk::Error::new(scm_sdk::ErrorKind::Decode))
        };
        let marked = |mark| typed(RIGHT).deleted_softly(mark);
        let with_both = |mark| found(&marked(mark).get(get).delete(async |_, _| Ok(())));
        assert_eq!(with_both("/revision"), "");
        assert!(with_both("revision").contains("not a JSON Pointer"));
        assert!(with_both("/revison").contains("the field `/revison`;"));
        assert!(found(&marked("/revision").get(get)).contains("needs a `delete` call"));
        let without_get = marked("/revision").delete(async |_, _| Ok(()));
        assert!(found(&without_get).contains("a `get` call"));
    }

    #[test]
    fn a_file_with_changes_is_for_an_api_that_takes_only_those() {
        let update = || resource().update(async |_, _, body: Value| Ok(body));
        assert_eq!(found(&update().update_from_file()), "");
        let whole = update().replace(async |_, _, body: Value| Ok(body));
        for wrong in [resource(), whole] {
            assert!(found(&wrong.update_from_file()).contains("changes from a file"));
        }
    }

    #[test]
    fn the_other_place_of_a_field_is_no_typo_and_never_sent() {
        let with = |field: Field| found(&typed(RIGHT).fields([field]));
        let maker = || Field::read_only("maker").at("/revision");
        assert_eq!(with(maker().or_at("/id")), "");
        assert!(with(maker().or_at("/revison")).contains("the field `/revison`;"));
        assert!(with(maker().or_at("id")).contains("`id` is not a JSON Pointer"));
        let in_file = || Field::only_in_file("maker").at("/revision");
        assert_eq!(with(in_file().or_at("/id")), "");
        assert!(with(in_file().or_at("/revison")).contains("the field `/revison`;"));
        let sent = Field::integer("size", "Size").or_at("/id");
        assert!(with(sent).contains("must be only a `Field::read_only`"));
    }

    #[test]
    fn a_plan_needs_its_action() {
        let resource = resource().plan("detahc", |_, _| Ok(String::new()));
        let problems = problems(&resource.spec, &resource.calls).join("; ");
        assert!(problems.contains("a plan for `detahc`"), "{problems}");
    }

    /// An `import` would create an item without it.
    #[test]
    fn a_plan_for_create_needs_a_create_without_import() {
        let plan =
            |resource: Resource<Client>| found(&resource.plan("create", |_, _| Ok(String::new())));
        let new = || resource().create(async |_, body: Value| Ok(body));
        assert_eq!(plan(new()), "");
        assert!(plan(resource()).contains("a plan for `create`"));
        let with_import = new().replace(async |_, _, body: Value| Ok(body));
        assert!(plan(with_import).contains("a plan for `create`"));
    }

    /// The dry run of an `import` would not ask it.
    #[test]
    fn a_look_before_create_needs_a_create_without_import() {
        let checked = |resource: Resource<Client>| found(&resource.check_new(async |_, _| Ok(())));
        let new = || resource().create(async |_, body: Value| Ok(body));
        assert_eq!(checked(new()), "");
        assert!(checked(resource()).contains("`check_new` needs"));
        let with_import = || new().replace(async |_, _, body: Value| Ok(body));
        assert!(checked(with_import()).contains("`check_new` needs"));
        assert_eq!(checked(with_import().without_export()), "");
        let problems = found(&resource().create_needs_file());
        assert!(problems.contains("no `create`"), "{problems}");
    }

    #[test]
    fn an_id_that_the_user_gives_needs_a_file() {
        let given = |resource: Resource<Client>| {
            let mut resource = resource;
            let identity = Identity::id(IdForm::Any, "/id").named("/name");
            resource.spec.identity = Some(identity.id_is_given());
            found(&resource)
        };
        let new = || resource().create(async |_, body: Value| Ok(body));
        assert_eq!(given(new().create_needs_file()), "");
        let with_import = new().create_needs_file();
        let with_import = with_import.replace(async |_, _, body: Value| Ok(body));
        let without = || new().replace(async |_, _, body: Value| Ok(body));
        assert_eq!(given(without().create_needs_file().without_export()), "");
        for wrong in [resource(), new(), with_import] {
            assert!(given(wrong).contains("an ID that the user gives"));
        }
    }

    #[test]
    fn only_a_command_that_can_say_who_makes_the_change_is_told_to() {
        let changing = || {
            resource()
                .create(async |_, body: Value| Ok(body))
                .delete(async |_, _| Ok(()))
                .fields([Field::read_only("made-by"), Field::text("note", "A note")])
        };
        let right = changing()
            .updated_by("delete")
            .updated_by_at("create", "/made_by");
        assert_eq!(found(&right.deleted_by_name()), "");
        for wrong in [
            changing().updated_by("create"),
            changing().updated_by("renew"),
            changing().updated_by_at("delete", "/made_by"),
            changing().updated_by_at("update", "/made_by"),
            changing().updated_by_at("create", "/note"),
        ] {
            let problems = found(&wrong);
            assert!(problems.contains("cannot say who"), "{problems}");
        }
        let imports = changing().update(async |_, _, body: Value| Ok(body));
        let problems = found(&imports.updated_by("delete"));
        assert!(problems.contains("`import` cannot say who"), "{problems}");
        let problems = found(&resource().deleted_by_name());
        assert!(problems.contains("`deleted_by_name`"), "{problems}");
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
            (
                vec![Field::text("a", "A").at("/b/a").in_object("/b")],
                "`/b` has to be an object",
            ),
            (
                vec![Field::text("a", "A").one_of("x").in_object("/b")],
                "`/b` has to be an object",
            ),
            (
                vec![
                    Field::text("a", "A").at("/c/a").one_of("x").in_object("/c"),
                    Field::text("b", "B").at("/c/b").one_of("x"),
                ],
                "`/c` has to be an object",
            ),
            (
                vec![
                    Field::text("a", "A").at("/c/a").one_of("x").in_object("/c"),
                    Field::text("b", "B").at("/c/b").in_object("/c"),
                ],
                "`/c` has to be an object",
            ),
            (
                vec![
                    Field::text("a", "A").at("/c/a").one_of("x").in_object("/c"),
                    Field::text("d", "D").one_of("x"),
                    Field::text("b", "B").at("/c/b").in_object("/c").required(),
                ],
                "`create` would always ask for `/c/b`",
            ),
        ] {
            let found = mistakes(fields);
            assert!(found.contains(problem), "{problem}: {found}");
        }
        let right = mistakes(vec![
            Field::text("a", "A").at("/c/a").one_of("x").in_object("/c"),
            Field::only_in_file("d").one_of("x"),
            Field::text("b", "B").at("/c/b").in_object("/c").required(),
        ]);
        for problem in ["has to be an object", "would always ask"] {
            assert!(!right.contains(problem), "{right}");
        }
    }

    #[test]
    fn only_a_list_that_update_sets_changes_one_by_one() {
        let list = || Field::texts("guest", "").one_by_one();
        let found = |fields: Vec<Field>| {
            let resource = resource()
                .replace(async |_, _, body: Value| Ok(body))
                .fields(fields);
            problems(&resource.spec, &resource.calls).join("; ")
        };
        assert_eq!(found(vec![list()]), "");
        let wrong = "`--guest` changes one by one";
        // Nothing updates these.
        assert!(mistakes([list()]).contains(wrong));
        assert!(found(vec![list().only_on_create()]).contains(wrong));
        assert!(found(vec![Field::text("guest", "").one_by_one()]).contains(wrong));
        let found = found(vec![list(), Field::text("add-guest", "")]);
        assert!(found.contains("`--add-guest` is there twice"), "{found}");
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
        assert!(!public(resource().public_at("/rooms/*")).contains("needs no `public_at`"));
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
        // Several go to the one file together.
        assert_eq!(once(&[("create", "/secret"), ("create", "/key")]), "");
        for (one, other) in [("/key", "/key"), ("/a", "/a/key"), ("/a/key", "/a")] {
            assert!(once(&[("create", one), ("create", other)]).contains("in the same place"));
        }
    }

    #[test]
    fn a_secret_that_need_not_come_has_one_beside_it_that_does() {
        let new = || {
            let resource = resource().create(async |_, body: Value| Ok(body));
            resource.shown_if_sent("create", "/key", "why")
        };
        let found = |resource: Resource<Client>| problems(&resource.spec, &resource.calls);
        assert!(found(new()).join("; ").contains("need not show `/key`"));
        assert!(found(new().shown_once("create", "/secret")).is_empty());
    }

    #[test]
    fn what_is_saved_beside_secrets_is_none_and_needs_several() {
        let beside = |secrets: &[&'static str], pointer| {
            let resource = resource().create(async |_, body: Value| Ok(body));
            let resource = secrets.iter().fold(resource, |resource, secret| {
                resource.shown_once("create", secret)
            });
            let resource = resource.saved_beside("create", pointer);
            problems(&resource.spec, &resource.calls).join("; ")
        };
        assert_eq!(beside(&["/secret", "/key"], "/id"), "");
        assert!(beside(&["/secret"], "/id").contains("only one secret or none"));
        assert!(beside(&["/secret", "/key"], "/key").contains("in the same place"));
        assert!(beside(&["/secret", "/key"], "/user_token").contains("looks like a secret"));
    }

    #[test]
    fn a_secret_is_looked_up_for_a_new_item_by_a_name() {
        let secret = || Field::secret("code", WhenUnchanged::LeaveOut, "the code");
        let by = || Field::text("label", "Label");
        let group = || [secret().one_of("x").required(), by().one_of("x").required()];
        let named = || {
            let codes = unlisted(Identity::name("/name"));
            codes.secret_at("/code", WhenUnchanged::SendBack)
        };
        let new = |fields: [Field; 2]| {
            let badges = unlisted(Identity::name("/name")).fields(fields);
            badges.create(async |_, body: Value| Ok(body))
        };
        let looked_up =
            |badges: Resource<Client>, other| found(&badges.looked_up("/code", "/label", other));
        assert_eq!(looked_up(new(group()), named()), "");
        for (badges, problem) in [
            (new([secret(), by()]), "one required group"),
            (
                new([secret().one_of("x"), by().one_of("x")]),
                "one required group",
            ),
            (
                unlisted(Identity::name("/name")).fields(group()),
                "one required group",
            ),
            (
                new(group())
                    .list(async |_, _| Ok(Vec::<Value>::new()))
                    .replace(async |_, _, body: Value| Ok(body)),
                "`import` cannot look up",
            ),
        ] {
            let found = looked_up(badges, named());
            assert!(found.contains(problem), "{problem}: {found}");
        }
        let id = unlisted(Identity::id(IdForm::Any, "/id"));
        let id = id.secret_at("/code", WhenUnchanged::SendBack);
        assert!(looked_up(new(group()), id).contains("a name and no ID"));
        let bare = unlisted(Identity::name("/name"));
        assert!(looked_up(new(group()), bare).contains("does not name the secret `/code`"));
    }

    #[test]
    fn only_a_create_that_import_does_not_repeat_needs_no_secret_for_if_lost() {
        let new = |resource: Resource<Client>| resource.create(async |_, body: Value| Ok(body));
        let lost = |resource: Resource<Client>, command| found(&resource.if_lost(command, "left"));
        assert_eq!(lost(new(resource()), "create"), "");
        assert!(lost(new(resource()), "update").contains("`if_lost` is for `update`"));
        assert!(lost(resource(), "create").contains("`if_lost` is for `create`"));
        let with_import = new(resource()).replace(async |_, _, body: Value| Ok(body));
        assert!(lost(with_import, "create").contains("`if_lost` is for `create`"));
    }

    #[test]
    fn an_address_is_shown_and_is_no_secret() {
        let map = || Field::text("map", "Map");
        let at = |pointer| found(&resource().fields([map()]).address_at(pointer));
        assert_eq!(at("/map"), "");
        assert_eq!(at("/stops/*/map"), "");
        assert!(at("map").contains("`map` is not a JSON Pointer"));
        let both = resource().secret_at("/map", WhenUnchanged::SendBack);
        assert!(found(&both.address_at("/map")).contains("`/map` is a secret as a whole"));
        let sometimes = resource().secret_unless("/map", WhenUnchanged::SendBack, |_, _| true);
        assert!(!found(&sometimes.address_at("/map")).contains("as a whole"));
        let number = resource().fields([Field::integer("map", "Map")]);
        assert!(found(&number.address_at("/map")).contains("`/map` is an address, so"));
        let either = |field| found(&resource().fields([field]).address_or_name_at("/map"));
        assert_eq!(either(Field::read_only("map")), "");
        assert_eq!(either(map()), "");
        assert!(either(Field::integer("map", "Map")).contains("`/map` is an address, so"));
    }

    #[test]
    fn a_filter_is_a_flag_of_its_own() {
        let flag = |name: &'static str| Arg::new(name).long(name);
        let mistakes = |filters: Vec<Arg>| found(&resource().filters(filters));
        // A field may have the same flag, which `list` does not have.
        let role = resource().fields([Field::text("role", "Role")]);
        let role = role.filters([
            flag("role"),
            flag("all-roles").action(ArgAction::SetTrue),
            flag("team").action(ArgAction::Append),
        ]);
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
            (vec![flag("a").action(ArgAction::Count)], "one value"),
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
    fn a_bad_request_is_an_unknown_id_only_where_an_id_has_a_form() {
        let of = |form| {
            let resource = unlisted(Identity::id(form, "/id"));
            let resource = resource.get(async |_, _| Ok(Value::Null));
            found(&resource.unknown_id_is_bad_request())
        };
        assert_eq!(of(IdForm::Pulid), "");
        assert!(of(IdForm::Any).contains("a form of their own"));
    }

    #[test]
    fn a_window_is_the_common_flag_of_a_list() {
        let days = || crate::flags::any_days("1");
        assert_eq!(found(&resource().days(days())), "");
        let own = Arg::new("hours").long("hours");
        assert!(found(&resource().days(own)).contains("from `flags::days`"));
        let no_list = unlisted(Identity::name("/name")).days(days());
        assert!(found(&no_list).contains("its window needs a `list` call"));
        assert_eq!(found(&resource().start_and_end()), "");
        assert_eq!(found(&resource().needs_start_and_end()), "");
        let no_list = unlisted(Identity::name("/name")).start_and_end();
        assert!(found(&no_list).contains("its times need a `list` call"));
        let own = resource().filters([Arg::new("start").long("start")]);
        assert!(found(&own).contains("`--start` is a common flag"));
    }

    #[test]
    fn an_id_that_is_not_enough_needs_no_call_that_takes_only_the_id() {
        let mistakes = |resource: Resource<Client>, by: &'static [&'static str]| {
            let mut resource = resource;
            let id = Identity::id(IdForm::Any, "/id").named("/name");
            resource.spec.identity = Some(id.told_apart_by(by));
            found(&resource)
        };
        assert_eq!(mistakes(resource(), &["/name"]), "");
        assert!(mistakes(resource(), &["name"]).contains("needs JSON Pointers"));
        let with_get = resource().get(async |_, _| Ok(Value::Null));
        assert!(mistakes(with_get, &["/name"]).contains("no `get` call"));

        let mut shared = resource().get(async |_, _| Ok(Value::Null));
        shared.spec.identity = Some(Identity::id(IdForm::Any, "/id").id_is_shared());
        assert!(found(&shared).contains("there can be no `get` call"));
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

    #[test]
    fn an_id_that_changes_needs_a_name() {
        let id = Identity::id(IdForm::Uuid, "/id").id_changes();
        assert!(found(&unlisted(id)).contains("needs a name beside it"));
        let mut listed = resource();
        listed.spec.identity = Some(id.named("/name"));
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

    #[test]
    fn a_mistake_in_an_area_that_is_checked_elsewhere_is_found_when_all_are_checked() {
        let wrong = || resource().fields([Field::text("all", "")]);
        let domain = || {
            let inner = Area::new("inner", "Inner").resource(wrong());
            let shared = Area::new("shared", "Shared").areas([inner]);
            Area::new("domain", "Domain").areas([shared.checked_elsewhere()])
        };
        let stops = |build: fn(&Area) -> clap::Command, area: &Area| {
            catch_unwind(AssertUnwindSafe(|| build(area))).is_err()
        };
        assert!(!stops(Area::command, &domain()));
        assert!(stops(Area::command_with_all_checked, &domain()));
        // The mark is for that area alone.
        assert!(stops(Area::command, &domain().resource(wrong())));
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

    fn found<K: crate::resource::Key>(resource: &Resource<Client, K>) -> String {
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
            .secret_at("/anything/a/b", WhenUnchanged::SendBack)
            .secret_unless("/headers/*", WhenUnchanged::SendBack, |_, _| true)
            .secret_unless("/headers/**", WhenUnchanged::SendBack, |_, _| true);
        assert_eq!(found(&right), "");

        let secret = |pointer| typed(RIGHT).secret_at(pointer, WhenUnchanged::LeaveOut);
        let maybe =
            |pointer| typed(RIGHT).secret_unless(pointer, WhenUnchanged::LeaveOut, |_, _| true);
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
            (maybe("/severs/*/key"), "/severs/*/key"),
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
        // The description puts in the rest.
        let finished = typed(RIGHT).prepare(|body, _| {
            body["revision"] = 1.into();
            Ok(())
        });
        assert_eq!(changes(finished), "");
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

    /// Belongs to `parent`.
    fn child(flag: &'static str, parent: Resource<Client>) -> Resource<Client> {
        resource().parent(flag, parent, |client, _| Ok(client))
    }

    fn all_calls(resource: Resource<Client>) -> Resource<Client> {
        resource
            .get(async |_, _| Ok(Value::Null))
            .create(async |_, body: Value| Ok(body))
            .replace(async |_, _, body: Value| Ok(body))
    }

    #[test]
    fn a_parent_has_a_flag_of_its_own() {
        assert_eq!(found(&child("group", resource())), "");
        assert_eq!(found(&child("group-id", resource())), "");
        assert!(found(&child("limit", resource())).contains("`--limit` is a common flag"));
        let field = child("size", resource()).create(async |_, body: Body| Ok(body));
        let field = field.fields([Field::integer("size", "Size")]);
        assert!(found(&field).contains("`--size` is there twice"));
        let filter = child("role", resource()).filters([Arg::new("role").long("role")]);
        assert!(found(&filter).contains("`--role` is there twice"));
    }

    #[test]
    fn the_id_of_the_parent_in_a_body_is_no_change() {
        #[derive(Serialize, Deserialize)]
        struct Change {
            group: String,
            name: Option<String>,
        }
        let update = |resource: Resource<Client>| {
            let resource = resource.fields([Field::read_only("group")]);
            resource.update(async |_, _, body: Change| Ok(body))
        };
        let of_group = || update(child("group-id", resource()));
        assert!(found(&of_group()).contains("missing field `group`"));
        assert_eq!(found(&of_group().parent_id_at("/group")), "");
        assert!(found(&of_group().parent_id_at("/gruop")).contains("a `Field::read_only`"));
        let alone = update(resource()).parent_id_at("/group");
        assert!(found(&alone).contains("there is no `parent`"));
    }

    #[test]
    fn a_parent_can_be_found_by_what_its_flag_takes() {
        let only_id = || unlisted(Identity::id(IdForm::Uuid, "/id"));
        assert_eq!(found(&child("scan-id", only_id())), "");
        assert!(found(&child("scan", only_id())).contains("must end in `-id`"));
        let only_name = || resource_named(Identity::name("/name"));
        assert_eq!(found(&child("label", only_name())), "");
        assert!(found(&child("label-id", only_name())).contains("has no ID"));
    }

    fn resource_named(identity: Identity) -> Resource<Client> {
        let mut resource = resource();
        resource.spec.identity = Some(identity);
        resource
    }

    #[test]
    fn a_draft_and_a_text_that_never_comes_back_need_what_makes_sense_of_them() {
        let drafted = |resource: Resource<Client>| resource.draft("it", "again", |_| Ok(()), Ok);
        assert_eq!(found(&drafted(all_calls(resource()))), "");
        assert!(found(&drafted(resource())).contains("a run of what is saved"));
        let with = |field: Field| found(&resource().fields([field.never_returned()]));
        assert_eq!(with(Field::text("prompt", "The prompt").required()), "");
        for wrong in [
            Field::text("prompt", "The prompt"),
            Field::integer("count", "A number").required(),
        ] {
            assert!(with(wrong).contains("is never returned"));
        }
    }

    #[test]
    fn what_is_published_needs_a_call_for_a_list_and_for_one_item() {
        assert_eq!(found(&all_calls(resource()).published(Ok)), "");
        assert!(found(&resource().published(Ok)).contains("what is published"));
    }

    #[test]
    fn a_parent_is_looked_for_in_the_scopes_of_the_command() {
        let in_form = |resource: Resource<Client>, form| {
            resource.workspace(Need::Optional, form, |client, _| Ok(client))
        };
        let uuid = |resource| in_form(resource, WorkspaceForm::Uuid);
        let slug = |resource| in_form(resource, WorkspaceForm::Slug);
        assert_eq!(found(&uuid(child("group", uuid(resource())))), "");
        assert_eq!(found(&uuid(child("group", resource()))), "");
        let missing = found(&child("group", uuid(resource())));
        assert!(missing.contains("`--workspace` too"), "{missing}");
        let other = found(&uuid(child("group", slug(resource()))));
        assert!(other.contains("another form"), "{other}");
        let folder = resource().containers(crate::resource::ContainerKind::ALL);
        assert!(found(&child("group", folder)).contains("in a container"));
    }

    #[test]
    fn a_parent_with_a_parent_is_found_by_its_id_alone() {
        let versions = || {
            unlisted(Identity::id(IdForm::Uuid, "/id")).parent_only_to_list(
                "model",
                resource(),
                |client, _| Ok(client),
            )
        };
        let versions = || versions().list(async |_, _| Ok(Vec::<JsonValue>::new()));
        assert_eq!(found(&versions()), "");
        assert_eq!(found(&child("version-id", versions())), "");
        let deep = child("version-id", child("model", resource()));
        assert!(found(&deep).contains("needs a parent itself"));
    }

    #[test]
    fn a_parent_that_only_the_list_needs_leaves_the_rest_to_the_id() {
        let only = |resource: Resource<Client>| {
            found(&resource.parent_only_to_list("job-id", resource_for_jobs(), |c, _| Ok(c)))
        };
        let id = Identity::id(IdForm::Uuid, "/id");
        let get = |resource: Resource<Client>| resource.get(async |_, _| Ok(Value::Null));
        assert_eq!(only(get(resource_named(id))), "");
        for wrong in [resource_named(id), get(resource())] {
            assert!(only(wrong).contains("by its ID alone"));
        }
    }

    fn resource_for_jobs() -> Resource<Client> {
        unlisted(Identity::id(IdForm::Uuid, "/id"))
    }

    #[test]
    fn only_a_command_that_would_be_there_is_switched_off() {
        assert_eq!(found(&resource().without_get()), "");
        let with_get = resource().get(async |_, _| Ok(Value::Null));
        assert!(found(&with_get.without_get()).contains("leave out its call"));
        assert_eq!(found(&all_calls(resource()).without_export()), "");
        assert!(found(&resource().without_export()).contains("no `export` to switch off"));
        let tested = |resource: Resource<Client>| resource.validate("it", "words", Ok);
        assert_eq!(found(&tested(all_calls(resource()))), "");
        assert!(found(&tested(resource())).contains("a test of what is saved"));
    }

    #[test]
    fn what_a_new_item_refers_to_is_found_without_another_flag() {
        let creates = |field: Field| {
            let resource = resource().fields([field]);
            resource.create(async |_, body: Value| Ok(body))
        };
        let field = || Field::text("kind", "Kind").at("/kind_id");
        let refers = |field, other| found(&creates(field).refers_to("/kind_id", other));
        assert_eq!(refers(field().only_on_create(), resource()), "");
        assert!(refers(field(), resource()).contains("only `create` sets"));
        let boolean = Field::boolean("kind", "Kind")
            .at("/kind_id")
            .only_on_create();
        assert!(refers(boolean, resource()).contains("a text field"));
        let named = unlisted(Identity::name("/name"));
        assert!(refers(field().only_on_create(), named).contains("must have an ID"));
        let unseen = creates(field().only_on_create()).refers_to("/kind_id", self::resource());
        let unseen = unseen.takes_id_unseen("/kind_id");
        assert_eq!(found(&unseen), "");
        let unseen = unseen.takes_from_reference("/kind_id", "/size");
        assert!(found(&unseen).contains("without a look"));
        let several = |field, other| found(&creates(field).refers_to_several("/kind_id", other));
        let kinds = || Field::texts("kind", "Kinds").at("/kind_id");
        assert_eq!(several(kinds(), resource()), "");
        assert!(several(field(), resource()).contains("must be a `Field::texts`"));
        let elsewhere = resource().region_of_tenant(|client, _| Ok(client));
        assert!(several(kinds(), elsewhere).contains("without another flag"));
    }

    #[test]
    fn workspaces_are_texts_and_what_a_change_does_needs_one() {
        let named = |field: Field| {
            found(
                &resource()
                    .fields([field])
                    .workspaces_at("/rooms", WorkspaceForm::Uuid),
            )
        };
        let rooms = Field::texts("room", "A room").at("/rooms");
        assert_eq!(named(rooms), "");
        for wrong in [
            Field::text("room", "A room").at("/rooms"),
            Field::texts("room", "A room"),
        ] {
            assert!(named(wrong).contains("must be a `Field::texts`"));
        }
        let noted = |resource: Resource<Client>| found(&resource.difference_note(|_, _| None));
        assert!(noted(resource()).contains("needs an `update` or a `replace` call"));
        let changes = resource().update(async |_, _, body: Value| Ok(body));
        assert_eq!(noted(changes), "");
        let changes = resource().replace(async |_, _, body: Value| Ok(body));
        assert_eq!(noted(changes), "");
        let checked = |resource: Resource<Client>| found(&resource.check_flags(|_, _| Ok(())));
        assert!(checked(resource()).contains("needs an `update` or a `replace` call"));
        let changes = resource().replace(async |_, _, body: Value| Ok(body));
        assert_eq!(checked(changes), "");
    }

    #[test]
    fn a_look_at_all_items_needs_one_list() {
        let looks = |resource: Resource<Client>| {
            let checked = resource.check_among_all("/name", |_, _, _| Ok(()));
            found(&checked.delete_warning_among_all(|_, _| Ok(None)))
        };
        assert_eq!(looks(resource()), "");
        let in_containers = resource().containers(crate::resource::ContainerKind::ALL);
        assert!(looks(in_containers).contains("live in no container"));
    }

    #[test]
    fn only_a_change_of_one_item_asks_before_it() {
        let asks = |resource: Resource<Client>| found(&resource.asks_before_change("bites", "run"));
        assert!(asks(resource()).contains("call can ask before a change"));
        let changes = || resource().update(async |_, _, body: Value| Ok(body));
        assert_eq!(asks(changes()), "");
        assert_eq!(
            asks(resource().replace(async |_, _, body: Value| Ok(body))),
            ""
        );
        let imports = || changes().create(async |_, body: Value| Ok(body));
        assert!(asks(imports()).contains("an `import` of several items cannot ask"));
        assert!(!asks(imports().without_export()).contains("cannot ask"));
        let names = crate::resource::Names {
            name: "door",
            one: "door",
            about: "Door",
        };
        let door = Resource::singleton(names, Service::Strata, Ok::<Client, _>)
            .get(async |_, ()| Ok(Value::Null))
            .replace(async |_, (), body: Value| Ok(body))
            .fields([Field::text("color", "Its color")])
            .asks_if(|_, _| true, "bites", "run");
        assert_eq!(found(&door), "");
    }

    #[test]
    fn a_sign_of_a_secret_needs_both_and_a_receipt() {
        let sign = |fields: [Field; 2], has_receipt: bool| {
            let resource = resource().fields(fields).fingerprint("/pin", "/last_two");
            found(&if has_receipt {
                resource.answers_with_receipt()
            } else {
                resource
            })
        };
        let pin = || Field::secret("pin", WhenUnchanged::LeaveOut, "the pin");
        let shown = || Field::read_only("last-two");
        let problem = "to tell `/pin` by `/last_two`";
        assert!(!sign([pin(), shown()], true).contains(problem));
        assert!(sign([pin(), shown()], false).contains(problem));
        assert!(sign([Field::text("pin", "Pin"), shown()], true).contains(problem));
        assert!(sign([pin(), Field::text("last-two", "Last two")], true).contains(problem));
    }

    #[test]
    fn a_list_of_one_item_follows_the_rules_of_lists() {
        let list = |command| {
            let list = async |_, _, _, _| Ok((Vec::<Value>::new(), None));
            let entries = |_: &Value, _: &ArgMatches| {
                Ok(Entries {
                    key: "/id",
                    told_apart_by: &[],
                    columns: &[],
                })
            };
            found(&resource().item_list_by_offset(command, entries, 9, list))
        };
        let attacks = || clap::Command::new("attacks");
        let flag = || Arg::new("severity").long("severity");
        assert_eq!(list(attacks().arg(flag())), "");
        let repeated = attacks().arg(flag().action(ArgAction::Append));
        assert_eq!(list(repeated), "");
        let many = attacks().arg(flag().num_args(1..));
        assert!(list(many).contains("one value"));
        let common = attacks().arg(crate::flags::limit());
        assert!(list(common).contains("`--limit` is a common flag"));
        let positional = attacks().arg(Arg::new("severity"));
        assert!(list(positional).contains("not a flag of that name"));
    }

    #[test]
    fn only_items_that_a_list_shows_by_name_can_be_found_again() {
        let new = |resource: Resource<Client>| resource.create(async |_, body: Value| Ok(body));
        let without_a_list = unlisted(Identity::id(IdForm::Any, "/id").named("/name"));
        let problem = found(&new(without_a_list).finds_new_by_name());
        assert!(
            problem.contains("to find a new item by its name"),
            "{problem}"
        );
        let problem = found(&resource().deletion_only_requested("`list` shows it"));
        assert!(problem.contains("needs a `delete` call"), "{problem}");
    }

    #[test]
    fn only_an_action_can_be_only_requested() {
        let requested = resource().only_requested("stop", "`get` shows it");
        assert!(found(&requested).contains("`stop` is only requested, but it is no action"));
        let stop = async |_, _, _| Ok(());
        let requested = requested.action(clap::Command::new("stop"), Shows::Item, stop);
        assert_eq!(found(&requested), "");
    }

    #[test]
    fn only_an_action_can_have_a_note() {
        let noted = resource().action_note("stop", |_| None);
        assert!(found(&noted).contains("there is a note on `stop`, but it is no action"));
        let noted = noted.action(clap::Command::new("stop"), Shows::Item, async |_, _, _| {
            Ok(())
        });
        assert_eq!(found(&noted), "");
    }

    #[test]
    fn an_action_that_sends_the_item_needs_the_calls_of_a_change() {
        let sends = || {
            let stop = async |_, _, _| Ok(());
            resource()
                .action(clap::Command::new("stop"), Shows::Item, stop)
                .sends_item("stop")
        };
        let with_calls = |of: Resource<Client>| {
            of.get(async |_, _| Ok(Value::Null))
                .update(async |_, _, body: Value| Ok(body))
        };
        assert_eq!(found(&with_calls(sends())), "");
        for wrong in [sends(), with_calls(resource().sends_item("stop"))] {
            assert!(found(&wrong).contains("`stop` sends the item again"));
        }
    }

    #[test]
    fn a_flag_that_names_another_item_is_one_of_its_action() {
        let with = |flag: &'static str| {
            let command = clap::Command::new("move").arg(Arg::new(flag).long(flag));
            let call = async |_, _, _| Ok(());
            let resource = resource().action(command, Shows::Item, call);
            resource.names_another("move", "before", "to the place before")
        };
        assert_eq!(found(&with("before")), "");
        let mut only_named = with("before");
        only_named.spec.identity = Some(Identity::name("/name"));
        assert_eq!(found(&only_named), "");
        let mut without_name = with("before");
        without_name.spec.identity = Some(Identity::id(IdForm::Uuid, "/id"));
        for wrong in [with("after"), without_name] {
            assert!(found(&wrong).contains("`--before` says where `move` puts an item"));
        }
    }

    #[test]
    fn a_rulebase_needs_containers() {
        let rules = || resource().rulebase(|client, _| Ok(client));
        assert!(found(&rules()).contains("a rulebase needs containers"));
        let rules = rules().containers(crate::resource::ContainerKind::ALL);
        assert_eq!(found(&rules), "");
        assert!(found(&resource().order_note("x")).contains("a note on the order needs"));
        assert!(found(&resource().no_new_in_post("x")).contains("only a rulebase can take no"));
    }

    #[test]
    fn a_receipt_needs_a_call_that_finds_the_item_again() {
        let get = async |_: Client, _: String| Ok(Value::Null);
        let all = || all_calls(resource());
        assert_eq!(found(&all().answers_with_receipt()), "");
        let mut only_named = all();
        only_named.spec.identity = Some(Identity::name("/name"));
        assert_eq!(found(&only_named.answers_with_receipt()), "");
        let without_get = resource()
            .containers(crate::resource::ContainerKind::ALL)
            .create(async |_, body: Value| Ok(body));
        let nothing_written = resource().get(get);
        let mut other_id = all();
        other_id.spec.identity = other_id.spec.identity.map(Identity::id_changes);
        let elsewhere = Field::only_in_file("rules").or_at("/old_rules");
        let elsewhere = all().fields([elsewhere]);
        for wrong in [without_get, nothing_written, other_id, elsewhere] {
            let problems = found(&wrong.answers_with_receipt());
            assert!(problems.contains("answers with a receipt"), "{problems}");
        }
    }
}

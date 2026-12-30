//! The words a resource is described with.

use std::path::Path;

use clap::builder::PossibleValue;
use clap::{Arg, ArgAction, value_parser};
use serde_json::{Number, Value};

use crate::error::Error;
use crate::flags;
use crate::output::Column;

/// What a resource is called. Each part ends up in help text and messages.
pub struct Names {
    /// The word that is typed, such as `address-groups`.
    pub name: &'static str,
    /// One item in the middle of a sentence, such as `address group`.
    pub one: &'static str,
    /// The help text of the resource, such as `Address groups`.
    pub about: &'static str,
}

impl Names {
    /// Several items in the middle of a sentence, such as `address groups`. An abbreviation at the start, as
    /// in `API keys` or `QoS profiles`, stays as it is.
    pub(super) fn many(&self) -> String {
        let (first, rest) = self.about.split_at(self.about.len().min(1));
        let mut word = rest.chars().take_while(|letter| !letter.is_whitespace());
        if word.any(char::is_uppercase) {
            self.about.into()
        } else {
            first.to_lowercase() + rest
        }
    }
}

/// How the API names one item, and where that is in the item. Pointers are JSON Pointers.
#[derive(Clone, Copy)]
pub struct Identity {
    /// What the API's own calls take.
    pub(super) key: &'static str,
    /// None if the key is the name.
    pub(super) form: Option<IdForm>,
    /// The name of an item that also has an ID.
    pub(super) name: Option<&'static str>,
    /// Another word that the service made to tell items apart.
    pub(super) slug: Option<&'static str>,
    /// What tells items with the same ID apart.
    pub(super) told_apart_by: &'static [&'static str],
    /// Several items can have one ID, and nothing says what tells them apart.
    pub(super) id_is_shared: bool,
    /// Only `create` sends the name.
    pub(super) has_fixed_name: bool,
    /// The ID is another one after each change.
    pub(super) id_changes: bool,
    /// Whoever creates an item says its ID.
    pub(super) id_is_given: bool,
}

impl Identity {
    /// Items have an ID and no name, unless [`named`](Self::named) follows.
    #[must_use]
    pub const fn id(form: IdForm, pointer: &'static str) -> Self {
        Self {
            key: pointer,
            form: Some(form),
            name: None,
            slug: None,
            told_apart_by: &[],
            id_is_shared: false,
            has_fixed_name: false,
            id_changes: false,
            id_is_given: false,
        }
    }

    /// Items also have a name, which need not be unique. An item is found by it in the list, so a
    /// resource with `get` needs a `list` call too.
    #[must_use]
    pub const fn named(self, pointer: &'static str) -> Self {
        Self {
            name: Some(pointer),
            ..self
        }
    }

    /// Items also have a slug, and are found by it as by their name. Give it a [`Field`] too, so that it
    /// shows.
    #[must_use]
    pub const fn with_slug(self, pointer: &'static str) -> Self {
        Self {
            slug: Some(pointer),
            ..self
        }
    }

    /// The API may send an ID more than once, and each is an item of its own if one of these fields differs,
    /// such as the name of an application. Then an ID can be ambiguous too. For an API whose calls take
    /// these fields beside the ID.
    #[must_use]
    pub const fn told_apart_by(self, pointers: &'static [&'static str]) -> Self {
        Self {
            told_apart_by: pointers,
            ..self
        }
    }

    /// Several items can have one ID, and nobody says what tells them apart. A list then shows each, also two that
    /// are the same in every field. Only for a resource without `get`.
    #[must_use]
    pub const fn id_is_shared(self) -> Self {
        Self {
            id_is_shared: true,
            ..self
        }
    }

    /// Items have a name, which the API's calls take, and no ID. Give the resource a `get` call only if the
    /// name is unique. Without one, a name that several items share is an error.
    #[must_use]
    pub const fn name(pointer: &'static str) -> Self {
        Self {
            key: pointer,
            form: None,
            name: None,
            slug: None,
            told_apart_by: &[],
            id_is_shared: false,
            has_fixed_name: false,
            id_changes: false,
            id_is_given: false,
        }
    }

    /// The API takes the name only when an item is created. `update` then has no `--name`, no change
    /// sends the name, and a file with another one is refused.
    #[must_use]
    pub const fn name_is_fixed(self) -> Self {
        Self {
            has_fixed_name: true,
            ..self
        }
    }

    /// The service gives an item another ID with every change. The ID in a file then says nothing: an `import`
    /// goes by the name alone. A change says the new ID, and help recommends the name.
    #[must_use]
    pub const fn id_changes(self) -> Self {
        Self {
            id_changes: true,
            ..self
        }
    }

    /// A new item gets its ID from the user and not from the service, so the file of `create` needs it as text.
    /// Only for a resource without `import`, which would take the ID for that of an item that is there.
    #[must_use]
    pub const fn id_is_given(self) -> Self {
        Self {
            id_is_given: true,
            ..self
        }
    }

    /// Nothing takes a word for the name of an item from here on, and no list is read to look for it.
    pub(super) fn only_by_id(&mut self) {
        (self.name, self.slug) = (None, None);
    }

    /// Where the name is, whether or not there is an ID.
    pub(super) fn name_pointer(&self) -> Option<&'static str> {
        self.name.or(self.form.is_none().then_some(self.key))
    }
}

/// What an ID looks like. It decides whether a word that was typed can be one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IdForm {
    Uuid,
    /// 24 hexadecimal digits, as MongoDB makes them.
    Hex24,
    /// The 29 characters of Prisma Access Browser: a zero, two capital letters for the kind, and 26 capital letters
    /// and digits.
    Pulid,
    /// Nothing tells an ID from a name.
    Any,
}

impl IdForm {
    pub(crate) fn fits(self, text: &str) -> bool {
        match self {
            Self::Uuid => {
                text.len() == 36
                    && text.bytes().enumerate().all(|(index, byte)| match index {
                        8 | 13 | 18 | 23 => byte == b'-',
                        _ => byte.is_ascii_hexdigit(),
                    })
            }
            Self::Hex24 => text.len() == 24 && text.bytes().all(|byte| byte.is_ascii_hexdigit()),
            Self::Pulid => {
                let text = text.as_bytes();
                text.len() == 29
                    && text[0] == b'0'
                    && text[1..3].iter().all(u8::is_ascii_uppercase)
                    && text[3..]
                        .iter()
                        .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            }
            Self::Any => true,
        }
    }

    pub(crate) fn is_same(self, one: &str, other: &str) -> bool {
        match self {
            Self::Uuid | Self::Hex24 => one.eq_ignore_ascii_case(other),
            Self::Pulid | Self::Any => one == other,
        }
    }
}

/// Where an item of shared configuration can live. An item names its container in the field of the
/// same name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContainerKind {
    Folder,
    Snippet,
    Device,
}

impl ContainerKind {
    pub const ALL: &'static [Self] = &[Self::Folder, Self::Snippet, Self::Device];

    /// The name of the flag and of the field.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Snippet => "snippet",
            Self::Device => "device",
        }
    }

    pub(super) fn pointer(self) -> &'static str {
        match self {
            Self::Folder => "/folder",
            Self::Snippet => "/snippet",
            Self::Device => "/device",
        }
    }

    pub(super) fn flag(self) -> Arg {
        match self {
            Self::Folder => flags::folder(),
            Self::Snippet => flags::snippet(),
            Self::Device => flags::device(),
        }
    }
}

/// One folder, snippet or device.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Container {
    pub(super) kind: ContainerKind,
    pub(super) name: String,
}

impl Container {
    #[must_use]
    pub fn kind(&self) -> ContainerKind {
        self.kind
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Such as `folder Texas`.
    pub(super) fn label(&self) -> String {
        format!("{} {}", self.kind.key(), self.name)
    }

    /// Such as `the folder Texas`.
    pub(super) fn in_words(&self) -> String {
        format!("the {}", self.label())
    }
}

/// What the answer to an action is, which decides how it is shown.
#[derive(Clone, Copy)]
pub enum Shows {
    /// The item itself, or nothing.
    Item,
    /// A list of items of the same resource, shown as `list` does.
    Items,
    /// Something else, or a list of it, with columns of its own. It may also be nothing.
    Other(&'static [Column]),
}

/// What the entries of a list that belongs to one item are, for
/// [`item_list_by_offset`](super::Resource::item_list_by_offset).
#[derive(Clone, Copy)]
pub struct Entries {
    /// Where the ID of each is.
    pub key: &'static str,
    /// What tells entries with the same ID apart.
    pub told_apart_by: &'static [&'static str],
    pub columns: &'static [Column],
}

/// Whether a command can do without a flag.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Required,
    Optional,
}

/// What the calls of a resource take to say which workspace they act in. Look it up: a service may take
/// the wrong one and answer with nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceForm {
    /// The ID in the Workspace Service, in IAM and in the configuration of the AI Gateway.
    Uuid,
    /// The word that the AI Gateway made for it.
    Slug,
    /// The UUID, but this word for the default workspace, which such an API does not know by its UUID. A
    /// command without `--workspace` then acts in the default one, and sends the word too. As the API
    /// answers a wrong one with nothing, `scm` looks up a UUID as well.
    UuidUnlessDefault(&'static str),
    /// The name of its scope in IAM, in the header `x-workspace-id`. Without `--workspace` no header is sent, and
    /// the API then acts in the default workspace. It does not take a UUID, so `scm` looks that up as well.
    ScopeName(ToldBy),
}

/// Who adds the header with the workspace to a request.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToldBy {
    /// The SDK's client, which knows which of its requests take it. The `select` of the resource gives it the name,
    /// and is not called without `--workspace`.
    Sdk,
    /// [`Connection::client_in_workspace`](crate::connection::Connection::client_in_workspace), with every request,
    /// because the SDK's client cannot. The `select` of the resource has nothing to do.
    Transport,
}

/// What `update` does with a secret that it was not given, when the API takes a whole item. It
/// depends on what the API returns and does, so look it up: a wrong answer destroys the secret.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WhenUnchanged {
    /// The API returns the secret, so send it back.
    SendBack,
    /// The API keeps the secret if the item leaves it out.
    LeaveOut,
    /// The API would lose the secret, so `update` insists on being given it.
    Refuse,
    /// The API shows the secret as an encrypted text that begins with `-AQ==`, and a live test showed that it takes that
    /// text back for the same secret. So it goes back if nothing is said of the secret, but only the one that this very
    /// item has now, and in a list that of the entry with the same `name`. Anything else that the API shows counts as
    /// for [`Refuse`](Self::Refuse), and nobody can give such a text.
    ///
    /// The pointers say where the secret goes and how it is protected on the way, such as `/address` and `/ssl`, or what
    /// it is for, such as `/spi`. They begin at the entry of the innermost list that has the secret, or else at the
    /// item. If something there is new, the secret has to be given again: it could reach somebody else. Those that
    /// differ only in their last part, such as `/server/*/address` and `/server/*/port`, are compared together for each
    /// entry.
    SendBackEncrypted(&'static [&'static str]),
}

impl WorkspaceForm {
    /// Whether a command without `--workspace` acts in the default workspace.
    pub(super) fn has_default(self) -> bool {
        matches!(self, Self::UuidUnlessDefault(_) | Self::ScopeName(_))
    }
}

pub(super) enum Kind {
    Text,
    Texts,
    Integer,
    Number,
    Boolean,
    Choice(&'static [&'static str]),
    Secret(WhenUnchanged),
    ReadOnly,
    /// It has no flag, but `--file` can set it.
    InFile,
    /// Its flag names a file, which this reads.
    FromFile(fn(&Path) -> Result<Value, Error>),
}

/// One field of an item: where it is, and the flag that sets it.
///
/// `flag` is the name of the flag without dashes, such as `ip-netmask`. The field is then
/// `/ip_netmask`, unless [`at`](Self::at) says otherwise. Fields without a [`Field`] still show in
/// JSON, and `--file` can set them.
pub struct Field {
    pub(super) flag: &'static str,
    pub(super) pointer: String,
    /// Where it is in an item that has nothing at `pointer`.
    pub(super) or: Option<&'static str>,
    pub(super) is_time: bool,
    pub(super) kind: Kind,
    pub(super) help: &'static str,
    pub(super) required: bool,
    pub(super) multiline: bool,
    pub(super) without_commas: bool,
    pub(super) file_takes_any: bool,
    pub(super) one_by_one: bool,
    pub(super) only_on_create: bool,
    pub(super) in_list: bool,
    pub(super) only_in_json: bool,
    pub(super) only_if_there: bool,
    pub(super) never_returned: bool,
    pub(super) must_stay: bool,
    pub(super) group: Option<&'static str>,
    /// The object of its own that goes with it. See [`Field::in_object`].
    pub(super) object: Option<&'static str>,
    pub(super) heading: Option<&'static str>,
}

impl Field {
    fn new(flag: &'static str, kind: Kind, help: &'static str) -> Self {
        Self {
            flag,
            pointer: format!("/{}", flag.replace('-', "_")),
            or: None,
            is_time: false,
            kind,
            help,
            required: false,
            multiline: false,
            without_commas: false,
            file_takes_any: false,
            one_by_one: false,
            only_on_create: false,
            in_list: false,
            only_in_json: false,
            only_if_there: false,
            never_returned: false,
            must_stay: false,
            group: None,
            object: None,
            heading: None,
        }
    }

    /// A flag called `name` is the common one, which has the same help everywhere, so `help` is not used for it.
    #[must_use]
    pub fn text(flag: &'static str, help: &'static str) -> Self {
        Self::new(flag, Kind::Text, help)
    }

    /// A list of texts. The flag can be repeated, and what is given replaces the whole list.
    #[must_use]
    pub fn texts(flag: &'static str, help: &'static str) -> Self {
        Self::new(flag, Kind::Texts, help)
    }

    #[must_use]
    pub fn integer(flag: &'static str, help: &'static str) -> Self {
        Self::new(flag, Kind::Integer, help)
    }

    /// A number that can have decimals, such as an amount. The flag refuses one that would change on its way
    /// (see [`decimal`]). 5 and 5.0 are the same number, so the one is no change of the other.
    #[must_use]
    pub fn number(flag: &'static str, help: &'static str) -> Self {
        Self::new(flag, Kind::Number, help)
    }

    /// The flag takes `true` or `false`, so that `update` can set either.
    #[must_use]
    pub fn boolean(flag: &'static str, help: &'static str) -> Self {
        Self::new(flag, Kind::Boolean, help)
    }

    /// One of a few texts.
    #[must_use]
    pub fn choice(flag: &'static str, values: &'static [&'static str], help: &'static str) -> Self {
        Self::new(flag, Kind::Choice(values), help)
    }

    /// A secret text. It gets the flags `--<flag>-stdin` and `--<flag>-file`, and is hidden wherever
    /// it would show. `help` completes "Read ... from this file", such as `the pre-shared key`.
    #[must_use]
    pub fn secret(flag: &'static str, when_unchanged: WhenUnchanged, help: &'static str) -> Self {
        Self::new(flag, Kind::Secret(when_unchanged), help)
    }

    /// What the service sets itself. It is shown, has no flag and is never sent.
    #[must_use]
    pub fn read_only(name: &'static str) -> Self {
        Self::new(name, Kind::ReadOnly, "")
    }

    /// What only a file can set, because a flag cannot say it, such as a list of objects. It is shown.
    #[must_use]
    pub fn only_in_file(name: &'static str) -> Self {
        Self::new(name, Kind::InFile, "")
    }

    /// What a flag cannot say and a file of its own can, such as a script or a list of objects. The flag, such as
    /// `script-file`, names that file, and `read` makes the value of it. In the file of `--file` the value is at
    /// the place of the field, so say where with [`at`](Self::at), and check it there with
    /// [`prepare`](super::Resource::prepare). `help` completes "Read ... from this file".
    #[must_use]
    pub fn from_file(
        flag: &'static str,
        read: fn(&Path) -> Result<Value, Error>,
        help: &'static str,
    ) -> Self {
        Self::new(flag, Kind::FromFile(read), help)
    }

    /// The JSON Pointer of the field in the item, such as `/owner/team`.
    #[must_use]
    pub fn at(mut self, pointer: &'static str) -> Self {
        self.pointer = pointer.into();
        self
    }

    /// Puts the field into the object at `pointer`, for one that several resources have in different places.
    #[must_use]
    pub fn inside(mut self, pointer: &'static str) -> Self {
        self.pointer.insert_str(0, pointer);
        self
    }

    /// Where a [`read_only`](Self::read_only) field is in an item that has nothing at its own place, such as
    /// the name of the one or the other object that it can be about. `pretty`, `table` and `--search` look at
    /// both.
    ///
    /// Also for an [`only_in_file`](Self::only_in_file) field that the service returns at `pointer` and takes at
    /// the place of the field. What a change shows then has only the one that the file gives.
    #[must_use]
    pub fn or_at(mut self, pointer: &'static str) -> Self {
        self.or = Some(pointer);
        self
    }

    /// The service sends it as milliseconds since 1970. `pretty` and `table` show a time in UTC, and JSON what came.
    #[must_use]
    pub fn milliseconds(mut self) -> Self {
        self.is_time = true;
        self
    }

    /// Every item needs it. A text must then not be empty, have spaces around it or have control
    /// characters.
    #[must_use]
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// A [`required`](Self::required) text that can have line breaks, tabs and spaces around it, such as a
    /// prompt. It must still not be empty, only spaces or have other control characters.
    #[must_use]
    pub fn multiline(mut self) -> Self {
        self.multiline = true;
        self
    }

    /// The flag of these [`texts`](Self::texts) takes no comma, for names in shared configuration: prisma-airs-cli
    /// split there, so `a,b` would become one name that nobody meant. A file can have one. Nor does the flag
    /// take a blank name, such as that of a variable that a script did not set.
    #[must_use]
    pub fn without_commas(mut self) -> Self {
        self.without_commas = true;
        self
    }

    /// `update` can also add texts to the list and remove some, with `--add-<flag>` and `--remove-<flag>`, for a list
    /// so long that whoever types all of it can lose one. The API still gets the whole list.
    #[must_use]
    pub fn one_by_one(mut self) -> Self {
        self.one_by_one = true;
        self
    }

    /// A file can have any text for this [`choice`](Self::choice), because the service may know more than the
    /// vendor's list. For [`texts`](Self::texts) it can have entries that are no text: check them in
    /// [`prepare`](super::Resource::prepare).
    #[must_use]
    pub fn file_takes_any(mut self) -> Self {
        self.file_takes_any = true;
        self
    }

    /// An item has at most one of the fields of the same group, so setting one removes the others.
    /// If they are [`required`](Self::required), it has exactly one.
    ///
    /// If the fields are the keys of one object with nothing else in it, such as `/method/ldap` and
    /// `/method/radius`, any other key there is a kind too: a file with one is refused, unless the service has it.
    #[must_use]
    pub fn one_of(mut self, group: &'static str) -> Self {
        self.group = Some(group);
        self
    }

    /// This field [of a group](Self::one_of) is in an object of its own, such as the port in `/protocol/udp`, and the
    /// object says what the item is. So an item has the objects of a group one at a time: another one takes the place
    /// of the whole object, also of what `scm` does not know in it, and a message says if that loses more than this
    /// field. A [`required`](Self::required) field is then needed in the object that is there.
    ///
    /// Also for another `required` field in the same object, without `one_of`. `create` asks for its flag, so the
    /// object has to be the only one of its group that flags can give.
    #[must_use]
    pub fn in_object(mut self, pointer: &'static str) -> Self {
        self.object = Some(pointer);
        self
    }

    /// The API does not let it change later, so `update` has no flag for it, a file with another value
    /// is refused, and no change sends it. A secret of this kind is still sent back.
    #[must_use]
    pub fn only_on_create(mut self) -> Self {
        self.only_on_create = true;
        self
    }

    /// `list` shows it too. `get` shows every field that is not [`only_in_json`](Self::only_in_json).
    #[must_use]
    pub fn in_list(mut self) -> Self {
        self.in_list = true;
        self
    }

    /// `pretty` and `table` never show it, as for a field that few people need or that is a whole tree.
    #[must_use]
    pub fn only_in_json(mut self) -> Self {
        self.only_in_json = true;
        self
    }

    /// `get` and a change leave it out of `pretty` and `table` for an item without it, as for a field that the
    /// service takes and does not return. A `-` there would say that the item has none.
    #[must_use]
    pub fn only_if_there(mut self) -> Self {
        self.only_if_there = true;
        self
    }

    /// A private text that the service wants with each change and never returns, such as the prompt of a test run.
    /// It has to be [`required`](Self::required). `update` insists on its flag, and output has `[hidden]` in its
    /// place. Do not take it for a difference in [`settle`](super::Resource::settle).
    #[must_use]
    pub fn never_returned(mut self) -> Self {
        self.never_returned = true;
        self.only_if_there()
    }

    /// No change can set this [`read_only`](Self::read_only) field, and one that loses it does harm. So `scm` fails
    /// if it is another one after a change. Only for a resource that
    /// [answers with a receipt](super::Resource::answers_with_receipt).
    #[must_use]
    pub fn must_stay(mut self) -> Self {
        self.must_stay = true;
        self
    }

    /// The heading in output, if it is not simply the name of the flag, such as `TSG ID`.
    #[must_use]
    pub fn heading(mut self, heading: &'static str) -> Self {
        self.heading = Some(heading);
        self
    }

    /// What tells that an item has this one of its group.
    pub(super) fn place(&self) -> &str {
        self.object.unwrap_or(&self.pointer)
    }

    /// Only a file can give it, and every item needs it, or another one of its group.
    pub(super) fn needs_file(&self) -> bool {
        self.required && matches!(self.kind, Kind::InFile)
    }

    pub(super) fn stdin_flag(&self) -> String {
        format!("{}-stdin", self.flag)
    }

    pub(super) fn file_flag(&self) -> String {
        format!("{}-file", self.flag)
    }

    /// The IDs of its flags.
    pub(super) fn flag_ids(&self) -> Vec<String> {
        match self.kind {
            Kind::ReadOnly | Kind::InFile => vec![],
            Kind::Secret(_) => vec![self.stdin_flag(), self.file_flag()],
            _ => vec![self.flag.into()],
        }
    }

    pub(super) fn flags(&self) -> Vec<Arg> {
        let flag = |id: String| Arg::new(id.clone()).long(id);
        let value = |name: &'static str| flag(self.flag.into()).value_name(name).help(self.help);
        match self.kind {
            Kind::ReadOnly | Kind::InFile => vec![],
            // Only a singleton has a field for it.
            Kind::Text if self.flag == "name" => vec![flags::new_name()],
            Kind::Text => vec![value("TEXT")],
            Kind::Texts => vec![
                value("TEXT")
                    .action(ArgAction::Append)
                    .help(format!("{}; can be repeated", self.help)),
            ],
            Kind::Integer => vec![
                value("N")
                    .value_parser(value_parser!(i64))
                    .allow_negative_numbers(true),
            ],
            Kind::Number => vec![
                value("NUMBER")
                    .value_parser(decimal)
                    .allow_negative_numbers(true),
            ],
            Kind::Boolean => {
                vec![value("BOOLEAN").value_parser(["true", "false"].map(PossibleValue::new))]
            }
            Kind::Choice(values) => vec![value("VALUE").value_parser(values.to_vec())],
            Kind::FromFile(_) => vec![
                value("PATH")
                    .value_parser(value_parser!(std::path::PathBuf))
                    .help(format!("Read {} from this file", self.help)),
            ],
            Kind::Secret(_) => vec![
                flag(self.stdin_flag())
                    .action(ArgAction::SetTrue)
                    .conflicts_with(self.file_flag())
                    .help(format!("Read {} from standard input", self.help)),
                flag(self.file_flag())
                    .value_name("PATH")
                    .value_parser(value_parser!(std::path::PathBuf))
                    .help(format!("Read {} from this file", self.help)),
            ],
        }
    }

    /// What a value of this field must be, if `value` is not it.
    pub(super) fn problem(&self, value: &Value) -> Option<String> {
        let (fits, needs) = match self.kind {
            Kind::ReadOnly | Kind::InFile | Kind::FromFile(_) => (true, ""),
            Kind::Text | Kind::Secret(_) => (value.is_string(), "text"),
            Kind::Texts if self.file_takes_any => (value.is_array(), "a list"),
            Kind::Texts => (
                value
                    .as_array()
                    .is_some_and(|list| list.iter().all(Value::is_string)),
                "a list of texts",
            ),
            Kind::Integer => (value.is_i64() || value.is_u64(), "a whole number"),
            Kind::Number => (value.is_number(), "a number"),
            Kind::Boolean => (value.is_boolean(), "true or false"),
            Kind::Choice(_) if self.file_takes_any => (value.is_string(), "text"),
            Kind::Choice(values) => {
                let fits = value.as_str().is_some_and(|text| values.contains(&text));
                return (!fits).then(|| format!("must be one of {}", values.join(", ")));
            }
        };
        (!fits).then(|| format!("must be {needs}"))
    }

    /// A value that fits, for checking a description. Null if there is no telling.
    pub(super) fn sample(&self) -> Value {
        match self.kind {
            Kind::InFile | Kind::FromFile(_) => Value::Null,
            Kind::ReadOnly | Kind::Text | Kind::Secret(_) => "sample".into(),
            Kind::Texts => vec!["sample"].into(),
            Kind::Integer => 1.into(),
            Kind::Number => 1.5.into(),
            Kind::Boolean => true.into(),
            Kind::Choice(values) => values.first().copied().unwrap_or_default().into(),
        }
    }

    pub(super) fn heading_text(&self) -> String {
        if let Some(heading) = self.heading {
            return heading.into();
        }
        let words = self.flag.split('-').enumerate().map(|(index, word)| {
            if ["id", "ip", "url", "fqdn", "tsg", "dns", "vpn"].contains(&word) {
                return word.to_ascii_uppercase();
            }
            let mut letters = word.chars();
            match letters.next() {
                Some(first) if index == 0 => {
                    first.to_ascii_uppercase().to_string() + letters.as_str()
                }
                _ => word.into(),
            }
        });
        words.collect::<Vec<_>>().join(" ")
    }
}

/// So many digits of any decimal number stay the same in the numbers that JSON is read and written with.
pub(crate) const MOST_DIGITS: usize = 15;

/// A number that is typed: digits, which can have a point among them and a minus before them. It has no exponent and
/// no comma, and not so many digits that another number would be sent. Clap's text is never shown.
fn decimal(text: &str) -> Result<Number, &'static str> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
    let is_plain =
        |digits: &str| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    if !is_plain(whole) || !is_plain(part) {
        return Err("no number");
    }
    let kept = whole.trim_start_matches('0').len() + part.trim_end_matches('0').len();
    if kept > MOST_DIGITS {
        return Err("too many digits");
    }
    let number = text.parse().ok().and_then(Number::from_f64);
    let number = number.ok_or("no number")?;
    Ok(without_empty_decimals(&number).unwrap_or(number))
}

/// The whole number that this is, if it is written with decimals, such as 5 for 5.0.
fn without_empty_decimals(number: &Number) -> Option<Number> {
    let number = number.as_f64().filter(|_| number.is_f64())?;
    // The digits of a larger one could be made up.
    let is_whole = number.fract() == 0.0 && number.abs() < 1e15;
    is_whole.then(|| Number::from(number as i64))
}

/// Gives a number one form, so that nothing takes 5.0 for another number than 5.
pub(super) fn settle_number(value: &mut Value) {
    if let Value::Number(number) = value
        && let Some(whole) = without_empty_decimals(number)
    {
        *value = whole.into();
    }
}

/// The name of a field in a message, such as `owner.team`.
pub(super) fn spell(pointer: &str) -> String {
    pointer.trim_start_matches('/').replace('/', ".")
}

/// Several of them, such as `` `a`, `b.c` and `d` ``. The last word is `and` or `or`.
pub(crate) fn spell_all<'p>(pointers: impl IntoIterator<Item = &'p str>, word: &str) -> String {
    let names = pointers.into_iter().map(|at| format!("`{}`", spell(at)));
    let mut names: Vec<String> = names.collect();
    match names.pop() {
        Some(last) if names.is_empty() => last,
        Some(last) => format!("{} {word} {last}", names.join(", ")),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_id_of_the_browser_is_told_from_a_name() {
        let id = "0AP0123456789ABCDEFGHJKMNPQR9";
        assert!(IdForm::Pulid.fits(id));
        assert!(!IdForm::Pulid.is_same(id, &id.to_ascii_lowercase()));
        for name in [
            "",
            "0AP0123456789ABCDEFGHJKMNPQR",
            "1AP0123456789ABCDEFGHJKMNPQR9",
            "0A10123456789ABCDEFGHJKMNPQR9",
            "0ap0123456789abcdefghjkmnpqr9",
            "0AP0123456789ABCDEFGHJKMNPQ-9",
            "0APé123456789ABCDEFGHJKMNPQR",
        ] {
            assert!(!IdForm::Pulid.fits(name), "{name}");
        }
    }

    #[test]
    fn an_id_of_24_hex_digits_is_told_from_a_name() {
        let id = "0123456789abcdefABCDEF01";
        assert!(IdForm::Hex24.fits(id));
        assert!(IdForm::Hex24.is_same(id, &id.to_ascii_lowercase()));
        for name in ["", "0123456789abcdef0123456", "0123456789abcdef0123456g"] {
            assert!(!IdForm::Hex24.fits(name), "{name}");
        }
    }

    #[test]
    fn a_decimal_number_is_sent_as_it_was_typed() {
        for (typed, sent) in [
            ("12.5", "12.5"),
            ("5.0", "5"),
            ("007.10", "7.1"),
            ("-0.0", "0"),
            ("-2.25", "-2.25"),
            ("0.1", "0.1"),
            ("999999999999999", "999999999999999"),
            ("99999999999999.9", "99999999999999.9"),
        ] {
            let number = decimal(typed).map(|number| number.to_string());
            assert_eq!(number.as_deref(), Ok(sent), "{typed}");
        }
        for typed in [
            "",
            "-",
            ".5",
            "5.",
            "+5",
            "1e3",
            "NaN",
            "inf",
            "1_000",
            "1,5",
            "1.2.3",
            "--5",
            " 5",
            "٣",
            "1000000000000000",
            "0.1234567890123456",
            "9007199254740993",
        ] {
            assert!(decimal(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn a_whole_number_has_one_form() {
        for (value, settled) in [
            (json!(5.0), json!(5)),
            (json!(5), json!(5)),
            (json!(5.5), json!(5.5)),
            (json!(1e30), json!(1e30)),
            (json!("5.0"), json!("5.0")),
        ] {
            let mut value = value;
            settle_number(&mut value);
            assert_eq!(value, settled);
        }
    }

    #[test]
    fn an_abbreviation_keeps_its_letters_in_a_sentence() {
        for (about, many) in [
            ("Address groups", "address groups"),
            ("API keys", "API keys"),
            ("QoS profiles", "QoS profiles"),
            ("", ""),
        ] {
            let (name, one) = ("things", "thing");
            assert_eq!(Names { name, one, about }.many(), many);
        }
    }

    #[test]
    fn a_uuid_has_its_dashes_in_their_places() {
        let fits = |text| IdForm::Uuid.fits(text);
        assert!(fits("ABCDEF00-0000-4000-8000-00000000000a"));
        for text in [
            "",
            "ABCDEF00000000400080000000000000000a",
            "ABCDEF0-00000-4000-8000-00000000000a",
            "ABCDEF00-0000-4000-8000-00000000000g",
            "ABCDEF00-0000-4000-8000-00000000000",
        ] {
            assert!(!fits(text), "{text}");
        }
    }
}

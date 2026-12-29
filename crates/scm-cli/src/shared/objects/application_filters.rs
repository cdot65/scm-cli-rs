use scm_sdk::strata::objects::ApplicationFiltersClient;
use serde_json::Value;

use super::NO_DEVICE;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls, tried, with_cause};
use crate::shared::sent::Sent;
use crate::tenant::Service;

const SENT: Sent = Sent {
    fields: &[
        "category",
        "subcategory",
        "technology",
        "risk",
        "exclude",
        "saas_certifications",
        "saas_risk",
        "evasive",
        "excessive_bandwidth_use",
        "has_known_vulnerabilities",
        "is_saas",
        "new_appid",
        "pervasive",
        "prone_to_misuse",
        "transfers_files",
        "tunnels_other_apps",
        "used_by_malware",
        "tagging",
    ],
    inside: &[],
    wrong: &[
        ("sub_category", Some("subcategory")),
        ("tag", Some("tagging.tag")),
    ],
};

/// The SDK (scm-sdk-rs 0.13.0) takes a filter without an ID, and insists only on the name.
const CAUSE: &str = "one known cause is a filter with a setting of another type than the SDK knows, such as a text in \
                     `risk`, which scm cannot read here yet";

/// For each command that sends something.
macro_rules! names {
    () => {
        "In a file, the subcategories are in `subcategory`, and the tags in `tagging`, such as `tagging: {tag: [web]}`, \
         or `tagging: {no_tag: true}` for applications without one. Any field that scm does not know is an error, \
         because the service could ignore it without an error, and the filter would then have more applications in it \
         than you want."
    };
}

pub(super) fn application_filters() -> Resource<ApplicationFiltersClient> {
    let list = |flag, help| Field::texts(flag, help).without_commas();
    // Without it nothing is known of the setting, so a `-` could be taken for a no.
    let switch = |flag, help| Field::boolean(flag, help).only_if_there();
    let resource = Resource::new(
        Names {
            name: "application-filters",
            one: "application filter",
            about: "Application filters for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ApplicationFiltersClient::new,
    )
    .fields([
        list("category", "A category, such as business-systems").in_list(),
        list("subcategory", "A subcategory, such as erp-crm"),
        list("technology", "A technology, such as browser-based").in_list(),
        Field::only_in_file("risk").in_list(),
        list(
            "exclude",
            "The name of an application that is not to be in it",
        ),
        list("saas-certification", "A certification of SaaS applications")
            .at("/saas_certifications")
            .heading("SaaS certifications"),
        list("saas-risk", "A risk of SaaS applications").heading("SaaS risk"),
        switch("evasive", "Only applications that are evasive"),
        switch(
            "excessive-bandwidth-use",
            "Only applications that use much bandwidth",
        ),
        switch(
            "has-known-vulnerabilities",
            "Only applications with known vulnerabilities",
        ),
        switch("is-saas", "Only SaaS applications").heading("Is SaaS"),
        switch("new-appid", "Only applications that are new").heading("New App-ID"),
        switch("pervasive", "Only applications that are widely used"),
        switch("prone-to-misuse", "Only applications that are often misused"),
        switch(
            "transfers-files",
            "Only applications that can transfer files",
        ),
        switch(
            "tunnels-other-apps",
            "Only applications that can carry others",
        ),
        switch("used-by-malware", "Only applications that malware uses"),
        list("tag", "A tag that an application has")
            .at("/tagging/tag")
            .one_of("tagging")
            .only_if_there(),
        Field::only_in_file("no-tag")
            .at("/tagging/no_tag")
            .one_of("tagging")
            .only_if_there(),
    ])
    // The SDK has another name for the one, and names the other only in an answer.
    .untyped("/subcategory")
    .untyped("/tagging/tag")
    .untyped("/tagging/no_tag")
    .settle(|before, after, given| {
        refuse_false(before, given)?;
        SENT.refuse_change(before, after)
    })
    .prepare(|body, _| SENT.refuse_others(body))
    .help_note(concat!(
        tried!(),
        " On 2026-12-28, `create`, `update` and `export` worked there with a subcategory, `replace` with a tag, and \
         `import` with `no_tag`. `list` shows the first 100, `--limit` sets another number, and `--all` reads every \
         one. `--name` asks for one filter, and `--search` looks in what the table shows. `export` leaves out what the vendor made."
    ))
    .create_note(concat!(
        names!(),
        " A switch such as `--evasive` can only be true. `risk`, a list of numbers from 1 to 5, comes from a file."
    ))
    .change_help(concat!(
        names!(),
        " A filter that has such a field already cannot be changed. `import` takes it if the file has it unchanged. \
         A switch such as `evasive` can only be true: to turn it off, use `replace` with a file without it."
    ));
    let resource = reading_calls!(resource, NO_DEVICE, cause: CAUSE);
    changing_calls!(resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    }))
    .delete_warning(async |_, found| Ok(SENT.cannot_make_again(&found.item)))
}

/// The vendor's specification says that only true is valid. What the service itself has can stay.
fn refuse_false(before: &Value, given: &Value) -> Result<(), Error> {
    let off = |name: &&&str| given[**name] == false && before[**name] != false;
    match SENT.fields.iter().find(off) {
        Some(name) => Err(Error::Operational(format!(
            "`{name}` can only be true; to turn it off, use `replace` with a file without it, and leave it out of a \
             new filter"
        ))),
        None => Ok(()),
    }
}

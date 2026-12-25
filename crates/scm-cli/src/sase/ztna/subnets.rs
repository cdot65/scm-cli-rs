use scm_sdk::prisma_access::ztna::{ZtnaClient, ZtnaPage};
use scm_sdk::{Client, RawRequest, Result as SdkResult};
use serde_json::Value;

use super::with_groups::WithGroups;
use super::{LAST, PAGE, filter_values, filter_values_command, options, page};
use crate::error::Error;
use crate::flags;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

/// Of the area `ztna`, where every client of the SDK has it too.
const PATH: &str = "/sse/connector/v2.0/api/subnets";

const ABOUT: &str = concat!(
    super::note!(),
    "\n\nA subnet has the IP addresses that the connectors of its groups lead to. The vendor's document has one text in \
     `ip_subnets`, and the SDK a list. Nobody has seen a real one, so scm shows it as it comes and never sends it: \
     `create`, `update`, `replace` and `import` are held back, because each of them would. Use the web interface for \
     them. `export` is held back too, because no command would take its file. `subnets list --all --output json` has \
     the data."
);

/// Reads subnets without the SDK's type, which would fail if the vendor's document is right (decision C8 of the PRD).
pub(super) struct Subnets {
    sdk: ZtnaClient,
    client: Client,
    region: Option<String>,
}

impl Subnets {
    fn new(client: Client) -> SdkResult<Self> {
        Ok(Self {
            sdk: ZtnaClient::new(client.clone())?,
            client,
            region: None,
        })
    }

    fn with_region(self, region: String) -> SdkResult<Self> {
        Ok(Self {
            sdk: self.sdk.with_region(&region)?,
            client: self.client,
            region: Some(region),
        })
    }

    fn read(&self) -> SdkResult<RawRequest> {
        let request = RawRequest::read(PATH);
        match &self.region {
            Some(region) => request.header("x-panw-region", region),
            None => Ok(request),
        }
    }
}

pub(super) fn subnets() -> Resource<Subnets> {
    Resource::new(
        Names {
            name: "subnets",
            one: "subnet",
            about: "Subnets",
        },
        Identity::id(IdForm::Any, "/oid").named("/name"),
        Service::Sase,
        Subnets::new,
    )
    .region_of_tenant(Subnets::with_region)
    .done_note(LAST)
    .help_note(ABOUT)
    .fields([
        Field::read_only("ip-subnets").heading("Subnets").in_list(),
        Field::read_only("description").in_list(),
        Field::read_only("group").heading("Connector groups"),
        Field::read_only("app-enabled").heading("Enabled").in_list(),
        Field::read_only("icmp-allowed").heading("ICMP allowed"),
        Field::read_only("created-time"),
        Field::read_only("updated-time"),
    ])
    .filters([flags::field_filter()])
    .list_by_offset_checked(PAGE, async |subnets, query, offset| {
        let options = options(&query, offset)?;
        let numbers = [("offset", options.offset), ("limit", options.limit)];
        let numbers = numbers.map(|(name, number)| (name, number.map(|number| number.to_string())));
        let typed = numbers.into_iter().chain([("filters", options.filters)]);
        let typed = typed.filter_map(|(name, value)| Some((name.to_owned(), value?)));
        let request = subnets.read()?.query(typed);
        let list = subnets.client.send_json(request, None).await;
        let list: ZtnaPage<Value> = list.map_err(Error::of_ztna)?;
        let (items, more) = page(list, offset)?;
        let items: Vec<_> = items.into_iter().map(WithGroups).collect();
        Ok::<_, Failure>((items, more))
    })
    .get_checked(async |subnets, id: String| {
        let request = subnets.read()?.segment(id)?;
        let item: SdkResult<Value> = subnets.client.send_json(request, None).await;
        Ok::<_, Failure>(WithGroups(item.map_err(Error::of_ztna)?))
    })
    .delete(async |subnets, found| subnets.sdk.subnets().delete(&found.id, None).await)
    .delete_warning(async |_, _| Ok(Some("which scm cannot make again".into())))
    .deletion_only_requested("`subnets list` shows whether it is still there")
    .hand_written(filter_values_command(), |program, matches| {
        filter_values(program, matches, async |client, options| {
            client.subnets().filters(&options, None).await
        })
    })
}

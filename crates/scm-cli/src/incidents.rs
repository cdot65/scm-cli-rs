//! `scm incidents`: what is wrong in any product of the tenant. It is a domain with one resource (DESIGN section 3).
//!
//! The alerts of `scm sase insights` come from another service. A real tenant answered on 2026-12-27.

use clap::{Arg, ArgAction};
use scm_sdk::strata::incidents::IncidentsClient;
use scm_sdk::{Client, Error as SdkError, ErrorKind, RawRequest, Result as SdkResult};
use serde::Serialize;
use serde_json::{Value, json};

use crate::error::Error;
use crate::resource::guess::is_suspect;
use crate::resource::{Failure, Field, FirstPage, IdForm, Identity, More, Names, Query, Resource};
use crate::sase::{hide_in_texts, request};
use crate::tenant::Service;

/// The most incidents that the SDK asks for on one page.
const MOST: u32 = 1000;

const SEARCH: &str = "/incidents/v1/search";
const DETAILS: &str = "/incidents/v1/details";

const NOTE: &str = "\
An incident can be about any product. It is not an alert of Prisma Access, which `scm sase insights alerts` shows, and \
not an incident of Enterprise DLP.

They ask in one region: that of the registered tenant, which `scm tenant update <name> --region <region>` sets, or the \
one of `--region`. Without either they stop. A wrong region can look like one without any incidents.

The service looks back about 180 days, and scm cannot change that. Older incidents are missing without a message.

Words of `--status`, `--severity` and `--product` that scm knows can be typed in small letters: Raised, Cleared, \
Critical, High, Warning, Informational, NGFW, Posture and `Prisma Access`. Any other word is sent as it is typed. The \
service tells capital letters from small ones, and with a word that it does not know, the list is empty. A field that it cannot sort by is an error.

An incident names what it is about, which can be sites, addresses and people, so take care who gets the output. \
JSON has its times in milliseconds since 1970, and the other formats in UTC.";

/// The words that a real tenant or the vendor's document has, with their capital letters.
const KNOWN: [&str; 9] = [
    "Raised",
    "Cleared",
    "Critical",
    "High",
    "Warning",
    "Informational",
    "NGFW",
    "Posture",
    "Prisma Access",
];

/// The SDK's client needs a region from the start, which a description gives only later.
pub(crate) struct Incidents {
    client: Client,
    region: String,
}

pub(crate) fn resource() -> Resource<Incidents> {
    let filter = |name: &'static str, value: &'static str, help: &'static str| {
        let flag = Arg::new(name).long(name).value_name(value);
        flag.action(ArgAction::Append).help(help)
    };
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "incidents",
            one: "incident",
            about: "Incidents",
        },
        Identity::id(IdForm::Any, "/incident_id"),
        Service::Strata,
        |client| {
            Ok(Incidents {
                client,
                region: String::new(),
            })
        },
    )
    .region_of_tenant(|incidents, region| {
        Ok(Incidents {
            region,
            ..incidents
        })
    })
    .help_note(NOTE)
    .fields([
        shown("title").in_list(),
        shown("severity").in_list(),
        shown("status").in_list(),
        shown("product").in_list(),
        shown("category").in_list(),
        shown("raised-time").milliseconds().in_list(),
        shown("updated-time").milliseconds().in_list(),
        shown("description"),
        shown("priority"),
        shown("sub-category"),
        // `get` has it at the second place.
        shown("code").or_at("/incident_code"),
        shown("cleared-time").milliseconds(),
        shown("acknowledged"),
        shown("acknowledged-by"),
        shown("primary-impacted-objects"),
        shown("related-impacted-objects"),
        shown("resource-context"),
        shown("remediations"),
        shown("detail"),
        shown("alerts"),
    ])
    .filters([
        filter(
            "status",
            "STATUS",
            "Show only incidents with this status, such as Raised; can be repeated",
        ),
        filter(
            "severity",
            "SEVERITY",
            "Show only incidents of this severity, such as Critical; can be repeated",
        ),
        filter(
            "product",
            "PRODUCT",
            "Show only incidents of this product, such as `Prisma Access`; can be repeated",
        ),
        Arg::new("sort-by")
            .long("sort-by")
            .value_name("FIELD")
            .help("Let the service sort by this field, such as updated_time; without it, the last changed come first"),
        Arg::new("descending")
            .long("descending")
            .action(ArgAction::SetTrue)
            .requires("sort-by")
            .help("Sort from high to low"),
    ])
    .list_by_page_checked(FirstPage::One, MOST, list)
    .get_checked(get)
}

impl Incidents {
    fn typed(&self) -> SdkResult<IncidentsClient> {
        IncidentsClient::new(self.client.clone(), &self.region, self.tenant())
    }

    fn tenant(&self) -> Option<String> {
        let tenant = self.client.oauth_context();
        tenant.map(|context| context.tsg_id().to_owned())
    }

    /// The answer to a read. The SDK insists on fields and types that an incident may not have, and then `request`
    /// asks once more without them.
    async fn or_raw(
        &self,
        answer: SdkResult<impl Serialize>,
        request: RawRequest,
    ) -> SdkResult<Value> {
        let error = match answer {
            Err(error) if error.kind() == ErrorKind::Decode => error,
            answer => return serde_json::to_value(answer?).map_err(|_| decode()),
        };
        // The first error says what was asked for, and the SDK does not know that of this request.
        self.raw(request).await.map_err(|_| error)
    }

    /// The answer as it came.
    async fn raw(&self, request: RawRequest) -> SdkResult<Value> {
        let mut request = request.header("x-panw-region", &self.region)?;
        if let Some(tenant) = self.tenant() {
            request = request.header("prisma-tenant", &tenant)?;
        }
        self.client.send_json(request, None).await
    }
}

fn decode() -> SdkError {
    SdkError::new(ErrorKind::Decode)
}

async fn list(
    incidents: Incidents,
    query: Query,
    page: u64,
) -> Result<(Vec<Value>, More), Failure> {
    let body = search(&query, page);
    let wanted = serde_json::from_value(body.clone());
    let wanted = wanted.map_err(|_| SdkError::new(ErrorKind::Validation))?;
    let answer = incidents.typed()?.search_raw(&wanted, None).await;
    let request = request(&incidents.client, "POST", SEARCH, &body)?;
    let mut answer = incidents.or_raw(answer, request).await?;
    let header = answer["header"].take();
    let total = count(&header["pagination"], "total_count")?;
    let mut found = match answer["data"].take() {
        Value::Array(found) => found,
        Value::Null if total == Some(0) => Vec::new(),
        _ => return Err(does_not_fit("data")),
    };
    let received = found.len() as u64;
    if count(&header, "dataCount")?.is_some_and(|counted| counted > received) {
        return Err(Failure::Own(Error::Operational(
            "the service counted more incidents on a page than it sent, so some may be missing"
                .into(),
        )));
    }
    // The service may send smaller pages than it was asked for. If it does not say so, only this page is certain.
    let up_to_here = |size| (page - 1).saturating_mul(size).saturating_add(received);
    let size = count(&header["pagination"], "page_size")?;
    let least = size.map_or(received, up_to_here);
    let most = up_to_here(size.unwrap_or(query.size.into()));
    let goes_on = count(&header["pagination"], "next_page")?.is_some_and(|next| next > page);
    let more = match total {
        Some(total) if received > 0 && total < least => More::Passed,
        // This may be the end or not, so it goes on until a page is empty. That one has the total to compare with.
        Some(total) if received > 0 && (total < most || total == most && goes_on) => More::Unknown,
        Some(total) => More::Total(total),
        None => More::Unknown,
    };
    found.iter_mut().for_each(read);
    Ok((found, more))
}

/// The SDK reads the answer as an incident, as the vendor documents it. But the service sends a list with one, or with
/// none for an unknown ID.
async fn get(incidents: Incidents, id: String) -> Result<Value, Failure> {
    let mut answer = incidents
        .raw(RawRequest::read(DETAILS).segment(&id)?)
        .await?;
    let mut incident = match answer.get_mut("data").map(Value::take) {
        None => answer,
        Some(Value::Array(mut found)) if found.len() <= 1 => found.pop().ok_or_else(|| {
            Failure::Own(Error::Operational(
                "there is no incident with that ID in this region".into(),
            ))
        })?,
        Some(_) => return Err(does_not_fit("data")),
    };
    read(&mut incident);
    Ok(incident)
}

/// Puts JSON in the place of the fields that are a text of it, and hides what looks like a secret in deeper ones.
fn read(incident: &mut Value) {
    for (name, field) in incident.as_object_mut().into_iter().flatten() {
        // As a text it is hidden as a whole. Names inside it may say nothing.
        if is_suspect(&format!("/{name}")) {
            continue;
        }
        let inner = field
            .as_str()
            .and_then(|text| serde_json::from_str(text).ok());
        if let Some(inner @ (Value::Array(_) | Value::Object(_))) = inner {
            *field = inner;
        }
    }
    hide_in_texts(incident);
}

/// The body of a search. The order that is sent without `--sort-by` is the one that the vendor's example has.
fn search(query: &Query, page: u64) -> Value {
    let field: Option<String> = query.filter("sort-by");
    let is_descending = field.is_none() || query.filter("descending").unwrap_or(false);
    let order = json!({
        "property": field.as_deref().unwrap_or("updated_time"),
        "order": if is_descending { "desc" } else { "asc" },
    });
    let mut body = json!({
        "pagination": {"page_size": query.size, "page_number": page, "order_by": [order]},
    });
    let rules = ["status", "severity", "product"].into_iter();
    let rules = rules.filter_map(|property| {
        let values: Vec<String> = query.filter_values(property);
        let values: Vec<String> = values.into_iter().map(in_capitals).collect();
        (!values.is_empty())
            .then(|| json!({"property": property, "operator": "in", "values": values}))
    });
    let rules: Vec<Value> = rules.collect();
    if !rules.is_empty() {
        body["filter"] = json!({"rules": rules});
    }
    body
}

/// A word that `scm` knows with the capital letters that the service wants.
fn in_capitals(word: String) -> String {
    let known = KNOWN.iter().find(|known| known.eq_ignore_ascii_case(&word));
    known.map_or(word, |known| (*known).to_owned())
}

/// A number in what the service says about a page, if it is there.
fn count(of: &Value, field: &str) -> Result<Option<u64>, Failure> {
    match &of[field] {
        Value::Null => Ok(None),
        number => number.as_u64().map(Some).ok_or_else(|| does_not_fit(field)),
    }
}

/// The same words as for an answer that the SDK cannot read.
fn does_not_fit(field: &str) -> Failure {
    Failure::Own(Error::Operational(format!(
        "the service sent a response scm does not understand: `{field}` is missing or not what scm expects"
    )))
}

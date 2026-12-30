//! Which version of the configuration a request reads. The service takes a word for it with each `list` and `get` of what
//! lives in the draft.

use std::ops::Deref;

use scm_sdk::Client;
use scm_sdk::prisma_browser::{ConfigurationVersion, PrismaBrowserClient};
use serde_json::Value;

use super::raw::{self, Place, own};
use crate::resource::{CursorPage, Failure, Query};

/// The client of a resource that lives in the draft. Only its own `list` and `get` know the version. Whatever else a
/// command does with it reads and changes the draft, which is what the service takes a request without a version for.
#[derive(Clone)]
pub(super) struct Versioned {
    browser: PrismaBrowserClient,
    is_published: bool,
}

impl Deref for Versioned {
    type Target = PrismaBrowserClient;

    fn deref(&self) -> &PrismaBrowserClient {
        &self.browser
    }
}

impl Versioned {
    pub(super) fn new(client: Client) -> scm_sdk::Result<Self> {
        Ok(Self {
            browser: PrismaBrowserClient::new(client)?,
            is_published: false,
        })
    }

    /// For [`Resource::published`](crate::resource::Resource::published).
    pub(super) fn published(self) -> scm_sdk::Result<Self> {
        Ok(Self {
            is_published: true,
            ..self
        })
    }

    pub(super) async fn list(
        &self,
        place: Place,
        query: &Query,
        cursor: Option<String>,
        mut filters: Vec<(String, String)>,
    ) -> Result<CursorPage<Value>, Failure> {
        if !self.is_published {
            return raw::list(self, place, query, cursor, filters).await;
        }
        filters.extend(active());
        let page = raw::page_and_rest(self, place.read()?, query.size, cursor, filters).await?;
        let (items, next, rest) = page;
        refuse_draft(&rest)?;
        Ok((items, next, None))
    }

    pub(super) async fn get(&self, place: Place, id: &str) -> Result<Value, Failure> {
        if !self.is_published {
            return raw::get(self, place, id).await;
        }
        let request = place.read()?.segment(id)?.query(active());
        let item = raw::item(self, request).await?;
        refuse_draft(&item)?;
        Ok(item)
    }
}

fn active() -> Vec<(String, String)> {
    let version = ConfigurationVersion::Active.as_str().to_owned();
    vec![("configurationVersion".to_owned(), version)]
}

/// Most answers say of which version they are. Not each `get` was tried with a real tenant, and one that ignores the
/// version would show the draft as if the users had it.
fn refuse_draft(answer: &Value) -> Result<(), Failure> {
    if answer["metadata"]["configurationVersion"]["status"] == "draft" {
        return Err(own(
            "scm asked for what is published, and the service sent the draft, so nothing is shown",
        ));
    }
    Ok(())
}

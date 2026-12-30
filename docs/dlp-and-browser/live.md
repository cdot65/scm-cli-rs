# What one real tenant answered on 2026-12-28

These facts win over the documents. No values of the tenant are here on purpose.

## DLP
- Every `/v2/api/*` list answered. Items: data-patterns 1187 (57 custom, 1130 predefined), data-profiles 27, dictionaries 32, data-filtering-profiles 27, document-types 44; peripherals, endpoint-policies and edm-datasets were empty. `ocr` is a list of 7 services with `ocr_enablement`: airs, email-dlp, endpoint-dlp, ngfw, prisma-access, prisma-access-browser, prisma-saas.
- **A page has at most 50 items,** also if `size` is 100, 500 or 1000. The answer then says `size: 50`, without an error. `last`, `number`, `total_elements` and `total_pages` are right.
- **Without `sort` the pages overlap:** all 24 pages of data-patterns had only 692 different IDs of 1187, the others twice or more. `sort=name,asc` and `sort=id,asc` gave all 1187. `sort=audit_metadata.created_at,asc` gave 606. So every list has to send a sort by a unique field.
- `name=<text>` filters by a part of the name, without case. Names were unique in every list, but nothing says that they have to be.
- IDs: 24 hex digits, but numbers of 8 digits for data profiles. `get` of an unknown data pattern: HTTP 404. `get` of a data pattern has the same fields as the list.
- Dictionary: `keywords` is null unless `keywords=true` is asked for. `original_file_name` can be empty.
- data-patterns: `type` custom or predefined; `status` active, disabled or deprecated; technique regex or ml. `is_parent_managed` is there on most.
- Times in `audit_metadata` are milliseconds since 1970. `created_by` and `updated_by` can be null, or an account.
- Incidents, `POST /v4/api/incidents` with `{"time_range": "HOUR_24"}` or `DAY_30`: at once `status: READY`, `rows: []`, `total_rows: 0`, a `query_token`. So no real incident could be seen.
- Old incidents, `GET /v2/api/incidents`: HTTP 400 without `region`; with `region=us` an empty list. `GET /v2/api/incidents/assignee`: HTTP 503; `/v1/api/incidents/assignee`: `[]`.

## Prisma Access Browser
- Every GET list answered: users 2, devices, device groups, user groups, tags, user requests, cloud storage, IdP sync: empty. applications 75909 (all of type `catalog`), application groups 3, policy: access-and-data 3 items, customization 1, security 1, sign-in 1.
- Paging: `limit` and `cursor`. `pageInfo` has `hasNextPage`, `cursor`, and mostly `totalCount` (missing for user requests and when the cursor is past the end). `limit=1000` worked for applications. The cursor is there also when `hasNextPage` is false. `cursor` can be null or "".
- `applications?name=github` filters by a part of the name (4 answers). `search=` is HTTP 400.
- `applications/<type>` with custom, catalog, private, ssh and rdp: HTTP 400. The right words of the types are to be taken from the SDK's document.
- An unknown or malformed ID is HTTP 400, not 404.
- A policy overview has items with `id`, `name`, `type` (`rule` or `section`), `mode`, `position`, `evaluationOrder`, `isBaseline`, `description`. A rule by its ID has `priority` in place of `position`, `scope`, and `applications`/`access`/`dataControls`/`tracking` or `controls` or `action`, by plane.
- Answers about configuration have `metadata.configurationVersion` with `status: draft`: changes go into a draft and need `publish`. `draft/pending-changes` was empty and answered with `draftUpdateTime`.
- evidences: HTTP 400 without `userId`, `startTime` and `endTime`; with them an empty list.
- A user has `email`, `name`, `externalId`, `profilePictureURL`, `firstSeen`, `lastSeen`, `deletedTime`, `status`, `provider`.

The SDK's types read and wrote all these answers without a loss.

- **`scm browser`, everything that reads** (2026-12-28): every `list`, `get` and filter worked. An ID is `0`, two letters for the kind (`UR` user, `AP` application, `AG` application group, `RL` rule) and 26 more. What has not this form is HTTP 400 `VALIDATION_ERROR`; an unknown one is `NOT_FOUND`.
- `user-requests?request.user_id=` wants the external ID of the user (a UUID). The ID of `users` is HTTP 400.
- A filter with `cursor` works, and the next page has other items. The tenant has 59 categories. Types that have applications: `catalog` and `localdesktopcatalog`.

### Changes (2026-12-28, with test items of its own)

- **Tags, user groups, applications, application groups, device groups:** create, change, export, import and delete work, all in the draft. A second tag with the same name: HTTP 409. An application that a group has cannot be deleted (HTTP 400), nor a tag that an application has (HTTP 409).
- **Applications:** `manifest.example` becomes `*://manifest.example/*`, a space `%20`, and `www.` goes. `protocol` of a non-web one is `ssh` or `rdp`, not `TCP`. `domainSuffix` is refused if the tenant has no short host names. `executables` is `{"data": [{"originalFileName": "…"}]}`. A request with `rdsGatewayHostname: null` and any `bypassRdsGatewayForLocalAddresses` is refused; with the first alone, both go. The classification and the tags of a catalog application can be changed and put back, and then it is no pending change.
- **Device groups:** the service adds `negate: false` to each attribute, and `devices`. PUT turns off what it does not name.
- **Rules and sections** of all four policies: create, change, move and delete work. A new rule or section goes to the top. `controls`, null for one of them, `scope` with a group and back to all, and `applications` with IDs and URLs work. If the last control goes, `dataControls` is not shown any more. A section goes without its rules.
- **`customization` rules refuse `customHttpHeader` and `userAgent`** (HTTP 400, "this control has migrated to Access & Data Controls"), although the default rule shows both. That rule can be changed as it is, with both at `{"mode": "default"}`.
- **Assets:** all six kinds were taken. The ID of a picture ends with `.png`. Nothing can delete them.
- **`publish`** with `draftUpdateTime` works. **`partial-publish` wants `{"entities": [{"entityId": "…"}]}`**, and refuses the documented `entityIds`. `discard` works.
- `lastUpdatedBy` of a pending change is the client ID of the service account.
- **Plugins** are no part of the draft. One for an application that is only in the draft: HTTP 400.
- **Users:** `suspend` shows as `suspended` at once, and `resume` as `active`. After a group was deleted and published, `users` still showed it for a while.
- **Cloud storage:** wrong credentials are HTTP 422, for Microsoft and Google, and nothing is saved.
- `export-terraform` has only `import` blocks, no bodies.

### The published version (2026-12-30, `configurationVersion`, with an empty draft)

- `list` of application groups, tags, applications and device groups, and of the `access-and-data` and `security` policies, take `draft` and `active`. So does `get` of an application group and of an application. Another word is HTTP 400.
- A tag that was only in the draft: `list` and `get` had it with `draft`. With `active` it was not in the list, and `get` was HTTP 404. The tag was deleted again, and nothing was published.
- Then with `scm` and `--published`: `list` of all twelve resources, and `get` of a rule of each policy, an application and an application group. A rule names its version in `metadata.configurationVersion.status`, `active` or `draft`. An application group and an application do not with `active`.
- A new tag, application group, device group and a section of each policy: not in the published lists, and `get --published` says that only the draft has them, by name and by ID. All were deleted, and the draft was empty again.
- Not tried: an item that is in both versions with different fields, and `get --published` of a tag, a device group or a section that is published. The tenant had none.

## DLP: changes (2026-12-28, with test items of its own)

- **PATCH of a data pattern** answers with success, but changes only the name and the description. `matching_rules` and `detection_config` stay as they were, without a word. The PUT changes all of it and counts `version` up.
- A pattern always has the levels `high` and `low`. Without them the service sets `proximity_distance` 200 and `tags` `{"classification": ["pab", "endpoint"]}`.
- A second pattern with the same name: HTTP 409. DELETE archives it: `status: deleted`, the name gets `_archived_` and the time, and it stays in the list. A new pattern can have the old name.
- **The name of a dictionary cannot be changed:** PATCH and PUT answer with success and keep the old one. A second dictionary with the same name is taken.
- PATCH of a dictionary changes description, category, region and `is_case_sensitive`. A PUT without `is_case_sensitive` makes it false. `tags` stay after a PUT.
- `region_name: us` is HTTP 400. `Germany` was taken. All keywords come back with `keywords=true`, in order, and the count is right.
- DELETE of a dictionary is final: it is no longer in the list.

**Data profiles**

- A new data profile gets a filtering profile of the same name, `tags` `{"classification": ["pab", "endpoint"]}` and `ai_onboarding` false. `advance_data_patterns_rule_request` is the text of its rules and follows them. A second one with the same name: HTTP 409.
- PUT changes the description and the rules. Another name: HTTP 500, and nothing changes.

**Filtering profiles**

- PUT with `direction` `UPLOAD` or `DOWNLOAD`: HTTP 400. `BOTH`, `both`, `c2s` and `s2c` are taken. `log_severity` in capitals is taken.
- After most changes, `exclusions` has `DLP App Exclusion` and `DLP App Exclusion Filter`, also if the PUT did not.
- The query `status` is HTTP 500 with every word that was tried (`enabled`, `ENABLED`, `active`, `true`, `disabled`).

**Endpoint policies**

- `usbs`, `printers` and `network_shares` each need `any` and `none`. `classifiers.file_types` needs `any: true`.
- **PUT gives the policy a new ID and `priority` null.** PATCH (`application/merge-patch+json`) changes name, description, severity, `enabled`, type, scope, response and classifiers, and keeps the ID and the place. It ignores `priority`.
- `priority: 1` of a new one moves the others down. Without it the new one goes to the end. Empty texts and lists are not shown again.
- A POST with the name of another one: HTTP 500.

**Peripherals, OCR, document types**

- `printer_type` is `usb` or `network`. A printer of the type `network` loses `vendor_id` and `product_id` without a word. PUT keeps the ID, and can change the name. A second one with the same name: HTTP 409.
- OCR: `ENABLED`, `DISABLED` and `REQUESTED` are each shown as they were set.
- `audit_metadata` has numbers for the times, which the SDK's types for document types, endpoint policies and peripherals refuse.
- Document types: a fingerprint is `completed` at once, a classifier `inProgress` first. `metadata.original_file_name` is there only for a fingerprint. Two can have the same name.

**Incidents and reports**

- There are none. The search takes every filter and window of `scm` and finds nothing. An unknown report ID is HTTP 400, an unknown incident a clear "not found".

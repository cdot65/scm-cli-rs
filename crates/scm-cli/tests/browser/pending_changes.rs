use super::*;

const PATH: &str = "/configuration-management/draft/pending-changes";

fn change(kind: &str, operation: &str) -> Value {
    json!({
        "entityId": id("RL", 1), "entityType": kind, "name": "night watch", "operation": operation,
        "lastUpdatedBy": "anna@harbour.example",
    })
}

#[test]
fn a_list_passes_its_filters_on() {
    let world = World::new(1);
    let request = page(PATH)
        .query("entityTypes", "securityRule")
        .query("entityTypes", "tag")
        .query("lastUpdatedBy", "me");
    let mut answer = listed(&[change("securityRule", "updated")]);
    answer["draftUpdateTime"] = "2026-02-01T00:00:00Z".into();
    world.expect(request, 200, answer);
    let words =
        "pending-changes list --type securityRule --type tag --changed-by me --output table";
    let run = world.run(words, &[]);
    let table = run.stdout_text();
    for shown in [
        "securityRule",
        "night watch",
        "updated",
        "anna@harbour.example",
    ] {
        assert!(table.contains(shown), "{shown}: {table}");
    }
    world.done();
}

#[test]
fn a_tenant_without_a_draft_is_said_to_be_one() {
    let world = World::new(1);
    world.expect(page(PATH), 501, json!({}));
    let error = failure(&world.run("pending-changes list", &[]), 1);
    assert!(error.contains("this tenant has no draft"), "{error}");
    world.done();
}

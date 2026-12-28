use super::*;

fn request() -> Value {
    json!({
        "id": id("UR", 1), "type": "WebAccess", "status": "Pending", "userId": id("US", 1),
        "url": "https://quay.example/plans?access_token=s3cretquery", "reason": "I need the plans",
        "createdAt": "2026-02-01T00:00:00Z",
    })
}

#[test]
fn a_list_passes_its_filters_on() {
    let world = World::new(1);
    let user = id("UR", 1);
    let query = page("/user-requests")
        .query("request.type", "WebAccess")
        .query("request.status", "Pending")
        .query("request.user_id", "external-1");
    let found = json!({"id": user, "externalId": "external-1"});
    world.expect(one(&format!("/users/{user}")), 200, found);
    let mut answer = listed(&[request()]);
    // The service sends no total here.
    answer["pageInfo"] = json!({"hasNextPage": false, "cursor": ""});
    world.expect(query, 200, answer);
    let words = "user-requests list --type WebAccess --status Pending --output table --user-id";
    let run = world.run(words, &[&user]);
    let table = run.stdout_text();
    assert!(
        table.contains("quay.example") && table.contains("Pending"),
        "{table}"
    );
    assert!(!table.contains("s3cretquery"), "{table}");
    world.done();
}

#[test]
fn a_request_is_found_by_its_id_alone() {
    let world = World::new(2);
    let path = format!("/user-requests/{}", id("UR", 1));
    world.expect(one(&path), 200, request());
    let shown = data(&world.run("user-requests get --output json", &[&id("UR", 1)]));
    assert_eq!(shown["reason"], "I need the plans");
    world.expect(one(&path), 400, json!({}));
    let error = failure(&world.run("user-requests get", &[&id("UR", 1)]), 1);
    assert!(error.contains("there is no user request"), "{error}");
    world.done();
}

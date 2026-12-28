use super::*;

fn user(number: usize, email: &str) -> Value {
    json!({
        "id": id("US", number), "externalId": format!("ext-{number}"), "email": email, "name": "Anna Boat",
        "status": "active", "provider": "scm", "firstSeen": "2026-01-01T00:00:00Z",
        "lastSeen": "2026-02-01T00:00:00Z", "deletedTime": "0001-01-01T00:00:00Z",
        "profilePictureURL": "https://pictures.example/a?sig=s3cretsignature",
    })
}

#[test]
fn a_list_passes_its_filters_on() {
    let world = World::new(1);
    let group = id("UG", 1);
    let request = page("/users")
        .query("user.status", "suspended")
        .query("groupId", &group)
        .query("includeDeleted", "true");
    world.expect(request, 200, listed(&[user(1, "anna@harbour.example")]));
    let words = "users list --status suspended --with-deleted --output table --user-group-id";
    let run = world.run(words, &[&group]);
    let table = run.stdout_text();
    for shown in [
        "anna@harbour.example",
        "Anna Boat",
        "active",
        "scm",
        "2026-02-01",
    ] {
        assert!(table.contains(shown), "{shown}: {table}");
    }
    assert!(!table.contains("0001-01-01"), "{table}");
    world.done();
}

#[test]
fn a_user_is_found_by_email_address_or_id() {
    let world = World::new(2);
    let anna = user(1, "anna@harbour.example");
    let path = format!("/users/{}", id("US", 1));
    world.expect(
        one("/users").query("limit", "1000"),
        200,
        listed(std::slice::from_ref(&anna)),
    );
    world.expect(one(&path).times(2), 200, anna);
    let run = world.run("users get anna@harbour.example --output json", &[]);
    let shown = data(&run);
    assert_eq!(shown["externalId"], "ext-1");
    assert!(!run.stdout_text().contains("s3cretsignature"));
    let run = world.run("users get --output json", &[&id("US", 1)]);
    assert_eq!(data(&run)["email"], "anna@harbour.example");
    world.done();
}

/// Private data is only in the output.
#[test]
fn no_error_and_no_trace_names_a_person() {
    let world = World::new(1);
    let anna = user(1, "anna@harbour.example");
    world.expect(one("/users").query("limit", "1000"), 200, listed(&[anna]));
    let run = world.run("users get bert@harbour.example --debug", &[]);
    let error = failure(&run, 1);
    let trace = world.traced();
    for private in ["anna", "bert", "Boat", "harbour"] {
        assert!(!error.contains(private), "{error}");
        assert!(!trace.contains(private), "{trace}");
    }
    world.done();
}

#[test]
fn two_users_with_one_address_are_told_apart_by_their_ids_alone() {
    let world = World::new(1);
    let both = [
        user(1, "anna@harbour.example"),
        user(2, "anna@harbour.example"),
    ];
    world.expect(one("/users").query("limit", "1000"), 200, listed(&both));
    let error = failure(&world.run("users get anna@harbour.example", &[]), 1);
    assert!(
        error.contains(&id("US", 1)) && error.contains(&id("US", 2)),
        "{error}"
    );
    assert!(!error.contains("harbour"), "{error}");
    world.done();
}

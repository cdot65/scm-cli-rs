use super::*;

const PREVIEW: &str = "x-prisma-browser-preview";

fn group(number: usize, provider: &str) -> Value {
    json!({"id": id("UG", number), "name": format!("crew {number}"), "provider": provider, "createdAt": "2026-01-01T00:00:00Z"})
}

fn member(number: usize) -> Value {
    json!({"id": id("US", number), "name": "Anna Boat", "email": format!("m{number}@harbour.example")})
}

#[test]
fn a_list_shows_where_the_groups_come_from() {
    let world = World::new(1);
    world.expect(
        page("/user-groups"),
        200,
        listed(&[group(1, "sso"), group(2, "local")]),
    );
    let run = world.run("user-groups list --output table", &[]);
    let table = run.stdout_text();
    assert!(table.contains("crew 1") && table.contains("sso"), "{table}");
    world.done();
}

#[test]
fn a_group_comes_with_its_members_from_every_page() {
    let world = World::new(1);
    let path = format!("/user-groups/{}", id("UG", 1));
    world.expect(one(&path), 200, group(1, "local"));
    let members = || {
        let request = one(&format!("{path}/members")).query("limit", "1000");
        request.header(PREVIEW, "user-group-members")
    };
    let more = json!({"data": [member(1)], "pageInfo": {"hasNextPage": true, "cursor": "c1"}});
    world.expect(members(), 200, more);
    world.expect(members().query("cursor", "c1"), 200, listed(&[member(2)]));
    let shown = data(&world.run("user-groups get --output json", &[&id("UG", 1)]));
    assert_eq!(shown["userIds"], json!([id("US", 1), id("US", 2)]));
    assert_eq!(shown["names"][id("US", 2)], "m2@harbour.example");
    world.done();
}

#[test]
fn a_group_without_all_of_its_members_is_not_shown() {
    for (answer, why) in [
        (
            json!({"pageInfo": {"hasNextPage": false}}),
            "without its items",
        ),
        (
            json!({"data": [{"name": "Anna Boat"}], "pageInfo": {"hasNextPage": false}}),
            "without its ID",
        ),
    ] {
        let world = World::new(1);
        let path = format!("/user-groups/{}", id("UG", 1));
        world.expect(one(&path), 200, group(1, "local"));
        world.expect(
            one(&format!("{path}/members")).query("limit", "1000"),
            200,
            answer,
        );
        let error = failure(&world.run("user-groups get", &[&id("UG", 1)]), 1);
        assert!(error.contains(why), "{error}");
        assert!(!error.contains("Anna"), "{error}");
        world.done();
    }
}

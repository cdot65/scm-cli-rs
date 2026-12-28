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

const PATH: &str = "/seb-api/v1/user-groups";

/// The two answers that a group is made of.
fn read(world: &World, provider: &str, members: &[usize]) {
    let path = format!("/user-groups/{}", id("UG", 1));
    world.expect(one(&path), 200, group(1, provider));
    let members: Vec<Value> = members.iter().map(|number| member(*number)).collect();
    world.expect(
        whole_page(&format!("{path}/members")),
        200,
        listed(&members),
    );
}

#[test]
fn members_come_and_go_by_their_addresses() {
    let world = World::new(1);
    read(&world, "local", &[1, 2]);
    // The whole list once, because the service was not seen to find a user by the address.
    world.expect(
        whole_page("/users"),
        200,
        listed(&[member(1), member(2), member(3)]),
    );
    let users = json!([
        {"userId": id("US", 3), "action": "add"}, {"userId": id("US", 1), "action": "remove"},
    ]);
    let put = Expect::put(format!("{PATH}/{}", id("UG", 1)));
    world.expect(put.json(json!({"users": users})), 200, json!({}));
    read(&world, "local", &[3, 2]);
    let run = world.run(
        "user-groups update --add-user m3@harbour.example --remove-user m1@harbour.example --output json",
        &[&id("UG", 1)],
    );
    assert_eq!(data(&run)["userIds"], json!([id("US", 3), id("US", 2)]));
    world.done();
}

#[test]
fn an_unknown_member_is_not_named_in_the_error() {
    let world = World::new(1);
    read(&world, "local", &[1]);
    world.expect(whole_page("/users"), 200, listed(&[member(1)]));
    let run = world.run(
        "user-groups update --remove-user m9@harbour.example",
        &[&id("UG", 1)],
    );
    let error = failure(&run, 1);
    assert!(
        error.contains("--remove-user") && error.contains("number 1"),
        "{error}"
    );
    assert!(!error.contains("harbour.example"), "{error}");
    world.done();
}

#[test]
fn a_member_who_does_not_leave_is_an_error() {
    let world = World::new(1);
    read(&world, "local", &[1, 2]);
    let body = json!({"users": [{"userId": id("US", 1), "action": "remove"}]});
    let put = Expect::put(format!("{PATH}/{}", id("UG", 1)));
    world.expect(put.json(body), 200, json!({}));
    read(&world, "local", &[1, 2]);
    let run = world.run(
        "user-groups update --remove-user",
        &[&id("US", 1), &id("UG", 1)],
    );
    let error = failure(&run, 1);
    assert!(error.contains("not what was asked for"), "{error}");
    world.done();
}

#[test]
fn a_group_of_the_directory_is_never_changed() {
    let world = World::new(2);
    for words in [
        "user-groups update --name crew",
        "user-groups delete --force",
    ] {
        read(&world, "sso", &[1]);
        let error = failure(&world.run(words, &[&id("UG", 1)]), 1);
        assert!(error.contains("comes from the directory"), "{error}");
    }
    world.done();
}

#[test]
fn a_new_group_has_the_ids_of_its_members() {
    let world = World::new(1);
    world.expect(whole_page("/users"), 200, listed(&[member(1), member(2)]));
    let body = json!({"name": "crew 1", "userIds": [id("US", 2)]});
    let made = json!({"id": id("UG", 1), "userGroupId": id("UG", 1)});
    world.expect(Expect::post(PATH).json(body), 201, made);
    read(&world, "local", &[2]);
    let run = world.run(
        "user-groups create --user m2@harbour.example --output json --name",
        &["crew 1"],
    );
    assert_eq!(data(&run)["userIds"], json!([id("US", 2)]));
    world.done();
}

/// What `export` writes is what is there, so `import` changes nothing.
#[test]
fn an_export_can_be_imported_again() {
    let world = World::new(2);
    let file = world
        .sandbox
        .home()
        .join("groups.json")
        .display()
        .to_string();
    let list = || {
        world.expect(
            whole_page("/user-groups"),
            200,
            listed(&[group(1, "local"), group(2, "sso")]),
        )
    };
    list();
    read(&world, "local", &[1]);
    let run = world.run("user-groups export --to-file", &[&file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    list();
    world.expect(one(&format!("/users/{}", id("US", 1))), 200, member(1));
    read(&world, "local", &[1]);
    let run = world.run("user-groups import --output json --file", &[&file]);
    assert_eq!(data(&run)[0]["result"], "unchanged");
    assert_eq!(data(&run).as_array().map(Vec::len), Some(1));
    world.done();
}

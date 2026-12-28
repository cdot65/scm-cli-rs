use super::*;

#[test]
fn a_tag_needs_the_header_of_the_preview() {
    let world = World::new(2);
    let tag = json!({"id": id("TG", 1), "name": "cargo"});
    let preview = |request: Expect| request.header("x-prisma-browser-preview", "application-tags");
    world.expect(
        preview(page("/applications/tags")),
        200,
        listed(std::slice::from_ref(&tag)),
    );
    let run = world.run("application-tags list --output json", &[]);
    assert_eq!(data(&run), json!([tag]));
    let path = format!("/applications/tags/{}", id("TG", 1));
    world.expect(preview(one(&path)), 200, tag.clone());
    let run = world.run("application-tags get --output json", &[&id("TG", 1)]);
    assert_eq!(data(&run), tag);
    world.done();
}

fn preview(request: Expect) -> Expect {
    request.header("x-prisma-browser-preview", "application-tags")
}

const PATH: &str = "/seb-api/v1/applications/tags";

#[test]
fn a_tag_is_made_renamed_and_deleted() {
    let world = World::new(4);
    let tag = |name: &str| json!({"id": id("TG", 1), "name": name});
    let path = format!("{PATH}/{}", id("TG", 1));
    let read = || preview(Expect::get(&path));
    let post = preview(Expect::post(PATH)).json(json!({"name": "cargo"}));
    world.expect(post, 201, json!({"id": id("TG", 1)}));
    world.expect(read(), 200, tag("cargo"));
    let run = world.run("application-tags create --name cargo --output json", &[]);
    assert_eq!(data(&run), tag("cargo"));
    let error = run.stderr_text();
    assert!(error.contains("scm browser publish"), "{error}");

    world.expect(read(), 200, tag("cargo"));
    let put = preview(Expect::put(&path)).json(json!({"name": "ballast"}));
    world.expect(put, 200, json!({}));
    world.expect(read(), 200, tag("ballast"));
    let run = world.run(
        "application-tags update --name ballast --output json",
        &[&id("TG", 1)],
    );
    assert_eq!(data(&run)["name"], "ballast");

    world.expect(read(), 200, tag("ballast"));
    world.expect(preview(Expect::delete(&path)), 409, json!({}));
    let error = failure(
        &world.run("application-tags delete --force", &[&id("TG", 1)]),
        1,
    );
    assert!(error.contains("still has this tag"), "{error}");
    world.done();
}

#[test]
fn a_name_that_is_too_long_is_not_sent() {
    let world = World::new(0);
    let error = failure(
        &world.run("application-tags create --name", &[&"a".repeat(128)]),
        1,
    );
    assert!(error.contains("at most 127"), "{error}");
    world.done();
}

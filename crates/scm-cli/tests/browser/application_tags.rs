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

use super::*;

fn group() -> Value {
    json!({
        "id": id("AG", 1), "name": "loading", "description": "All of the quay",
        "applications": [{"id": id("AP", 1), "name": "manifest", "type": "custom"}],
    })
}

#[test]
fn a_group_is_shown_in_the_form_that_a_change_takes() {
    let world = World::new(2);
    world.expect(page("/application-groups"), 200, listed(&[group()]));
    let run = world.run("application-groups list --output table", &[]);
    assert!(
        run.stdout_text().contains("All of the quay"),
        "{}",
        run.stderr_text()
    );
    world.expect(
        one(&format!("/application-groups/{}", id("AG", 1))),
        200,
        group(),
    );
    let shown = data(&world.run("application-groups get --output json", &[&id("AG", 1)]));
    assert_eq!(shown["applications"], json!([id("AP", 1)]));
    assert_eq!(shown["names"], json!({id("AP", 1): "manifest"}));
    world.done();
}

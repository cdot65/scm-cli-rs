//! `scm airs gateway ai-providers`: what an integration can be made for.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure};

const PATH: &str = "/ai_gw/admin/v2/utils/static-resources/ai-providers";

fn uuid(number: usize) -> String {
    format!("a0000000-0000-4000-8000-{number:012}")
}

fn provider(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "slug": slug, "name": name, "status": "active", "description": "Texts",
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
    })
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn catalog(world: &World, items: &[Value]) {
    let list = Expect::get(PATH).header("x-tsg-id", &*world.tenant.tsg_id);
    world.expect(list, 200, json!({"success": true, "data": items}));
}

/// Runs `scm airs gateway ai-providers <words>`.
#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    let args = ["airs", "gateway", "ai-providers", "--output", "json"];
    done(world.runner(&[&args, words].concat()).run())
}

#[test]
fn the_catalog_is_listed_whole() {
    let world = world(1);
    let all = [
        provider(1, "Lumen", "lumen"),
        provider(2, "Basalt", "basalt"),
    ];
    catalog(&world, &all);
    assert_eq!(data(&run(&world, &["list"])), Value::from(all.to_vec()));
    world.done();
}

#[test]
fn one_is_found_by_its_name_slug_or_id() {
    let world = world(4);
    let all = [
        provider(1, "Lumen", "lumen"),
        provider(2, "Basalt", "basalt"),
    ];
    let id = uuid(1);
    for word in ["Lumen", "lumen", &id, &id.to_uppercase()] {
        catalog(&world, &all);
        assert_eq!(data(&run(&world, &["get", word])), all[0], "{word}");
    }
    world.done();
}

#[test]
fn a_word_for_two_or_for_none_is_an_error() {
    let world = world(3);
    let all = [
        provider(1, "Lumen", "basalt"),
        provider(2, "basalt", "stone"),
    ];
    // Capitals count, as they do in every other name.
    for (word, why) in [
        ("basalt", "2 items match"),
        (
            "LUMEN",
            "there is no AI provider with that name, ID or slug",
        ),
        (
            "slate",
            "there is no AI provider with that name, ID or slug",
        ),
    ] {
        catalog(&world, &all);
        let error = failure(&run(&world, &["get", word]), 1);
        assert!(error.contains(why), "{word}: {error}");
    }
    world.done();
}

#[test]
fn an_answer_without_the_list_is_no_empty_list() {
    let world = world(1);
    world.expect(Expect::get(PATH), 200, json!({"success": true}));
    let error = failure(&run(&world, &["list"]), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

//! What an area can have besides resources: commands with their own code, and placeholders.

use serde_json::json;

use super::*;

/// The same command through `scm` and through the AIRS shortcut.
fn both(world: &World, words: &str) -> [Run; 2] {
    let inside = words.split(' ').skip(1);
    let runner = || Runner::new(&world.sandbox, PROBE);
    [
        runner().args(words.split(' ')).run(),
        runner().through_airs_link().args(inside).run(),
    ]
    .map(|run| run.unwrap_or_else(|error| panic!("{error}")))
}

#[test]
fn a_hand_written_command_runs_at_any_depth_and_beside_resources() {
    let world = World::new(0);
    for command in ["airs scan", "airs runtime scan", "airs apps probe"] {
        let [scm, airs] = both(&world, &format!("{command} --text hello --output json"));
        assert_eq!(data(&scm), json!({"domain": "scm airs", "text": "hello"}));
        assert_eq!(data(&airs), json!({"domain": "airs", "text": "hello"}));
    }
    world.done();
}

#[test]
fn a_placeholder_names_its_whole_path() {
    let world = World::new(0);
    for path in ["airs runtime sessions", "airs runtime later things"] {
        for more in ["", " list --limit s3cret", " --quiet"] {
            let [scm, airs] = both(&world, &format!("{path}{more}"));
            let error = |spelled| format!("error: `{spelled}` is not available yet\n");
            assert_eq!(failure(&scm, 2), error(format!("scm {path}")));
            assert_eq!(failure(&airs, 2), error(path.to_owned()));
        }
    }
    world.done();
}

#[test]
fn an_area_is_marked_only_while_nothing_in_it_works() {
    let world = World::new(0);
    let help = |words: &str| {
        let run = world.run(&args(words, &["--help"]));
        run.stdout_text().into_owned()
    };
    assert!(help("airs").starts_with("Prisma AIRS\n"));
    let runtime = help("airs runtime");
    assert!(runtime.starts_with("Runtime\n"), "{runtime}");
    assert!(runtime.contains("Later (not available yet)\n"), "{runtime}");
    assert!(
        runtime.contains("Sessions (not available yet)\n"),
        "{runtime}"
    );
    world.done();
}

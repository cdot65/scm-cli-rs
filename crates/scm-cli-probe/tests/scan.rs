//! `scm airs runtime scan` on a terminal, in the shipped `scm`. Everything else is tested in
//! `crates/scm-cli/tests/airs/runtime/scan.rs`.

use scm_cli_test_harness::{Runner, Sandbox};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

/// A line that somebody types there is not taken for the whole prompt.
#[test]
fn a_prompt_is_not_read_from_a_terminal() {
    let sandbox = Sandbox::new().unwrap();
    for flag in ["--prompt-file", "--response-file"] {
        let run = Runner::new(&sandbox, IN_TERMINAL)
            .args([SCM, "airs", "runtime", "scan", "--profile", "strict"])
            .args([flag, "-"])
            .run()
            .unwrap();
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(1), "{shown}");
        assert!(shown.contains("cannot be typed on a terminal"), "{shown}");
        assert!(shown.contains(&format!("`{flag}`")), "{shown}");
    }
}

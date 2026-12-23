//! `old_commands.txt` against the program and the migration page.

use super::super::old_commands::Table;

fn table() -> Table<'static> {
    Table::read("gateway", include_str!("old_commands.txt"))
}

#[test]
fn every_old_command_is_here() {
    table().has_every_old_command(113);
}

#[test]
fn an_old_command_that_is_still_right_works() {
    table().what_is_kept_works();
}

#[test]
fn an_old_command_that_changed_says_what_to_type() {
    table().what_changed_says_what_to_type();
}

#[test]
fn what_an_old_command_became_works() {
    table().what_it_became_works();
}

#[test]
fn the_migration_page_says_the_same() {
    table().migration_page_says_the_same();
}

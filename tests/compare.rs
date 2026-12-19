use serde_json::json;
use unflagged::compare_help;

#[test]
fn reorder_duplicates_and_descriptions_are_quiet() {
    let before = "Options:\n  -c, --config <PATH>\n  --json  Print as JSON\n";
    let after = "--json\r\n-c --config=FILE\r\n--config\r\n";
    assert!(compare_help("tool", before, after).unwrap().is_empty());
}

#[test]
fn only_option_rows_count_and_changes_are_sorted() {
    let before = "Usage: tool --extra\n  --old\n  -h, --help  See --other\n";
    let after = "-q, --quiet\n --color[=WHEN]\n --help\n --  End options\n";
    let changes = compare_help("tool run", before, after).unwrap();
    assert_eq!(
        json!(changes),
        json!([
            {"command":"tool run", "flag":"--color", "kind":"added"},
            {"command":"tool run", "flag":"--old", "kind":"removed"},
            {"command":"tool run", "flag":"--quiet", "kind":"added"}
        ])
    );
}

#[test]
fn unrecognised_input_is_never_a_mass_removal_or_an_empty_diff() {
    for bad in [
        "",
        "error: unknown option '--bad'",
        "Usage: cmd --help",
        "-h\n--",
    ] {
        assert!(compare_help("cmd", "--ok", bad).is_err());
        assert!(compare_help("cmd", bad, "--ok").is_err());
        assert!(compare_help("cmd", bad, bad).is_err());
    }
}

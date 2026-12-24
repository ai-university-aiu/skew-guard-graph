// Import the checker under test - Purpose: Exercise the repeated key refusal directly
use skew_guard_graph::repeated_json_key_checking::{repeated_json_key_checking_check, repeated_json_key_checking_check_lines};
// Import the command runner - Purpose: Drive every entry point through the real command line
use skew_guard_graph::command_line::{command_line_execute, Outcome};
// Import the property test tools - Purpose: Check the rule on many generated documents
use proptest::prelude::*;
// Import the file system module - Purpose: Copy fixtures and edit one input file
use std::fs;
// Import the counter types - Purpose: Number the temporary folders
use std::sync::atomic::{AtomicUsize, Ordering};
// Import the path types - Purpose: Name folders
use std::path::{Path, PathBuf};

// Create a counter - Purpose: Give every run its own temporary folder so parallel tests never collide
static RUN_COUNTER: AtomicUsize = AtomicUsize::new(0);

// Define a function called message_of with a result - Purpose: Pull the refusal message out of an error so tests can read it
fn message_of(result: Result<(), skew_guard_graph::error_model::GuardError>) -> String {
    // Return the message or an empty text - Purpose: Let tests assert on text
    result.err().map(|error| error.message).unwrap_or_default()
}

// Define a function called copy_folder with a source and a target - Purpose: Copy a fixture so edits never touch committed files
fn copy_folder(source: &Path, target: &Path) {
    // Create the target folder - Purpose: Have somewhere to copy to
    fs::create_dir_all(target).unwrap();
    // Loop block: For each entry in the source - Purpose: Copy every file and folder
    for entry in fs::read_dir(source).unwrap() {
        // Create a path variable called path - Purpose: Know what to copy
        let path = entry.unwrap().path();
        // Create the destination path - Purpose: Keep names the same
        let destination = target.join(path.file_name().unwrap());
        // Copy folders by recursion and files directly - Purpose: Copy the whole tree
        if path.is_dir() { copy_folder(&path, &destination); } else { fs::copy(&path, &destination).unwrap(); }
    }
}

// Define a function called insert_after with text, a position and a snippet - Purpose: Splice a snippet into a document
fn insert_after(text: &str, position: usize, snippet: &str) -> String {
    // Return the three parts joined - Purpose: Build the edited document
    format!("{}{}{}", &text[..=position], snippet, &text[position + 1..])
}

// Define a function called nth_open_brace with text and a count - Purpose: Find the position of the nth opening brace
fn nth_open_brace(text: &str, count: usize) -> usize {
    // Return the position of that brace - Purpose: Tell the caller where to insert
    text.match_indices('{').nth(count).map(|found| found.0).expect("the file has enough objects")
}

// Define a function called first_array_object with text - Purpose: Find the first object that sits directly inside an array
fn first_array_object(text: &str) -> usize {
    // Create the position of the first bracket followed by an opening brace - Purpose: Walk over the white space between them
    let bracket = text.match_indices('[').map(|found| found.0).find(|at| text[at + 1..].trim_start().starts_with('{')).expect("the file has an array of objects");
    // Return the brace position - Purpose: Tell the caller where to insert
    bracket + 1 + (text[bracket + 1..].len() - text[bracket + 1..].trim_start().len())
}

// Define the edits the tests make - Purpose: One name per kind of repeated key
#[derive(Clone, Copy, Debug)]
// Define a list of edit kinds - Purpose: Cover every place a repeated key can sit
enum Edit {
    // Add the top level repeat - Purpose: Repeat a key in the outermost object
    Top,
    // Add the nested repeat - Purpose: Repeat a key in the second object of the file
    Nested,
    // Add the repeat inside an array - Purpose: Repeat a key in an object that is an array element
    InsideArray,
    // Add the escaped repeat - Purpose: Write the same key twice, once with a unicode escape
    Escaped,
}

// Define a function called apply_edit with text and an edit - Purpose: Return the text with one repeated key added
fn apply_edit(text: &str, edit: Edit) -> String {
    // Conditional block: Choose the edit - Purpose: Put the repeat in the right place
    match edit {
        // Top level - Purpose: Insert right after the first brace
        Edit::Top => insert_after(text, nth_open_brace(text, 0), "\"zz_key\":1,\"zz_key\":2,"),
        // Nested - Purpose: Insert right after the second brace
        Edit::Nested => insert_after(text, nth_open_brace(text, 1), "\"zz_key\":1,\"zz_key\":2,"),
        // Inside an array - Purpose: Insert in the first array element object
        Edit::InsideArray => insert_after(text, first_array_object(text), "\"zz_key\":1,\"zz_key\":2,"),
        // Escaped - Purpose: The second key is the same text written with a unicode escape
        Edit::Escaped => insert_after(text, nth_open_brace(text, 0), "\"zz_key\":1,\"zz_\\u006bey\":2,"),
    }
}

// Define a structure called Entry - Purpose: Describe one place the tool reads JSON, with a fixture that reaches it
struct Entry { name: &'static str, fixture: &'static str, file: &'static str, arguments: Vec<&'static str>, lines: bool }

// Define a function called entries - Purpose: List every covered entry point with a command that reaches it
fn entries() -> Vec<Entry> {
    // Create the common tail of arguments - Purpose: Make runs deterministic
    let time = ["--current-time", "2026-12-23T00:00:00Z"];
    // Create a helper that joins arguments and the time - Purpose: Keep the table short
    let with_time = |mut list: Vec<&'static str>| { list.extend(time.iter().copied()); list };
    // Return the table - Purpose: One row per entry point
    vec![
        // The tool's own node file read by the native importer - Purpose: Cover importer_native
        Entry { name: "native importer", fixture: "fixture_clean_pair", file: "baseline.json", arguments: with_time(vec!["check", "--baseline", "{fixture}/baseline.json", "--candidate", "{fixture}/candidate.json", "--policy", "{fixture}/policy.json", "--graph", "{fixture}/graph.json"]), lines: false },
        // The statistics file read by the TensorFlow Data Validation importer - Purpose: Cover importer_tensorflow_parse
        Entry { name: "tensorflow importer", fixture: "fixture_importer_set", file: "statistics.json", arguments: with_time(vec!["check", "--baseline", "{fixture}/baseline.json", "--candidate", "{fixture}/statistics.json", "--candidate-format", "tensorflow_data_validation", "--policy", "{fixture}/policy.json"]), lines: false },
        // The graph file - Purpose: Cover graph_load
        Entry { name: "graph file", fixture: "fixture_blast_radius_chain", file: "graph.json", arguments: with_time(vec!["blast_radius", "--graph", "{fixture}/graph.json", "--feature", "raw"]), lines: false },
        // The policy file with its waivers - Purpose: Cover policy_load
        Entry { name: "policy file", fixture: "fixture_validate_policy_ok", file: "policy.json", arguments: with_time(vec!["validate_policy", "--policy", "{fixture}/policy.json", "--graph", "{fixture}/graph.json"]), lines: false },
        // The report file - Purpose: Cover command_support_load_report
        Entry { name: "report file", fixture: "fixture_render_report", file: "report.json", arguments: with_time(vec!["render", "--graph", "{fixture}/graph.json", "--report", "{fixture}/report.json", "--output-format", "dot"]), lines: false },
        // The shadow observation batch - Purpose: Cover the shadow_diff reader
        Entry { name: "shadow batch", fixture: "fixture_shadow_pairs", file: "observations.json", arguments: with_time(vec!["shadow_diff", "--observations", "{fixture}/observations.json", "--policy", "{fixture}/policy.json"]), lines: false },
        // The edge list given to build_graph - Purpose: Cover command_graph_read_list for edges
        Entry { name: "edge list", fixture: "fixture_build_graph", file: "edges.json", arguments: with_time(vec!["build_graph", "--nodes", "{fixture}/nodes.json", "--edges", "{fixture}/edges.json", "--models", "{fixture}/models.json"]), lines: false },
        // The model list given to build_graph - Purpose: Cover command_graph_read_list for models
        Entry { name: "model list", fixture: "fixture_build_graph", file: "models.json", arguments: with_time(vec!["build_graph", "--nodes", "{fixture}/nodes.json", "--edges", "{fixture}/edges.json", "--models", "{fixture}/models.json"]), lines: false },
        // The history file read back from storage - Purpose: Cover history_store_read_lines
        Entry { name: "history lines", fixture: "fixture_rolling_baseline_seasonal", file: "history/windows.jsonl", arguments: with_time(vec!["evaluate", "--graph", "{fixture}/graph.json", "--window-location", "{fixture}/window.json", "--policy", "{fixture}/policy.json", "--history", "{fixture}/history"]), lines: true },
    ]
}

// Define a function called run_entry with an entry and an optional edited file text - Purpose: Copy the fixture, apply the edit, run the command and return the outcome with the folder name
fn run_entry(entry: &Entry, edited: Option<&dyn Fn(&str) -> String>) -> (Outcome, String) {
    // Create the temporary folder path - Purpose: Isolate the run
    let temporary: PathBuf = std::env::temp_dir().join(format!("skew_guard_graph_repeated_keys_{}_{}_{}", std::process::id(), RUN_COUNTER.fetch_add(1, Ordering::SeqCst), entry.fixture));
    // Remove any old copy - Purpose: Start clean
    let _ = fs::remove_dir_all(&temporary);
    // Copy the fixture - Purpose: Protect committed files
    copy_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance").join(entry.fixture), &temporary);
    // Conditional block: If an edit was given then rewrite the file - Purpose: Plant the repeated key
    if let Some(edit) = edited { let path = temporary.join(entry.file); let text = fs::read_to_string(&path).unwrap(); fs::write(&path, edit(&text)).unwrap(); }
    // Create a text variable called folder - Purpose: Substitute the placeholder
    let folder = temporary.to_string_lossy().to_string();
    // Create the argument list - Purpose: Mimic a real call
    let mut arguments = vec!["skew_guard_graph".to_string()];
    // Add every argument with the placeholder replaced - Purpose: Point at the copy
    arguments.extend(entry.arguments.iter().map(|item| item.replace("{fixture}", &folder)));
    // Run the command - Purpose: Get the real outcome
    let outcome = command_line_execute(arguments);
    // Remove the temporary copy - Purpose: Leave no litter
    let _ = fs::remove_dir_all(&temporary);
    // Return the outcome and the folder - Purpose: Let the caller mask the folder name
    (outcome, folder)
}

// Define a function called history_edit with a line number and an edit - Purpose: Plant the repeat in one line of a JSON Lines file
fn history_edit(line_index: usize, edit: Edit) -> impl Fn(&str) -> String {
    // Return the closure - Purpose: Edit only the chosen line
    move |text: &str| text.lines().enumerate().map(|(index, line)| if index == line_index { apply_edit(line, edit) } else { line.to_string() }).collect::<Vec<_>>().join("\n") + "\n"
}

// Define a function called refusal_failures with an edit kind - Purpose: Check that every entry point refuses that kind of repeat the same way
fn refusal_failures(edit: Edit) -> Vec<String> {
    // Create an empty list called failures - Purpose: Report every mismatch at once
    let mut failures = Vec::new();
    // Loop block: For each entry point - Purpose: Cover them all
    for entry in entries() {
        // Create the edit function - Purpose: Use the line editor for JSON Lines files
        let function: Box<dyn Fn(&str) -> String> = if entry.lines { Box::new(history_edit(1, edit)) } else { Box::new(move |text: &str| apply_edit(text, edit)) };
        // Skip the array edit for files that hold no array of objects - Purpose: Only test places that exist
        if matches!(edit, Edit::InsideArray) && entry.lines { continue; }
        // Run the edited command - Purpose: Get the outcome
        let (outcome, _) = run_entry(&entry, Some(function.as_ref()));
        // Parse the error line - Purpose: Check the error report
        let report: serde_json::Value = serde_json::from_str(outcome.standard_error.trim()).unwrap_or(serde_json::Value::Null);
        // Check the exit code, the kind, the empty output and the message - Purpose: The refusal must look like every other schema refusal
        let message = report["message"].as_str().unwrap_or("");
        // Record a failure when any part is wrong - Purpose: Name the entry point
        if outcome.exit_code != 2 || report["error_kind"] != "schema_invalid" || !outcome.standard_output.is_empty() || !message.contains("repeats the key \"zz_key\"") || !message.contains(" at line ") || !message.contains(" column ") { failures.push(format!("{} {:?}: exit {} output {:?} error {}", entry.name, edit, outcome.exit_code, outcome.standard_output.len(), outcome.standard_error)); }
    }
    // Return the failures - Purpose: Hand them to the test
    failures
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: A repeated key at the top level is refused at every entry point
fn every_entry_point_refuses_a_repeated_top_level_key() {
    // Check that nothing failed - Purpose: Fail with the list
    assert_eq!(refusal_failures(Edit::Top), Vec::<String>::new());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: A repeated key in a nested object is refused at every entry point
fn every_entry_point_refuses_a_repeated_nested_key() {
    // Check that nothing failed - Purpose: Fail with the list
    assert_eq!(refusal_failures(Edit::Nested), Vec::<String>::new());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: A repeated key in an object inside an array is refused at every entry point that has such an array
fn every_entry_point_refuses_a_repeated_key_inside_an_array_object() {
    // Check that nothing failed - Purpose: Fail with the list
    assert_eq!(refusal_failures(Edit::InsideArray), Vec::<String>::new());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Two spellings of one key are one key
fn every_entry_point_refuses_an_escaped_equal_key_pair() {
    // Check that nothing failed - Purpose: Fail with the list
    assert_eq!(refusal_failures(Edit::Escaped), Vec::<String>::new());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Unedited fixtures with distinct keys run exactly as before, and the recorded conformance output is unchanged
fn documents_with_distinct_keys_are_accepted_with_unchanged_output() {
    // Create the list of failures - Purpose: Report every mismatch at once
    let mut failures = Vec::new();
    // Loop block: For each entry point - Purpose: Cover them all
    for entry in entries() {
        // Run the unedited command - Purpose: Get the real outcome
        let (outcome, folder) = run_entry(&entry, None);
        // Read the recorded case - Purpose: Know whether this entry uses the recorded arguments
        let case_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance").join(entry.fixture);
        // Create the recorded expectations - Purpose: Compare byte for byte when the command is the recorded one
        let case: serde_json::Value = serde_json::from_str(&fs::read_to_string(case_path.join("case.json")).unwrap()).unwrap();
        // Create a flag - Purpose: Know if the recorded command was used
        let recorded = case["arguments"].as_array().unwrap().iter().map(|item| item.as_str().unwrap()).collect::<Vec<_>>() == entry.arguments.to_vec();
        // Conditional block: If recorded then compare output - Purpose: Prove identical bytes
        if recorded && outcome.standard_output.replace(&folder, "{fixture}") != fs::read_to_string(case_path.join("expected_output.txt")).unwrap() { failures.push(format!("{}: output differs", entry.name)); }
        // Check that the run did not refuse a repeated key - Purpose: Distinct keys must pass the checker
        if outcome.standard_error.contains("repeats the key") { failures.push(format!("{}: refused wrongly", entry.name)); }
    }
    // Check that nothing failed - Purpose: Fail with the list
    assert_eq!(failures, Vec::<String>::new());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: A malformed document that also repeats a key still gets the original parser error
fn malformed_json_still_reports_its_original_error() {
    // Create the list of failures - Purpose: Report every mismatch at once
    let mut failures = Vec::new();
    // Loop block: For each entry point - Purpose: Cover them all
    for entry in entries() {
        // Create the truncating edit - Purpose: Cut the file in the middle so that it is malformed
        let truncate = |text: &str| { let line_text: String = if entry.lines { text.lines().next().unwrap().to_string() } else { text.to_string() }; line_text[..line_text.len() / 2].to_string() };
        // Create the truncating edit with a repeat planted before the cut - Purpose: Prove malformed input is passed through
        let repeat_then_truncate = |text: &str| { let line_text: String = if entry.lines { text.lines().next().unwrap().to_string() } else { text.to_string() }; apply_edit(&line_text, Edit::Top)[..(line_text.len() / 2) + 24].to_string() };
        // Run both - Purpose: Compare the errors
        let (plain, folder_plain) = run_entry(&entry, Some(&truncate));
        // Run the version with the repeat - Purpose: Get its error
        let (repeated, folder_repeated) = run_entry(&entry, Some(&repeat_then_truncate));
        // Check that both report a schema error with an end-of-file or syntax message and no repeat message - Purpose: Original error unchanged
        if plain.exit_code != 2 || repeated.exit_code != 2 || repeated.standard_error.contains("repeats the key") || !repeated.standard_error.contains("The file is not valid for its schema") || plain.standard_error.replace(&folder_plain, "") .contains("repeats") { failures.push(format!("{}: {} / {} / {}", entry.name, plain.exit_code, repeated.exit_code, repeated.standard_error.replace(&folder_repeated, ""))); }
    }
    // Check that nothing failed - Purpose: Fail with the list
    assert_eq!(failures, Vec::<String>::new());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: The checker finds a repeat at the top level and names the key, line and column
fn the_checker_names_the_key_the_line_and_the_column() {
    // Create the document - Purpose: Put the repeat on the second line
    let message = message_of(repeated_json_key_checking_check(b"{\n \"first\": 1,\n \"first\": 2\n}", "file.json"));
    // Check the message - Purpose: It names the key and the position of the repeat
    assert_eq!(message, "The file repeats the key \"first\" at line 3 column 8");
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: The same key in two different objects is not a repeat
fn the_same_key_in_two_different_objects_is_accepted() {
    // Check a document where objects share key names - Purpose: Only keys inside one object count
    assert!(repeated_json_key_checking_check(b"{\"a\":{\"a\":1},\"b\":[{\"a\":1},{\"a\":2}],\"c\":{\"a\":{\"a\":3}}}", "file.json").is_ok());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Repeats at depth and in arrays inside arrays are found
fn deep_repeats_are_found() {
    // Check a repeat three levels down inside arrays - Purpose: The walk must reach every object
    assert!(repeated_json_key_checking_check(b"{\"a\":[[{\"b\":{\"c\":1,\"d\":2,\"c\":3}}]]}", "file.json").is_err());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Malformed text, empty text and non-JSON bytes pass through the checker without error
fn malformed_documents_pass_through_the_checker() {
    // Create the samples - Purpose: Cover several kinds of damage
    let samples: Vec<&[u8]> = vec![b"", b"{", b"{\"a\":1,\"a\":", b"not json", b"[1,2", b"\xff\xfe{\"a\":1,\"a\":2}", b"{\"a\":1} {\"a\":1,\"a\":2}", b"{\"a\":1,\"a\":2} trailing"];
    // Loop block: For each sample - Purpose: Check each
    for sample in samples {
        // Run the checker - Purpose: Every damaged sample must pass through
        let result = repeated_json_key_checking_check(sample, "file.json");
        // Check the sample passes - Purpose: Junk after a complete document is the parser's concern, so it passes through like the rest
        assert!(result.is_ok(), "{:?}", String::from_utf8_lossy(sample));
    }
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: A document nested deeper than the parser allows passes through so the parser reports its usual error
fn a_document_nested_beyond_the_parser_limit_passes_through() {
    // Create a very deep document with a repeat at the bottom - Purpose: The parser refuses depth, not the checker
    let deep = format!("{}{{\"a\":1,\"a\":2}}{}", "[".repeat(300), "]".repeat(300));
    // Check it - Purpose: Pass through
    assert!(repeated_json_key_checking_check(deep.as_bytes(), "file.json").is_ok());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: The escaped and plain forms of a key are the same key
fn escaped_and_plain_forms_of_a_key_are_the_same_key() {
    // Check a pair written two ways - Purpose: Keys compare as decoded text
    assert!(repeated_json_key_checking_check(b"{\"a\":1,\"\\u0061\":2}", "file.json").is_err());
    // Check a pair with a surrogate pair escape - Purpose: Decoded text must match for non-ASCII keys
    assert!(repeated_json_key_checking_check("{\"\u{1F600}\":1,\"\\ud83d\\ude00\":2}".as_bytes(), "file.json").is_err());
    // Check two different keys that merely look alike - Purpose: Different text is a different key
    assert!(repeated_json_key_checking_check(b"{\"a\":1,\"A\":2,\"a \":3}", "file.json").is_ok());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: The message prints the key and nothing else from the file, and cuts a very long key
fn the_message_never_prints_more_than_the_key() {
    // Create a document with a secret value after the repeat - Purpose: Prove values are never echoed
    let message = message_of(repeated_json_key_checking_check(b"{\"k\":\"SECRET-VALUE\",\"k\":\"OTHER-SECRET\"}", "file.json"));
    // Check the message - Purpose: No values appear
    assert!(!message.contains("SECRET") && message.contains("\"k\""), "{}", message);
    // Create a very long key - Purpose: The message stays short
    let long_key = "x".repeat(5000);
    // Check a document that repeats it - Purpose: The key is cut
    let long_message = message_of(repeated_json_key_checking_check(format!("{{\"{}\":1,\"{}\":2}}", long_key, long_key).as_bytes(), "file.json"));
    // Check the message length - Purpose: Never print an unbounded amount
    assert!(long_message.len() < 300, "{}", long_message.len());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: JSON Lines are checked one line at a time and the file line number is reported
fn json_lines_are_checked_per_line_with_the_file_line_number() {
    // Check lines that share a key across lines - Purpose: Different lines are different documents
    assert!(repeated_json_key_checking_check_lines(b"{\"a\":1}\n\n{\"a\":2}\n", "history.jsonl").is_ok());
    // Check a repeat on the fourth line, after a blank line - Purpose: The number counts blank lines too
    let message = message_of(repeated_json_key_checking_check_lines(b"{\"a\":1}\n\n{\"a\":2}\n{\"b\":{\"c\":1,\"c\":2}}\n", "history.jsonl"));
    // Check the message - Purpose: Line four is named
    assert!(message.starts_with("The file repeats the key \"c\" at line 4 column "), "{}", message);
    // Check that a damaged line passes through - Purpose: The existing reader reports it
    assert!(repeated_json_key_checking_check_lines(b"{\"a\":1}\n{broken\n", "history.jsonl").is_ok());
}

// Define a strategy for any JSON value - Purpose: Generate documents whose objects have distinct keys
fn any_value() -> impl Strategy<Value = serde_json::Value> {
    // Build the leaves - Purpose: Cover every scalar kind
    let leaf = prop_oneof![Just(serde_json::Value::Null), any::<bool>().prop_map(serde_json::Value::from), any::<i64>().prop_map(serde_json::Value::from), "[a-z\\\\\"\u{e9}\u{1F600} ]{0,6}".prop_map(serde_json::Value::from)];
    // Return the recursive strategy - Purpose: Nest arrays and objects
    leaf.prop_recursive(4, 40, 5, |inner| prop_oneof![prop::collection::vec(inner.clone(), 0..5).prop_map(serde_json::Value::from), prop::collection::btree_map("[a-c\u{e9}\"\\\\]{0,3}", inner, 0..5).prop_map(|map| serde_json::Value::Object(map.into_iter().collect()))])
}

// Run the property tests - Purpose: Check the rule on many generated documents
proptest! {
    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a property - Purpose: Any valid document with distinct keys passes the checker and parses to the same value as before
    fn distinct_key_documents_pass_and_parse_to_the_same_value(value in any_value(), pretty in any::<bool>()) {
        // Write the document - Purpose: Use both compact and pretty forms
        let text = if pretty { serde_json::to_string_pretty(&value).unwrap() } else { serde_json::to_string(&value).unwrap() };
        // Check it - Purpose: It must pass
        prop_assert!(repeated_json_key_checking_check(text.as_bytes(), "x").is_ok());
        // Parse it - Purpose: The checker must not change what parsing gives
        let parsed: serde_json::Value = serde_json::from_slice(text.as_bytes()).unwrap();
        // Compare - Purpose: Same value as the original
        prop_assert_eq!(parsed, value);
    }

    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a property - Purpose: Any object with one key written twice is refused wherever it sits
    fn a_repeated_key_is_refused_at_any_depth(keys in prop::collection::btree_set("[a-z]{1,4}", 1..5), depth in 0usize..5, array in any::<bool>()) {
        // Create the member list with the first key written twice - Purpose: Plant exactly one repeat
        let keys: Vec<String> = keys.into_iter().collect();
        // Build the object text - Purpose: Every key once, the first key again
        let members: Vec<String> = keys.iter().chain(std::iter::once(&keys[0])).map(|key| format!("\"{}\":1", key)).collect();
        // Create the innermost object - Purpose: The place of the repeat
        let mut text = format!("{{{}}}", members.join(","));
        // Loop block: Wrap it in objects or arrays - Purpose: Test every depth
        for _ in 0..depth { text = if array { format!("[{}]", text) } else { format!("{{\"w\":{}}}", text) }; }
        // Check it - Purpose: It must be refused
        prop_assert!(repeated_json_key_checking_check(text.as_bytes(), "x").is_err());
    }
}

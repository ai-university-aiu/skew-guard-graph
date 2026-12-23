// Import the command runner - Purpose: Run each recorded command in process
use skew_guard_graph::command_line::command_line_execute;
// Import the file system module - Purpose: Copy fixtures and read expectations
use std::fs;
// Import the path types - Purpose: Name folders
use std::path::{Path, PathBuf};

// Define a function called copy_folder with a source and a target - Purpose: Copy a fixture so commands that write history never touch the committed files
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

// Define a function called replay_case with the conformance root and a case name - Purpose: Replay one case and return its failures
fn replay_case(root: &Path, name: &str) -> Vec<String> {
    // Create the temporary folder path - Purpose: Isolate the run
    let temporary: PathBuf = std::env::temp_dir().join(format!("skew_guard_graph_conformance_{}_{}", std::process::id(), name));
    // Remove any old copy - Purpose: Start clean
    let _ = fs::remove_dir_all(&temporary);
    // Copy the fixture - Purpose: Protect committed files
    copy_folder(&root.join(name), &temporary);
    // Read the case description - Purpose: Know the command
    let case: serde_json::Value = serde_json::from_str(&fs::read_to_string(temporary.join("case.json")).unwrap()).unwrap();
    // Create a text variable called folder - Purpose: Substitute the placeholder
    let folder = temporary.to_string_lossy().to_string();
    // Create the argument list starting with the program name - Purpose: Mimic a real call
    let mut arguments = vec!["skew_guard_graph".to_string()];
    // Add every argument with the placeholder replaced - Purpose: Point at the copy
    arguments.extend(case["arguments"].as_array().unwrap().iter().map(|item| item.as_str().unwrap().replace("{fixture}", &folder)));
    // Run the command - Purpose: Get the real outcome
    let outcome = command_line_execute(arguments);
    // Create an empty list called failures - Purpose: Collect mismatches
    let mut failures = Vec::new();
    // Read the expected output - Purpose: Compare byte for byte
    let expected_out = fs::read_to_string(temporary.join("expected_output.txt")).unwrap();
    // Read the expected error output or nothing - Purpose: Compare byte for byte
    let expected_err = fs::read_to_string(temporary.join("expected_error.txt")).unwrap_or_default();
    // Record an exit code mismatch - Purpose: Catch changed gates
    if outcome.exit_code as i64 != case["expected_exit_code"].as_i64().unwrap() { failures.push(format!("{}: exit code {}", name, outcome.exit_code)); }
    // Record an output mismatch - Purpose: Catch changed reports
    if outcome.standard_output.replace(&folder, "{fixture}") != expected_out { failures.push(format!("{}: standard output differs", name)); }
    // Record an error output mismatch - Purpose: Catch changed errors
    if outcome.standard_error.replace(&folder, "{fixture}") != expected_err { failures.push(format!("{}: standard error differs", name)); }
    // Remove the temporary copy - Purpose: Leave no litter
    let _ = fs::remove_dir_all(&temporary);
    // Return the failures - Purpose: Hand them to the test
    failures
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test called conformance_every_case_replays_byte_for_byte - Purpose: Prove every recorded command still gives the recorded exit code and bytes
fn conformance_every_case_replays_byte_for_byte() {
    // Create the conformance folder path - Purpose: Find the fixtures
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    // Create the sorted list of case names - Purpose: Replay every case
    let mut names: Vec<String> = fs::read_dir(&root).unwrap().filter_map(|entry| entry.ok()).filter(|entry| entry.path().join("case.json").exists()).map(|entry| entry.file_name().to_string_lossy().to_string()).collect();
    // Sort the names - Purpose: Replay in a fixed order
    names.sort();
    // Check that the suite has not shrunk - Purpose: Catch deleted fixtures
    assert!(names.len() >= 25, "expected at least 25 conformance cases, found {}", names.len());
    // Create the list of all failures - Purpose: Report every mismatch at once
    let failures: Vec<String> = names.iter().flat_map(|name| replay_case(&root, name)).collect();
    // Check that nothing failed - Purpose: Fail the test with the list
    assert!(failures.is_empty(), "conformance failures: {:?}", failures);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test called conformance_two_runs_give_the_same_report_digest - Purpose: Prove determinism: the same inputs give the same digest twice
fn conformance_two_runs_give_the_same_report_digest() {
    // Create the fixture path - Purpose: Use the digest fixture
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance").join("fixture_four_platform_digest");
    // Create a text variable called folder - Purpose: Substitute the placeholder
    let folder = root.to_string_lossy().to_string();
    // Create a helper called run that runs the case and returns its output - Purpose: Run it twice
    let run = || { let mut arguments = vec!["skew_guard_graph".to_string()]; let case: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join("case.json")).unwrap()).unwrap(); arguments.extend(case["arguments"].as_array().unwrap().iter().map(|item| item.as_str().unwrap().replace("{fixture}", &folder))); command_line_execute(arguments).standard_output };
    // Check that both outputs are identical bytes - Purpose: Prove deterministic output
    assert_eq!(run(), run());
}

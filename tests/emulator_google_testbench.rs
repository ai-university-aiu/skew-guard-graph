// Compile this file only when the Google feature is on - Purpose: Keep the default test run free of cloud code
#![cfg(feature = "google_cloud")]

// Include the shared helpers - Purpose: Share the testbench setup between the two test programs
mod google_testbench_support;
// Import the helpers - Purpose: Use them below
use google_testbench_support::{run, Setup};
// Import the error helpers - Purpose: Check kinds and exit codes
use skew_guard_graph::error_model::{error_model_exit_code, ErrorKind};
// Import the storage trait - Purpose: Call the abilities
use skew_guard_graph::storage_adapter::StorageAdapter;

// Mark the test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: The adapter's real write, read back byte for byte through the adapter and through the JSON interface
fn adapter_write_reads_back_through_both_interfaces() {
    // Create the setup or skip - Purpose: Respect the switches
    let Some(setup) = Setup::new("write", true) else { return };
    // Create bytes holding every possible value - Purpose: Prove binary data survives unchanged
    let every_byte: Vec<u8> = (0..=255u8).collect();
    // Create a five megabyte pattern - Purpose: Prove a larger single request survives unchanged
    let large: Vec<u8> = (0..5 * 1024 * 1024u32).map(|index| (index % 251) as u8).collect();
    // Loop block: For each object - Purpose: Check each one
    for (name, bytes) in [("write/small.bin", every_byte), ("write/large.bin", large), ("write/empty.bin", Vec::new())] {
        // Write through the adapter - Purpose: The real write path
        setup.write(name, &bytes);
        // Read back through the adapter - Purpose: First interface
        assert_eq!(setup.storage.storage_adapter_read(&setup.at(name)).unwrap(), bytes, "adapter read of {}", name);
        // Read back through the JSON interface - Purpose: Second, independent interface
        assert_eq!(setup.json_read(name), bytes, "JSON read of {}", name);
        // Check it exists - Purpose: The true case
        assert!(setup.storage.storage_adapter_exists(&setup.at(name)), "{}", name);
    }
    // Check a missing object does not exist - Purpose: The false case
    assert!(!setup.storage.storage_adapter_exists(&setup.at("write/absent.bin")));
    // Overwrite an existing object - Purpose: A second write replaces the first, byte for byte
    setup.write("write/small.bin", b"replaced");
    // Check the replacement through both interfaces - Purpose: No stale bytes
    assert_eq!(setup.storage.storage_adapter_read(&setup.at("write/small.bin")).unwrap(), b"replaced");
    // Check through the JSON interface - Purpose: Same answer from the independent view
    assert_eq!(setup.json_read("write/small.bin"), b"replaced");
}

// Mark the test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Writing into a bucket that does not exist is refused with exit code three naming the location
fn write_to_missing_bucket_gives_exit_three() {
    // Create the setup or skip - Purpose: Respect the switches
    let Some(setup) = Setup::new("missing", true) else { return };
    // Create a location in a bucket that was never created - Purpose: The failure case
    let nowhere = format!("gs://{}-nowhere/a.json", setup.container);
    // Try the write - Purpose: Get the error
    let error = setup.storage.storage_adapter_write(&nowhere, b"x").unwrap_err();
    // Check kind, code and location - Purpose: Match the tool's rules
    assert!(error.error_kind == ErrorKind::LocationUnwritable && error_model_exit_code(error.error_kind) == 3 && error.location == nowhere, "{:?}", error);
}

// Mark the test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Objects the adapter wrote are all there when listed through the JSON interface, and the adapter's own listing is recorded as a limit of this emulator
fn listing_limit_and_adapter_written_objects() {
    // Create the setup or skip - Purpose: Respect the switches
    let Some(setup) = Setup::new("listing", true) else { return };
    // Loop block: For each name written out of order - Purpose: Write through the adapter
    for name in ["dir/b.json", "dir/c.json", "dir/a.json", "other.json"] { setup.write(name, name.as_bytes()); }
    // List through the JSON interface - Purpose: The independent view of what was stored
    let listed = setup.json_list("dir/");
    // Check the names - Purpose: The adapter wrote exactly these
    assert_eq!(listed, ["dir/a.json", "dir/b.json", "dir/c.json"]);
    // Ask the adapter to list - Purpose: Its list request is the XML style one, which the testbench answers with not found
    let outcome = setup.storage.storage_adapter_list(&setup.at("dir/"));
    // Conditional block: If the testbench now lists then fail so the documents are updated - Purpose: Never leave a stale claim of a limit
    if let Ok(names) = outcome { panic!("the testbench now answers the XML-style list ({:?}): update the Completion matrix and this test", names); }
    // Check the error is the readable-location kind with exit code three - Purpose: A refused list still follows the tool's error rules
    let error = outcome.unwrap_err();
    // Check the details - Purpose: Exit code three
    assert!(error.error_kind == ErrorKind::LocationUnreadable && error_model_exit_code(error.error_kind) == 3, "{:?}", error);
}

// Mark the test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: The check command reads inputs the adapter itself wrote and writes its result to Google with --out, and the written bytes equal the local-file result
fn check_command_inputs_and_output_through_the_adapter() {
    // Create the setup or skip - Purpose: Respect the switches
    let Some(setup) = Setup::new("headline", true) else { return };
    // Create the conformance root - Purpose: Find the fixtures
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    // Loop block: For each fixture - Purpose: Cover a clean, a warning and a failing case
    for name in ["fixture_four_platform_digest", "fixture_psi_warn", "fixture_kl_div_fail"] {
        // Loop block: For each file in the fixture - Purpose: Upload it through the adapter's own write
        for entry in std::fs::read_dir(root.join(name)).unwrap() { let entry = entry.unwrap(); setup.write(&format!("{}/{}", name, entry.file_name().to_string_lossy()), &std::fs::read(entry.path()).unwrap()); }
        // Read the case - Purpose: Know the arguments
        let case: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join(name).join("case.json")).unwrap()).unwrap();
        // Create the arguments with a given place and an optional output location - Purpose: Same command, different places
        let make = |place: &str, out: Option<&str>| -> Vec<String> { let mut list: Vec<String> = case["arguments"].as_array().unwrap().iter().map(|item| item.as_str().unwrap().replace("{fixture}", place)).collect(); if let Some(location) = out { list.push("--out".to_string()); list.push(location.to_string()); } list };
        // Create the local place - Purpose: The reference location
        let local_place = root.join(name).to_string_lossy().to_string();
        // Create the local output path in a unique temporary folder - Purpose: The reference output file
        let local_out = std::env::temp_dir().join(format!("skew-guard-graph-testbench-{}-{}.out", name, std::process::id()));
        // Run on local files writing a local file - Purpose: The reference result
        let reference = run(&setup.storage, &make(&local_place, Some(&local_out.to_string_lossy())));
        // Read the local output - Purpose: The reference bytes
        let local_bytes = std::fs::read(&local_out).unwrap_or_default();
        // Remove the local output - Purpose: Leave nothing behind
        let _ = std::fs::remove_file(&local_out);
        // Create the remote place and the Google output location - Purpose: Inputs and output both in the testbench
        let remote_place = setup.at(name);
        // Create the output name - Purpose: Where the tool writes its result
        let out_name = format!("{}/result.out", name);
        // Remember it for cleanup - Purpose: Delete it at the end
        setup.remember(&out_name);
        // Run on Google inputs writing to a Google output - Purpose: The headline command through the adapter's read and write
        let outcome = run(&setup.storage, &make(&remote_place, Some(&setup.at(&out_name))));
        // Compare the exit code and the error text - Purpose: Same behavior modulo the location text
        assert_eq!((outcome.0, outcome.1.replace(&remote_place, &local_place), outcome.2.replace(&remote_place, &local_place)), reference, "{}", name);
        // Check the promised exit code - Purpose: Prove the reference run is the real thing
        assert_eq!(reference.0 as i64, case["expected_exit_code"].as_i64().unwrap(), "{}", name);
        // Read the written result through the JSON interface - Purpose: The bytes the testbench really stored
        let stored = setup.json_read(&out_name);
        // Check the stored bytes equal the local result modulo the location text - Purpose: The written result is the same result
        assert_eq!(String::from_utf8(stored.clone()).unwrap().replace(&remote_place, &local_place), String::from_utf8(local_bytes).unwrap(), "{}", name);
        // Read the result back through the adapter - Purpose: Both interfaces agree
        assert_eq!(setup.storage.storage_adapter_read(&setup.at(&out_name)).unwrap(), stored, "{}", name);
        // Check that a nonempty result was written - Purpose: An empty object would be a silent failure
        assert!(!stored.is_empty(), "{}", name);
    }
}

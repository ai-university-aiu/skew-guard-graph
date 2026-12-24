// Compile this file only when the Google feature is on - Purpose: Keep the default test run free of cloud code
#![cfg(feature = "google_cloud")]

// Include the shared helpers - Purpose: Share the testbench setup between the two test programs
mod google_testbench_support;
// Import the helpers - Purpose: Use them below
use google_testbench_support::Setup;
// Import the error helpers - Purpose: Check kinds and exit codes
use skew_guard_graph::error_model::{error_model_exit_code, ErrorKind};
// Import the storage trait - Purpose: Call the abilities
use skew_guard_graph::storage_adapter::StorageAdapter;

// Mark the test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Record the testbench limit, with the adapter talking to it directly: the put request is accepted and the bytes are stored, but the testbench omits the entity tag and modified time that real Google always sends, so the client library reports the write as failed
fn direct_write_lands_but_the_reply_lacks_the_headers_real_google_sends() {
    // Create the setup with no forwarder or skip - Purpose: Respect the switches and talk to the testbench directly
    let Some(setup) = Setup::new("limits", false) else { return };
    // Remember the name - Purpose: Delete it at the end
    setup.remember("limit/direct.bin");
    // Write through the real adapter - Purpose: The real request goes straight to the testbench
    let outcome = setup.storage.storage_adapter_write(&setup.at("limit/direct.bin"), b"landed");
    // Conditional block: If the write now completes then fail so the documents are updated - Purpose: Never leave a stale claim of a limit
    if outcome.is_ok() { panic!("the testbench now sends the headers real Google sends: update the Completion matrix and this test"); }
    // Check the error kind and code - Purpose: A refused write is the unwritable kind with exit code three and no secret
    let error = outcome.unwrap_err();
    // Check the details - Purpose: Exit code three, the location named, the kind unwritable
    assert!(error.error_kind == ErrorKind::LocationUnwritable && error_model_exit_code(error.error_kind) == 3 && error.location == setup.at("limit/direct.bin"), "{:?}", error);
    // Check the bytes did land - Purpose: The request itself was accepted and stored, so the failure is only the missing reply headers
    assert_eq!(setup.json_read("limit/direct.bin"), b"landed");
}

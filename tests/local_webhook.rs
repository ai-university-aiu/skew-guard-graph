// Import the command runner - Purpose: Run dispatch for real
use skew_guard_graph::command_line::command_line_execute;
// Import the stream traits - Purpose: Speak a tiny bit of HTTP
use std::io::{Read, Write};
// Import the listener - Purpose: Act as a local webhook receiver
use std::net::TcpListener;

// Define a function called receive_one with a listener - Purpose: Accept one request, answer it, and return its body
fn receive_one(listener: &TcpListener) -> String {
    // Accept a connection - Purpose: Receive the post
    let (mut stream, _) = listener.accept().unwrap();
    // Create an empty byte list called buffer - Purpose: Collect the request
    let mut buffer = Vec::new();
    // Create a byte array called chunk - Purpose: Read in pieces
    let mut chunk = [0u8; 4096];
    // Loop block: Read until the whole body has arrived - Purpose: Handle split packets
    loop {
        // Read some bytes - Purpose: Get data
        let count = stream.read(&mut chunk).unwrap();
        // Keep them - Purpose: Assemble the request
        buffer.extend_from_slice(&chunk[..count]);
        // Create the text so far - Purpose: Look for the end
        let text = String::from_utf8_lossy(&buffer).to_string();
        // Conditional block: If the head is complete then perform the following actions - Purpose: Read the content length
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            // Create a number variable called length - Purpose: Know when the body ends
            let length: usize = head.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length:").map(|value| value.trim().parse().unwrap())).unwrap_or(0);
            // Answer and return the body when complete - Purpose: Finish the exchange
            if body.len() >= length { stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap(); return body.to_string(); }
        }
        // Return nothing when the stream ended early - Purpose: Avoid looping forever
        if count == 0 { return String::new(); }
    }
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Prove real delivery over the loopback address with a secret read from the environment
fn dispatch_delivers_slack_and_webhook_payloads_to_a_local_receiver_without_printing_the_secret() {
    // Create a listener on a free port - Purpose: Receive the posts
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    // Create the secret address - Purpose: Put it in the environment only
    let secret_url = format!("http://127.0.0.1:{}/secret-token-path", listener.local_addr().unwrap().port());
    // Set the environment variable - Purpose: Let the policy reference it
    std::env::set_var("SKEW_GUARD_WEBHOOK_TEST", &secret_url);
    // Create a temporary folder path - Purpose: Hold the policy
    let folder = std::env::temp_dir().join(format!("skew_guard_graph_webhook_{}", std::process::id()));
    // Create the folder - Purpose: Write into it
    std::fs::create_dir_all(&folder).unwrap();
    // Create two routes that use the same secret reference - Purpose: Test two channels
    let routes: Vec<serde_json::Value> = ["slack", "webhook"].iter().map(|channel| serde_json::json!({"route_identifier": channel, "channel": channel, "minimum_severity": "warn", "cooldown_seconds": 0, "destination_reference": "environment:SKEW_GUARD_WEBHOOK_TEST"})).collect();
    // Create the policy document - Purpose: Write it
    let policy = serde_json::json!({"schema_name": "policy_file", "schema_version": "1", "alert_routes": routes});
    // Write the policy file - Purpose: Give dispatch its routes
    std::fs::write(folder.join("policy.json"), policy.to_string()).unwrap();
    // Create the report path - Purpose: Dispatch its alerts
    let report = format!("{}/conformance/fixture_psi_fail/expected_output.txt", env!("CARGO_MANIFEST_DIR"));
    // Start a thread that receives two posts - Purpose: Run beside the command
    let receiver = std::thread::spawn(move || (receive_one(&listener), receive_one(&listener)));
    // Create the outcome of running dispatch - Purpose: Send for real
    let outcome = command_line_execute(["skew_guard_graph", "dispatch", "--report", &report, "--policy", folder.join("policy.json").to_str().unwrap()].iter().map(|item| item.to_string()).collect());
    // Collect the two bodies - Purpose: Check them
    let (first, second) = receiver.join().unwrap();
    // Check the exit code is zero - Purpose: Match a successful delivery
    assert_eq!(outcome.exit_code, 0, "{}", outcome.standard_error);
    // Check the chat payload names the feature - Purpose: Match the Slack format
    assert!(serde_json::from_str::<serde_json::Value>(&first).unwrap()["text"].as_str().unwrap().contains("Feature income"));
    // Check the generic payload is the alert - Purpose: Match the webhook format
    assert!(serde_json::from_str::<serde_json::Value>(&second).unwrap()["alert_identifier"].is_string());
    // Check that the secret address is never printed - Purpose: Match requirement_secret_safety
    assert!(!outcome.standard_output.contains("secret-token-path") && !outcome.standard_error.contains("secret-token-path"));
    // Check that both deliveries were reported as sent - Purpose: Prove delivery
    assert!(outcome.standard_output.matches("\"status\": \"sent\"").count() == 2);
    // Remove the temporary folder - Purpose: Leave no litter
    let _ = std::fs::remove_dir_all(&folder);
}

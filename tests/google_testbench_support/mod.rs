// Allow items that only one of the two test files uses - Purpose: Two test programs share this folder and each uses a different part of it
#![allow(dead_code)]

// Import the parser trait - Purpose: Build command lines in tests
use clap::Parser;
// Import the command line type - Purpose: Parse arguments
use skew_guard_graph::command_arguments::Cli;
// Import the clock - Purpose: Build the services bundle
use skew_guard_graph::clock_adapter::SystemClock;
// Import the runner - Purpose: Run commands against the emulator
use skew_guard_graph::command_line::command_line_run;
// Import the services bundle - Purpose: Pass the adapters
use skew_guard_graph::command_support::Services;
// Import the real router - Purpose: Test exactly what the command line uses
use skew_guard_graph::platform_storage::platform_storage_new;
// Import the notifier and secrets - Purpose: Build the services bundle
use skew_guard_graph::{notification_adapter::HttpNotifier, secret_adapter::LocalSecrets};
// Import the storage trait - Purpose: Call the abilities
use skew_guard_graph::storage_adapter::StorageAdapter;
// Import the hash helper - Purpose: Make the stand-in entity tag the real service would send
use sha2::{Digest, Sha256};
// Import the input and output traits - Purpose: Read and write sockets
use std::io::{BufRead, BufReader, Read, Write};
// Import the socket types - Purpose: Run the small header-adding forwarder
use std::net::{TcpListener, TcpStream};
// Import the shared pointer, mutex, once guard and cell - Purpose: Share state between test threads
use std::sync::{Mutex, Once, OnceLock};

// Define the default address of Google's own storage-testbench - Purpose: Name the one endpoint these tests touch unless GOOGLE_TESTBENCH_HOST names another local address
const TESTBENCH_DEFAULT_HOST: &str = "127.0.0.1:9000";

// Define a function called testbench_host - Purpose: Read the address from GOOGLE_TESTBENCH_HOST or use the local default
pub fn testbench_host() -> String {
    // Return the variable or the default - Purpose: One documented place for the address
    std::env::var("GOOGLE_TESTBENCH_HOST").ok().filter(|text| !text.trim().is_empty()).unwrap_or_else(|| TESTBENCH_DEFAULT_HOST.to_string())
}

// Define a function called encode_segment with text - Purpose: Percent-encode an object name for the JSON interface
pub fn encode_segment(text: &str) -> String {
    // Return the text with every byte outside the safe set encoded - Purpose: Slashes become %2F as the interface requires
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { (byte as char).to_string() } else { format!("%{:02X}", byte) }).collect()
}

// Define a function called testbench_answers - Purpose: Report whether the testbench answers, so the tests skip with a note when it does not
pub fn testbench_answers() -> bool {
    // Create the probe address - Purpose: A plain JSON-interface listing request
    let address = format!("http://{}/storage/v1/b?project=skew-guard-graph-test", testbench_host());
    // Return true when any http answer comes back - Purpose: Even an error status proves the service is listening
    match ureq::get(&address).call() { Ok(_) => true, Err(ureq::Error::Status(_, _)) => true, Err(_) => false }
}

// Define a function called forward_one with a client stream - Purpose: Serve every request on one connection by passing it to the testbench and adding the headers real Google always sends
fn forward_one(mut client: TcpStream) {
    // Create the buffered reader - Purpose: Read request lines
    let mut reader = BufReader::new(client.try_clone().unwrap());
    // Loop block: Serve requests until the connection closes - Purpose: The client keeps connections alive
    loop {
        // Read the request line - Purpose: Method and path
        let mut line = String::new();
        // Conditional block: If nothing more arrives then stop - Purpose: The client closed the connection
        if reader.read_line(&mut line).unwrap_or(0) == 0 { return; }
        // Split the request line - Purpose: Find the method and the path
        let mut parts = line.split_whitespace();
        // Take the method - Purpose: Forward it unchanged
        let method = parts.next().unwrap_or("GET").to_string();
        // Take the path - Purpose: Forward it unchanged
        let path = parts.next().unwrap_or("/").to_string();
        // Create the header list and the body length - Purpose: Forward the headers that matter
        let mut headers: Vec<(String, String)> = Vec::new();
        // Create the length holder - Purpose: Know how many body bytes follow
        let mut length = 0usize;
        // Loop block: Read the header lines - Purpose: Collect them until the blank line
        loop {
            // Read one header line - Purpose: Name and value
            let mut header = String::new();
            // Conditional block: If the stream ended then stop - Purpose: Avoid spinning
            if reader.read_line(&mut header).unwrap_or(0) == 0 { return; }
            // Trim the line ending - Purpose: Clean the text
            let header = header.trim_end().to_string();
            // Conditional block: If the line is blank then the headers are over - Purpose: Stop reading headers
            if header.is_empty() { break; }
            // Split name and value - Purpose: Keep what the testbench needs
            if let Some((name, value)) = header.split_once(':') { let (name, value) = (name.trim().to_lowercase(), value.trim().to_string()); if name == "content-length" { length = value.parse().unwrap_or(0); } else if name == "content-type" || name == "range" { headers.push((name, value)); } }
        }
        // Read the body - Purpose: The bytes of a put request
        let mut body = vec![0u8; length];
        // Fill it - Purpose: Read exactly the announced length
        if reader.read_exact(&mut body).is_err() { return; }
        // Create the request to the testbench - Purpose: Pass it on unchanged
        let mut request = ureq::request(&method, &format!("http://{}{}", testbench_host(), path));
        // Loop block: Copy the kept headers - Purpose: Content type and range
        for (name, value) in &headers { request = request.set(name, value); }
        // Send it and take the answer whether it is a success or an error status - Purpose: Pass every answer on
        let response = match request.send_bytes(&body) { Ok(response) => response, Err(ureq::Error::Status(_, response)) => response, Err(_) => { let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n"); return; } };
        // Take the status - Purpose: Pass it on
        let status = response.status();
        // Create the header text and look for the headers the library requires - Purpose: Pass the testbench headers on
        let mut out = String::new();
        // Create the generation holder - Purpose: Derive the entity tag from it when present
        let mut generation = String::new();
        // Loop block: For each answer header - Purpose: Copy those worth keeping
        for name in response.headers_names() {
            // Take the value or skip the header - Purpose: A header without a value is dropped
            let Some(value) = response.header(&name) else { continue };
            // Create the lowercase name - Purpose: Compare names without case
            let lower = name.to_lowercase();
            // Conditional block: If this is the generation then remember it - Purpose: It becomes the entity tag
            if lower == "x-goog-generation" { generation = value.to_string(); }
            // Skip the headers this forwarder rewrites - Purpose: Avoid sending a length or connection header twice
            if lower == "content-length" || lower == "connection" || lower == "transfer-encoding" || lower == "server" { continue; }
            // Copy the header - Purpose: Pass it on to the client
            out.push_str(&format!("{}: {}\r\n", name, value));
        }
        // Create the entity tag - Purpose: Real Google sends one on every object answer; the testbench omits it. Use the generation for objects, or a hash of the body for a put
        let tag = if generation.is_empty() { format!("{:x}", Sha256::digest(&body)) } else { generation };
        // Add the entity tag and a modified time - Purpose: The two headers the client library requires and real Google always sends
        out.push_str(&format!("ETag: \"{}\"\r\nLast-Modified: Thu, 01 Jan 2026 00:00:00 GMT\r\n", tag));
        // Read the answer body - Purpose: Pass it on, unless the request was a header request
        let mut answer = Vec::new();
        // Read it - Purpose: Collect the bytes
        let _ = response.into_reader().read_to_end(&mut answer);
        // Create the length to announce - Purpose: A header request announces the object length but sends no body, so use the testbench's own content range or the body length
        let announced = answer.len();
        // Write the status line, headers and length - Purpose: Answer the client
        let head = format!("HTTP/1.1 {} X\r\n{}Content-Length: {}\r\n\r\n", status, out, announced);
        // Send the head and the body - Purpose: Finish the answer
        if client.write_all(head.as_bytes()).is_err() || client.write_all(&answer).is_err() { return; }
    }
}

// Define a function called shim_address - Purpose: Start the small header-adding forwarder once and return its address, for tests that need the adapter to complete against the testbench
pub fn shim_address() -> String {
    // Create the once cell holding the address - Purpose: Start a single forwarder per process
    static ADDRESS: OnceLock<String> = OnceLock::new();
    // Return the address, starting the forwarder on first use - Purpose: Share it between tests
    ADDRESS.get_or_init(start_forwarder).clone()
}

// Define a function called start_forwarder - Purpose: Bind a local port and serve connections on background threads
fn start_forwarder() -> String {
    // Run the start steps - Purpose: Keep them in one place
    {
        // Bind a free local port - Purpose: Never touch another builder's port
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        // Read the address - Purpose: Hand it to the adapter
        let address = listener.local_addr().unwrap().to_string();
        // Start the accepting thread - Purpose: Serve connections for the life of the test program
        std::thread::spawn(move || { for stream in listener.incoming().flatten() { std::thread::spawn(move || forward_one(stream)); } });
        // Return the address - Purpose: Use it in the environment setting
        address
    }
}

// Define a function called prepare_environment with the host the adapter should use - Purpose: Remove every real cloud setting and point the Google adapter at that host, once per process
pub fn prepare_environment(adapter_host: &str) {
    // Create the once guard - Purpose: Set the process environment a single time before any client is built
    static ONCE: Once = Once::new();
    // Run the setup once - Purpose: Avoid races between parallel tests
    ONCE.call_once(|| {
        // Loop block: For each existing variable - Purpose: Make sure no real credential or endpoint can be picked up
        for (key, _) in std::env::vars() { if key.starts_with("AWS_") || key.starts_with("GOOGLE_APPLICATION") || key.starts_with("AZURE_") || key == "STORAGE_EMULATOR_HOST" { std::env::remove_var(key); } }
        // Point the Google adapter at the chosen host by the standard convention - Purpose: The setting the adapter reads
        std::env::set_var("STORAGE_EMULATOR_HOST", adapter_host);
    });
}

// Define a structure called Setup - Purpose: Hold one test's unique bucket, its router and the names it wrote so they can be deleted
pub struct Setup {
    // Declare the field container - Purpose: The unique bucket name
    pub container: String,
    // Declare the field storage - Purpose: The real router the command line uses
    pub storage: skew_guard_graph::platform_storage::PlatformStorage,
    // Declare the field written - Purpose: Object names to delete at the end through the JSON interface
    written: Mutex<Vec<String>>,
}

// Define the methods of Setup - Purpose: Group creation, naming and checking
impl Setup {
    // Define a function called new with a test name and a flag for the forwarder - Purpose: Create the bucket in the testbench, or return nothing and print a note when tests are disabled or the testbench is down
    pub fn new(name: &str, through_forwarder: bool) -> Option<Setup> {
        // Conditional block: If tests are not enabled then print the note and stop - Purpose: Keep cargo test hermetic by default
        if std::env::var("EMULATOR_TESTS").map(|value| value != "1").unwrap_or(true) { println!("skipped {}: set EMULATOR_TESTS=1 to run against the local emulators", name); return None; }
        // Conditional block: If the testbench does not answer then print the note and stop - Purpose: Skip cleanly instead of failing
        if !testbench_answers() { println!("skipped {}: the storage-testbench does not answer at {} (set GOOGLE_TESTBENCH_HOST)", name, testbench_host()); return None; }
        // Choose the host the adapter will use - Purpose: Either the forwarder or the testbench directly
        let adapter_host = if through_forwarder { shim_address() } else { testbench_host() };
        // Prepare the environment - Purpose: Point the adapter at that host
        prepare_environment(&adapter_host);
        // Create the unique bucket name - Purpose: Start with the tool name and never clash with the other builders
        let container = format!("skew-guard-graph-testbench-{}-{}", name, std::process::id());
        // Create the bucket through the JSON interface - Purpose: The testbench creates buckets only this way
        let created = ureq::post(&format!("http://{}/storage/v1/b?project=skew-guard-graph-test", testbench_host())).set("Content-Type", "application/json").send_string(&format!("{{\"name\":\"{}\"}}", container)).map(|response| response.status());
        // Check the creation worked - Purpose: Fail loudly when the testbench misbehaves
        assert!(matches!(created, Ok(200) | Ok(201)), "the testbench did not create {}: {:?}", container, created.map_err(|error| error.to_string()));
        // Return the setup - Purpose: Hand it to the test
        Some(Setup { container, storage: platform_storage_new(), written: Mutex::new(Vec::new()) })
    }

    // Define a function called at with a name - Purpose: Build the full location of an object
    pub fn at(&self, name: &str) -> String { format!("gs://{}/{}", self.container, name) }

    // Define a function called remember with a name - Purpose: Delete the object at the end
    pub fn remember(&self, name: &str) { self.written.lock().unwrap().push(name.to_string()); }

    // Define a function called write with a name and bytes - Purpose: Write through the real adapter and remember the name
    pub fn write(&self, name: &str, bytes: &[u8]) {
        // Remember first - Purpose: Clean up even when the write fails half way
        self.remember(name);
        // Write through the real router - Purpose: Exercise the real Google write path
        self.storage.storage_adapter_write(&self.at(name), bytes).expect("the adapter write to the testbench failed");
    }

    // Define a function called json_list with a prefix - Purpose: List object names through the JSON interface, independent of the adapter
    pub fn json_list(&self, prefix: &str) -> Vec<String> {
        // Create the listing address - Purpose: The JSON interface lists with a prefix query
        let address = format!("http://{}/storage/v1/b/{}/o?prefix={}", testbench_host(), self.container, encode_segment(prefix));
        // Read and parse the answer - Purpose: Get the item list
        let answer: serde_json::Value = serde_json::from_str(&ureq::get(&address).call().expect("the JSON listing failed").into_string().unwrap()).unwrap();
        // Collect the names, sorted - Purpose: Compare with the expected list
        let mut names: Vec<String> = answer["items"].as_array().map(|items| items.iter().map(|item| item["name"].as_str().unwrap().to_string()).collect()).unwrap_or_default();
        // Sort them - Purpose: Stable comparison
        names.sort();
        // Return them - Purpose: Hand them to the test
        names
    }

    // Define a function called json_read with a name - Purpose: Read the object back through the JSON interface, independent of the adapter
    pub fn json_read(&self, name: &str) -> Vec<u8> {
        // Create the media download address - Purpose: The JSON interface returns the raw bytes with alt=media
        let address = format!("http://{}/storage/v1/b/{}/o/{}?alt=media", testbench_host(), self.container, encode_segment(name));
        // Create the buffer - Purpose: Collect every byte
        let mut bytes = Vec::new();
        // Read the whole body - Purpose: Compare it byte for byte
        ureq::get(&address).call().expect("the JSON read from the testbench failed").into_reader().read_to_end(&mut bytes).unwrap();
        // Return the bytes - Purpose: Hand them to the comparison
        bytes
    }
}

// Implement the drop behavior for Setup - Purpose: Delete everything the test created even when it fails
impl Drop for Setup {
    // Define the drop function - Purpose: Clean the shared emulator through the JSON interface, because the XML delete is not implemented there
    fn drop(&mut self) {
        // Loop block: For each written name - Purpose: Delete the object first
        for name in self.written.lock().map(|names| names.clone()).unwrap_or_default() { let _ = ureq::delete(&format!("http://{}/storage/v1/b/{}/o/{}", testbench_host(), self.container, encode_segment(&name))).call(); }
        // Delete the bucket - Purpose: Leave nothing behind
        let _ = ureq::delete(&format!("http://{}/storage/v1/b/{}", testbench_host(), self.container)).call();
    }
}

// Define a function called run with the storage and arguments - Purpose: Run one command line against the given storage
pub fn run(storage: &dyn StorageAdapter, arguments: &[String]) -> (i32, String, String) {
    // Create the full argument list - Purpose: Mimic a real call
    let mut full = vec!["skew_guard_graph".to_string()];
    // Add the arguments - Purpose: Build the command
    full.extend(arguments.iter().cloned());
    // Parse them - Purpose: Use the real parser
    let cli = Cli::try_parse_from(full).unwrap();
    // Create the services bundle - Purpose: Use the given storage
    let services = Services { storage, secrets: &LocalSecrets, notifier: &HttpNotifier, clock: &SystemClock };
    // Run the command - Purpose: Get the outcome
    let outcome = command_line_run(&cli, &services);
    // Return the parts - Purpose: Compare them
    (outcome.exit_code, outcome.standard_output, outcome.standard_error)
}

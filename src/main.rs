// Import the write trait - Purpose: Print without panicking on a closed pipe
use std::io::Write;

// Define a function called main - Purpose: Start the program as a thin shell over the library
fn main() {
    // Replace the panic message with a short internal_fault report and exit code five - Purpose: Never print a stack trace by default
    std::panic::set_hook(Box::new(|_| { eprintln!("{{\"error_kind\":\"internal_fault\",\"location\":\"program\",\"message\":\"The program hit an internal fault\",\"remediation\":\"Report this with the command you ran\"}}"); std::process::exit(5); }));
    // Create the outcome by running the library - Purpose: Keep every capability in the library
    let outcome = skew_guard_graph::command_line::command_line_execute(std::env::args().collect());
    // Print the output - Purpose: Give the result to the caller
    let _ = std::io::stdout().write_all(outcome.standard_output.as_bytes());
    // Print the messages - Purpose: Give errors to the caller
    let _ = std::io::stderr().write_all(outcome.standard_error.as_bytes());
    // Exit with the chosen code - Purpose: Let pipelines act on the result
    std::process::exit(outcome.exit_code);
}

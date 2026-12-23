// Define a trait called ClockAdapter - Purpose: Keep the system clock and sleeping at the edge so tests can fake them
pub trait ClockAdapter {
    // Declare the ability to read the current time in seconds since 1970 - Purpose: Supply current_time to the core
    fn clock_adapter_now_seconds(&self) -> i64;
    // Declare the ability to pause - Purpose: Space out delivery retries
    fn clock_adapter_pause_milliseconds(&self, milliseconds: u64);
}

// Define a structure called SystemClock - Purpose: Provide the real clock
pub struct SystemClock;

// Implement ClockAdapter for SystemClock - Purpose: Provide the real version
impl ClockAdapter for SystemClock {
    // Define the now ability - Purpose: Read the system clock
    fn clock_adapter_now_seconds(&self) -> i64 {
        // Return the seconds since 1970 - Purpose: Give the current time
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0)
    }
    // Define the pause ability - Purpose: Sleep between retries
    fn clock_adapter_pause_milliseconds(&self, milliseconds: u64) {
        // Sleep for the given time - Purpose: Give a failing service time to recover
        std::thread::sleep(std::time::Duration::from_millis(milliseconds));
    }
}

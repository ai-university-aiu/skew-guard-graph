// Define a function called time_stamp_days_from_civil with a year, month and day - Purpose: Count days since 1970-01-01 without any calendar library
fn time_stamp_days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // Create a number variable called adjusted_year that treats January and February as part of the previous year - Purpose: Move the leap day to the end of the counting year
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    // Create a number variable called era holding the four-hundred-year block - Purpose: Use the repeating Gregorian cycle
    let era = adjusted_year.div_euclid(400);
    // Create a number variable called year_of_era holding the year inside the block - Purpose: Prepare the day count inside the cycle
    let year_of_era = adjusted_year - era * 400;
    // Create a number variable called month_index counting months from March - Purpose: Make February the last month of the counting year
    let month_index = (month + 9) % 12;
    // Create a number variable called day_of_year - Purpose: Count days from the first of March
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    // Create a number variable called day_of_era counting days inside the block - Purpose: Include leap days correctly
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    // Return the days since 1970-01-01 - Purpose: Give the caller a single comparable number
    era * 146097 + day_of_era - 719468
}

// Define a function called time_stamp_parse with text - Purpose: Read a UTC instant such as 2026-12-23T10:30:00Z into seconds since 1970
pub fn time_stamp_parse(text: &str) -> Option<i64> {
    // Create a text variable called trimmed without surrounding spaces - Purpose: Tolerate stray spaces in policy files
    let trimmed = text.trim();
    // Conditional block: Split the text at the letter T when it has one - Purpose: Accept both a date alone and a date with a time
    let (date_part, time_part) = match trimmed.split_once('T') {
        // If a time part exists then keep it without the trailing Z - Purpose: Read the time digits only
        Some((date_text, time_text)) => (date_text, time_text.trim_end_matches('Z')),
        // Otherwise use midnight - Purpose: Treat a plain date as the start of that day
        None => (trimmed, "00:00:00"),
    };
    // Create a list of numbers from the date pieces - Purpose: Get year, month and day
    let date_numbers: Vec<i64> = date_part.split('-').filter_map(|piece| piece.parse::<i64>().ok()).collect();
    // Create a list of numbers from the time pieces - Purpose: Get hour, minute and second
    let time_numbers: Vec<i64> = time_part.split(':').filter_map(|piece| piece.parse::<i64>().ok()).collect();
    // Conditional block: If either part does not have three numbers then perform the following actions - Purpose: Refuse malformed instants
    if date_numbers.len() != 3 || time_numbers.len() != 3 {
        // Return nothing to the calling function - Purpose: Signal that the text is not a valid instant
        return None;
    }
    // Conditional block: If the month or day is out of range then perform the following actions - Purpose: Refuse impossible dates
    if date_numbers[1] < 1 || date_numbers[1] > 12 || date_numbers[2] < 1 || date_numbers[2] > 31 {
        // Return nothing to the calling function - Purpose: Signal that the date is invalid
        return None;
    }
    // Create a number variable called days from the civil date - Purpose: Convert the date to a day count
    let days = time_stamp_days_from_civil(date_numbers[0], date_numbers[1], date_numbers[2]);
    // Return days times the seconds in a day plus the time of day - Purpose: Give the caller seconds since 1970
    Some(days * 86400 + time_numbers[0] * 3600 + time_numbers[1] * 60 + time_numbers[2])
}

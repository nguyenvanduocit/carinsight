fn main() -> Result<(), String> {
    let input = std::env::args().nth(1).unwrap_or_else(|| "{}".to_owned());
    let query = serde_json::from_str(&input).map_err(|e| e.to_string())?;
    println!("{}", car_core::presets::library(&query)?);
    Ok(())
}

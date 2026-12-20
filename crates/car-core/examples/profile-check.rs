fn main() -> Result<(), String> {
    let bytes = std::fs::read(std::env::args().nth(1).ok_or("usage: profile-check FILE")?)
        .map_err(|e| e.to_string())?;
    let p = car_core::profile::Profile::parse(&bytes)?;
    println!(
        "{}: {} signals, {} pages, {} columns",
        p.key(),
        p.signals.len(),
        p.grid.pages.len(),
        p.log.columns.len()
    );
    Ok(())
}

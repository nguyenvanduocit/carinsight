fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let file = args
        .next()
        .ok_or("profile-layout INPUT [WIDTH HEIGHT SCALE]")?;
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let input = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let w = args
        .next()
        .unwrap_or_else(|| "390".into())
        .parse()
        .map_err(|_| "bad width")?;
    let h = args
        .next()
        .unwrap_or_else(|| "844".into())
        .parse()
        .map_err(|_| "bad height")?;
    let scale = args
        .next()
        .unwrap_or_else(|| "3".into())
        .parse()
        .map_err(|_| "bad scale")?;
    let result = car_core::layout::report(&input, w, h, scale);
    println!("{result}");
    if result.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        std::process::exit(1)
    }
    Ok(())
}

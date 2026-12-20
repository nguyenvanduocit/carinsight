fn main() {
    println!(
        "{}",
        car_core::studio::library(std::env::args().nth(1).as_deref())
    );
}

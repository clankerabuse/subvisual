use clap::Parser;
use subvisual::{render, Args};

fn main() {
    if let Err(error) = render(Args::parse()) {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}

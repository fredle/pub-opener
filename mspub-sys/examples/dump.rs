//! Writes libmspub's drawing calls for a .pub file as JSON:
//! `cargo run --release --example dump -- <file.pub> <out.json>`
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(input), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("usage: dump <file.pub> <out.json>");
        std::process::exit(2);
    };
    let data = std::fs::read(input).expect("read input");
    match mspub_sys::parse(&data) {
        Ok(json) => std::fs::write(out, json).expect("write output"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

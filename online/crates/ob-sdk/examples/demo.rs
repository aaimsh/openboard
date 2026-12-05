//! Fills a new OpenBoard Online server with the requirements prototype's demo workspace
//! (`ob_sdk::demo`) and prints who can sign in (on stdout; what it did goes to stderr). A server
//! that is already set up is left alone.
//!
//! `cargo run -p ob-sdk --features demo --example demo -- <server> <setup token> <sample-data.json>`
use ob_sdk::demo::{self, Filled};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [server, token, sample] = args.as_slice() else {
        eprintln!("usage: demo <server> <setup token> <sample-data.json>");
        std::process::exit(2);
    };
    let file = std::fs::read_to_string(sample).unwrap_or_else(|e| {
        eprintln!("demo: can't read {sample}: {e}");
        std::process::exit(1);
    });
    match demo::fill(server, token, &file, demo::local_today()).await {
        Ok(Filled::Made) => eprintln!("Made the demo workspace {} on {server}.", demo::WORKSPACE),
        Ok(Filled::AlreadySetUp) => eprintln!("{server} is already set up, so its data stays as it is."),
        Err(e) => {
            eprintln!("demo: {e}");
            std::process::exit(1);
        }
    }
    print!("{}", demo::people_table());
}

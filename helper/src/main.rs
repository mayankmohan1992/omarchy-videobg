mod stream;
mod util;
mod videobg;
mod youtube;

use std::env;
use std::path::Path;

fn main() {
    let argv: Vec<String> = env::args().collect();
    let base = argv
        .first()
        .and_then(|p| Path::new(p).file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let (module, args): (String, &[String]) = if base == "youtube" {
        ("youtube".into(), &argv[1..])
    } else if base == "stream" {
        ("stream".into(), &argv[1..])
    } else if base == "videobg" {
        ("videobg".into(), &argv[1..])
    } else if let Some(first) = argv.get(1) {
        // Running the raw binary (e.g. during tests): helper <module> ...
        (first.clone(), &argv[2..])
    } else {
        ("videobg".into(), &argv[1..])
    };

    let code = match module.as_str() {
        "youtube" => youtube::main(args),
        "stream" => stream::main(args),
        "videobg" => videobg::main(args),
        _ => {
            util::err_json("unknown command");
            1
        }
    };
    std::process::exit(code);
}

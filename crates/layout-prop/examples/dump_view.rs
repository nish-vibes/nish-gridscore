//! Prints the layout JSON of an example score, for the UI's render tests.
//! cargo run -p layout-prop --example dump_view -- sketch
//! cargo run -p layout-prop --example dump_view -- stress 1000
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let project = match args.first().map(String::as_str) {
        Some("stress") => {
            score_model::examples::stress(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(1000))
        }
        _ => score_model::examples::canvas_sketch(),
    };
    print!("{}", layout_prop::layout(&project, 8).to_json().to_pretty());
}

//! Types (or pastes) text into the focused app with Sayzap's insertion path.
//! `cargo run -p sayzap-platform --example type_text -- type|paste "text"`
use sayzap_core::settings::InsertMethod;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let method = match args.first().map(String::as_str) {
        Some("paste") => InsertMethod::Paste,
        Some("auto") => InsertMethod::Auto,
        _ => InsertMethod::Type,
    };
    let text = args.get(1).cloned().unwrap_or_else(|| "Hello from Sayzap".into());
    let app = sayzap_platform::focused_app();
    eprintln!("focused app: {app:?}");
    match sayzap_platform::insert_text(&text, &method, true, app.as_ref()) {
        Ok(how) => eprintln!("inserted: {how:?}"),
        Err(e) => {
            eprintln!("failed: {e}");
            std::process::exit(1);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
}

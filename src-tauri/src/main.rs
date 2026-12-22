#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(zowncode_lib::TOOL_BRIDGE_FLAG) {
        zowncode_lib::tool_bridge();
        return;
    }
    if let Some(code) = zowncode_lib::before_start(&args) {
        std::process::exit(code);
    }
    zowncode_lib::run()
}

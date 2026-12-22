//! Tells the code what the built style and script are called, so their names can change with their contents.
fn main() {
    println!("cargo:rerun-if-changed=dist/names.json");
    let names = std::fs::read_to_string("dist/names.json").unwrap_or_default();
    let find = |k: &str| names.split('"').skip_while(|p| *p != k).nth(2).unwrap_or("").to_string();
    println!("cargo:rustc-env=FETCH_CSS={}", find("css"));
    println!("cargo:rustc-env=FETCH_JS={}", find("js"));
}

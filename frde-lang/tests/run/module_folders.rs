#[path = "module_folders/at_a_path.rs"]
mod at_a_path;
fn main() {
    println!("{}", at_a_path::from_the_file_beside_it());
}

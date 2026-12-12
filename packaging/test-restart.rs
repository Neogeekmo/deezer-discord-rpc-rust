#![windows_subsystem = "windows"]

// Stand in for the player in the isolated installer test only.
fn main() {
    let path = std::env::current_exe()
        .unwrap()
        .with_file_name("restart.txt");
    let argument = std::env::args().nth(1).unwrap_or_default();
    std::fs::write(path, argument).unwrap();
}

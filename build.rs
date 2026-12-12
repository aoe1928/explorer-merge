fn main() -> std::io::Result<()> {
    let icon = "assets/ExplorerMerge-character.ico";
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new()
        .set_icon(icon)
        .set("ProductName", "Explorer Merge")
        .set("FileDescription", "Explorer Merge")
        .set("OriginalFilename", "ExplorerMerge.exe")
        .compile()
}

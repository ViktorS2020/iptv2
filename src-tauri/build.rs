fn main() {
    // Повідомити cargo, що зміни в www/ потребують перекомпіляції
    println!("cargo:rerun-if-changed=../android-remote/www/app.js");
    println!("cargo:rerun-if-changed=../android-remote/www/index.html");
    println!("cargo:rerun-if-changed=../android-remote/www/style.css");
    tauri_build::build()
}

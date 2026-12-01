use colored::Colorize;

pub fn success(text: &str) {
    println!("{} {text}", "[SUCCESS]".green().bold());
}

pub fn error(text: &str) {
    eprintln!("{} {text}", "[ERR]".red().bold());
}

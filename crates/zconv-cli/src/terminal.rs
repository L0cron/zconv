use colored::Colorize;
use std::{
    io::{self, IsTerminal, Write},
    path::Path,
};

pub fn success(text: &str) {
    println!("{} {text}", "[SUCCESS]".green().bold());
}

pub fn error(text: &str) {
    eprintln!("{} {text}", "[ERR]".red().bold());
}

const MAX_FILENAME: usize = 10;
const MAX_BAR: usize = 40;

pub fn progress_columns() -> Option<usize> {
    let stderr = io::stderr();
    if !stderr.is_terminal() || std::env::var("TERM").as_deref() == Ok("dumb") {
        return None;
    }
    #[cfg(windows)]
    let _ = colored::control::set_virtual_terminal(true);
    let columns = terminal_width().or_else(|| {
        std::env::var("COLUMNS")
            .ok()
            .and_then(|value| value.parse().ok())
    });
    let columns = columns.unwrap_or(80);
    (columns >= 24).then_some(columns)
}

#[cfg(unix)]
fn terminal_width() -> Option<usize> {
    use std::os::fd::AsRawFd;
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // TIOCGWINSZ fills the supplied winsize for the terminal used by stderr.
    let result = unsafe { libc::ioctl(io::stderr().as_raw_fd(), libc::TIOCGWINSZ, &mut size) };
    (result == 0 && size.ws_col > 0).then_some(usize::from(size.ws_col))
}

#[cfg(not(unix))]
fn terminal_width() -> Option<usize> {
    None
}

pub struct ProgressDisplay<W> {
    writer: W,
    total: usize,
    completed: usize,
    columns: Option<usize>,
    file_percent: Option<u8>,
}

impl<W: Write> ProgressDisplay<W> {
    pub fn new(mut writer: W, total: usize, columns: Option<usize>) -> Self {
        let _ = writeln!(writer, "Total files: {total}");
        Self {
            writer,
            total,
            completed: 0,
            columns,
            file_percent: None,
        }
    }

    pub fn start(&mut self, input: &Path, output: &Path) {
        if self.columns.is_some() && self.completed > 0 {
            self.rewind(1);
        }
        self.file_percent = None;
        let _ = writeln!(
            self.writer,
            "{} -> {}",
            short_name(input),
            short_name(output)
        );
        if self.columns.is_some() {
            self.file_line("");
            if self.total > 1 {
                self.total_line();
            }
            let _ = self.writer.flush();
        }
    }

    pub fn update(&mut self, percent: u8) {
        if self.columns.is_none() || self.file_percent.is_some_and(|last| percent <= last) {
            return;
        }
        self.file_percent = Some(percent);
        self.rewind(1 + usize::from(self.total > 1));
        self.file_line("");
        if self.total > 1 {
            self.total_line();
        }
        let _ = self.writer.flush();
    }

    pub fn finish_file(&mut self, success: bool) {
        if success {
            self.completed += 1;
            self.file_percent = Some(100);
        }
        if self.columns.is_some() {
            self.rewind(1 + usize::from(self.total > 1));
        }
        self.file_line(if success { " ✓" } else { " ✗" });
    }

    pub fn show_total(&mut self, failed: bool) {
        if self.total > 1 && (self.columns.is_some() || failed || self.completed == self.total) {
            self.total_line();
            let _ = self.writer.flush();
        }
    }

    fn file_line(&mut self, mark: &str) {
        self.bar("└─", self.file_percent, mark);
    }

    fn total_line(&mut self) {
        let label = format!("-> {}/{}", self.completed, self.total);
        let percent = (self.completed * 100 / self.total) as u8;
        self.bar(
            &label,
            Some(percent),
            if self.completed == self.total {
                " ✓"
            } else {
                ""
            },
        );
    }

    fn bar(&mut self, label: &str, percent: Option<u8>, mark: &str) {
        // Leave one unused column so autowrap cannot introduce an extra row.
        let width = self
            .columns
            .unwrap_or(80)
            .saturating_sub(label.chars().count() + 15)
            .min(MAX_BAR);
        let filled = usize::from(percent.unwrap_or_default()) * width / 100;
        let amount = percent.map_or_else(|| "--".to_owned(), |value| value.to_string());
        let _ = writeln!(
            self.writer,
            "{label} | {}{} | {amount:>3}%|>{mark}",
            "|".repeat(filled),
            "_".repeat(width - filled)
        );
    }

    fn rewind(&mut self, lines: usize) {
        // Clear only the progress area below the cursor we return to.
        let _ = write!(self.writer, "\x1b[{lines}F\x1b[J");
    }
}

fn short_name(path: &Path) -> String {
    let safe = |name: &std::ffi::OsStr| -> String {
        name.to_string_lossy()
            .chars()
            .map(|ch| if ch.is_control() { '�' } else { ch })
            .collect()
    };
    let name = safe(path.file_name().unwrap_or(path.as_os_str()));
    if name.chars().count() <= MAX_FILENAME {
        return name;
    }
    if let Some(extension) = path.extension() {
        let extension = safe(extension);
        let suffix_len = extension.chars().count() + 2;
        if suffix_len < MAX_FILENAME {
            let beginning: String = name.chars().take(MAX_FILENAME - suffix_len).collect();
            return format!("{beginning}….{extension}");
        }
    }
    let beginning: String = name.chars().take(MAX_FILENAME - 1).collect();
    format!("{beginning}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names_keep_a_readable_extension_and_fit_the_limit() {
        for (original, expected) in [
            ("video.mp4", "video.mp4"),
            ("path/example-video.webm", "exam….webm"),
            ("пример видео.mp4", "приме….mp4"),
            ("abcdefghijk.verylongextension", "abcdefghi…"),
            ("bad\nname.mp4", "bad�n….mp4"),
        ] {
            let name = short_name(Path::new(original));
            assert_eq!(name, expected);
            assert!(name.chars().count() <= MAX_FILENAME);
        }
    }

    #[test]
    fn live_progress_reaches_100_only_at_success_and_keeps_total_below() {
        let input = Path::new("input.mp4");
        let output = Path::new("out.webm");
        let mut writer = Vec::new();
        let mut display = ProgressDisplay::new(&mut writer, 3, Some(40));
        display.start(input, output);
        display.update(80);
        display.finish_file(true);
        display.show_total(false);
        display.start(input, output);
        display.update(40);
        display.finish_file(false);
        display.show_total(true);
        let text = String::from_utf8(writer).unwrap();

        assert_eq!(text.matches("100%|> ✓").count(), 1);
        assert!(text.contains("80%|>\n-> 0/3 |"));
        assert!(text.contains("100%|> ✓\n-> 1/3 |"));
        assert!(text.contains("40%|> ✗\n-> 1/3 |"));
        assert!(text.lines().last().unwrap().ends_with("33%|>"));
    }
}

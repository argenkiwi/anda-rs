use std::io;

pub trait Console {
    /// Writes `text` as-is (no newline).
    fn write(&mut self, text: &str);
    /// Reads one line, including its newline. Returns an empty string at end
    /// of input.
    fn read_line(&mut self) -> io::Result<String>;

    fn write_line(&mut self, text: &str) {
        self.write(text);
        self.write("\n");
    }
}
